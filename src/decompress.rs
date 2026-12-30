//! Compressed files (`.gz`, `.zst`, `.xz`, `.bz2`): rotated logs are almost always compressed.
//! They are unpacked once, streaming, into a temporary file that is then opened like any other
//! file, so the editor keeps its random access and bounded memory. Archives (`.zip`, `.tar`,
//! `.tar.gz` and the like) list their files, and the one picked is unpacked the same way.

use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::limits::Skips;
use verilume_repair::progress::{Cancel, Progress};
#[cfg(test)]
use verilume_repair::progress::{CancelFlag, Counter};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Gzip,
    Zstd,
    Xz,
    Bzip2,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Gzip => "gzip",
            Kind::Zstd => "zstd",
            Kind::Xz => "xz",
            Kind::Bzip2 => "bzip2",
        }
    }

    /// The usual file extension.
    pub fn extension(self) -> &'static str {
        match self {
            Kind::Gzip => "gz",
            Kind::Zstd => "zst",
            Kind::Xz => "xz",
            Kind::Bzip2 => "bz2",
        }
    }

    pub const ALL: [Kind; 4] = [Kind::Gzip, Kind::Zstd, Kind::Xz, Kind::Bzip2];

    fn magic_ok(self, m: &[u8]) -> bool {
        match self {
            Kind::Gzip => m.starts_with(&[0x1F, 0x8B]),
            Kind::Zstd => m.starts_with(&[0x28, 0xB5, 0x2F, 0xFD]),
            Kind::Xz => m.starts_with(&[0xFD, b'7', b'z', b'X', b'Z', 0]),
            Kind::Bzip2 => m.starts_with(b"BZh"),
        }
    }

    /// A reader of the unpacked bytes of `input`.
    fn decoder<'a, R: BufRead + 'a>(self, input: R) -> io::Result<Box<dyn Read + 'a>> {
        Ok(match self {
            Kind::Gzip => Box::new(flate2::bufread::MultiGzDecoder::new(input)),
            Kind::Zstd => Box::new(ZstdFrames {
                input: Some(input),
                frame: None,
            }),
            // Dictionaries up to 1 GB (xz -9 uses 64 MB).
            Kind::Xz => Box::new(lzma_rust2::XzReader::new_mem_limit(input, true, 1 << 20)),
            Kind::Bzip2 => Box::new(bzip2::bufread::MultiBzDecoder::new(input)),
        })
    }
}

/// zstd frames back to back (as a log rotator appends them), read as one stream.
struct ZstdFrames<R: BufRead> {
    /// The input between frames; a frame's decoder owns it while it is read.
    input: Option<R>,
    frame: Option<ruzstd::decoding::StreamingDecoder<R, ruzstd::decoding::FrameDecoder>>,
}

impl<R: BufRead> Read for ZstdFrames<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            if let Some(f) = &mut self.frame {
                let n = f.read(buf)?;
                if n > 0 || buf.is_empty() {
                    return Ok(n);
                }
                // The frame is done: take the input back for the next one.
                self.input = self.frame.take().map(|f| f.into_inner());
            }
            let Some(mut input) = self.input.take() else {
                return Ok(0);
            };
            if input.fill_buf()?.is_empty() {
                self.input = Some(input);
                return Ok(0);
            }
            self.frame =
                Some(ruzstd::decoding::StreamingDecoder::new(input).map_err(io::Error::other)?);
        }
    }
}

const EXTENSIONS: [(&str, Kind); 7] = [
    ("gz", Kind::Gzip),
    ("gzip", Kind::Gzip),
    ("zst", Kind::Zstd),
    ("zstd", Kind::Zstd),
    ("xz", Kind::Xz),
    ("bz2", Kind::Bzip2),
    ("bzip2", Kind::Bzip2),
];

fn head(path: &Path, n: usize) -> Option<Vec<u8>> {
    let mut b = vec![0u8; n];
    let mut f = File::open(path).ok()?;
    let mut got = 0;
    while got < n {
        match f.read(&mut b[got..]) {
            Ok(0) => break,
            Ok(k) => got += k,
            Err(_) => return None,
        }
    }
    b.truncate(got);
    Some(b)
}

/// The compression of `path`, judged by its extension and confirmed by its magic bytes.
/// Compressed tar files are archives ([`detect_archive`]).
pub fn detect(path: &Path) -> Option<Kind> {
    if detect_archive(path).is_some() {
        return None;
    }
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    let kind = EXTENSIONS.iter().find(|(e, _)| *e == ext)?.1;
    kind.magic_ok(&head(path, 8)?).then_some(kind)
}

/// The name of the unpacked file: `app.log.gz` → `app.log`.
pub fn inner_name(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "unpacked".into())
}

/// A file of files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Archive {
    Zip,
    /// A tar file, compressed as a whole or not.
    Tar(Option<Kind>),
}

const TARS: [(&str, Option<Kind>); 10] = [
    (".tar", None),
    (".tar.gz", Some(Kind::Gzip)),
    (".tgz", Some(Kind::Gzip)),
    (".tar.zst", Some(Kind::Zstd)),
    (".tzst", Some(Kind::Zstd)),
    (".tar.xz", Some(Kind::Xz)),
    (".txz", Some(Kind::Xz)),
    (".tar.bz2", Some(Kind::Bzip2)),
    (".tbz2", Some(Kind::Bzip2)),
    (".tbz", Some(Kind::Bzip2)),
];

/// Whether `path` is an archive, by its name and confirmed by its first bytes.
pub fn detect_archive(path: &Path) -> Option<Archive> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    if name.ends_with(".zip") {
        let h = head(path, 4)?;
        return (h.starts_with(b"PK\x03\x04") || h.starts_with(b"PK\x05\x06"))
            .then_some(Archive::Zip);
    }
    let kind = TARS.iter().find(|(s, _)| name.ends_with(s))?.1;
    match kind {
        None => {
            let h = head(path, 265)?;
            (h.len() >= 262 && &h[257..262] == b"ustar").then_some(Archive::Tar(None))
        }
        Some(k) => k.magic_ok(&head(path, 8)?).then_some(Archive::Tar(Some(k))),
    }
}

/// A file in an archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// Its path inside the archive.
    pub name: String,
    pub size: u64,
    pub modified: Option<SystemTime>,
}

/// Most files listed from one archive.
pub const MEMBERS_MAX: usize = 100_000;

/// Days since 1970-01-01 of a civil date.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn zip_time(t: zip::DateTime) -> Option<SystemTime> {
    let days = days_from_civil(t.year() as i64, t.month() as u32, t.day() as u32);
    let secs = days * 86_400 + t.hour() as i64 * 3600 + t.minute() as i64 * 60 + t.second() as i64;
    u64::try_from(secs)
        .ok()
        .map(|s| UNIX_EPOCH + Duration::from_secs(s))
}

/// The input of a tar archive, unpacked as it is read.
fn tar_input<'a>(
    path: &Path,
    kind: Option<Kind>,
    cancel: &'a dyn Cancel,
    progress: &'a dyn Progress,
) -> io::Result<Box<dyn Read + 'a>> {
    let file = File::open(path)?;
    progress.set_total(file.metadata()?.len());
    let input = BufReader::with_capacity(
        1 << 20,
        Counting {
            inner: file,
            progress,
            cancel,
        },
    );
    match kind {
        None => Ok(Box::new(input)),
        Some(k) => k.decoder(input),
    }
}

fn damaged(what: &str, e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("The {what} archive is damaged or uses a kind of compression that cannot be read ({e})."))
}

/// The code page of a zip archive's member names that are not UTF-8, when it is not the
/// spec's code page 437: zip tools on Chinese, Japanese, Korean and Russian Windows write names
/// in the system's code page without saying so (#38). One guess for the whole archive, from
/// all such names (one alone is often too short), helped by the system's locale; taken only
/// when every one of them reads in it.
fn zip_name_encoding<'a>(
    names: impl Iterator<Item = &'a [u8]>,
    locale: Option<&[u8]>,
) -> Option<&'static encoding_rs::Encoding> {
    // The code pages zip tools write names in, besides 437 (which chardetng does not know;
    // its windows-125x guesses for Western names are wrong for zip files).
    const CODE_PAGES: [&encoding_rs::Encoding; 5] = [
        encoding_rs::GBK,
        encoding_rs::BIG5,
        encoding_rs::SHIFT_JIS,
        encoding_rs::EUC_KR,
        encoding_rs::IBM866,
    ];
    let odd: Vec<&[u8]> = names.filter(|n| std::str::from_utf8(n).is_err()).collect();
    if odd.is_empty() {
        return None;
    }
    let mut detector = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    let mut fed = 0;
    for n in &odd {
        if fed >= 64 << 10 {
            break;
        }
        detector.feed(n, false);
        detector.feed(b"\n", false);
        fed += n.len() + 1;
    }
    detector.feed(b"", true);
    let enc = detector.guess(locale, chardetng::Utf8Detection::Deny);
    (CODE_PAGES.contains(&enc)
        && odd.iter().all(|n| {
            enc.decode_without_bom_handling_and_without_replacement(n)
                .is_some()
        }))
    .then_some(enc)
}

/// The country [`zip_name_encoding`] takes as a hint, from a locale tag such as `zh_CN.UTF-8`
/// or `zh-Hant-TW`: short Chinese, Japanese and Korean names read in each other's code pages
/// too, and a system most likely gets zip files written in its own.
fn locale_country(tag: &str) -> Option<&'static [u8]> {
    let mut parts = tag
        .split(['-', '_', '.', '@'])
        .map(|p| p.to_ascii_lowercase());
    match parts.next()?.as_str() {
        "zh" => {
            let rest: Vec<String> = parts.collect();
            let has = |s: &str| rest.iter().any(|p| p == s);
            let traditional = !has("hans") && (has("hant") || has("tw") || has("hk") || has("mo"));
            Some(if traditional { b"tw" } else { b"cn" })
        }
        "ja" => Some(b"jp"),
        "ko" => Some(b"kr"),
        _ => None,
    }
}

/// [`zip_name_encoding`] for this archive, with the system's locale as the hint.
fn zip_code_page<R: Read + Seek>(z: &zip::ZipArchive<R>) -> Option<&'static encoding_rs::Encoding> {
    static COUNTRY: std::sync::OnceLock<Option<&'static [u8]>> = std::sync::OnceLock::new();
    let country = *COUNTRY.get_or_init(|| locale_country(&crate::sysinfo::os_locale()?));
    zip_name_encoding(z.file_names_raw(), country)
}

/// A zip member's name read in `code_page` when it is not UTF-8; `None` when the `zip` crate's
/// own reading is right (UTF-8, or code page 437 as the spec says).
fn zip_name(raw: &[u8], code_page: Option<&'static encoding_rs::Encoding>) -> Option<String> {
    match (std::str::from_utf8(raw), code_page) {
        (Ok(_), _) | (_, None) => None,
        (Err(_), Some(enc)) => Some(enc.decode_without_bom_handling(raw).0.into_owned()),
    }
}

/// What an archive listing held and what its member limit left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberList {
    pub members: Vec<Member>,
    pub skips: Skips,
}

impl MemberList {
    pub fn skips(&self) -> &Skips {
        &self.skips
    }
}

fn member_skips(skipped: u64) -> Skips {
    let mut skips = Skips::new();
    skips.record(
        "decompress.members",
        skipped,
        "members",
        "MEMBERS_MAX",
        MEMBERS_MAX as u64,
        "members",
    );
    skips
}

/// The regular files of an archive (at most [`MEMBERS_MAX`]) and the count the limit left out.
/// `None` when cancelled.
pub fn list_members_report(
    path: &Path,
    archive: Archive,
    cancel: &dyn Cancel,
    progress: &dyn Progress,
) -> io::Result<Option<MemberList>> {
    let mut out = Vec::new();
    let mut skipped = 0u64;
    let r = (|| -> io::Result<()> {
        match archive {
            Archive::Zip => {
                let mut z =
                    zip::ZipArchive::new(File::open(path)?).map_err(|e| damaged("zip", e))?;
                progress.set_total(z.len() as u64);
                let code_page = zip_code_page(&z);
                for i in 0..z.len() {
                    if cancel.is_cancelled() {
                        return Err(io::Error::other("cancelled"));
                    }
                    let f = z.by_index_raw(i).map_err(|e| damaged("zip", e))?;
                    if f.is_file() {
                        if out.len() >= MEMBERS_MAX {
                            skipped += 1;
                        } else {
                            let name = match zip_name(f.name_raw(), code_page) {
                                Some(name) => name,
                                None => f.name().map_err(|e| damaged("zip", e))?.into_owned(),
                            };
                            out.push(Member {
                                name,
                                size: f.size(),
                                modified: f.last_modified().and_then(zip_time),
                            });
                        }
                    }
                    progress.set_done(i as u64 + 1);
                }
            }
            Archive::Tar(kind) => {
                let mut t = tar::Archive::new(tar_input(path, kind, cancel, progress)?);
                for e in t.entries()? {
                    let e = e?;
                    let h = e.header();
                    if h.entry_type().is_file() {
                        if out.len() >= MEMBERS_MAX {
                            skipped += 1;
                        } else {
                            let name = e.path()?.to_string_lossy().into_owned();
                            out.push(Member {
                                name,
                                size: e.size(),
                                modified: h
                                    .mtime()
                                    .ok()
                                    .map(|s| UNIX_EPOCH + Duration::from_secs(s)),
                            });
                        }
                    }
                }
            }
        }
        Ok(())
    })();
    match r {
        Ok(()) => Ok(Some(MemberList {
            members: out,
            skips: member_skips(skipped),
        })),
        Err(_) if cancel.is_cancelled() => Ok(None),
        Err(e) => Err(e),
    }
}

/// The regular files of an archive (at most [`MEMBERS_MAX`]). `None` when cancelled.
pub fn list_members(
    path: &Path,
    archive: Archive,
    cancel: &dyn Cancel,
    progress: &dyn Progress,
) -> io::Result<Option<Vec<Member>>> {
    Ok(list_members_report(path, archive, cancel, progress)?.map(|l| l.members))
}

/// The last part of a member's path, safe as a file name.
pub fn member_file_name(member: &str) -> String {
    let base = member
        .rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or("");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    if clean.is_empty() || clean == "." || clean == ".." {
        "member".into()
    } else {
        clean
    }
}

/// Unpacks the archive's file `member` into a new temporary file: its path, or `None` when
/// cancelled.
pub fn unpack_member(
    path: &Path,
    archive: Archive,
    member: &str,
    cancel: &dyn Cancel,
    progress: &dyn Progress,
) -> io::Result<Option<PathBuf>> {
    let target = temp_file(&member_file_name(member));
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir)?;
    }
    let r = (|| -> io::Result<bool> {
        let mut w = create_guarded(&target, 8 << 20)?;
        let found = match archive {
            Archive::Zip => {
                let mut z =
                    zip::ZipArchive::new(File::open(path)?).map_err(|e| damaged("zip", e))?;
                // The name as listed; then as the `zip` crate reads it (UTF-8 or code page
                // 437), which is also how Verilume 0.25 and before listed names in other code
                // pages (saved sessions).
                let code_page = zip_code_page(&z);
                let i = z
                    .file_names_raw()
                    .position(|raw| zip_name(raw, code_page).as_deref() == Some(member))
                    .or_else(|| z.index_for_name(member))
                    .ok_or_else(|| damaged("zip", zip::result::ZipError::FileNotFound))?;
                let f = z.by_index(i).map_err(|e| damaged("zip", e))?;
                progress.set_total(f.size());
                io::copy(
                    &mut Counting {
                        inner: f,
                        progress,
                        cancel,
                    },
                    &mut w,
                )?;
                true
            }
            Archive::Tar(kind) => {
                let mut t = tar::Archive::new(tar_input(path, kind, cancel, progress)?);
                let mut found = false;
                for e in t.entries()? {
                    let mut e = e?;
                    if e.header().entry_type().is_file() && e.path()?.to_string_lossy() == member {
                        io::copy(&mut e, &mut w)?;
                        found = true;
                        break;
                    }
                }
                found
            }
        };
        w.flush()?;
        Ok(found)
    })();
    match r {
        Ok(true) => Ok(Some(target)),
        Ok(false) => {
            remove_temp(&target);
            Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("{member} is not in the archive"),
            ))
        }
        Err(_) if cancel.is_cancelled() => {
            remove_temp(&target);
            Ok(None)
        }
        Err(e) => {
            remove_temp(&target);
            Err(e)
        }
    }
}

/// A folder chosen for unpacked copies instead of the system temp folder.
static UNPACK_DIR: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Puts unpacked copies (and other temporary files) in a folder of `dir` (`None`: the system
/// temp folder).
pub fn set_unpack_dir(dir: Option<PathBuf>) {
    *UNPACK_DIR.lock().unwrap() = dir;
}

fn default_temp_dir() -> PathBuf {
    std::env::temp_dir().join("Verilume").join("unpacked")
}

/// Directory for unpacked copies (in the system temp directory unless one was chosen).
pub fn temp_dir() -> PathBuf {
    match &*UNPACK_DIR.lock().unwrap() {
        Some(d) => d.join("Verilume unpacked"),
        None => default_temp_dir(),
    }
}

/// About how large `path` is unpacked: gzip's size field (small files), zstd's frame header,
/// or twelve times the packed size.
pub fn estimate_unpacked(path: &Path, kind: Kind) -> u64 {
    let len = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let guess = len.saturating_mul(12);
    let exact = (|| -> Option<u64> {
        match kind {
            // ISIZE is the size modulo 4 GiB, and of the last member only.
            Kind::Gzip if len < 300 << 20 => {
                let mut f = File::open(path).ok()?;
                f.seek(SeekFrom::End(-4)).ok()?;
                let mut b = [0u8; 4];
                f.read_exact(&mut b).ok()?;
                Some(u32::from_le_bytes(b) as u64)
            }
            Kind::Zstd => zstd_content_size(&head(path, 18)?),
            _ => None,
        }
    })();
    exact.map(|n| n.max(len)).unwrap_or(guess)
}

/// The content size in a zstd frame header, when it has one.
fn zstd_content_size(h: &[u8]) -> Option<u64> {
    let fhd = *h.get(4)?;
    let single = fhd & 0x20 != 0;
    let at = 5 + usize::from(!single) + [0, 1, 2, 4][(fhd & 3) as usize];
    let n = match fhd >> 6 {
        0 if single => 1,
        0 => return None,
        1 => 2,
        2 => 4,
        _ => 8,
    };
    let b = h.get(at..at + n)?;
    let v = b.iter().rev().fold(0u64, |v, &x| v << 8 | x as u64);
    Some(if n == 2 { v + 256 } else { v })
}

/// A fresh path in [`temp_dir`] for unpacking `path`.
pub fn temp_path_for(path: &Path) -> PathBuf {
    temp_file(&inner_name(path))
}

/// A fresh path for a temporary file named `name`, in its own folder in [`temp_dir`] (which
/// [`remove_temp`] deletes with it, and [`cleanup_old`] after a crash).
pub fn temp_file(name: &str) -> PathBuf {
    // A counter as well as the time: two calls in the same clock tick (two comparisons started
    // together, or tests running in parallel) must not share a folder and its files.
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    temp_dir()
        .join(format!("{}-{nanos:x}-{n}", std::process::id()))
        .join(name)
}

/// Removes unpacked copies left behind (by a crash) more than two days ago. Files still open
/// in another Verilume window cannot be deleted on Windows and are skipped.
pub fn cleanup_old() {
    let limit = SystemTime::now() - Duration::from_secs(2 * 24 * 3600);
    let mut folders = vec![default_temp_dir()];
    if temp_dir() != folders[0] {
        folders.push(temp_dir());
    }
    for folder in folders {
        let Ok(dirs) = fs::read_dir(folder) else {
            continue;
        };
        for d in dirs.flatten() {
            if d.metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t < limit)
            {
                let _ = fs::remove_dir_all(d.path());
            }
        }
    }
}

/// Deletes an unpacked copy and its directory, retrying while a worker still maps the file.
///
/// A copy written as `run/a/b.txt` sits two folders deep, so one `remove_dir` leaves the run folder
/// standing empty; every such folder is taken while it is empty, stopping at the unpack root, which
/// belongs to the application and not to one copy.
pub fn remove_temp(path: &Path) {
    for _ in 0..100 {
        if fs::remove_file(path).is_ok() || !path.exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let Some(dir) = path.parent() else { return };
    let _ = fs::remove_dir(dir);
    let root = temp_dir();
    let mut up = dir.to_path_buf();
    while let Some(parent) = up.parent() {
        if parent == root || !parent.starts_with(&root) {
            break;
        }
        if fs::remove_dir(parent).is_err() {
            break;
        }
        up = parent.to_path_buf();
    }
}

/// The compression an output file gets from its name: `lines.txt.gz` → gzip. `None` for other
/// names (and for archives such as `.tgz`).
pub fn target_kind(path: &Path) -> Option<Kind> {
    let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
    if TARS.iter().any(|(s, _)| name.ends_with(s)) {
        return None;
    }
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    EXTENSIONS.iter().find(|(e, _)| *e == ext).map(|e| e.1)
}

/// zstd output in frames of [`ZSTD_FRAME`] bytes (ruzstd compresses a buffer at a time).
pub struct ZstdPacker<W: Write> {
    inner: W,
    buf: Vec<u8>,
    frames: u64,
}

/// Bytes compressed into one zstd frame.
pub const ZSTD_FRAME: usize = 8 << 20;

impl<W: Write> ZstdPacker<W> {
    fn frame(&mut self) -> io::Result<()> {
        let packed = ruzstd::encoding::compress_to_vec(
            &self.buf[..],
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        self.inner.write_all(&packed)?;
        self.buf.clear();
        self.frames += 1;
        Ok(())
    }
}

impl<W: Write> Write for ZstdPacker<W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = b.len().min(ZSTD_FRAME - self.buf.len());
        self.buf.extend_from_slice(&b[..n]);
        if self.buf.len() >= ZSTD_FRAME {
            self.frame()?;
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// A writer that compresses what it is given for a `.gz`, `.zst`, `.xz` or `.bz2` file (or
/// passes it through). [`Packer::finish`] must end it.
pub enum Packer<W: Write> {
    Plain(W),
    Gzip(flate2::write::GzEncoder<W>),
    Zstd(ZstdPacker<W>),
    Xz(Box<lzma_rust2::XzWriter<W>>),
    Bzip2(bzip2::write::BzEncoder<W>),
}

impl<W: Write> Packer<W> {
    pub fn new(inner: W, kind: Option<Kind>) -> io::Result<Packer<W>> {
        Ok(match kind {
            None => Packer::Plain(inner),
            Some(Kind::Gzip) => Packer::Gzip(flate2::write::GzEncoder::new(
                inner,
                flate2::Compression::default(),
            )),
            Some(Kind::Zstd) => Packer::Zstd(ZstdPacker {
                inner,
                buf: Vec::new(),
                frames: 0,
            }),
            Some(Kind::Xz) => Packer::Xz(Box::new(lzma_rust2::XzWriter::new(
                inner,
                lzma_rust2::XzOptions::with_preset(3),
            )?)),
            Some(Kind::Bzip2) => Packer::Bzip2(bzip2::write::BzEncoder::new(
                inner,
                bzip2::Compression::default(),
            )),
        })
    }

    /// Whether the output is compressed.
    pub fn packs(&self) -> bool {
        !matches!(self, Packer::Plain(_))
    }

    /// Ends the compressed stream and gives the writer back.
    pub fn finish(self) -> io::Result<W> {
        match self {
            Packer::Plain(w) => Ok(w),
            Packer::Gzip(e) => e.finish(),
            Packer::Zstd(mut z) => {
                // An empty input still gets one (empty) frame.
                if !z.buf.is_empty() || z.frames == 0 {
                    z.frame()?;
                }
                Ok(z.inner)
            }
            Packer::Xz(x) => x.finish(),
            Packer::Bzip2(b) => b.finish(),
        }
    }
}

impl<W: Write> Write for Packer<W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        match self {
            Packer::Plain(w) => w.write(b),
            Packer::Gzip(e) => e.write(b),
            Packer::Zstd(z) => z.write(b),
            Packer::Xz(x) => x.write(b),
            Packer::Bzip2(e) => e.write(b),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Packer::Plain(w) => w.flush(),
            Packer::Gzip(e) => e.flush(),
            Packer::Zstd(z) => z.flush(),
            Packer::Xz(x) => x.flush(),
            Packer::Bzip2(e) => e.flush(),
        }
    }
}

/// Only a plain output can be written out of order (an Excel file, for one).
impl<W: Write + Seek> Seek for Packer<W> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            Packer::Plain(w) => w.seek(pos),
            _ => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "this kind of file cannot be written compressed",
            )),
        }
    }
}

/// Counts the compressed bytes read, for the progress bar, and stops reading when cancelled.
struct Counting<'a, R> {
    inner: R,
    progress: &'a dyn Progress,
    cancel: &'a dyn Cancel,
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        // Not `Interrupted`: readers retry that kind forever.
        if self.cancel.is_cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        let n = self.inner.read(buf)?;
        self.progress.add(n as u64);
        Ok(n)
    }
}

/// Remembers whether a failure came from the output (disk full) rather than the decoder.
struct Output<'a, W> {
    inner: &'a mut W,
    failed: bool,
}

impl<W: Write> Write for Output<'_, W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.inner.write(b).inspect_err(|_| self.failed = true)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush().inspect_err(|_| self.failed = true)
    }
}

/// Bytes a writer may hand on between two looks at the volume (8 MB: a stat of the disk costs
/// microseconds, and a run that stops sooner leaves less to clean up), and the reserve a run that
/// has written this much still expects to find on the volume (128 MB: enough for a save, a crash
/// dump and the next program).
pub(crate) const SPACE_CHECK: u64 = 8 << 20;
const SPACE_FLOOR: u64 = 128 << 20;

/// A writer that stops a run once the volume it fills is nearly gone.
///
/// The dialog at open asks about the size the header promises, and a damaged or hostile file can
/// understate that by orders of magnitude; a folder comparison or a table export does not ask at
/// all. This is the check that runs while the bytes are being written, so a file that grows past
/// what the disk holds fails with a sentence instead of filling the volume and taking the rest of
/// the machine with it. The first look is a whole [`SPACE_CHECK`] in, so a small file never waits
/// on the stat and a volume already nearly full still unpacks a kilobyte.
///
/// A run is asked for [`SPACE_FLOOR`] only once it has itself written that much; before then it is
/// asked for what it has written. A modest extraction on a tight disk is therefore allowed to
/// finish — it cannot have taken more than the volume had — while a runaway is stopped the moment
/// it has used as much room as remains, which is the point: the guard reserves space, it does not
/// decide that a person with 200 MB left may unpack nothing.
///
/// [`guarded`] puts a writer the caller opened already inside one; [`create_guarded`] and
/// [`create_new_guarded`] make the file too.
pub struct SpaceGuard<W> {
    inner: W,
    /// The folder the file being written lives in, whose volume is the one to ask.
    dir: PathBuf,
    written: u64,
    next: u64,
    floor: u64,
}

impl<W> SpaceGuard<W> {
    /// The writer underneath, for the caller that has to reach the file being guarded — to bring it
    /// to disk before a part is counted as written, which is the one thing a buffered writer cannot
    /// promise on its own.
    pub(crate) fn inner(&self) -> &W {
        &self.inner
    }
}

/// The refusal a guard raises, carrying the sentence with the numbers in it. An error the operating
/// system raises for a full volume can name no size, so a caller that wants to say how much was
/// left asks [`out_of_room`] rather than matching on the words.
#[derive(Debug)]
pub struct OutOfRoom {
    said: String,
}

impl std::fmt::Display for OutOfRoom {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.said.fmt(f)
    }
}

impl std::error::Error for OutOfRoom {}

/// The sentence a [`SpaceGuard`] raised with `e`, or `None` when the volume filled without one, as
/// a write to a full disk does. The sentence starts in lower case, to be read after a lead-in.
pub fn out_of_room(e: &io::Error) -> Option<&str> {
    e.get_ref()
        .and_then(|p| p.downcast_ref::<OutOfRoom>())
        .map(|o| o.said.as_str())
}

/// The rule and the sentence both guards answer with: a run is asked for `floor` only once it has
/// itself written that much, so a modest output on a tight volume finishes while a runaway stops
/// the moment it has used as much room as remains. A volume that cannot be asked (a dead network
/// share) is a volume that is not policed; an ordinary full-disk error from the write itself
/// still says so.
fn room(dir: &Path, written: u64, floor: u64) -> io::Result<()> {
    if let Some(free) = crate::sysinfo::free_space(dir) {
        if free < floor.min(written) {
            return Err(io::Error::new(
                io::ErrorKind::StorageFull,
                OutOfRoom {
                    said: format!(
                        "only {} free after {} was written. Free some space, or choose a folder on \
                         a volume with more of it.",
                        verilume_repair::worker::human_bytes(free),
                        verilume_repair::worker::human_bytes(written)
                    ),
                },
            ));
        }
    }
    Ok(())
}

/// Asks the volume on behalf of a run that writes several files in turn, none of them large enough
/// for a [`SpaceGuard`] of its own to look at. A split of a 40 GB file into parts of 4 MB takes the
/// disk one part at a time, and each part ends well before the eight megabytes its own guard first
/// asks about; the run, not the part, is what added up to the room that was not there.
pub(crate) fn check_run(dir: &Path, written: u64) -> io::Result<()> {
    room(dir, written, SPACE_FLOOR)
}

impl<W: Write> Write for SpaceGuard<W> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(b)?;
        self.written += n as u64;
        if self.written >= self.next {
            self.next = self.written + SPACE_CHECK;
            room(&self.dir, self.written, self.floor)?;
        }
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// An exporter that has to come back and patch what it wrote (a footer, or a count written at the
/// top) seeks through the guard, which flushes first so the bytes already handed over cannot land
/// after the new position. The count of what the run wrote is kept rather than rewound: a run that
/// writes a block twice has taken the volume's attention twice over, and asking again sooner is the
/// safe direction to be wrong in.
impl<W: Write + Seek> Seek for SpaceGuard<W> {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.inner.flush()?;
        self.inner.seek(pos)
    }
}

/// `target`, created, as a buffered file that refuses to fill the volume it sits on. [`crate::spill`]
/// writes its comparison files through this too, since those run to the size of the data being
/// compared rather than to the size of anything a header promised.
pub fn create_guarded(target: &Path, cap: usize) -> io::Result<SpaceGuard<io::BufWriter<File>>> {
    Ok(guarded(
        target,
        io::BufWriter::with_capacity(cap, File::create(target)?),
    ))
}

/// `target`, created only when nothing of that name is there yet, as a buffered file that refuses
/// to fill the volume it sits on. A split writes parts named after the file a person chose, and the
/// run that finds `app.part001.log` already there must fail rather than truncate it; the plain
/// constructor above cannot say both, so the two answers are made from the same guard here.
pub fn create_new_guarded(
    target: &Path,
    cap: usize,
) -> io::Result<SpaceGuard<io::BufWriter<File>>> {
    let f = File::options().write(true).create_new(true).open(target)?;
    Ok(guarded(target, io::BufWriter::with_capacity(cap, f)))
}

/// Wraps a writer in the guard, which asks the volume `target` lives on rather than the one the
/// program was started from. A caller that keeps the file handle for itself, to sync it or to move
/// the file into place afterwards, wraps it here; one that only means to write uses
/// [`create_guarded`] or [`create_new_guarded`].
pub fn guarded<W>(target: &Path, inner: W) -> SpaceGuard<W> {
    let dir = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    SpaceGuard {
        inner,
        dir,
        written: 0,
        next: SPACE_CHECK,
        floor: SPACE_FLOOR,
    }
}

/// A reader of the unpacked bytes of `src` as a stream, for a command that works a line at a time and
/// writes the packed file back packed. Unlike [`unpack`] this needs no copy of the whole of it on
/// disk, which is the point of a packed file a person keeps packed.
pub fn unpacked(src: &Path, kind: Kind) -> io::Result<Box<dyn BufRead>> {
    let input = BufReader::with_capacity(1 << 20, File::open(src)?);
    Ok(Box::new(BufReader::with_capacity(
        1 << 20,
        kind.decoder(input)?,
    )))
}

/// Unpacks `src` into `out`. Returns the unpacked size, or `None` when cancelled.
pub fn unpack_to<W: Write>(
    src: &Path,
    kind: Kind,
    out: &mut W,
    cancel: &dyn Cancel,
    progress: &dyn Progress,
) -> io::Result<Option<u64>> {
    let file = File::open(src)?;
    progress.set_total(file.metadata()?.len());
    let input = BufReader::with_capacity(
        1 << 20,
        Counting {
            inner: file,
            progress,
            cancel,
        },
    );
    let mut out = Output {
        inner: out,
        failed: false,
    };
    let out = &mut out;
    let r = kind.decoder(input).and_then(|mut d| io::copy(&mut d, out));
    match r {
        Ok(n) => Ok(Some(n)),
        Err(_) if cancel.is_cancelled() => Ok(None),
        Err(e) if out.failed => Err(e),
        Err(e) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("The {} data is damaged or incomplete ({e}).", kind.name()),
        )),
    }
}

/// Unpacks `src` into a new temporary file. Returns its path, or `None` when cancelled (the
/// partial file is removed).
pub fn unpack(
    src: &Path,
    kind: Kind,
    cancel: &dyn Cancel,
    progress: &dyn Progress,
) -> io::Result<Option<PathBuf>> {
    let target = temp_path_for(src);
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir)?;
    }
    let r = (|| {
        let mut w = create_guarded(&target, 8 << 20)?;
        let n = unpack_to(src, kind, &mut w, cancel, progress)?;
        w.flush()?;
        Ok(n)
    })();
    match r {
        Ok(Some(_)) => Ok(Some(target)),
        Ok(None) => {
            remove_temp(&target);
            Ok(None)
        }
        Err(e) => {
            remove_temp(&target);
            Err(e)
        }
    }
}

/// [`unpack_live`] calls back once this much is written.
pub const LIVE_READY: u64 = 1 << 20;

/// Unpacks `src` into `target` like [`unpack`], calling `ready` once the first megabyte is
/// written out, so the copy can be opened while the rest is unpacked. `Ok(None)` when cancelled;
/// the caller removes `target`.
pub fn unpack_live(
    src: &Path,
    kind: Kind,
    target: &Path,
    cancel: &dyn Cancel,
    progress: &dyn Progress,
    ready: impl FnOnce(),
) -> io::Result<Option<u64>> {
    write_live(target, ready, |mut w| {
        unpack_to(src, kind, &mut w, cancel, progress)
    })
    .map(|(n, _)| n)
}

/// Creates `target` and lets `fill` write into it, calling `ready` once the first megabyte is
/// out (so the file can be opened while the rest is written). Returns what `fill` returned and
/// the bytes written.
pub fn write_live<T>(
    target: &Path,
    ready: impl FnOnce(),
    fill: impl FnOnce(&mut dyn Write) -> io::Result<T>,
) -> io::Result<(T, u64)> {
    struct Live<W, F> {
        inner: W,
        written: u64,
        ready: Option<F>,
    }
    impl<W: Write, F: FnOnce()> Write for Live<W, F> {
        fn write(&mut self, b: &[u8]) -> io::Result<usize> {
            let n = self.inner.write(b)?;
            self.written += n as u64;
            if self.written >= LIVE_READY && self.ready.is_some() {
                self.inner.flush()?;
                if let Some(f) = self.ready.take() {
                    f();
                }
            }
            Ok(n)
        }
        fn flush(&mut self) -> io::Result<()> {
            self.inner.flush()
        }
    }
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir)?;
    }
    // A small buffer: what is unpacked shows up in the file soon.
    let mut w = Live {
        inner: create_guarded(target, 1 << 20)?,
        written: 0,
        ready: Some(ready),
    };
    let r = fill(&mut w)?;
    w.flush()?;
    Ok((r, w.written))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Calls in the same instant get folders of their own: two table comparisons running at
    /// once shared one, so each read the other's bucket files (and deleted them when done).
    #[test]
    fn temp_files_made_at_once_get_their_own_folders() {
        let (threads, each) = (8, 2000);
        let start = std::sync::Barrier::new(threads);
        let folders: std::collections::HashSet<PathBuf> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..threads)
                .map(|_| {
                    s.spawn(|| {
                        start.wait();
                        (0..each)
                            .map(|_| temp_file("x").parent().unwrap().to_path_buf())
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            handles
                .into_iter()
                .flat_map(|h| h.join().unwrap())
                .collect()
        });
        assert_eq!(folders.len(), threads * each);
    }

    #[test]
    fn member_skips_name_their_stage_count_and_limit() {
        let skips = member_skips(3);
        let hits = skips.hits();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].stage, "decompress.members");
        assert_eq!(hits[0].skipped, 3);
        assert_eq!(hits[0].limit_name, "MEMBERS_MAX");
        assert_eq!(hits[0].limit, MEMBERS_MAX as u64);
        assert!(member_skips(0).is_empty());
    }

    #[test]
    fn live_unpacking_says_when_the_start_is_there() {
        let dir = tempfile::tempdir().unwrap();
        let data: Vec<u8> = (0..300_000)
            .flat_map(|i| format!("line {i}\n").into_bytes())
            .collect();
        let src = dir.path().join("a.log.gz");
        fs::write(&src, gz(&data)).unwrap();
        let target = dir.path().join("out").join("a.log");
        let mut seen = None;
        let n = unpack_live(
            &src,
            Kind::Gzip,
            &target,
            &CancelFlag::new(),
            &Counter::default(),
            || seen = Some(fs::metadata(&target).unwrap().len()),
        )
        .unwrap();
        assert_eq!(n, Some(data.len() as u64));
        assert!(
            seen.is_some_and(|s| s >= LIVE_READY && s < data.len() as u64),
            "{seen:?}"
        );
        assert_eq!(fs::read(&target).unwrap(), data);
        // Smaller than a megabyte: never ready, but whole.
        let small = dir.path().join("b.gz");
        fs::write(&small, gz(b"x\n")).unwrap();
        let mut called = false;
        unpack_live(
            &small,
            Kind::Gzip,
            &dir.path().join("b"),
            &CancelFlag::new(),
            &Counter::default(),
            || called = true,
        )
        .unwrap();
        assert!(!called);
    }

    use crate::test_space::with_free;

    /// A copy written below its run folder takes the emptied folders above it with it, stops at one
    /// that still holds a copy, and never touches the unpack root.
    #[test]
    fn remove_temp_takes_the_emptied_run_folders_with_it() {
        let deep = temp_dir().join(stem("nest")).join("inner").join("a.txt");
        fs::create_dir_all(deep.parent().unwrap()).unwrap();
        fs::write(&deep, b"x").unwrap();
        let run = deep.ancestors().nth(2).unwrap().to_path_buf();
        remove_temp(&deep);
        assert!(!run.exists(), "{run:?} stood empty behind the copy");

        // A run folder holding another copy must survive, however empty the branch being removed is.
        let run = temp_dir().join(stem("nest2"));
        let inner = run.join("inner");
        let keep = run.join("keep.txt");
        let lost = inner.join("a.txt");
        fs::create_dir_all(&inner).unwrap();
        fs::write(&keep, b"y").unwrap();
        fs::write(&lost, b"x").unwrap();
        remove_temp(&lost);
        assert!(!inner.exists(), "the emptied branch goes");
        assert!(run.exists(), "the folder still holding a copy stays");
        remove_temp(&keep);
        assert!(!run.exists());
        assert!(temp_dir().exists(), "the unpack root is never taken");
    }

    /// A name no earlier run of these tests can have left in the unpack folder behind.
    fn stem(t: &str) -> String {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        format!("{t}-{}-{nanos:x}", std::process::id())
    }

    /// Every path in the unpack folder named `name`. A test of what a run leaves behind cannot ask
    /// for the file by name, because each run writes into a folder of its own.
    fn left_in_temp(name: &str) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut wanted = |p: PathBuf| {
            if p.file_name().is_some_and(|n| n == name) {
                out.push(p);
            }
        };
        let Ok(top) = fs::read_dir(temp_dir()) else {
            return out;
        };
        for folder in top.flatten() {
            let folder = folder.path();
            wanted(folder.clone());
            if let Ok(files) = fs::read_dir(&folder) {
                for f in files.flatten() {
                    wanted(f.path());
                }
            }
        }
        out
    }

    /// A guard over an in-memory sink, with the first look at the disk and the floor it insists on
    /// set by hand, so the test does not depend on how full the machine running it is.
    fn fill(out: &mut Vec<u8>, next: u64, floor: u64) -> SpaceGuard<&mut Vec<u8>> {
        SpaceGuard {
            inner: out,
            dir: std::env::temp_dir(),
            written: 0,
            next,
            floor,
        }
    }

    /// A run that would take the volume with it stops with the space error, and the bytes of an
    /// ordinary unpacking still arrive whole.
    #[test]
    fn unpacking_stops_before_the_disk_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("filler.gz");
        let data = b"filler line\n".repeat(20_000);
        fs::write(&src, gz(&data)).unwrap();
        // A volume that cannot be that free: the write error is what the caller reads, not the
        // "the compressed data is damaged" reading a failed write would otherwise get.
        let mut part = Vec::new();
        let mut g = fill(&mut part, 1, u64::MAX);
        let e = with_free(1, || {
            unpack_to(
                &src,
                Kind::Gzip,
                &mut g,
                &CancelFlag::new(),
                &Counter::default(),
            )
        })
        .unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::StorageFull, "{e}");
        assert!(e.to_string().contains("free"), "{e}");
        assert!(!e.to_string().contains("damaged"), "{e}");
        // Stopped early, so only the bytes up to the refusal were handed on.
        assert!(part.len() < data.len(), "{}", part.len());
        // The same file under a floor the writer is free of, and past the first look at the disk:
        // whole, in order, byte for byte.
        let mut whole = Vec::new();
        let mut g = fill(&mut whole, SPACE_CHECK, 0);
        unpack_to(
            &src,
            Kind::Gzip,
            &mut g,
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(whole, data);
        // A modest run on a tight volume finishes: until a run has written the whole reserve it is
        // asked for what it took, not for the reserve, so 200 MB left is not a reason to refuse
        // 240 KB. (An absolute floor would have refused this, which is the bug the reserve avoids.)
        let mut modest = Vec::new();
        let mut g = fill(&mut modest, 64 << 10, SPACE_FLOOR);
        let unpack = || {
            unpack_to(
                &src,
                Kind::Gzip,
                &mut g,
                &CancelFlag::new(),
                &Counter::default(),
            )
        };
        with_free(4 << 20, unpack).unwrap().unwrap();
        assert_eq!(modest, data);
        // The writer the production paths build, on the real volume, with a file no larger than a
        // log line count implies: nothing refused, nothing lost.
        let out = dir.path().join("out");
        let mut g = create_guarded(&out, 8 << 20).unwrap();
        g.write_all(&data).unwrap();
        g.flush().unwrap();
        assert_eq!(fs::read(&out).unwrap(), data);
    }

    /// The writer `unpack` builds is the guarded one, which is the case the estimate at open was
    /// written for: a file that promises little and delivers gigabytes.
    #[test]
    fn unpacking_a_bomb_stops_and_leaves_no_copy_behind() {
        let dir = tempfile::tempdir().unwrap();
        let name = stem("guard-stop");
        let src = dir.path().join(format!("{name}.gz"));
        let data = b"over and over the same log line\n".repeat(400_000); // 12 MB unpacked
        fs::write(&src, gz(&data)).unwrap();
        let r = with_free(1, || {
            unpack(&src, Kind::Gzip, &CancelFlag::new(), &Counter::default())
        });
        match r {
            Ok(temp) => {
                if let Some(p) = temp {
                    remove_temp(&p);
                }
                panic!("12 MB reached a volume with 1 byte free");
            }
            Err(e) => {
                assert_eq!(e.kind(), io::ErrorKind::StorageFull, "{e}");
                assert!(e.to_string().contains("free"), "{e}");
            }
        }
        // A stopped run does not keep the room it took: the partial copy is gone with its folder.
        assert!(left_in_temp(&name).is_empty(), "{:?}", left_in_temp(&name));
        // The same file where the volume has the room writes whole, in order. A guard is not a
        // refusal to unpack. (Asked under the same fake volume, so that no other test's answer
        // can be read here: the variable is one for the process.)
        let p = with_free(1 << 40, || {
            unpack(&src, Kind::Gzip, &CancelFlag::new(), &Counter::default())
        })
        .unwrap()
        .unwrap();
        assert_eq!(fs::read(&p).unwrap(), data);
        remove_temp(&p);
    }

    /// The live writer, which is how an unpacking opens while it runs, how a table is exported and
    /// how a folder comparison writes its buckets, stops the same way.
    #[test]
    fn live_writing_stops_when_the_volume_runs_out() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("live-stop.gz");
        let data = b"over and over the same log line\n".repeat(400_000);
        fs::write(&src, gz(&data)).unwrap();
        let target = dir.path().join("out").join("live.log");
        let e = with_free(1, || {
            unpack_live(
                &src,
                Kind::Gzip,
                &target,
                &CancelFlag::new(),
                &Counter::default(),
                || {},
            )
        })
        .expect_err("12 MB reached a volume with 1 byte free");
        assert_eq!(e.kind(), io::ErrorKind::StorageFull, "{e}");
        // Whoever asked for `target` owns it and removes it (`open_live` does); only the part that
        // was out before the refusal is in it.
        let partial = fs::read(&target).unwrap();
        assert!(
            !partial.is_empty() && partial.len() < data.len(),
            "{} of {}",
            partial.len(),
            data.len()
        );
    }

    /// A member of an archive is a decompression bomb with a friendlier face, and it is unpacked
    /// by the same kind of writer.
    #[test]
    fn a_bomb_of_an_archive_member_stops_the_run() {
        let dir = tempfile::tempdir().unwrap();
        let data = b"over and over the same log line\n".repeat(400_000);
        let member = format!("{}.log", stem("guard-member"));
        let p = dir.path().join("bomb.zip");
        fs::write(&p, zip_of(&[(&member, &data)])).unwrap();
        let e = with_free(1, || {
            unpack_member(
                &p,
                Archive::Zip,
                &member,
                &CancelFlag::new(),
                &Counter::default(),
            )
        })
        .expect_err("the member was written to a volume with 1 byte free");
        assert_eq!(e.kind(), io::ErrorKind::StorageFull, "{e}");
        assert!(
            left_in_temp(&member).is_empty(),
            "{:?}",
            left_in_temp(&member)
        );
    }

    /// The constructor the export paths reach for: a name that is already taken is refused with the
    /// file whole, a runaway is stopped with the room it left named, and a small output never asks.
    #[test]
    fn a_create_new_guarded_refuses_a_name_that_is_taken() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("taken.csv");
        fs::write(&p, b"keep me").unwrap();
        let e = create_new_guarded(&p, 8 << 20)
            .err()
            .expect("an export may not truncate a file");
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists, "{e}");
        assert_eq!(
            fs::read(&p).unwrap(),
            b"keep me",
            "the refusal wrote nothing"
        );
    }

    #[test]
    fn a_create_new_guarded_stops_a_runaway_and_says_the_room() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("export.csv");
        let line = b"2024-05-01 10:00:00 INFO worker 7 heartbeat ok queue 12 latency 3ms\n";
        let e = with_free(1, || -> io::Result<()> {
            let mut w = create_new_guarded(&p, 8 << 20)?;
            for _ in 0..300_000 {
                w.write_all(line)?;
            }
            w.flush()
        })
        .expect_err("13 MB reached a volume with 1 byte free");
        assert_eq!(e.kind(), io::ErrorKind::StorageFull, "{e}");
        assert!(out_of_room(&e).is_some(), "{e}");
        assert!(e.to_string().contains("free after"), "{e}");
    }

    /// An output smaller than the first look at the volume is written without asking it, which is
    /// what lets a person with 200 MB left export a table of a few kilobytes.
    #[test]
    fn a_small_export_through_a_guard_never_asks_the_volume() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("small.csv");
        with_free(1, || -> io::Result<()> {
            let mut w = create_new_guarded(&p, 8 << 20)?;
            w.write_all(b"a,b\n1,2\n")?;
            w.flush()
        })
        .expect("a kilobyte does not need a volume to be asked about");
        assert_eq!(fs::read(&p).unwrap(), b"a,b\n1,2\n");
    }

    /// The two refusals a save can meet are told apart: the guard names the room that is left, an
    /// error from the operating system cannot, and the caller writes its own sentence for that one.
    #[test]
    fn an_out_of_room_error_names_which_refusal_it_was() {
        let said = io::Error::new(
            io::ErrorKind::StorageFull,
            OutOfRoom {
                said: "only 40 MB free".into(),
            },
        );
        assert_eq!(out_of_room(&said), Some("only 40 MB free"));
        let os = io::Error::from_raw_os_error(28);
        assert_eq!(out_of_room(&os), None, "the operating system's own: {os}");
        let other = io::Error::new(io::ErrorKind::PermissionDenied, "no");
        assert_eq!(out_of_room(&other), None);
    }

    /// A writer that comes back to patch what it wrote works through the guard, which is what an
    /// export does with a byte count it can only write once it knows it.
    #[test]
    fn a_guard_can_be_seeked_through_to_patch_a_header() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("patched.bin");
        {
            let mut w = create_guarded(&p, 4 << 10).unwrap();
            w.write_all(b"0000-body").unwrap();
            w.seek(io::SeekFrom::Start(0)).unwrap();
            w.write_all(b"1234").unwrap();
            w.flush().unwrap();
        }
        assert_eq!(fs::read(&p).unwrap(), b"1234-body");
    }

    fn gz(data: &[u8]) -> Vec<u8> {
        let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }

    fn zst(data: &[u8]) -> Vec<u8> {
        ruzstd::encoding::compress_to_vec(data, ruzstd::encoding::CompressionLevel::Fastest)
    }

    fn roundtrip(name: &str, packed: &[u8]) -> Vec<u8> {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join(name);
        fs::write(&p, packed).unwrap();
        let kind = detect(&p).expect("detected");
        let mut out = Vec::new();
        unpack_to(&p, kind, &mut out, &CancelFlag::new(), &Counter::default())
            .unwrap()
            .unwrap();
        out
    }

    #[test]
    fn gzip_and_zstd_with_several_members() {
        let a = b"first part\n".repeat(1000);
        let b = b"second part\n".repeat(1000);
        let mut two_gz = gz(&a);
        two_gz.extend(gz(&b));
        assert_eq!(
            roundtrip("app.log.gz", &two_gz),
            [a.clone(), b.clone()].concat()
        );
        let mut two_zst = zst(&a);
        two_zst.extend(zst(&b));
        assert_eq!(roundtrip("app.log.zst", &two_zst), [a, b].concat());
    }

    #[test]
    fn detection_needs_extension_and_magic() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("notes.gz");
        fs::write(&plain, b"not compressed").unwrap();
        assert_eq!(detect(&plain), None);
        let other = dir.path().join("data.bin");
        fs::write(&other, gz(b"x")).unwrap();
        assert_eq!(detect(&other), None);
        assert_eq!(inner_name(Path::new("/x/app.log.gz")), "app.log");
        // A compressed tar is an archive, not a compressed file.
        let tgz = dir.path().join("backup.tgz");
        fs::write(&tgz, gz(b"x")).unwrap();
        assert_eq!(
            (detect(&tgz), detect_archive(&tgz)),
            (None, Some(Archive::Tar(Some(Kind::Gzip))))
        );
    }

    fn xz(data: &[u8]) -> Vec<u8> {
        let mut w =
            lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(1)).unwrap();
        w.write_all(data).unwrap();
        w.finish().unwrap()
    }

    fn bz2(data: &[u8]) -> Vec<u8> {
        let mut e = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
        e.write_all(data).unwrap();
        e.finish().unwrap()
    }

    #[test]
    fn packing_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let data: Vec<u8> = (0..300_000)
            .flat_map(|i: u32| format!("line {i} of the log\n").into_bytes())
            .collect();
        for name in [
            "out.txt.gz",
            "out.txt.zst",
            "out.txt.xz",
            "out.txt.bz2",
            "empty.zst",
        ] {
            let p = dir.path().join(name);
            let kind = target_kind(&p);
            assert!(kind.is_some(), "{name}");
            let mut w = Packer::new(Vec::new(), kind).unwrap();
            let body: &[u8] = if name.starts_with("empty") {
                b""
            } else {
                &data
            };
            // Small writes and one large one.
            w.write_all(&body[..body.len().min(10)]).unwrap();
            w.write_all(&body[body.len().min(10)..]).unwrap();
            assert!(w.packs());
            let packed = w.finish().unwrap();
            assert!(packed.len() < body.len().max(100), "{name}");
            fs::write(&p, &packed).unwrap();
            assert_eq!(detect(&p), kind, "{name}");
            let mut out = Vec::new();
            unpack_to(
                &p,
                kind.unwrap(),
                &mut out,
                &CancelFlag::new(),
                &Counter::default(),
            )
            .unwrap()
            .unwrap();
            assert!(out == body, "{name}");
        }
        assert_eq!(target_kind(Path::new("lines.txt")), None);
        assert_eq!(target_kind(Path::new("backup.tgz")), None);
        assert_eq!(target_kind(Path::new("logs.tar.gz")), None);
        let mut plain = Packer::new(std::io::Cursor::new(Vec::new()), None).unwrap();
        plain.write_all(b"abc").unwrap();
        assert_eq!(plain.seek(SeekFrom::Start(1)).unwrap(), 1);
        let mut gz = Packer::new(std::io::Cursor::new(Vec::new()), Some(Kind::Gzip)).unwrap();
        assert!(gz.seek(SeekFrom::Start(0)).is_err());
    }

    #[test]
    fn size_estimates() {
        let dir = tempfile::tempdir().unwrap();
        let data = b"estimate me\n".repeat(50_000);
        let g = dir.path().join("a.log.gz");
        fs::write(&g, gz(&data)).unwrap();
        assert_eq!(estimate_unpacked(&g, Kind::Gzip), data.len() as u64);
        let z = dir.path().join("a.log.zst");
        // ruzstd leaves the content size out of its frame headers (the zstd tool writes it).
        let packed = zst(&data);
        fs::write(&z, &packed).unwrap();
        assert_eq!(estimate_unpacked(&z, Kind::Zstd), packed.len() as u64 * 12);
        let x = dir.path().join("a.log.xz");
        let packed = xz(&data);
        fs::write(&x, &packed).unwrap();
        assert_eq!(estimate_unpacked(&x, Kind::Xz), packed.len() as u64 * 12);
        // Single-segment, 1-byte and 2-byte sizes.
        assert_eq!(
            zstd_content_size(&[0x28, 0xB5, 0x2F, 0xFD, 0x20, 200]),
            Some(200)
        );
        assert_eq!(
            zstd_content_size(&[0x28, 0xB5, 0x2F, 0xFD, 0x40, 0x58, 0x00, 0x10]),
            Some(0x1000 + 256)
        );
        assert_eq!(
            zstd_content_size(&[0x28, 0xB5, 0x2F, 0xFD, 0x00, 0x58]),
            None
        );
    }

    #[test]
    fn xz_and_bzip2() {
        let a = b"xz and bzip2 line\n".repeat(5000);
        assert_eq!(roundtrip("app.log.xz", &xz(&a)), a);
        let mut two = bz2(&a[..1000]);
        two.extend(bz2(&a[1000..]));
        assert_eq!(roundtrip("app.log.bz2", &two), a);
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("cut.log.xz");
        let packed = xz(&a);
        fs::write(&p, &packed[..packed.len() / 2]).unwrap();
        let err = unpack_to(
            &p,
            Kind::Xz,
            &mut Vec::new(),
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("xz"), "{err}");
    }

    fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in files {
            z.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(data).unwrap();
        }
        z.add_directory("empty/", zip::write::SimpleFileOptions::default())
            .unwrap();
        z.finish().unwrap().into_inner()
    }

    fn tar_of(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut b = tar::Builder::new(Vec::new());
        for (name, data) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(data.len() as u64);
            h.set_mode(0o644);
            h.set_mtime(1_700_000_000);
            h.set_cksum();
            b.append_data(&mut h, name, *data).unwrap();
        }
        b.into_inner().unwrap()
    }

    /// A zip whose member names are the raw bytes given, without the UTF-8 flag, as zip tools
    /// on Chinese, Japanese or Russian Windows write them: written with ASCII stand-ins of the
    /// same length, which are then swapped in both headers.
    fn zip_with_raw_names(files: &[(&[u8], &[u8])]) -> Vec<u8> {
        let stand_in = |i: usize, len: usize| format!("{i}{}", "~".repeat(len - 1));
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (i, (name, data)) in files.iter().enumerate() {
            z.start_file(
                stand_in(i, name.len()),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            z.write_all(data).unwrap();
        }
        let mut bytes = z.finish().unwrap().into_inner();
        for (i, (name, _)) in files.iter().enumerate() {
            let from = stand_in(i, name.len()).into_bytes();
            let mut at = 0;
            let mut swapped = 0;
            while let Some(p) = memchr::memmem::find(&bytes[at..], &from) {
                bytes[at + p..at + p + from.len()].copy_from_slice(name);
                at += p + from.len();
                swapped += 1;
            }
            assert_eq!(swapped, 2, "local and central header");
        }
        bytes
    }

    /// Names without the UTF-8 flag read in the archive's own code page (#38): GBK from Chinese
    /// Windows, Shift_JIS, CP866; code page 437 stays the default, and a name as an older
    /// Verilume listed it (code page 437) still unpacks, for sessions saved before.
    #[test]
    fn zip_names_in_legacy_code_pages() {
        let dir = tempfile::tempdir().unwrap();
        let gbk = |s: &str| encoding_rs::GBK.encode(s).0.into_owned();
        // Each zip: its members' raw names and how they should read.
        type Names = Vec<(Vec<u8>, &'static str)>;
        let cases: [(Names, &str); 4] = [
            (
                vec![
                    (gbk("新建文件夹/说明.txt"), "新建文件夹/说明.txt"),
                    (gbk("数据/用户表.csv"), "数据/用户表.csv"),
                    (b"plain.log".to_vec(), "plain.log"),
                ],
                "gbk.zip",
            ),
            (
                vec![(
                    encoding_rs::SHIFT_JIS
                        .encode("新しいフォルダー/報告書.txt")
                        .0
                        .into_owned(),
                    "新しいフォルダー/報告書.txt",
                )],
                "sjis.zip",
            ),
            (
                vec![(
                    encoding_rs::IBM866
                        .encode("Новая папка/журнал ошибок.log")
                        .0
                        .into_owned(),
                    "Новая папка/журнал ошибок.log",
                )],
                "cp866.zip",
            ),
            (
                vec![(b"Caf\x82/R\x82sum\x82.txt".to_vec(), "Café/Résumé.txt")],
                "cp437.zip",
            ),
        ];
        for (files, zip_name) in cases {
            let raw: Vec<(&[u8], &[u8])> = files
                .iter()
                .map(|(n, _)| (n.as_slice(), n.as_slice()))
                .collect();
            let p = dir.path().join(zip_name);
            fs::write(&p, zip_with_raw_names(&raw)).unwrap();
            let listed = list_members(&p, Archive::Zip, &CancelFlag::new(), &Counter::default())
                .unwrap()
                .unwrap();
            let names: Vec<&str> = listed.iter().map(|m| m.name.as_str()).collect();
            let want: Vec<&str> = files.iter().map(|(_, s)| *s).collect();
            assert_eq!(names, want, "{zip_name}");
            for (raw_name, name) in &files {
                let out = unpack_member(
                    &p,
                    Archive::Zip,
                    name,
                    &CancelFlag::new(),
                    &Counter::default(),
                )
                .unwrap()
                .unwrap();
                assert_eq!(&fs::read(&out).unwrap(), raw_name, "{zip_name}: {name}");
                assert_eq!(
                    out.file_name().unwrap().to_string_lossy(),
                    member_file_name(name)
                );
                remove_temp(&out);
            }
        }
        // As Verilume 0.25 and before listed a GBK name (code page 437), for saved sessions.
        let p = dir.path().join("gbk.zip");
        let old = "╨┬╜¿╬─╝■╝╨/╦╡├≈.txt";
        let out = unpack_member(
            &p,
            Archive::Zip,
            old,
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(fs::read(&out).unwrap(), gbk("新建文件夹/说明.txt"));
        remove_temp(&out);
    }

    /// A short name alone reads in several code pages; the system's locale decides then.
    #[test]
    fn zip_name_encoding_takes_the_locale_as_a_hint() {
        let short = encoding_rs::GBK.encode("备份.sql").0.into_owned();
        let names = || std::iter::once(short.as_slice());
        assert_eq!(
            zip_name_encoding(names(), Some(b"cn")),
            Some(encoding_rs::GBK)
        );
        assert_eq!(
            zip_name_encoding(std::iter::once(&b"plain.log"[..]), Some(b"cn")),
            None
        );
        // Western names keep code page 437, even on a Chinese system: "Café" is not GBK.
        assert_eq!(
            zip_name_encoding(std::iter::once(&b"Caf\x82.txt"[..]), Some(b"cn")),
            None
        );
        let cases: [(&str, Option<&[u8]>); 8] = [
            ("zh-CN", Some(b"cn")),
            ("zh_CN.UTF-8", Some(b"cn")),
            ("zh-Hans-HK", Some(b"cn")),
            ("zh-TW", Some(b"tw")),
            ("zh_HK.UTF-8", Some(b"tw")),
            ("ja-JP", Some(b"jp")),
            ("ko_KR.UTF-8", Some(b"kr")),
            ("en-US", None),
        ];
        for (tag, want) in cases {
            assert_eq!(locale_country(tag), want, "{tag}");
        }
    }

    #[test]
    fn archives_list_and_unpack_members() {
        let dir = tempfile::tempdir().unwrap();
        let files: [(&str, &[u8]); 2] = [
            ("logs/app.log", b"one\ntwo\n"),
            ("logs/old/app.log.gz", &gz(b"packed\n")),
        ];
        let cases = [
            ("bundle.zip", zip_of(&files), Archive::Zip),
            ("bundle.tar", tar_of(&files), Archive::Tar(None)),
            (
                "bundle.tar.gz",
                gz(&tar_of(&files)),
                Archive::Tar(Some(Kind::Gzip)),
            ),
            (
                "bundle.tar.xz",
                xz(&tar_of(&files)),
                Archive::Tar(Some(Kind::Xz)),
            ),
        ];
        for (name, bytes, kind) in cases {
            let p = dir.path().join(name);
            fs::write(&p, &bytes).unwrap();
            assert_eq!(detect_archive(&p), Some(kind), "{name}");
            let m = list_members(&p, kind, &CancelFlag::new(), &Counter::default())
                .unwrap()
                .unwrap();
            let names: Vec<&str> = m.iter().map(|m| m.name.as_str()).collect();
            assert_eq!(names, ["logs/app.log", "logs/old/app.log.gz"], "{name}");
            assert_eq!(m[0].size, 8);
            let out = unpack_member(
                &p,
                kind,
                "logs/app.log",
                &CancelFlag::new(),
                &Counter::default(),
            )
            .unwrap()
            .unwrap();
            assert_eq!(
                (
                    fs::read(&out).unwrap(),
                    out.file_name().unwrap().to_string_lossy().into_owned()
                ),
                (b"one\ntwo\n".to_vec(), "app.log".to_string())
            );
            remove_temp(&out);
            // A compressed file inside is unpacked as it is; it is then a .gz like any other.
            let inner = unpack_member(
                &p,
                kind,
                "logs/old/app.log.gz",
                &CancelFlag::new(),
                &Counter::default(),
            )
            .unwrap()
            .unwrap();
            assert_eq!(detect(&inner), Some(Kind::Gzip));
            remove_temp(&inner);
            assert!(unpack_member(
                &p,
                kind,
                "nope.txt",
                &CancelFlag::new(),
                &Counter::default()
            )
            .is_err());
        }
        let t = list_members(
            &dir.path().join("bundle.tar"),
            Archive::Tar(None),
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            t[0].modified,
            Some(UNIX_EPOCH + Duration::from_secs(1_700_000_000))
        );
        let plain = dir.path().join("fake.zip");
        fs::write(&plain, b"not a zip").unwrap();
        assert_eq!(detect_archive(&plain), None);
        assert_eq!(member_file_name("a/b\\c:d.log"), "c_d.log");
        assert_eq!(member_file_name("../"), "member");
        assert_eq!(days_from_civil(2024, 2, 29), 19_782);
    }

    #[test]
    fn damaged_data_and_cancel() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("cut.log.gz");
        let packed = gz(&b"some log line\n".repeat(10_000));
        fs::write(&p, &packed[..packed.len() / 2]).unwrap();
        let err = unpack_to(
            &p,
            Kind::Gzip,
            &mut Vec::new(),
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap_err();
        assert!(err.to_string().contains("gzip"), "{err}");
        fs::write(&p, &packed).unwrap();
        let c = CancelFlag::new();
        c.cancel();
        assert_eq!(
            unpack(&p, Kind::Gzip, &c, &Counter::default()).unwrap(),
            None
        );
    }
}
