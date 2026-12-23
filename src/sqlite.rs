//! SQLite database files read as the tables they hold: the b-tree pages walked, the records
//! decoded and the overflow chains followed. No SQL runs here, so a file written by any program
//! opens, and what a view or a trigger is stays what the schema table says it is: text to show.
//!
//! Nothing is taken on trust — a page number past the end of the file, a record header that runs
//! past its payload, a b-tree that reads a page twice all stop the walk with a message — because
//! a file from elsewhere is not known to be well formed. Only rowid tables are browsable: a
//! `WITHOUT ROWID` table and an index share the index b-tree, so both are named and refused.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use memmap2::Mmap;

use crate::codec::hex_encode;
use crate::jobs::{CancelToken, Progress};
use crate::sqldump::rows::{created_columns, csv_field, Column};

/// The first 16 bytes of every database file.
pub const MAGIC: &[u8; 16] = b"SQLite format 3\0";

/// Where the database header of page 1 ends and its b-tree header begins.
const DB_HEADER: usize = 100;
/// Offsets in the database header of the fields read here.
const PAGE_SIZE: usize = 16;
const RESERVED: usize = 20;
const COUNTER: usize = 24;
const IN_HEADER: usize = 28;
const FREELIST: usize = 32;
const SCHEMA_FORMAT: usize = 44;
const LARGEST_ROOT: usize = 52;
const ENCODING: usize = 56;
const VALID_FOR: usize = 92;

/// The lock-byte region: a file longer than this holds one page that no table can use.
const PENDING: u64 = 1 << 30;
/// A record longer than this is a broken file rather than a row: a cell's payload size is a
/// varint, and a payload is assembled whole in memory before it is decoded.
const MAX_ROW: u64 = 64 << 20;

/// The byte width of an integer of serial type 1 to 6, in that order.
const INT_BYTES: [usize; 6] = [1, 2, 3, 4, 6, 8];

/// A value of a row, as the file stores it.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Int(i64),
    Real(f64),
    Text(String),
    Blob(Vec<u8>),
}

impl Value {
    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }

    /// As a table shows it: nothing for NULL and `X'…'` for a blob, which is how a dump writes one.
    pub fn text(&self) -> String {
        match self {
            Value::Null => String::new(),
            Value::Int(i) => i.to_string(),
            Value::Real(r) => real(*r),
            Value::Text(s) => s.clone(),
            Value::Blob(b) => format!("X'{}'", hex_encode(b).to_uppercase()),
        }
    }

    /// As JSON: a number for an integer or a real, a string for a blob, and null for NULL.
    pub fn json(&self) -> String {
        match self {
            Value::Null => "null".into(),
            Value::Int(i) => i.to_string(),
            // Neither Infinity nor NaN is a JSON number, so a real that is one becomes null.
            Value::Real(r) if r.is_finite() => r.to_string(),
            Value::Real(_) => "null".into(),
            Value::Text(s) => serde_json::to_string(s).unwrap_or("null".into()),
            Value::Blob(b) => {
                serde_json::to_string(&format!("X'{}'", hex_encode(b).to_uppercase()))
                    .unwrap_or("null".into())
            }
        }
    }
}

/// A row of a table b-tree: its key and the values of its record.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub rowid: i64,
    pub values: Vec<Value>,
}

/// What the file says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub page_size: u32,
    pub reserved: u8,
    /// 1 for UTF-8, 2 for UTF-16 little-endian, 3 for UTF-16 big-endian.
    pub encoding: u8,
    /// The pages the file holds, the lock-byte page and any pointer map of them own.
    pub pages: u64,
    /// What page 1 claims the size is, which is only current when its change counter is.
    pub claimed: u64,
    pub schema_format: u32,
    pub free_pages: u32,
    /// Whether the file holds ptrmap pages, which no b-tree pointer points at.
    pub ptrmap: bool,
    /// What the `-wal` file beside it turns out to be, which is the rows this one does not have.
    pub wal: WalState,
}

impl Info {
    pub fn encoding_name(encoding: u8) -> &'static str {
        match encoding {
            1 => "UTF-8",
            2 => "UTF-16LE",
            3 => "UTF-16BE",
            _ => "unknown",
        }
    }

    /// The lines `verilume-cli sqlite FILE info` writes.
    pub fn text(&self, name: &str) -> String {
        use std::fmt::Write as _;
        let mut s = String::new();
        let _ = writeln!(s, "{name}: SQLite database");
        let _ = writeln!(
            s,
            "{} pages of {} bytes, {} reserved, {}",
            self.pages,
            self.page_size,
            self.reserved,
            Self::encoding_name(self.encoding),
        );
        let _ = writeln!(
            s,
            "schema format {}, {} free page(s), auto-vacuum {}",
            self.schema_format,
            self.free_pages,
            if self.ptrmap { "on" } else { "off" },
        );
        if self.claimed != self.pages {
            let _ = writeln!(
                s,
                "the header says {} pages, a count it last wrote for an older file",
                self.claimed
            );
        }
        match &self.wal {
            WalState::Absent => {}
            WalState::Refused(why) => {
                let _ = writeln!(s, "a -wal file beside it was not read: {why}");
            }
            WalState::Read {
                frames,
                pages,
                held,
                left,
            } => {
                let _ = writeln!(
                    s,
                    "a -wal file beside it was read: {frames} frame(s) rewrote {pages} page(s), \
                     {held} page(s) in all"
                );
                if *left > 0 {
                    let _ = writeln!(
                        s,
                        "{left} frame(s) of it belong to no transaction that finished"
                    );
                }
            }
        }
        s
    }
}

/// One row of the schema table: a table, an index, a view or a trigger.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    /// `table`, `index`, `view` or `trigger`.
    pub kind: String,
    pub name: String,
    /// The table an index or a trigger belongs to; empty for the rest.
    pub parent: String,
    /// The root of its b-tree; 0 for a view or a trigger, which store nothing.
    pub root: u32,
    /// The statement that made it, as the schema holds it.
    pub sql: String,
    /// The columns of a table, from its own `CREATE TABLE`.
    pub columns: Vec<Column>,
    /// Whether rows are keyed by rowid, which is what makes a table browsable.
    pub rowid: bool,
}

impl Object {
    /// Whether [`Db::rows`] can read it: an index b-tree holds no rows to show.
    pub fn browsable(&self) -> bool {
        self.kind == "table" && self.root != 0 && self.rowid
    }

    /// What a list of the schema says beside an object: where its b-tree starts, or why there is
    /// nothing to read there.
    pub fn list_note(&self) -> String {
        if self.browsable() {
            format!("{} columns, root page {}", self.columns.len(), self.root)
        } else if self.root == 0 {
            "stores nothing".into()
        } else if self.kind == "table" {
            format!("without a rowid, root page {}", self.root)
        } else {
            format!("root page {}", self.root)
        }
    }
}

/// A database file, mapped whole.
pub struct Db {
    map: Arc<Mmap>,
    page: usize,
    /// The bytes of a page that hold content: the page less its reserved tail.
    usable: usize,
    /// The page number of the lock-byte page, or 0 when the file is too short to hold one.
    lock: u32,
    pages: u64,
    encoding: u8,
    info: Info,
    /// The log beside the file, when reading it changed which pages the database has.
    wal: Option<Wal>,
}

impl std::fmt::Debug for Db {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Db").field("info", &self.info).finish()
    }
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

fn be2(b: &[u8], at: usize) -> u32 {
    u16::from_be_bytes([b[at], b[at + 1]]) as u32
}

fn be4(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// A big-endian integer of `n` bytes, 1 to 8, read as signed: the top bit of the first is its sign.
fn be_int(b: &[u8], at: usize, n: usize) -> i64 {
    let mut v = 0i64;
    for i in 0..n {
        v = v << 8 | i64::from(b[at + i]);
    }
    // Eight bytes fill the type, so what was read is already the two's complement of the value.
    if n == 8 {
        return v;
    }
    if b[at] & 0x80 != 0 {
        v.wrapping_sub(1i64 << (8 * n))
    } else {
        v
    }
}

/// The varint at `at` and where the next one starts: 1 to 9 bytes, big-endian, high bit to carry on.
fn varint(b: &[u8], mut at: usize) -> io::Result<(i64, usize)> {
    let mut v = 0u64;
    for i in 0..9 {
        let Some(&c) = b.get(at) else {
            return Err(bad("a varint runs off the end of the page"));
        };
        at += 1;
        if i == 8 {
            return Ok(((v << 8 | u64::from(c)) as i64, at));
        }
        v = v << 7 | u64::from(c & 0x7f);
        if c & 0x80 == 0 {
            return Ok((v as i64, at));
        }
    }
    Err(bad("a varint is longer than 9 bytes"))
}

/// A real as SQLite writes it, keeping the `.0` that tells it from an integer.
fn real(r: f64) -> String {
    if !r.is_finite() {
        return r.to_string();
    }
    let s = r.to_string();
    if s.contains(['.', 'e', 'E', 'n']) {
        s
    } else {
        format!("{s}.0")
    }
}

/// Whether the file is a database, from its magic string alone: cheap enough for a file filter.
pub fn is_sqlite(path: &Path) -> bool {
    let mut b = [0u8; 16];
    std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut b))
        .is_ok_and(|n| n == b.len() && &b == MAGIC)
}

/// The name of the write-ahead log of `path`, which holds what the database file does not yet.
pub fn wal_path(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_os_string();
    p.push("-wal");
    PathBuf::from(p)
}

/// The bytes a write-ahead log opens with, and the bytes that open each of its frames.
const WAL_HEADER: usize = 32;
const WAL_FRAME: usize = 24;
/// A log's magic, whose last bit says whether its checksums read their words little- or
/// big-endian. The pair a frame stores is big-endian either way.
const WAL_LE: u32 = 0x377f_0682;
const WAL_BE: u32 = 0x377f_0683;
/// The one log format there is.
const WAL_VERSION: u32 = 3_007_000;

/// What a log beside the database says the file is — which the file alone cannot say, because a
/// checkpoint moves the log's pages into it and then writes the log again from the front, so
/// between two checkpoints the newest rows live in the log and not in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WalState {
    /// No log, or a log with no frames in it: the file is the whole database.
    Absent,
    /// A log that is not one. Its own header is what says so, so nothing in it can be told from
    /// the bytes of an older log or of another database, and the file is read on its own — which is
    /// what SQLite does with it too, starting the log over rather than trusting it.
    Refused(String),
    /// A log that was read. `frames` of its frames belong to a transaction that finished and
    /// rewrote `pages` pages the file has older copies of; `held` is how many pages the database
    /// has once the last of them commits, which is what a page number is checked against after
    /// that. `left` counts the frames the log holds that no commit covers: the tail of a
    /// transaction whose writer never finished, and anything past a frame that did not verify.
    Read {
        frames: usize,
        pages: usize,
        held: u64,
        left: usize,
    },
}

/// The pages a log rewrote, as offsets into its own bytes.
///
/// Only frames that a commit covers are in here: a frame of an unfinished transaction is a page the
/// database never agreed to have. Of the frames that do, the last of a page wins, which is what a
/// log appending one frame per write means. The bytes are mapped and not copied, the way the
/// database file's are, because a log is a file and a copy of it is a second one on the heap.
struct Wal {
    map: Arc<Mmap>,
    page: usize,
    /// Where the content of the last committed frame for each page starts.
    at: std::collections::HashMap<u32, usize>,
    /// Frames a commit covers, frames that no commit reached, and the pages after the last commit.
    frames: usize,
    left: usize,
    held: u64,
}

/// One word of a log, read the way its magic says words are read.
fn wal_word(b: &[u8], le: bool) -> u32 {
    let w = [b[0], b[1], b[2], b[3]];
    if le {
        u32::from_le_bytes(w)
    } else {
        u32::from_be_bytes(w)
    }
}

/// SQLite's own running checksum over a whole number of word pairs: each sum takes a word of the
/// bytes and the other's value, so a reader that has verified frames up to here can continue from
/// the pair it ended with rather than read them again.
fn cksum(le: bool, bytes: &[u8], mut s0: u32, mut s1: u32) -> (u32, u32) {
    let mut at = 0;
    while at + 8 <= bytes.len() {
        let a = wal_word(&bytes[at..], le);
        let c = wal_word(&bytes[at + 4..], le);
        s0 = s0.wrapping_add(a).wrapping_add(s1);
        s1 = s1.wrapping_add(c).wrapping_add(s0);
        at += 8;
    }
    (s0, s1)
}

impl Wal {
    /// The committed frames of `path`, which has to be a log written for pages of `page` bytes.
    ///
    /// The walk is SQLite's recovery: a frame belongs to this log if its salts are the header's and
    /// its checksum is the one that follows the frame before it, and the log ends at the first
    /// frame that is neither. That is not a corruption to report — a log is written forward and
    /// reused from the front after a checkpoint, so what does not verify is either an older
    /// incarnation of it or a frame half written by a process that stopped.
    fn read(path: &Path, page: usize) -> io::Result<Wal> {
        let file = std::fs::File::open(path)?;
        if file.metadata()?.len() <= WAL_HEADER as u64 {
            return Err(bad("it holds no frames"));
        }
        // SAFETY: the log is mapped read only and never written by us. If another program changes
        // it under us the worst that follows is a frame that reads wrong, and a frame is checked
        // against its own checksum before any page of it is used.
        let map = unsafe { Mmap::map(&file) }?;
        let map = Arc::new(map);
        let b: &[u8] = &map;
        let magic = be4(b, 0);
        let le = match magic {
            WAL_LE => true,
            WAL_BE => false,
            _ => {
                return Err(bad(format!(
                    "it does not begin with a write-ahead log's magic (found {:08x})",
                    magic
                )));
            }
        };
        if be4(b, 4) != WAL_VERSION {
            return Err(bad(format!(
                "a log format of {} is not the {WAL_VERSION} that is written",
                be4(b, 4)
            )));
        }
        let size = be4(b, 8) as usize;
        if size != page {
            return Err(bad(format!(
                "it was written for pages of {size} bytes, not the database's {page}"
            )));
        }
        let (mut s0, mut s1) = cksum(le, &b[..24], 0, 0);
        if (s0, s1) != (be4(b, 24), be4(b, 28)) {
            return Err(bad("the checksum of its header is not what its bytes give"));
        }
        let step = WAL_FRAME + page;
        let salt = &b[16..24];
        let mut at = WAL_HEADER;
        let mut pages = std::collections::HashMap::new();
        // The frames since the last commit, which become pages only if a commit follows them.
        let mut run: Vec<(u32, usize)> = Vec::new();
        let mut walked = 0usize;
        let mut held = 0u64;
        while at + step <= b.len() {
            let head = &b[at..at + WAL_FRAME];
            let content = at + WAL_FRAME;
            let (a, c) = cksum(le, &head[..8], s0, s1);
            let (a, c) = cksum(le, &b[content..content + page], a, c);
            if &head[8..16] != salt || (a, c) != (be4(head, 16), be4(head, 20)) {
                break;
            }
            (s0, s1) = (a, c);
            let no = be4(head, 0);
            // A commit frame names the pages the database has once it lands, and a frame that names
            // none is a write that no transaction finished. No database reaches 2^31 pages, so a
            // count with the top bit set is not one this reader can use, and the rest of the field
            // is the count.
            let size = be4(head, 4) & 0x7fff_ffff;
            if no == 0 {
                break;
            }
            run.push((no, content));
            walked += 1;
            at += step;
            if size != 0 {
                held = u64::from(size);
                pages.extend(run.drain(..));
            }
        }
        // Frames of the file the walk never reached, which is one more than whole frames present
        // whenever the last frame was only partly written.
        let present = b.len().saturating_sub(WAL_HEADER).div_ceil(step);
        Ok(Wal {
            map,
            page,
            at: pages,
            frames: walked - run.len(),
            left: present - (walked - run.len()),
            held,
        })
    }

    fn state(&self) -> WalState {
        WalState::Read {
            frames: self.frames,
            pages: self.at.len(),
            held: self.held,
            left: self.left,
        }
    }

    /// The newest committed copy of page `no`, if the log has one.
    fn page(&self, no: u32) -> Option<&[u8]> {
        let at = *self.at.get(&no)?;
        self.map.get(at..at + self.page)
    }
}

/// What a database header says, which page 1 of the file carries and a log can carry a newer copy
/// of. Every field here is one a record is decoded with, so which copy is the database's own is not
/// a detail: text encoding and reserved space between them decide what the bytes of a row mean.
struct Header {
    page: usize,
    reserved: u8,
    encoding: u8,
    format: u32,
    free_pages: u32,
    ptrmap: bool,
    /// The size the header names, when the counter beside it matches the version written for it.
    /// Without that match the count is one an older, smaller file left behind.
    claimed: Option<u32>,
}

fn header(b: &[u8]) -> io::Result<Header> {
    if b.len() < DB_HEADER {
        return Err(bad("the file is too short to hold a database header"));
    }
    if &b[..16] != MAGIC {
        return Err(bad("the file does not start with the SQLite magic string"));
    }
    let raw = be2(b, PAGE_SIZE);
    // A page size of 1 is how 65536 is written, since 65536 does not fit in two bytes.
    let page = if raw == 1 { 65536 } else { raw as usize };
    if !page.is_power_of_two() || !(512..=65536).contains(&page) {
        return Err(bad(format!(
            "a page size of {raw} is not one SQLite writes (512 to 65536, a power of 2)"
        )));
    }
    let reserved = b[RESERVED];
    if reserved > 127 || (page - reserved as usize) < 480 {
        return Err(bad(format!(
            "{reserved} reserved bytes leave a page with less than the 480 usable bytes"
        )));
    }
    // Zero for either of these is not a lie but an absence: the schema format "can be zero" for a
    // database with no schema, and a page 1 that was never written past its magic and page size
    // names no encoding either. WAL mode reaches that state routinely — the log holds the real page
    // 1 until the first checkpoint moves it into the file — so the file is opened and the log, if
    // there is one, is asked. UTF-8 is what a reader takes when nothing says otherwise.
    let encoding = be4(b, ENCODING);
    if !(0..=3).contains(&encoding) {
        return Err(bad(format!(
            "text encoding {encoding} is none of UTF-8, UTF-16LE or UTF-16BE"
        )));
    }
    let format = be4(b, SCHEMA_FORMAT);
    if !(0..=4).contains(&format) {
        return Err(bad(format!("schema format {format} is newer than 4")));
    }
    Ok(Header {
        page,
        reserved,
        encoding: encoding as u8,
        format,
        free_pages: be4(b, FREELIST + 4),
        ptrmap: be4(b, LARGEST_ROOT) != 0,
        claimed: (be4(b, COUNTER) == be4(b, VALID_FOR)).then(|| be4(b, IN_HEADER).max(1)),
    })
}

impl Db {
    pub fn open(path: &Path) -> io::Result<Db> {
        let file = std::fs::File::open(path)?;
        // A file of no bytes at all is what a database looks like before SQLite has written its
        // first page, and a map of it is an error the operating system raises, not a message.
        if file.metadata()?.len() == 0 {
            return Err(bad(
                "the file is empty, so nothing has been written to it yet",
            ));
        }
        // SAFETY: the file is mapped read only and is never written by us. If another program
        // changes it under us the worst that follows is a page that reads wrong, and every page
        // read is checked before it is used.
        let map = unsafe { Mmap::map(&file) }?;
        let mut db = Db::new(Arc::new(map))?;
        db.read_wal(&wal_path(path));
        Ok(db)
    }

    pub fn new(map: Arc<Mmap>) -> io::Result<Db> {
        let b: &[u8] = &map;
        let h = header(b)?;
        let page = h.page;
        let lock = if b.len() as u64 > PENDING {
            (PENDING / page as u64) as u32 + 1
        } else {
            0
        };
        // The count of pages leaves the lock-byte page out, so a file that holds one holds one
        // page fewer than its length divided by the page size.
        let len = b.len() / page - usize::from(lock != 0);
        Ok(Db {
            page,
            usable: page - h.reserved as usize,
            lock,
            pages: len as u64,
            encoding: h.encoding,
            info: Info {
                page_size: page as u32,
                reserved: h.reserved,
                encoding: h.encoding,
                pages: len as u64,
                // The size in the header is only current when the change counter matches the
                // number of transactions that the header was written for.
                claimed: u64::from(h.claimed.unwrap_or(len as u32)),
                schema_format: h.format,
                free_pages: h.free_pages,
                ptrmap: h.ptrmap,
                wal: WalState::Absent,
            },
            wal: None,
            map,
        })
    }

    /// Merge the log beside a database into the pages this reads, and say what the log turned out
    /// to be.
    ///
    /// A database and its log are one state, and a reader that shows the file alone shows rows the
    /// writer believes it committed, so the log is read before the first page is. A log that is not
    /// one leaves the file as it stands, which is the whole answer for a database that was
    /// checkpointed before it was copied.
    fn read_wal(&mut self, path: &Path) {
        if !std::fs::metadata(path).is_ok_and(|m| m.len() > WAL_HEADER as u64) {
            return;
        }
        match Wal::read(path, self.page) {
            Err(e) => self.info.wal = WalState::Refused(e.to_string()),
            // Frames that no commit covers are not the database, and a log of none has no size to
            // name, so the file keeps answering for the pages either way.
            Ok(wal) if wal.held == 0 => self.info.wal = wal.state(),
            Ok(wal) => match self.merge(&wal) {
                Ok(state) => {
                    self.info.wal = state;
                    self.wal = Some(wal);
                }
                Err(why) => self.info.wal = WalState::Refused(why),
            },
        }
    }

    /// Take the log's newest pages for the database's, and the header it carries with them.
    ///
    /// A log's page 1 is the header as of the transaction that finished last, and the fields of
    /// that header are what every record after it is decoded with. Keeping the file's older copy
    /// while reading the log's rows turns those rows into noise that looks like data, so the merged
    /// page 1 answers — and a log whose own page 1 is not a header is one this reader does not use.
    fn merge(&mut self, wal: &Wal) -> Result<WalState, String> {
        let state = wal.state();
        self.pages = wal.held;
        self.info.pages = wal.held;
        let Some(b) = wal.page(1) else {
            self.info.claimed = wal.held;
            return Ok(state);
        };
        let h = header(b).map_err(|e| e.to_string())?;
        if h.page != self.page {
            return Err(format!(
                "its page 1 says pages of {}, which its own header denies",
                h.page
            ));
        }
        self.usable = self.page - h.reserved as usize;
        self.encoding = h.encoding;
        self.info.reserved = h.reserved;
        self.info.encoding = h.encoding;
        self.info.schema_format = h.format;
        self.info.free_pages = h.free_pages;
        self.info.ptrmap = h.ptrmap;
        self.info.claimed = h.claimed.map(u64::from).unwrap_or(wal.held);
        Ok(state)
    }

    pub fn info(&self) -> Info {
        self.info.clone()
    }

    /// The pages the file holds, which is what a page number is checked against.
    pub fn pages(&self) -> u64 {
        self.pages
    }

    /// The bytes of a page: every page is whole, and page 1 carries the database header too.
    ///
    /// A log's copy comes first, because it is the page the last transaction left: the file holds
    /// the same page from before the log was written, and showing it would show an older row.
    fn page(&self, no: u32) -> io::Result<&[u8]> {
        if no == 0 || u64::from(no) > self.pages {
            return Err(bad(format!(
                "page {no} is outside the {} pages of the database",
                self.pages
            )));
        }
        if let Some(wal) = &self.wal {
            if let Some(b) = wal.page(no) {
                return Ok(b);
            }
        }
        let at = (no as usize - 1) * self.page
            + if self.lock != 0 && no >= self.lock {
                self.page
            } else {
                0
            };
        self.map.get(at..at + self.page).ok_or_else(|| {
            bad(format!(
                "page {no} is past the end of the file ({at} + {} of {} bytes)",
                self.page,
                self.map.len()
            ))
        })
    }

    /// Whether page `no` is one of the ptrmap pages, which hold no b-tree.
    pub fn is_ptrmap(&self, no: u32) -> bool {
        if !self.info.ptrmap || no < 2 {
            return false;
        }
        // Page 2 is the first map and each describes J pages, so a map starts every J+1 pages.
        let j = (self.usable / 5) as u32;
        j > 0 && (no - 2).is_multiple_of(j + 1)
    }

    /// Every object of the schema, in the order the schema table holds them. The columns of a
    /// table come from its own `CREATE TABLE`, which is why the walk is of the file itself.
    pub fn objects(&self) -> io::Result<Vec<Object>> {
        let cancel = CancelToken::new();
        let mut out = Vec::new();
        self.rows(1, None, &cancel, None, |row| {
            let v = &row.values;
            let kind = text_of(v.first());
            let name = text_of(v.get(1));
            let parent = text_of(v.get(2));
            let root = match v.get(3) {
                Some(Value::Int(i)) if *i > 0 => *i as u32,
                _ => 0,
            };
            let sql = text_of(v.get(4));
            let rowid = !without_rowid(sql.as_bytes());
            let columns = if kind == "table" && !sql.is_empty() {
                created_columns(sql.as_bytes())
            } else {
                Vec::new()
            };
            out.push(Object {
                kind,
                name,
                parent,
                root,
                sql,
                columns,
                rowid,
            });
            true
        })?;
        Ok(out)
    }

    /// The tables of the file, in the order the schema lists them.
    pub fn tables(&self) -> io::Result<Vec<Object>> {
        Ok(self
            .objects()?
            .into_iter()
            .filter(|o| o.kind == "table")
            .collect())
    }

    /// The object named `name`, matched without regard to case, as SQLite names go.
    pub fn find(&self, name: &str) -> io::Result<Option<Object>> {
        Ok(self
            .objects()?
            .into_iter()
            .find(|o| o.name.eq_ignore_ascii_case(name)))
    }

    /// The rows of the table b-tree rooted at `root`, smallest key first; `false` from `row`
    /// stops the walk. Returns how many rows were read, or `None` when cancelled.
    pub fn rows(
        &self,
        root: u32,
        limit: Option<u64>,
        cancel: &CancelToken,
        progress: Option<&Progress>,
        mut row: impl FnMut(&Row) -> bool,
    ) -> io::Result<Option<u64>> {
        if self.is_ptrmap(root) {
            return Err(bad(format!(
                "page {root} is a pointer map, so it is not the root of a table"
            )));
        }
        if let Some(pr) = progress {
            pr.set_total(self.pages * self.page as u64);
        }
        let mut stack = vec![root];
        // A file whose pointers lead in a loop would otherwise walk for ever; a well-formed
        // b-tree reads each page once.
        let mut seen = 0u64;
        let mut n = 0u64;
        while let Some(no) = stack.pop() {
            if seen > self.pages {
                return Err(bad(format!(
                    "the b-tree at page {root} reads {} pages, more than the file has",
                    seen
                )));
            }
            seen += 1;
            if cancel.is_cancelled() {
                return Ok(None);
            }
            let d = self.page(no)?;
            let co = usize::from(no == 1) * DB_HEADER;
            let Some(&flag) = d.get(co) else {
                return Err(bad(format!("page {no} holds no b-tree header")));
            };
            let cells = be2(d, co + 3) as usize;
            let content = content_start(d, co, self.page)?;
            let head = co + usize::from(flag == 0x05) * 4 + 8;
            if head + cells * 2 > self.usable {
                return Err(bad(format!(
                    "page {no} says it holds {cells} cells, which its header has no room for"
                )));
            }
            match flag {
                0x0d => {
                    for i in 0..cells {
                        if limit.is_some_and(|l| n >= l) {
                            return Ok(Some(n));
                        }
                        let at = pointer(d, head, i, no)?;
                        if at < content || at >= self.usable {
                            return Err(bad(format!(
                                "cell {i} of page {no} starts outside its content area"
                            )));
                        }
                        let r = self.leaf(d, no, at)?;
                        n += 1;
                        if !row(&r) {
                            return Ok(Some(n));
                        }
                    }
                }
                0x05 => {
                    // A cell holds the pointer to the left of its key and the header the
                    // right-most one, so the children of a page are the cells, then the header.
                    stack.push(be4(d, co + 8));
                    for i in (0..cells).rev() {
                        let at = pointer(d, head, i, no)?;
                        let child = be4(d, at);
                        if child == 0 || u64::from(child) > self.pages {
                            return Err(bad(format!(
                                "cell {i} of page {no} points at page {child}, which the \
                                 database does not have"
                            )));
                        }
                        stack.push(child);
                    }
                }
                0x0a | 0x02 => {
                    return Err(bad(format!(
                        "page {no} is an index b-tree: a WITHOUT ROWID table and an index both \
                         key their rows by primary key, and neither has a rowid to browse"
                    )));
                }
                _ => {
                    return Err(bad(format!(
                        "page {no} is b-tree type {flag}, which is not one of the four SQLite \
                         writes"
                    )));
                }
            }
            if let Some(pr) = progress {
                pr.set_done(seen * self.page as u64);
            }
        }
        Ok(Some(n))
    }

    /// A row of a table leaf page: the payload on the page, plus the overflow pages it spilled on.
    fn leaf(&self, d: &[u8], no: u32, at: usize) -> io::Result<Row> {
        let (payload, mut at) = varint(d, at)?;
        if payload < 0 || payload as u64 > MAX_ROW {
            return Err(bad(format!(
                "a row of page {no} claims {payload} bytes, more than a record can hold"
            )));
        }
        let payload = payload as usize;
        let (rowid, next) = varint(d, at)?;
        at = next;
        let inline = payload.min(self.inline_of(payload));
        if at + inline > self.usable {
            return Err(bad(format!(
                "the payload of a row of page {no} runs past the usable end of the page"
            )));
        }
        let mut buf = Vec::with_capacity(inline);
        buf.extend_from_slice(&d[at..at + inline]);
        if payload > inline {
            if at + inline + 4 > self.usable {
                return Err(bad(format!(
                    "a row of page {no} spills to overflow with no room left for the page number"
                )));
            }
            let mut next = be4(d, at + inline);
            let mut hops = 0u64;
            while buf.len() < payload {
                if next == 0 {
                    return Err(bad(format!(
                        "the overflow chain of a row of page {no} ends with {} of its {} bytes \
                         read",
                        buf.len(),
                        payload
                    )));
                }
                if hops > self.pages {
                    return Err(bad(format!(
                        "the overflow chain started at page {next} does not end"
                    )));
                }
                hops += 1;
                let o = self.page(next)?;
                let take = (self.usable - 4).min(payload - buf.len());
                let part = o.get(4..4 + take).ok_or_else(|| {
                    bad(format!(
                        "overflow page {next} is shorter than its page size"
                    ))
                })?;
                buf.extend_from_slice(part);
                next = be4(o, 0);
            }
        }
        Ok(Row {
            rowid,
            values: record(&buf, self.encoding)?,
        })
    }

    /// How many bytes of a payload of `payload` bytes sit on the page itself, which is all of
    /// them when they fit. The thresholds count the usable space of a page, and of page 1 too:
    /// the 100-byte header costs it room for a cell, but not the space a spill is measured in.
    fn inline_of(&self, payload: usize) -> usize {
        let u = self.usable as u64;
        let p = payload as u64;
        let x = u - 35;
        if p <= x {
            return payload;
        }
        let m = ((u - 12) * 32 / 255) - 23;
        let k = m + (p - m) % (u - 4);
        if k <= x {
            k as usize
        } else {
            m as usize
        }
    }
}

/// Where the content area of a b-tree page starts; a zero in the header is 65536.
fn content_start(d: &[u8], co: usize, page: usize) -> io::Result<usize> {
    let raw = be2(d, co + 5);
    Ok(if raw == 0 { page } else { raw as usize })
}

/// The offset a cell pointer names.
fn pointer(d: &[u8], head: usize, i: usize, no: u32) -> io::Result<usize> {
    let at = head + i * 2;
    if at + 2 > d.len() {
        return Err(bad(format!(
            "page {no} has more cells than its pointer array holds"
        )));
    }
    Ok(be2(d, at) as usize)
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::Text(s)) => s.clone(),
        Some(Value::Blob(b)) => String::from_utf8_lossy(b).into_owned(),
        Some(v) => v.text(),
        None => String::new(),
    }
}

/// Whether a `CREATE TABLE` ends in `WITHOUT ROWID`, which puts its rows in an index b-tree.
fn without_rowid(b: &[u8]) -> bool {
    let (mut i, mut q, mut depth) = (0, None, 0u32);
    while i < b.len() {
        let c = b[i];
        match q {
            Some(x) if c == x => q = None,
            Some(_) => {}
            None => match c {
                b'\'' | b'"' | b'`' => q = Some(c),
                b'(' => depth += 1,
                b')' => depth = depth.saturating_sub(1),
                // A comment can hold the words of a clause that was never written, so it is
                // skipped rather than read, and an unterminated one ends the statement.
                b'/' if b.get(i + 1).is_some_and(|&c| c == b'*') => {
                    i += 2;
                    while i + 1 < b.len() && !(b[i] == b'*' && b[i + 1] == b'/') {
                        i += 1;
                    }
                    i = (i + 2).min(b.len());
                    continue;
                }
                b'-' if b.get(i + 1).is_some_and(|&c| c == b'-') => {
                    while i < b.len() && b[i] != b'\n' {
                        i += 1;
                    }
                    continue;
                }
                _ if c.is_ascii_alphabetic() && depth == 0 => {
                    let w = word(b, i);
                    if w.eq_ignore_ascii_case(b"WITHOUT") {
                        let mut j = i + w.len();
                        while b.get(j).is_some_and(u8::is_ascii_whitespace) {
                            j += 1;
                        }
                        if word(b, j).eq_ignore_ascii_case(b"ROWID") {
                            return true;
                        }
                    }
                    i += w.len();
                    continue;
                }
                _ => {}
            },
        }
        i += 1;
    }
    false
}

/// The run of letters, digits and underscores at `at`.
fn word(b: &[u8], at: usize) -> &[u8] {
    let mut i = at;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
        i += 1;
    }
    &b[at..i]
}

/// The values of a record: a header of serial types, then the bytes of each.
fn record(b: &[u8], encoding: u8) -> io::Result<Vec<Value>> {
    let (size, mut at) = varint(b, 0)?;
    let size = size.max(0) as usize;
    if size == 0 || size > b.len() {
        return Err(bad(format!(
            "a record header of {size} bytes does not fit in the {} bytes it is read from",
            b.len()
        )));
    }
    let mut types = Vec::new();
    while at < size {
        let (t, next) = varint(b, at)?;
        at = next;
        types.push(t);
    }
    // The body starts where the header says it ends, which is past the last serial type.
    let mut body = size;
    let mut out = Vec::with_capacity(types.len());
    for t in types {
        let v = match t {
            0 => Value::Null,
            1..=6 => {
                // Serial types 1 to 6 hold integers of these widths. The last two are 6 and 8
                // bytes, not 5 and 6: no integer range needs the widths that the count skips.
                let n = INT_BYTES[t as usize - 1];
                if body + n > b.len() {
                    return Err(bad("a record's integer runs past its payload"));
                }
                let i = be_int(b, body, n);
                body += n;
                Value::Int(i)
            }
            7 => {
                if body + 8 > b.len() {
                    return Err(bad("a record's real runs past its payload"));
                }
                let bits = u64::from_be_bytes([
                    b[body],
                    b[body + 1],
                    b[body + 2],
                    b[body + 3],
                    b[body + 4],
                    b[body + 5],
                    b[body + 6],
                    b[body + 7],
                ]);
                body += 8;
                Value::Real(f64::from_bits(bits))
            }
            8 => Value::Int(0),
            9 => Value::Int(1),
            10 | 11 => {
                return Err(bad(format!(
                    "serial type {t} is reserved for the temporary files SQLite writes for itself"
                )));
            }
            n if n % 2 == 0 => {
                let len = (n as usize - 12) / 2;
                if body + len > b.len() {
                    return Err(bad("a record's blob runs past its payload"));
                }
                body += len;
                Value::Blob(b[body - len..body].to_vec())
            }
            n => {
                // A text serial type counts the bytes of its value, so the same length in UTF-16
                // is written as twice the type it gets in UTF-8, and nothing needs scaling here.
                let len = (n as usize - 13) / 2;
                if body + len > b.len() {
                    return Err(bad("a record's text runs past its payload"));
                }
                body += len;
                Value::Text(decode(&b[body - len..body], encoding))
            }
        };
        out.push(v);
    }
    Ok(out)
}

fn decode(b: &[u8], encoding: u8) -> String {
    let units = |be: bool| {
        b.chunks(2)
            .filter(|c| c.len() == 2)
            .map(|c| {
                let (x, y) = (c[0], c[1]);
                if be {
                    u16::from_be_bytes([x, y])
                } else {
                    u16::from_le_bytes([x, y])
                }
            })
            .collect::<Vec<u16>>()
    };
    match encoding {
        2 => String::from_utf16_lossy(&units(false)),
        3 => String::from_utf16_lossy(&units(true)),
        _ => String::from_utf8_lossy(b).into_owned(),
    }
}

/// What the rows of a table are written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Csv,
    Jsonl,
}

/// The rows of `root` written to `out`, named by `columns` where the schema knows them and by
/// position where it does not. Returns how many rows were written, or `None` when cancelled.
#[allow(clippy::too_many_arguments)]
pub fn write<W: Write + ?Sized>(
    db: &Db,
    root: u32,
    columns: &[Column],
    format: Format,
    limit: Option<u64>,
    out: &mut W,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<u64>> {
    // A record can hold fewer values than the table has columns, because ALTER TABLE adds a
    // column without rewriting the rows; the names say so and JSON leaves them out.
    let mut names: Vec<String> = columns.iter().map(|c| c.name.clone()).collect();
    let mut done = false;
    let mut err: Option<io::Error> = None;
    let n = db.rows(root, limit, cancel, progress, |row| {
        if format == Format::Csv {
            if !done {
                done = true;
                names.extend((names.len()..row.values.len()).map(|i| format!("column_{}", i + 1)));
                if let Err(e) = write_row(out, format, &names, None) {
                    err = Some(e);
                    return false;
                }
            }
            if let Err(e) = write_row(out, format, &names, Some(&row.values)) {
                err = Some(e);
                return false;
            }
            return true;
        }
        if names.len() < row.values.len() {
            names.extend((names.len()..row.values.len()).map(|i| format!("column_{}", i + 1)));
        }
        if let Err(e) = write_row(out, format, &names, Some(&row.values)) {
            err = Some(e);
            return false;
        }
        true
    })?;
    if let Some(e) = err {
        return Err(e);
    }
    let Some(n) = n else {
        return Ok(None);
    };
    if format == Format::Csv && !done && !names.is_empty() {
        write_row(out, format, &names, None)?;
    }
    Ok(Some(n))
}

/// One line: the names, or the values, in the shape the format asks for.
fn write_row<W: Write + ?Sized>(
    out: &mut W,
    format: Format,
    names: &[String],
    values: Option<&[Value]>,
) -> io::Result<()> {
    match values {
        None => {
            for (i, n) in names.iter().enumerate() {
                if i > 0 {
                    out.write_all(b",")?;
                }
                csv_field(out, n)?;
            }
            out.write_all(b"\n")
        }
        Some(vs) if format == Format::Csv => {
            for (i, v) in vs.iter().enumerate() {
                if i > 0 {
                    out.write_all(b",")?;
                }
                let t = v.text();
                csv_field(out, &t)?;
            }
            out.write_all(b"\n")
        }
        Some(vs) => {
            let parts: Vec<String> = vs
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let key = names
                        .get(i)
                        .map_or_else(|| format!("column_{}", i + 1), String::clone);
                    format!("{}:{}", quote(&key), v.json())
                })
                .collect();
            let line = parts.join(",");
            out.write_all(b"{")?;
            out.write_all(line.as_bytes())?;
            out.write_all(b"}\n")
        }
    }
}

fn quote(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"column\"".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sqldump::rows::Kind;

    /// Written by `sqlite3` 3.54 at 512-byte pages, which is small enough that a value spills
    /// onto overflow pages and a table's b-tree grows an interior page. `tests/sqlite/README.md`
    /// says what each holds.
    const SALES: &[u8] = include_bytes!("../tests/sqlite/sales.sqlite");
    /// The same with `PRAGMA auto_vacuum=FULL`, which inserts pointer map pages.
    const VACUUM: &[u8] = include_bytes!("../tests/sqlite/vacuum.sqlite");
    /// `PRAGMA encoding='UTF-16LE'`, which every text value of every record follows.
    const UTF16: &[u8] = include_bytes!("../tests/sqlite/utf16.sqlite");
    /// A database one page long, written by `sqlite3` 3.54 at 1024-byte pages and copied out of a
    /// directory while the session that wrote it still held the database, so that everything the
    /// transactions committed is in the log beside it and nothing is in the file. The log's last
    /// frame is one that no transaction finished. `tests/sqlite/README.md` keeps the recipe and the
    /// answers `sqlite3` gives for them, which are the numbers these tests ask for.
    const WAL: &[u8] = include_bytes!("../tests/sqlite/wal.sqlite");
    const WAL_LOG: &[u8] = include_bytes!("../tests/sqlite/wal.sqlite-wal");

    /// A database and a log written beside it, opened as one file is opened: by its own name, since
    /// the name of a log is the name of the database with `-wal` on the end of it.
    fn wal(bytes: &[u8], log: &[u8]) -> Db {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("t.sqlite");
        std::fs::write(&path, bytes).unwrap();
        std::fs::write(wal_path(&path), log).unwrap();
        std::mem::forget(dir);
        Db::open(&path).unwrap()
    }

    /// A database of bytes: written out and mapped, as it is in use, because a map is of a file.
    fn db(bytes: &[u8]) -> Db {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("t.sqlite");
        std::fs::write(&path, bytes).unwrap();
        std::mem::forget(dir);
        Db::open(&path).unwrap()
    }

    fn sales() -> Db {
        db(SALES)
    }

    fn object(db: &Db, name: &str) -> Object {
        db.find(name).unwrap().expect("no such object")
    }

    /// The rows a test asks for, in the file's own order.
    fn take(db: &Db, root: u32, want: impl Fn(&Row) -> bool) -> Vec<Row> {
        let mut out = Vec::new();
        db.rows(root, None, &CancelToken::new(), None, |r| {
            if want(r) {
                out.push(r.clone());
            }
            true
        })
        .unwrap();
        out
    }

    /// The map a `Db` reads, from bytes written to a file that outlives it.
    fn map(bytes: &[u8]) -> Mmap {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("m.sqlite");
        std::fs::write(&path, bytes).unwrap();
        let f = std::fs::File::open(&path).unwrap();
        // SAFETY: the file is written once, before the map, and never written again, and the
        // temporary directory is not removed while the process still holds the map.
        unsafe { Mmap::map(&f) }.unwrap()
    }

    #[test]
    fn header_fields() {
        let d = sales();
        let i = d.info();
        assert_eq!((i.page_size, i.reserved), (512, 12));
        assert_eq!(i.encoding, 1);
        assert_eq!(i.pages, 64);
        assert_eq!(i.schema_format, 4);
        assert!(!i.ptrmap);
        assert_eq!(i.wal, WalState::Absent);
        assert_eq!(d.pages(), 64);
        let v = db(VACUUM);
        assert!(
            v.info().ptrmap,
            "auto_vacuum=FULL writes a largest root page"
        );
        // The first map is page 2, and each page of 500 usable bytes holds 100 entries.
        assert!(v.is_ptrmap(2) && v.is_ptrmap(103));
        assert!(!v.is_ptrmap(1) && !v.is_ptrmap(3) && !v.is_ptrmap(50));
        assert!(!d.is_ptrmap(2), "a file without maps has no map pages");
        let u = db(UTF16);
        assert_eq!((u.info().encoding, u.info().page_size), (2, 1024));
        assert_eq!(Info::encoding_name(2), "UTF-16LE");
        assert_eq!(Info::encoding_name(7), "unknown");
    }

    /// A file longer than 1 GiB holds one page that is no table's: the lock-byte page. It is
    /// written sparse here, so the pages after it sit a whole page later in the file.
    #[test]
    fn the_lock_byte_page_is_counted_out() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("big.sqlite");
        let mut head = vec![0u8; DB_HEADER];
        head[..16].copy_from_slice(MAGIC);
        head[PAGE_SIZE..PAGE_SIZE + 2].copy_from_slice(&512u16.to_be_bytes());
        head[RESERVED] = 12;
        head[COUNTER..COUNTER + 4].copy_from_slice(&1u32.to_be_bytes());
        head[VALID_FOR..VALID_FOR + 4].copy_from_slice(&1u32.to_be_bytes());
        head[SCHEMA_FORMAT..SCHEMA_FORMAT + 4].copy_from_slice(&4u32.to_be_bytes());
        head[ENCODING..ENCODING + 4].copy_from_slice(&1u32.to_be_bytes());
        std::fs::write(&path, &head).unwrap();
        let f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        f.set_len(PENDING + 5 * 512).unwrap();
        drop(f);
        let d = Db::open(&path).unwrap();
        let all = PENDING / 512 + 5;
        assert_eq!(d.pages(), all - 1);
        assert_eq!(d.info().pages, all - 1);
        let lock = (PENDING / 512) as u32 + 1;
        assert_eq!(d.lock, lock);
        // Bytes 100 to 108 of the file are still page 1, and the last page is five after the lock.
        assert_eq!(d.page(1).unwrap().as_ptr(), d.map.as_ptr());
        assert_eq!(d.page(lock - 1).unwrap()[0], 0);
        assert!(d.page(lock + 1).is_ok());
        assert!(d.page(d.pages() as u32).is_ok());
        assert!(d.page(d.pages() as u32 + 1).is_err());
    }

    #[test]
    fn schema_objects_and_their_columns() {
        let d = sales();
        let all = d.objects().unwrap();
        let kinds: Vec<(&str, &str, bool)> = all
            .iter()
            .map(|o| (o.kind.as_str(), o.name.as_str(), o.browsable()))
            .collect();
        assert!(kinds.contains(&("table", "sales", true)), "{kinds:?}");
        assert!(kinds.contains(&("view", "big_sales", false)));
        assert!(kinds.contains(&("trigger", "sales_after_delete", false)));
        assert!(kinds.contains(&("index", "sales_city", false)));
        // WITHOUT ROWID moves a table into an index b-tree, which has no rowid to browse.
        let kv = object(&d, "kv");
        assert!(!kv.rowid);
        assert!(!kv.browsable());
        assert_eq!(kv.parent, "kv");
        assert_eq!(object(&d, "big_sales").root, 0);
        let tables = d.tables().unwrap();
        let names: Vec<&str> = tables.iter().map(|t| t.name.as_str()).collect();
        assert!(names.contains(&"sales"), "{names:?}");
        assert!(names.contains(&"sqlite_sequence"));
        let sales = object(&d, "sales");
        assert_eq!(
            sales
                .columns
                .iter()
                .map(|c| c.name.as_str())
                .collect::<Vec<_>>(),
            ["city", "qty", "price", "note", "tag"]
        );
        assert_eq!(sales.columns[0].kind, Kind::Other);
        assert_eq!(sales.columns[2].kind, Kind::Number);
        assert!(
            d.find("SALES").unwrap().is_some(),
            "names match without regard to case"
        );
        assert!(d.find("nope").unwrap().is_none());
    }

    /// 517 characters of `CREATE TABLE` is more than a 512-byte page holds inline, so reading the
    /// schema at all means an overflow chain was followed before any row of any table was.
    #[test]
    fn a_long_create_table_spills_to_overflow() {
        let d = sales();
        let long = object(&d, "quarterly_regional_sales_summary_backup");
        assert_eq!(long.sql.chars().count(), 517);
        assert!(long.sql.starts_with("CREATE TABLE quarterly_"));
        assert!(long.sql.ends_with("note TEXT)"));
        assert_eq!(long.columns.len(), 10);
        assert_eq!(long.columns[1].name, "region_name_0");
        assert!(long.rowid && long.browsable());
        let rows = take(&d, long.root, |_| true);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].values[9], Value::Null);
        assert_eq!(rows[0].values[8].text(), "h");
    }

    #[test]
    fn values_of_every_serial_type() {
        let d = sales();
        let rows = take(&d, object(&d, "sales").root, |_| true);
        assert_eq!(rows.len(), 402);
        assert_eq!(rows.first().map(|r| r.rowid), Some(1));
        assert_eq!(rows.last().map(|r| r.rowid), Some(402));
        assert_eq!(
            rows[0].values,
            [
                Value::Text("撒马尔罕".into()),
                Value::Int(1),
                Value::Real(0.25),
                Value::Blob(vec![0, 1, 2]),
                Value::Text("plain".into()),
            ]
        );
        // A NULL column is serial type 0, and a wide negative integer is type 6.
        assert_eq!(rows[6].values[1], Value::Null);
        assert_eq!(rows[10].values[1], Value::Int(-1_100_000_000_000));
        assert_eq!(rows[401].values.iter().filter(|v| v.is_null()).count(), 4);
        assert_eq!(
            rows.iter().filter(|r| r.values[1].is_null()).count(),
            58,
            "one row in seven has no quantity"
        );
        // A tag with a newline and a quote in it, which is what a CSV has to survive.
        let odd = &rows
            .iter()
            .find(|r| r.values[4].text().contains('\n'))
            .expect("a tag with a newline in it")
            .values[4];
        assert_eq!(odd.text(), "said \"hi\"\nagain");
    }

    /// Two bytes under the threshold at which a leaf cell of this page size spills, so the whole
    /// row sits on one page and ends at its last usable byte. A longer value chains elsewhere,
    /// which is the case the schema above covers.
    #[test]
    fn a_value_of_the_largest_size_that_fits_a_page() {
        let d = sales();
        let rows = take(&d, object(&d, "sales").root, |r| r.rowid == 401);
        assert_eq!(rows.len(), 1);
        let tag = rows[0].values[4].text();
        assert_eq!(tag.chars().count(), 445);
        assert!(tag.starts_with("Lorem ipsum dolor sit amet"));
        assert!(tag.ends_with("id est laborum."));
    }

    /// The order a page's child pointers are read in is only wrong once a tree has an interior
    /// page, which is where the file's own order is checked.
    #[test]
    fn rows_across_an_interior_page() {
        let d = sales();
        let ids: Vec<i64> = take(&d, object(&d, "sales").root, |_| true)
            .iter()
            .map(|r| r.rowid)
            .collect();
        assert!(ids.len() > 400);
        let mut sorted = ids.clone();
        sorted.sort();
        assert_eq!(ids, sorted, "the file holds its rows in key order");
        assert_eq!(ids.first(), Some(&1));
        assert_eq!(ids.last(), Some(&402));
    }

    #[test]
    fn a_without_rowid_table_is_refused_by_name() {
        let d = sales();
        for root in [object(&d, "kv").root, object(&d, "sales_city").root] {
            assert_ne!(root, 0);
            let msg = d
                .rows(root, None, &CancelToken::new(), None, |_| true)
                .unwrap_err()
                .to_string();
            assert!(msg.contains("index b-tree"), "{msg}");
        }
    }

    #[test]
    fn utf16_text() {
        let d = db(UTF16);
        let rows = take(&d, object(&d, "greet").root, |r| r.rowid <= 3);
        assert_eq!(
            rows.iter().map(|r| r.values[0].text()).collect::<Vec<_>>(),
            ["Naomie", "Bonjour à tous", "你好，世界"]
        );
        assert_eq!(rows[2].values[1], Value::Int(5));
        assert_eq!(rows[1].values[0].text().chars().count(), 14);
    }

    #[test]
    fn rows_past_the_pointer_maps() {
        let d = db(VACUUM);
        let root = object(&d, "book").root;
        assert!(!d.is_ptrmap(root));
        let rows = take(&d, root, |_| true);
        let sum: i64 = rows
            .iter()
            .map(|r| match r.values[1] {
                Value::Int(i) => i,
                _ => 0,
            })
            .sum();
        assert_eq!((rows.len(), sum), (285, 285_285));
    }

    #[test]
    fn csv_and_jsonl() {
        let d = sales();
        let table = object(&d, "sales");
        let mut csv = Vec::new();
        let n = write(
            &d,
            table.root,
            &table.columns,
            Format::Csv,
            Some(3),
            &mut csv,
            &CancelToken::new(),
            None,
        )
        .unwrap();
        assert_eq!(n, Some(3));
        assert_eq!(
            String::from_utf8(csv).unwrap(),
            "city,qty,price,note,tag\n\
             撒马尔罕,1,0.25,X'000102',plain\n\
             \"Bukhara,Five\",2,0.5,X'000102',plain\n\
             Khiva,3,0.75,X'000102',plain\n"
        );
        let mut json = Vec::new();
        write(
            &d,
            table.root,
            &table.columns,
            Format::Jsonl,
            Some(2),
            &mut json,
            &CancelToken::new(),
            None,
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(json).unwrap(),
            "{\"city\":\"撒马尔罕\",\"qty\":1,\"price\":0.25,\"note\":\"X'000102'\",\"tag\"\
             :\"plain\"}\n\
             {\"city\":\"Bukhara,Five\",\"qty\":2,\"price\":0.5,\"note\":\"X'000102'\",\"tag\"\
             :\"plain\"}\n"
        );
    }

    /// A table with no rows in the output still has a header, so a CSV of it loads as a table of
    /// the right columns and no data rather than as a file of nothing.
    #[test]
    fn a_table_of_no_rows_writes_its_header() {
        let d = sales();
        let table = object(&d, "sales");
        let mut out = Vec::new();
        let n = write(
            &d,
            table.root,
            &table.columns,
            Format::Csv,
            Some(0),
            &mut out,
            &CancelToken::new(),
            None,
        )
        .unwrap();
        assert_eq!(n, Some(0));
        assert_eq!(String::from_utf8(out).unwrap(), "city,qty,price,note,tag\n");
        // The same limit in JSON writes no line at all, since it has no header to write.
        let mut out = Vec::new();
        write(
            &d,
            table.root,
            &table.columns,
            Format::Jsonl,
            Some(0),
            &mut out,
            &CancelToken::new(),
            None,
        )
        .unwrap();
        assert!(out.is_empty());
    }

    /// Cancelling part way through stops the walk and says that it did not finish.
    #[test]
    fn a_cancelled_walk_reports_nothing() {
        let d = sales();
        let cancel = CancelToken::new();
        let mut n = 0;
        let got = d
            .rows(object(&d, "sales").root, None, &cancel, None, |_| {
                n += 1;
                if n == 5 {
                    cancel.cancel();
                }
                true
            })
            .unwrap();
        assert_eq!(got, None);
        // A leaf holds many rows, and cancellation is honoured at page boundaries, so the last
        // page of all is read before the walk gives up.
        assert!((5..20).contains(&n), "{n} rows before it stopped");
    }

    #[test]
    fn not_a_database() {
        let dir = tempfile::TempDir::new().unwrap();
        let path = dir.path().join("x.sqlite");
        let text = concat!(
            "just text, not a database file at all. It is long enough that a reader has to look ",
            "at the first sixteen bytes and say no, rather than at the length of the file."
        );
        std::fs::write(&path, text).unwrap();
        assert!(!is_sqlite(&path));
        assert!(Db::open(&path)
            .unwrap_err()
            .to_string()
            .contains("magic string"));
        std::fs::write(&path, b"").unwrap();
        assert!(!is_sqlite(&path));
        assert!(Db::open(&path).unwrap_err().to_string().contains("empty"));
        std::fs::write(&path, &text[..60]).unwrap();
        assert!(Db::open(&path)
            .unwrap_err()
            .to_string()
            .contains("too short"));
        assert_eq!(
            Db::open(&dir.path().join("nope.sqlite"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::NotFound
        );
        // The first 300 bytes of a real database: a header that is honest, and a file that stops
        // before the page it describes. Opening it is fine; reading page 1 is where it fails.
        std::fs::write(&path, &SALES[..300]).unwrap();
        assert!(is_sqlite(&path));
        let d = Db::open(&path).unwrap();
        assert_eq!(d.pages(), 0);
        assert!(d.page(1).is_err());
        assert!(d.objects().is_err());
    }

    /// A header that names a page size no writer would use, or an encoding that is none of three.
    #[test]
    fn a_header_that_lies_is_turned_away() {
        let lie = |at: usize, bytes: &[u8]| {
            let mut b = SALES.to_vec();
            b[at..at + bytes.len()].copy_from_slice(bytes);
            Db::new(Arc::new(map(&b))).unwrap_err().to_string()
        };
        assert!(lie(PAGE_SIZE, &700u16.to_be_bytes()).contains("page size"));
        assert!(lie(PAGE_SIZE, &3u16.to_be_bytes()).contains("page size"));
        assert!(lie(RESERVED, &[200]).contains("reserved"));
        assert!(lie(ENCODING, &9u32.to_be_bytes()).contains("encoding"));
        assert!(lie(SCHEMA_FORMAT, &9u32.to_be_bytes()).contains("schema format"));
    }

    /// Cutting the pages of a table off the end of the file must stop the walk with a message
    /// rather than read past the map or report a shorter table as a whole one.
    #[test]
    fn a_short_file_stops_the_walk() {
        let mut b = SALES.to_vec();
        b.truncate(20 * 512);
        let d = Db::new(Arc::new(map(&b))).unwrap();
        assert_eq!(d.pages(), 20);
        let msg = d
            .objects()
            .expect_err("the schema page points at leaves the file does not have")
            .to_string();
        assert!(msg.contains("does not have"), "{msg}");
        let rows = d
            .rows(1, None, &CancelToken::new(), None, |_| true)
            .unwrap_err();
        assert!(rows.to_string().contains("does not have"), "{rows}");
    }

    /// A file whose pointers lead in a loop would otherwise be walked for ever.
    #[test]
    fn a_cycle_is_stopped() {
        let mut b = SALES.to_vec();
        // Page 1 of the fixture is an interior page, so its right-most pointer is a child.
        b[DB_HEADER + 8..DB_HEADER + 12].copy_from_slice(&1u32.to_be_bytes());
        let d = Db::new(Arc::new(map(&b))).unwrap();
        let msg = d
            .rows(1, None, &CancelToken::new(), None, |_| true)
            .expect_err("a b-tree that reads a page twice is corrupt")
            .to_string();
        assert!(msg.contains("more than the file has"), "{msg}");
    }

    #[test]
    fn varints_and_signed_integers() {
        assert_eq!(varint(&[0x01], 0).unwrap(), (1, 1));
        // 0x81 carries on with 7 bits of 1, so the pair is 128 + 116; 500 needs the 3 of 0x83.
        assert_eq!(varint(&[0x81, 0x74], 0).unwrap(), (244, 2));
        assert_eq!(varint(&[0x83, 0x74], 0).unwrap(), (500, 2));
        assert_eq!(varint(&[0x74], 0).unwrap(), (116, 1));
        // The groups are 7 bits each, most significant first, so 16384 is 1 followed by two zeros.
        assert_eq!(varint(&[0x81, 0x80, 0x00], 0).unwrap(), (16384, 3));
        assert_eq!(varint(&[0x80, 0x80, 0x01], 0).unwrap(), (1, 3));
        assert_eq!(
            varint(&[0x80, 0x80], 0).unwrap_err().kind(),
            io::ErrorKind::InvalidData
        );
        // Nine bytes carry all 64 bits, sign included, with no continuation bit left over.
        let mut nine = vec![0x81; 8];
        nine.push(0xff);
        assert_eq!(varint(&nine, 0).unwrap().1, 9);
        assert_eq!(be_int(&[0xff], 0, 1), -1);
        assert_eq!(be_int(&[0x7f], 0, 1), 127);
        assert_eq!(be_int(&[0xff, 0xff], 0, 2), -1);
        assert_eq!(be_int(&[0x00, 0x80], 0, 2), 128);
        assert_eq!(be_int(&[0xff; 8], 0, 8), -1);
        assert_eq!(be_int(&[0x01, 0x00, 0x00], 0, 3), 65536);
    }

    #[test]
    fn records_of_their_own() {
        // NULL, the integer 1, a 1-byte integer, a real and two characters of text. A serial type
        // of 15 is text of (15-13)/2 = 1 unit, so 17 is two of them.
        let mut r = vec![0x06, 0x00, 0x09, 0x01, 0x07, 0x11];
        r.extend_from_slice(&[0x2a]);
        r.extend_from_slice(&1.5f64.to_be_bytes());
        r.extend_from_slice(b"hi");
        assert_eq!(
            record(&r, 1).unwrap(),
            [
                Value::Null,
                Value::Int(1),
                Value::Int(42),
                Value::Real(1.5),
                Value::Text("hi".into()),
            ]
        );
        // The two widths the serial types skip: 6 bytes for a 48-bit integer, 8 for a 64-bit one.
        let mut r = vec![0x03, 0x05, 0x06];
        r.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xf1]);
        r.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xf1]);
        assert_eq!(record(&r, 1).unwrap(), [Value::Int(-15), Value::Int(-15)]);
        let big = 5_000_000_000_000_000_000i64;
        let mut r = vec![0x02, 0x06];
        r.extend_from_slice(&big.to_be_bytes());
        assert_eq!(record(&r, 1).unwrap(), [Value::Int(big)]);
        // A header longer than the payload, a value past it, and a reserved serial type.
        assert!(record(&[0x40, 0x00], 1).is_err());
        assert!(record(&[0x03, 0x01, 0x01], 1).is_err());
        assert!(record(&[0x02, 0x0a], 1).is_err());
        assert!(record(&[], 1).is_err());
        // A blob of 3 bytes is serial type 18, which is the even half of the number line.
        let r = vec![0x02, 0x12, 1, 2, 3];
        assert_eq!(record(&r, 1).unwrap(), [Value::Blob(vec![1, 2, 3])]);
        // UTF-16LE "A\0B" is 6 bytes, and a text serial type counts bytes, so it is 2*6+13 = 25.
        // A NUL is a character like any other, which is why the length is taken from the type.
        let r = vec![0x02, 0x19, 0x41, 0x00, 0x00, 0x00, 0x42, 0x00];
        assert_eq!(record(&r, 2).unwrap(), [Value::Text("A\0B".into())]);
        // Five bytes of UTF-16LE is not a whole number of code units, and the odd one is dropped.
        let r = vec![0x02, 0x17, 0x41, 0x00, 0x00, 0x00, 0x42];
        assert_eq!(record(&r, 2).unwrap(), [Value::Text("A\0".into())]);
    }

    #[test]
    fn values_write_themselves_as_text_and_json() {
        assert_eq!(Value::Null.text(), "");
        assert_eq!(Value::Int(-3).text(), "-3");
        assert_eq!(Value::Real(2.0).text(), "2.0");
        assert_eq!(Value::Real(0.25).text(), "0.25");
        assert_eq!(Value::Blob(vec![0, 1, 254]).text(), "X'0001FE'");
        assert!(Value::Null.is_null());
        assert!(!Value::Int(0).is_null());
        assert_eq!(Value::Null.json(), "null");
        // JSON has one number type, so a whole real loses the `.0` that tells it from an integer.
        assert_eq!(Value::Real(2.0).json(), "2");
        assert_eq!(Value::Int(7).json(), "7");
        assert_eq!(Value::Text("a\"b".into()).json(), "\"a\\\"b\"");
        assert_eq!(Value::Blob(vec![0xab]).json(), "\"X'AB'\"");
        let inf = Value::Real(f64::INFINITY);
        assert_eq!(inf.json(), "null");
        assert_eq!(inf.text(), "inf");
    }

    #[test]
    fn without_rowid_is_the_tail_of_a_create_table() {
        assert!(without_rowid(b"CREATE TABLE k(a TEXT) WITHOUT ROWID"));
        assert!(without_rowid(b"create table k(a text) without   rowid"));
        assert!(!without_rowid(
            b"CREATE TABLE k(a TEXT, b TEXT DEFAULT 'without rowid')"
        ));
        assert!(!without_rowid(b"CREATE TABLE without_rowid(a TEXT)"));
        assert!(!without_rowid(
            b"CREATE TABLE k(a TEXT) /* without rowid */"
        ));
        assert!(without_rowid(
            b"CREATE TABLE k(a TEXT) /* c */ WITHOUT ROWID -- and nothing else"
        ));
        assert!(!without_rowid(b"CREATE TABLE k(a TEXT) -- WITHOUT ROWID"));
        assert!(!without_rowid(b"CREATE TABLE k(a TEXT WITHOUT ROWID"));
    }

    #[test]
    fn info_text_names_the_file() {
        let s = sales().info().text("sales.sqlite");
        assert!(s.starts_with("sales.sqlite: SQLite database\n"), "{s}");
        assert!(s.contains("64 pages of 512 bytes"), "{s}");
        assert!(s.contains("UTF-8"), "{s}");
        assert!(s.contains("auto-vacuum off"), "{s}");
        assert!(!s.contains("-wal"), "{s}");
        assert!(db(VACUUM).info().text("v").contains("auto-vacuum on"));
    }

    /// The rows of the fixture's one table, as the file and the log answer them together. Whole
    /// floats are here as the integers they are stored as: "If the affinity of a column is REAL and
    /// that column contains a value that can be converted to an integer without loss of information
    /// ... then the column may be stored in the record as an integer", and this reader reports the
    /// record, not what the declared type of the column would make of it.
    fn readings(db: &Db) -> Vec<String> {
        let root = db.find("readings").unwrap().expect("no such table").root;
        take(db, root, |_| true)
            .iter()
            .map(|r| {
                r.values
                    .iter()
                    .map(|v| v.text())
                    .collect::<Vec<_>>()
                    .join("|")
            })
            .collect()
    }

    #[test]
    fn a_wal_shows_rows_the_file_does_not_have() {
        // The file alone is a database with one page and no table on it: every row the writer
        // committed is in the log, and a reader that shows the file shows an empty database.
        let only = db(WAL);
        assert_eq!(only.info().wal, WalState::Absent);
        assert_eq!(only.pages(), 1);
        assert!(only.objects().unwrap().is_empty());

        let d = wal(WAL, WAL_LOG);
        let i = d.info();
        assert_eq!(
            i.wal,
            WalState::Read {
                frames: 6,
                pages: 3,
                held: 3,
                left: 1
            }
        );
        // Three pages, which is more than the file holds: the schema, the table and its index.
        assert_eq!((d.pages(), i.pages, i.claimed), (3, 3, 3));
        assert_eq!(
            i.text("wal.sqlite"),
            "wal.sqlite: SQLite database\n\
             3 pages of 1024 bytes, 12 reserved, UTF-8\n\
             schema format 4, 0 free page(s), auto-vacuum off\n\
             a -wal file beside it was read: 6 frame(s) rewrote 3 page(s), 3 page(s) in all\n\
             1 frame(s) of it belong to no transaction that finished\n",
        );
        let objects = d.objects().unwrap();
        assert_eq!(
            objects
                .iter()
                .map(|o| format!("{} {} root={}", o.kind, o.name, o.root))
                .collect::<Vec<_>>()
                .join(" / "),
            "table readings root=2 / index ix_deg root=3",
        );
        // The UPDATE is in the log too, so the degree that comes back is the one the file has not.
        assert_eq!(
            readings(&d),
            [
                "bishkek|25|2026-06-01",
                "tallas|28|2026-06-01",
                "naryn|18.25|2026-06-01",
            ]
        );
    }

    #[test]
    fn a_frame_that_never_committed_is_not_the_database() {
        let d = wal(WAL, WAL_LOG);
        assert!(
            !readings(&d).iter().any(|r| r.starts_with('B')),
            "an unfinished transaction was read: {:?}",
            readings(&d)
        );

        // The same log with the one thing a tail frame lacks: the size of the database after the
        // commit, which is inside the frame's checksum and so has to be written again with it.
        let step = WAL_FRAME + 1024;
        let at = WAL_LOG.len() - step;
        assert_eq!(
            &WAL_LOG[at..at + 4],
            &2u32.to_be_bytes(),
            "the tail is not page 2"
        );
        let mut log = WAL_LOG.to_vec();
        log[at + 4..at + 8].copy_from_slice(&3u32.to_be_bytes());
        let (s0, s1) = (be4(&log, at - step + 16), be4(&log, at - step + 20));
        let (a, c) = cksum(true, &log[at..at + 8], s0, s1);
        let (a, c) = cksum(true, &log[at + WAL_FRAME..at + step], a, c);
        log[at + 16..at + 20].copy_from_slice(&a.to_be_bytes());
        log[at + 20..at + 24].copy_from_slice(&c.to_be_bytes());

        // Which is the whole difference, and `sqlite3` answers the same for these bytes.
        let d = wal(WAL, &log);
        assert_eq!(
            d.info().wal,
            WalState::Read {
                frames: 7,
                pages: 3,
                held: 3,
                left: 0
            }
        );
        assert_eq!(
            readings(&d),
            [
                "Bishkek|25|2026-06-01",
                "tallas|28|2026-06-01",
                "naryn|18.25|2026-06-01",
            ]
        );
    }

    #[test]
    fn a_log_that_is_not_one_is_named_and_left_alone() {
        // Bytes that are not a log at all, which is what an editor finds beside a database that was
        // copied after its log was checkpointed and then written by something else.
        let d = wal(WAL, &[7u8; 64]);
        let why = match d.info().wal {
            WalState::Refused(ref why) => why.clone(),
            ref other => panic!("a log of junk was not refused: {other:?}"),
        };
        assert!(why.contains("magic"), "{why}");
        assert!(
            d.info().text("t").contains("was not read: "),
            "{}",
            d.info().text("t")
        );
        // Refused means the file reads on its own, which is the whole answer for it.
        assert_eq!(d.pages(), 1);
        assert!(d.objects().unwrap().is_empty());
        assert_eq!(readings_len(&d), 0);

        // A header whose own checksum is not what its bytes give is not a header to trust.
        let mut log = WAL_LOG.to_vec();
        log[12] ^= 0xff;
        log[24] ^= 0xff;
        assert!(matches!(
            wal(WAL, &log).info().wal,
            WalState::Refused(ref w) if w.contains("checksum")
        ));

        // A log written for another database's page size cannot describe this one.
        let mut log = WAL_LOG.to_vec();
        log[8..12].copy_from_slice(&4096u32.to_be_bytes());
        assert!(matches!(
            wal(WAL, &log).info().wal,
            WalState::Refused(ref w) if w.contains("4096")
        ));

        // A format that is not the one there is, and a log with a header and no frames.
        let mut log = WAL_LOG.to_vec();
        log[4..8].copy_from_slice(&3_007_001u32.to_be_bytes());
        assert!(matches!(
            wal(WAL, &log).info().wal,
            WalState::Refused(ref w) if w.contains("format")
        ));
        assert_eq!(
            wal(WAL, &WAL_LOG[..WAL_HEADER]).info().wal,
            WalState::Absent
        );
    }

    #[test]
    fn old_frames_of_a_reset_log_are_not_read() {
        // A reset log writes new salts into its header, and a frame carries the salts of the log it
        // was written into, so the pages an earlier round left on disk are not the database again.
        // The salts sit outside the eight bytes a frame's own checksum covers, which is why this
        // leaves a log whose header verifies and none of whose frames do.
        let mut log = WAL_LOG.to_vec();
        log[16] ^= 0x5a;
        let (a, c) = cksum(true, &log[..24], 0, 0);
        log[24..28].copy_from_slice(&a.to_be_bytes());
        log[28..32].copy_from_slice(&c.to_be_bytes());
        let d = wal(WAL, &log);
        assert_eq!(
            d.info().wal,
            WalState::Read {
                frames: 0,
                pages: 0,
                held: 0,
                left: 7
            }
        );
        // Nothing was applied, so the file is what there is: one page, no table, no rows.
        assert_eq!(d.pages(), 1);
        assert!(d.objects().unwrap().is_empty());
        assert_eq!(readings_len(&d), 0);

        // Here one frame's salts name a round that is not this log's, and its checksum still adds
        // up: the table its predecessor made is there, and the rows written after it are not, which
        // is what a walk that trusted the frame's checksum alone would show instead.
        let mut log = WAL_LOG.to_vec();
        log[WAL_HEADER + 2 * (WAL_FRAME + 1024) + 8] ^= 0x5a;
        let d = wal(WAL, &log);
        assert_eq!(
            d.info().wal,
            WalState::Read {
                frames: 2,
                pages: 2,
                held: 2,
                left: 5
            }
        );
        assert_eq!(d.pages(), 2);
        assert_eq!(d.objects().unwrap().len(), 1);
        assert!(readings(&d).is_empty(), "a frame of another round was read");
    }

    #[test]
    fn a_frame_cut_short_stops_where_the_log_ends() {
        // A writer that stopped mid-frame leaves the page it was writing nowhere, and the frames
        // before it stand: the last commit the log finished is still the database.
        let step = WAL_FRAME + 1024;
        let cut = WAL_HEADER + 5 * step + 10;
        let d = wal(WAL, &WAL_LOG[..cut]);
        assert_eq!(
            d.info().wal,
            WalState::Read {
                frames: 4,
                pages: 2,
                held: 2,
                left: 2
            }
        );
        // Two pages now, so the index the schema names is past the end of the database and says so.
        assert_eq!(d.pages(), 2);
        let err = d
            .rows(3, None, &CancelToken::new(), None, |_| true)
            .unwrap_err();
        assert!(err.to_string().contains("outside the 2 pages"), "{err}");
        assert_eq!(
            readings(&d),
            [
                "bishkek|25|2026-06-01",
                "tallas|28|2026-06-01",
                "naryn|18.25|2026-06-01",
            ]
        );
    }

    /// How many rows the fixture's table has, for a test that expects it not to be there.
    fn readings_len(db: &Db) -> usize {
        match db.find("readings") {
            Ok(Some(o)) => take(db, o.root, |_| true).len(),
            _ => 0,
        }
    }
}
