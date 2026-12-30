//! Crash-safe saving: stream the document to a temp file in the target's directory, fsync, then
//! atomically replace the target. The original is never touched until the final rename, and any
//! failure leaves it intact.
//!
//! On Windows the replacement uses `ReplaceFileW`, which keeps the original's attributes and
//! ACLs and handles the optional backup. The caller must release every mapping/handle of the
//! target first (Windows refuses to replace a memory-mapped file).

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::csv::{self, Dialect};
use crate::decompress::guarded;
use crate::encoding::{Codec, Encoding, LineEnding, NlByte, REPLACEMENT};
use crate::replace::{self, ReplaceStats, Template};
use crate::search::Matcher;
use crate::text::TextBuf;
use verilume_repair::progress::{Cancel, Progress};
#[cfg(test)]
use verilume_repair::progress::{CancelFlag, Counter};

const WRITE_BUF: usize = 8 * 1024 * 1024;

pub enum Transform<'a> {
    Identity,
    /// Convert line breaks to the given style; with `true`, a CR not followed by LF (in a file
    /// whose line breaks are LF) becomes a line break too instead of staying as it is. In a
    /// file whose line breaks are CR every CR is a line break, so the `bool` does not matter.
    Eol(LineEnding, bool),
    /// Replace every match in the range.
    Replace {
        matcher: &'a Matcher,
        template: &'a Template,
        range: std::ops::Range<u64>,
    },
    /// Delete the columns `cols` (sorted, distinct) of a CSV document.
    DeleteColumns {
        dialect: Dialect,
        cols: &'a [usize],
    },
    /// Re-encode into `enc` (with a byte order mark if `bom`), optionally converting line
    /// breaks (the `bool` as in [`Transform::Eol`]). Sequences not valid in the document's own
    /// encoding are written as U+FFFD, as the view shows them. `ReplaceStats::count` is, for a
    /// Unicode `enc`, the number of those sequences; for another `enc`, which has no U+FFFD, the
    /// number of characters it cannot represent, those sequences included (written as '?').
    Transcode {
        enc: Encoding,
        bom: bool,
        eol: Option<(LineEnding, bool)>,
    },
    /// Sort rows, swap or select columns of a CSV document.
    Csv {
        dialect: Dialect,
        rewrite: &'a csv::Rewrite,
    },
    /// Only the lines `keep` is true for (given a line's bytes without its line break).
    Lines {
        keep: &'a dyn Fn(&[u8]) -> bool,
    },
    /// A text operation (case, trimming, indentation, JSON format) over `range`.
    TextOp {
        op: crate::textops::Op,
        range: std::ops::Range<u64>,
    },
    /// The affixes of `spec` written on the lines of `range`.
    Affix {
        spec: &'a crate::textops::AffixSpec,
        range: std::ops::Range<u64>,
    },
    /// A column of cells filled from the line at `from` to the end.
    ColumnEdit {
        from: u64,
        cells: (u32, u32),
        gen: &'a crate::column_edit::ColumnGen,
    },
    /// The lines sorted (or unique) through temporary runs, each ending with `eol`.
    Sort {
        spec: crate::extsort::SortSpec,
        eol: &'a [u8],
    },
}

const TRANSCODE_STEP: u64 = 4 * 1024 * 1024;

/// Streams `buf` re-encoded into `enc`. Pieces are cut at character boundaries, and a CR at
/// the end of a piece waits for the next one so a CRLF is never split.
///
/// With `eol`, line breaks become that style; with its `true`, a CR not followed by LF (in a
/// file whose line breaks are LF) becomes a line break too instead of staying as it is, as
/// [`Transform::Eol`] does. In a file whose line breaks are CR every CR is a line break.
pub fn transcode_to<W: Write>(
    buf: &TextBuf,
    enc: Encoding,
    bom: bool,
    eol: Option<(LineEnding, bool)>,
    out: &mut W,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> io::Result<Option<ReplaceStats>> {
    let target = Codec::new(enc, NlByte::Lf, 0);
    let len = buf.len();
    let mut stats = ReplaceStats {
        count: 0,
        bytes_in: len,
        bytes_out: 0,
    };
    let mut emit = |b: &[u8], stats: &mut ReplaceStats| -> io::Result<()> {
        stats.bytes_out += b.len() as u64;
        out.write_all(b)
    };
    if bom {
        emit(enc.bom(), &mut stats)?;
    }
    let breaks =
        eol.map(|(e, lone_cr)| (target.line_break(e), lone_cr || buf.codec.nl == NlByte::Cr));
    let mut pending_cr = false;
    let mut pos = buf.codec.bom_len as u64;
    while pos < len {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let mut end = buf.snap_char((pos + TRANSCODE_STEP).min(len));
        if end <= pos {
            end = buf.next_char(pos);
        }
        let raw = buf
            .read(pos..end)
            .ok_or_else(|| io::Error::other("Could not read the document"))?;
        let (mut text, invalid) = decode_counting_invalid(&buf.codec, &raw);
        // A Unicode target writes them as U+FFFD; another counts them below with the
        // characters it lacks.
        if enc.is_unicode() {
            stats.count += invalid;
        }
        if let Some((nl, lone_breaks)) = &breaks {
            if pending_cr {
                text.insert(0, '\r');
            }
            pending_cr = end < len && text.ends_with('\r');
            if pending_cr {
                text.pop();
            }
            let mut normalized = text.replace("\r\n", "\n");
            if *lone_breaks {
                normalized = normalized.replace('\r', "\n");
            }
            let encoded = count_and_encode(&target, &normalized, &mut stats);
            if nl.as_slice() == target.encode("\n").as_slice() {
                emit(&encoded, &mut stats)?;
            } else {
                // Re-encode with the wanted break (it is ASCII, so splitting is safe).
                let mut first = true;
                for part in normalized.split('\n') {
                    if !first {
                        emit(nl, &mut stats)?;
                    }
                    first = false;
                    emit(&target.encode(part), &mut stats)?;
                }
            }
        } else {
            let encoded = count_and_encode(&target, &text, &mut stats);
            emit(&encoded, &mut stats)?;
        }
        if let Some(p) = progress {
            p.set_done(end);
        }
        pos = end;
    }
    if pending_cr {
        if let Some((nl, _)) = &breaks {
            emit(nl, &mut stats)?;
        }
    }
    Ok(Some(stats))
}

/// Decodes `raw`, each sequence that is not valid in `codec` becoming U+FFFD (as the view shows
/// it), and returns the text with how many such sequences there were; a U+FFFD that is really
/// in the text is not counted.
fn decode_counting_invalid(codec: &Codec, raw: &[u8]) -> (String, u64) {
    let text = codec.decode_lossy(raw);
    if !text.contains(REPLACEMENT) {
        return (text, 0);
    }
    let mut out = String::with_capacity(text.len());
    let mut invalid = 0;
    if codec.enc == Encoding::Utf8 {
        for chunk in raw.utf8_chunks() {
            out.push_str(chunk.valid());
            if !chunk.invalid().is_empty() {
                out.push(REPLACEMENT);
                invalid += 1;
            }
        }
    } else {
        let literal = codec.encode(&REPLACEMENT.to_string());
        let mut i = 0;
        while i < raw.len() {
            if codec.enc.is_multibyte() {
                // One sequence can decode to two characters (a Big5 letter and its tone mark),
                // so decode the whole sequence, not just its first character.
                let l = codec.char_len(&raw[i..]).max(1).min(raw.len() - i);
                let seq = &raw[i..i + l];
                let decoded = codec.decode_lossy(seq);
                if decoded == REPLACEMENT.to_string() && seq != &literal[..] {
                    out.push(REPLACEMENT);
                    invalid += 1;
                } else {
                    out.push_str(&decoded);
                }
                i += l;
                continue;
            }
            let (c, l) = codec.decode_char(&raw[i..]);
            let l = l.min(raw.len() - i);
            if c == REPLACEMENT && raw[i..i + l] != literal[..] {
                out.push(REPLACEMENT);
                invalid += 1;
            } else {
                out.push(c);
            }
            i += l;
        }
    }
    (out, invalid)
}

fn count_and_encode(target: &Codec, text: &str, stats: &mut ReplaceStats) -> Vec<u8> {
    if !target.can_encode(text) {
        stats.count += text
            .chars()
            .filter(|c| !target.can_encode(c.encode_utf8(&mut [0; 4])))
            .count() as u64;
    }
    target.encode(text)
}

#[derive(Debug)]
pub enum SaveError {
    Cancelled,
    Io(String),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SaveError::Cancelled => write!(f, "cancelled"),
            SaveError::Io(s) => write!(f, "{s}"),
        }
    }
}

/// Whether the file at `path` carries the mark that says its owner may not write it. A save that
/// writes a new file and renames it never asks the mark: the rename needs the folder's permission
/// only, so a caller that means to respect it reads it here. A path with no file behind it answers
/// false, because writing a new file replaces nothing.
pub fn read_only(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|m| m.permissions().readonly())
}

/// Where a save writes. A path whose last component is a link stands for the file the link leads
/// to, so the new text, the backup and the permission bits belong to that file and the link keeps
/// working afterwards; renaming over the link would take away the way the user reaches the file
/// and leave the file itself with the old text. A link is read the way the system reads one: an
/// absolute target stands on its own, a relative one is looked for beside the link. A name that is
/// no link, or one whose link goes nowhere (a new file, a loop), is written as it was named.
fn written_through(target: &Path) -> PathBuf {
    let mut path = target.to_path_buf();
    // Ten hops is far past any real chain, and the count is what stops a loop of links.
    for _ in 0..10 {
        match fs::symlink_metadata(&path) {
            Ok(t) if t.is_symlink() => {}
            _ => return path,
        }
        let Ok(to) = fs::read_link(&path) else {
            return path;
        };
        path = match (to.is_absolute(), path.parent()) {
            (true, _) => to,
            (false, Some(dir)) => dir.join(to),
            (false, None) => to,
        };
    }
    target.to_path_buf()
}

/// Temp file next to the file `target` names (see [`written_through`]), which is the volume the
/// final rename needs.
pub fn temp_path_for(target: &Path) -> PathBuf {
    /// The longest name one entry of a folder may take (APFS and ext4 count bytes, NTFS counts
    /// UTF-16 units, so this is never too many). A name already at it has to give up part of
    /// itself: the temp file adds a dot, the process id and an extension, and a save that cannot
    /// name its temp file refuses a file it could have written.
    const NAME_MAX: usize = 255;
    let target = written_through(target);
    let dir = target
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tail = format!(".{}-{nanos:x}.verilume.tmp", std::process::id());
    // Cut by characters, or a Chinese name at the limit would end in half a one. The dot that
    // hides the temp file counts against the limit too.
    let room = NAME_MAX.saturating_sub(tail.len() + 1);
    let mut stem = String::new();
    for c in name.chars() {
        if stem.len() + c.len_utf8() > room {
            break;
        }
        stem.push(c);
    }
    dir.join(format!(".{stem}{tail}"))
}

/// Creates `temp` (from [`temp_path_for`]) for writing; it must not exist yet. On Unix, when
/// `target` exists, the new file takes its owner, group and permission bits before anything is
/// written, so the text of a private file is never readable by others while it is saved. (On
/// Windows `ReplaceFileW` gives the replacement the original's attributes and ACLs.)
///
/// Fails for a folder or a device: root could replace `/dev/null` with a file. A read-only
/// `target` does not stop it, because the rename in [`finalize`] asks the folder's permission
/// only; a caller that means to respect the mark reads [`read_only`] first, which is what the
/// window and `--in-place` do, and `--force` is the answer they give for it.
pub fn create_temp(temp: &Path, target: &Path) -> io::Result<File> {
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    let original = fs::metadata(target).ok();
    #[cfg(unix)]
    if let Some(m) = original.as_ref().filter(|m| !m.is_file()) {
        // Fails for a folder or a device: root could replace `/dev/null` with a file. The folder's
        // own words say what it is, because a person reading the refusal looks for that word.
        return Err(if m.is_dir() {
            io::Error::new(io::ErrorKind::IsADirectory, "is a directory")
        } else {
            io::Error::other("not a regular file")
        });
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        if original.is_some() {
            // The owner only, until the original's bits are set below.
            options.mode(0o600);
        }
    }
    #[cfg(not(unix))]
    let _ = target;
    let file = options.open(temp)?;
    #[cfg(unix)]
    {
        if let Some(original) = original {
            take_access(&file, &original);
        }
    }
    Ok(file)
}

/// Gives `file` the owner, group and permission bits of `original`, as far as this process may: a
/// file saved by root stays its user's, one shared by a group stays the group's. A file system
/// without Unix permissions (FAT, some network shares) does not stop the save.
#[cfg(unix)]
fn take_access(file: &File, original: &fs::Metadata) {
    use std::os::unix::fs::{fchown, MetadataExt, PermissionsExt};
    let mut mode = original.permissions().mode() & 0o7777;
    if let Ok(m) = file.metadata() {
        let (uid, gid) = (original.uid(), original.gid());
        if (m.uid(), m.gid()) != (uid, gid) && fchown(file, Some(uid), Some(gid)).is_err() {
            // Only root gives a file away; a member of the group may still set the group.
            let group_kept = m.gid() == gid || fchown(file, None, Some(gid)).is_ok();
            // Programs that run as the file's owner or group must not get this user's rights.
            mode &= 0o1777;
            if !group_kept {
                // This user's group gets no more than everybody had.
                mode = mode & !0o070 | (mode & 0o007) << 3;
            }
        }
    }
    // After the owner: changing it clears the set-user-ID bits.
    let _ = file.set_permissions(fs::Permissions::from_mode(mode));
}

/// The backup a save of `target` leaves behind, which is the backup of the file the save wrote —
/// see [`written_through`], so that a file reached through a link is found again by the commands
/// that restore it.
pub fn backup_path_for(target: &Path) -> PathBuf {
    let mut s = written_through(target).into_os_string();
    s.push(".bak");
    PathBuf::from(s)
}

/// Human-readable message for an I/O error while saving.
pub fn describe(e: &io::Error, path: &Path) -> String {
    let p = crate::file::display_path(path);
    // Windows error codes; the same numbers mean other things elsewhere (5 is EIO on Linux).
    let windows = e.raw_os_error().filter(|_| cfg!(windows));
    match windows {
        Some(32) | Some(33) => {
            format!("“{p}” is in use by another process. Close it there and try again.")
        }
        Some(5) => format!("Access denied writing “{p}”. The file may be read-only or protected."),
        Some(112) | Some(39) => format!("Not enough disk space to save “{p}”."),
        Some(1224) => format!("“{p}” is still mapped by another program."),
        _ => match e.kind() {
            io::ErrorKind::PermissionDenied => {
                format!("Access denied writing “{p}”. The file or its folder may be read-only.")
            }
            io::ErrorKind::QuotaExceeded => {
                format!("Could not save “{p}”: your disk quota is used up.")
            }
            // The numbers above are the Windows ones; these kinds are how the same refusals reach
            // the program on Unix, where the disk-full code differs.
            io::ErrorKind::StorageFull => match crate::decompress::out_of_room(e) {
                // The guard that stopped the run knows how much was left and how much was written;
                // an ordinary full-disk error from the operating system knows neither.
                Some(said) => format!("Not enough disk space to save “{p}”: {said}"),
                None => format!("Not enough disk space to save “{p}”."),
            },
            io::ErrorKind::ReadOnlyFilesystem => format!(
                "“{p}” is on a read-only volume, which takes no writes. Save it to a folder you own."
            ),
            io::ErrorKind::IsADirectory => format!(
                "“{p}” is a folder, not a file. Choose a name inside it, or save elsewhere."
            ),
            io::ErrorKind::NotFound => format!("Folder not found for “{p}”."),
            _ => format!("Could not save “{p}”: {e}"),
        },
    }
}

/// The same refusal in the few words a sentence about a file is built from: the window wraps
/// [`describe`]'s whole advice around it, the command line puts it after the step that failed, and
/// neither shows the errno's capitals and number, which a person reading a refusal has no use for.
/// A failure the program has no words for keeps the text the operating system gave.
pub fn reason(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::IsADirectory => "is a directory".to_string(),
        io::ErrorKind::NotADirectory => "is not a directory".to_string(),
        io::ErrorKind::PermissionDenied => "permission denied".to_string(),
        io::ErrorKind::NotFound => "is not there".to_string(),
        io::ErrorKind::StorageFull => match crate::decompress::out_of_room(e) {
            Some(said) => said.to_string(),
            None => "no space left on the volume".to_string(),
        },
        io::ErrorKind::ReadOnlyFilesystem => "is on a read-only volume".to_string(),
        io::ErrorKind::QuotaExceeded => "the disk quota is used up".to_string(),
        // Where a read fails rather than an open, the kind can stay Uncategorized while the number
        // is the C runtime's own, which Linux, macOS and Windows agree on for these five.
        _ => match e.raw_os_error() {
            Some(2) => "is not there".to_string(),
            Some(13) => "permission denied".to_string(),
            Some(20) => "is not a directory".to_string(),
            Some(21) => "is a directory".to_string(),
            Some(28) => "no space left on the volume".to_string(),
            _ => e.to_string(),
        },
    }
}

/// Line-ending converter that streams with one unit of look-behind.
struct EolWriter<'w, W: Write> {
    out: &'w mut W,
    codec: Codec,
    target: Vec<u8>,
    pending_cr: bool,
    /// A CR without LF after it becomes `target` too.
    lone_cr: bool,
    written: u64,
}

impl<W: Write> EolWriter<'_, W> {
    fn emit(&mut self, b: &[u8]) -> io::Result<()> {
        self.written += b.len() as u64;
        self.out.write_all(b)
    }

    fn write(&mut self, chunk: &[u8]) -> io::Result<()> {
        let unit = self.codec.unit();
        let cr = self.codec.cr_unit().to_vec();
        let lf: Vec<u8> = match self.codec.enc {
            crate::encoding::Encoding::Utf16Le => b"\n\0".to_vec(),
            crate::encoding::Encoding::Utf16Be => b"\0\n".to_vec(),
            _ => b"\n".to_vec(),
        };
        let target = self.target.clone();
        if unit == 1 {
            let mut i = 0;
            while i < chunk.len() {
                if self.pending_cr {
                    self.pending_cr = false;
                    if chunk[i] == b'\n' {
                        self.emit(&target)?;
                        i += 1;
                        continue;
                    } else if self.codec.nl == NlByte::Lf && !self.lone_cr {
                        self.emit(b"\r")?;
                    } else {
                        self.emit(&target)?;
                    }
                }
                match memchr::memchr2(b'\r', b'\n', &chunk[i..]) {
                    Some(j) => {
                        self.emit(&chunk[i..i + j])?;
                        let c = chunk[i + j];
                        if c == b'\r' {
                            self.pending_cr = true;
                        } else if self.codec.nl == NlByte::Lf {
                            self.emit(&target)?;
                        } else {
                            self.emit(b"\n")?;
                        }
                        i += j + 1;
                    }
                    None => {
                        self.emit(&chunk[i..])?;
                        break;
                    }
                }
            }
        } else {
            for u in chunk.chunks(2) {
                if self.pending_cr {
                    self.pending_cr = false;
                    if u == lf.as_slice() {
                        self.emit(&target)?;
                        continue;
                    } else if self.codec.nl == NlByte::Lf && !self.lone_cr {
                        self.emit(&cr)?;
                    } else {
                        self.emit(&target)?;
                    }
                }
                if u == cr.as_slice() {
                    self.pending_cr = true;
                } else if u == lf.as_slice() && self.codec.nl == NlByte::Lf {
                    self.emit(&target)?;
                } else {
                    self.emit(u)?;
                }
            }
        }
        Ok(())
    }

    fn finish(&mut self) -> io::Result<()> {
        if self.pending_cr {
            self.pending_cr = false;
            if self.codec.nl == NlByte::Lf && !self.lone_cr {
                let cr = self.codec.cr_unit().to_vec();
                self.emit(&cr)?;
            } else {
                let t = self.target.clone();
                self.emit(&t)?;
            }
        }
        Ok(())
    }
}

/// Streams `buf` (a snapshot) through `transform` into a new temp file next to `target`, and
/// fsyncs it. On any error or cancellation the temp file is removed.
pub fn write_temp(
    buf: &TextBuf,
    target: &Path,
    transform: Transform,
    cancel: &dyn Cancel,
    progress: &dyn Progress,
) -> Result<(PathBuf, ReplaceStats), SaveError> {
    let temp = temp_path_for(target);
    let file = create_temp(&temp, target).map_err(|e| SaveError::Io(describe(&e, target)))?;
    let result = (|| -> Result<ReplaceStats, SaveError> {
        // The temp file is what takes the room, so the volume is asked as the bytes go by rather
        // than after a whole document has been written into a folder that could not hold it.
        let mut w = guarded(&temp, BufWriter::with_capacity(WRITE_BUF, &file));
        let len = buf.len();
        progress.set_total(len);
        let io = |e: io::Error| SaveError::Io(describe(&e, target));
        let stats = match transform {
            Transform::Replace {
                matcher,
                template,
                range,
            } => {
                match replace::replace_all_to(
                    buf,
                    matcher,
                    template,
                    range,
                    &mut w,
                    cancel,
                    Some(progress),
                )
                .map_err(io)?
                {
                    Some(s) => s,
                    None => return Err(SaveError::Cancelled),
                }
            }
            Transform::DeleteColumns { dialect, cols } => {
                match csv::delete_columns_to(buf, dialect, cols, &mut w, cancel, Some(progress))
                    .map_err(io)?
                {
                    Some(s) => s,
                    None => return Err(SaveError::Cancelled),
                }
            }
            Transform::Csv { dialect, rewrite } => {
                match csv::rewrite_to(buf, dialect, rewrite, &mut w, cancel, Some(progress))
                    .map_err(io)?
                {
                    Some(s) => s,
                    None => return Err(SaveError::Cancelled),
                }
            }
            Transform::TextOp { op, range } => match crate::textops::text_op_to(
                buf,
                range,
                op,
                crate::text::rows::TAB_WIDTH,
                &mut w,
                cancel,
                Some(progress),
            ) {
                Ok(Some(n)) => ReplaceStats {
                    count: 0,
                    bytes_in: len,
                    bytes_out: n,
                },
                Ok(None) => return Err(SaveError::Cancelled),
                // The text's own problem (not JSON, not valid in its encoding), said as it is.
                Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                    return Err(SaveError::Io(e.to_string()))
                }
                Err(e) => return Err(io(e)),
            },
            Transform::Affix { spec, range } => {
                match crate::textops::affix_to(buf, range, spec, &mut w, cancel, Some(progress)) {
                    Ok(Some(n)) => ReplaceStats {
                        count: 0,
                        bytes_in: len,
                        bytes_out: n,
                    },
                    Ok(None) => return Err(SaveError::Cancelled),
                    // A line longer than the window, or bytes the encoding would not give back.
                    Err(e) if e.kind() == io::ErrorKind::InvalidData => {
                        return Err(SaveError::Io(e.to_string()))
                    }
                    Err(e) => return Err(io(e)),
                }
            }
            Transform::Sort { spec, eol } => {
                match crate::extsort::sort_to(buf, spec, eol, &mut w, cancel, Some(progress))
                    .map_err(io)?
                {
                    Some(n) => ReplaceStats {
                        count: n,
                        bytes_in: len,
                        bytes_out: 0,
                    },
                    None => return Err(SaveError::Cancelled),
                }
            }
            Transform::ColumnEdit { from, cells, gen } => match crate::column_edit::column_edit_to(
                buf,
                from,
                cells,
                gen,
                &mut w,
                cancel,
                Some(progress),
            )
            .map_err(io)?
            {
                Some(n) => ReplaceStats {
                    count: n,
                    bytes_in: len,
                    bytes_out: 0,
                },
                None => return Err(SaveError::Cancelled),
            },
            // The byte order mark stays (write_pred_lines_to writes it).
            Transform::Lines { keep } => match crate::filter::write_pred_lines_to(
                buf,
                crate::filter::FilterSpec::default(),
                keep,
                &mut w,
                cancel,
                Some(progress),
            )
            .map_err(io)?
            {
                Some(n) => ReplaceStats {
                    count: n.lines,
                    bytes_in: len,
                    bytes_out: n.bytes,
                },
                None => return Err(SaveError::Cancelled),
            },
            Transform::Transcode { enc, bom, eol } => {
                match transcode_to(buf, enc, bom, eol, &mut w, cancel, Some(progress))
                    .map_err(io)?
                {
                    Some(s) => s,
                    None => return Err(SaveError::Cancelled),
                }
            }
            Transform::Identity | Transform::Eol(..) => {
                let mut sink = match &transform {
                    Transform::Eol(style, lone_cr) => Sink::Eol(EolWriter {
                        out: &mut w,
                        codec: buf.codec,
                        // The style asked for: `line_break` of a CR file's own codec is always
                        // CR (what Enter types there), which would leave its breaks as they are.
                        target: Codec {
                            nl: NlByte::Lf,
                            ..buf.codec
                        }
                        .line_break(*style),
                        pending_cr: false,
                        lone_cr: *lone_cr,
                        written: 0,
                    }),
                    _ => Sink::Plain(&mut w, 0),
                };
                let mut err = None;
                let mut done = 0u64;
                // Read in bounded pieces so cancellation and progress stay responsive.
                const STEP: u64 = 16 * 1024 * 1024;
                let mut pos = 0;
                while pos < len {
                    if cancel.is_cancelled() {
                        return Err(SaveError::Cancelled);
                    }
                    let end = (pos + STEP).min(len);
                    let r = buf.for_each_chunk(pos..end, |_, b| {
                        if let Err(e) = sink.write(b) {
                            err = Some(e);
                            return false;
                        }
                        done += b.len() as u64;
                        true
                    });
                    if let Some(e) = err.take() {
                        return Err(io(e));
                    }
                    if r.is_none() {
                        return Err(SaveError::Io(
                            "Could not read the document while saving.".into(),
                        ));
                    }
                    progress.set_done(done);
                    pos = end;
                }
                sink.finish().map_err(io)?;
                ReplaceStats {
                    count: 0,
                    bytes_in: len,
                    bytes_out: sink.written(),
                }
            }
        };
        w.flush().map_err(io)?;
        drop(w);
        file.sync_all().map_err(io)?;
        Ok(stats)
    })();
    drop(file);
    match result {
        Ok(s) => Ok((temp, s)),
        Err(e) => {
            let _ = fs::remove_file(&temp);
            Err(e)
        }
    }
}

enum Sink<'w, W: Write> {
    Plain(&'w mut W, u64),
    Eol(EolWriter<'w, W>),
}

impl<W: Write> Sink<'_, W> {
    fn write(&mut self, b: &[u8]) -> io::Result<()> {
        match self {
            Sink::Plain(w, n) => {
                *n += b.len() as u64;
                w.write_all(b)
            }
            Sink::Eol(e) => e.write(b),
        }
    }
    fn finish(&mut self) -> io::Result<()> {
        match self {
            Sink::Plain(..) => Ok(()),
            Sink::Eol(e) => e.finish(),
        }
    }
    fn written(&self) -> u64 {
        match self {
            Sink::Plain(_, n) => *n,
            Sink::Eol(e) => e.written,
        }
    }
}

/// Atomically moves `temp` over `target`, optionally keeping `target.bak`. Retries briefly on
/// transient sharing violations (virus scanners, indexers). On failure the temp file is removed
/// and the original is left as it was.
pub fn finalize(temp: &Path, target: &Path, backup: bool) -> Result<(), String> {
    let r = finalize_impl(temp, &written_through(target), backup);
    if r.is_err() {
        let _ = fs::remove_file(temp);
    }
    r
}

#[cfg(windows)]
fn finalize_impl(temp: &Path, target: &Path, backup: bool) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    extern "system" {
        fn ReplaceFileW(
            replaced: *const u16,
            replacement: *const u16,
            backup: *const u16,
            flags: u32,
            exclude: *mut std::ffi::c_void,
            reserved: *mut std::ffi::c_void,
        ) -> i32;
        fn GetLastError() -> u32;
    }
    fn wide(p: &Path) -> Vec<u16> {
        // `\\?\` turns off the normalisation of `/` and `..`, so do it first (a path like
        // E:/logs/x.log comes from Git Bash).
        let full = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
        let p = full.as_path();
        let s = p.as_os_str();
        let st = s.to_string_lossy();
        let mut v: Vec<u16> = if p.is_absolute() && !st.starts_with(r"\\") {
            r"\\?\".encode_utf16().chain(s.encode_wide()).collect()
        } else if let Some(unc) = st.strip_prefix(r"\\").filter(|r| !r.starts_with(r"?\")) {
            format!(r"\\?\UNC\{unc}").encode_utf16().collect()
        } else {
            s.encode_wide().collect()
        };
        v.push(0);
        v
    }
    let Ok(meta) = fs::metadata(target) else {
        return rename_retry(temp, target).map_err(|e| describe(&e, target));
    };
    let failed = |code: u32| describe(&io::Error::from_raw_os_error(code as i32), target);
    // ReplaceFileW refuses a read-only target, and a forced save is allowed to replace one, so the
    // mark is cleared for the swap and put back on whatever the target becomes. A caller that means
    // to respect it never gets here; the window and `--in-place` ask first.
    let was_readonly = meta.permissions().readonly();
    let mark_readonly = |p: &Path, on: bool| {
        if let Ok(m) = fs::metadata(p) {
            if m.permissions().readonly() != on {
                let mut perm = m.permissions();
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(on);
                let _ = fs::set_permissions(p, perm);
            }
        }
    };
    let restore_readonly = |p: &Path| {
        if was_readonly {
            mark_readonly(p, true);
        }
    };
    if was_readonly {
        mark_readonly(target, false);
    }
    // ReplaceFileW gives the new file the attributes, ACLs, streams and creation time of the old
    // one, but in two renames: between them there is no file under the name, and a process killed
    // there leaves none. So it works on a second name (a hard link) of the old file, and then one
    // rename, which is atomic, puts the result in place. FAT and some network shares have no hard
    // links: there it works on the file itself.
    let link = temp.with_extension("link.tmp");
    let linked = fs::hard_link(target, &link).is_ok();
    let replaced: &Path = if linked { &link } else { target };
    // It always gets a backup name so a half-finished replace can be undone.
    let user_bak = backup_path_for(target);
    let internal_bak = temp.with_extension("bak.tmp");
    let bak = if backup {
        user_bak.clone()
    } else {
        internal_bak.clone()
    };
    if backup && bak.exists() {
        let _ = fs::remove_file(&bak);
    }
    let (wt, wr, wb) = (wide(replaced), wide(temp), wide(&bak));
    let mut last = 0u32;
    for attempt in 0..40 {
        // REPLACEFILE_IGNORE_MERGE_ERRORS = 2
        let ok = unsafe {
            ReplaceFileW(
                wt.as_ptr(),
                wr.as_ptr(),
                wb.as_ptr(),
                2,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if ok != 0 {
            let moved = if linked {
                rename_retry(&link, target)
            } else {
                Ok(())
            };
            if moved.is_err() {
                // The old file is still in place, under the backup's name too.
                let _ = fs::remove_file(&link);
                let _ = fs::remove_file(&bak);
            } else if !backup {
                let _ = fs::remove_file(&internal_bak);
            }
            // The mark belongs to the file, which now has new bytes under it, and a backup is the
            // file the target was, so both get it back.
            restore_readonly(target);
            if backup {
                restore_readonly(&user_bak);
            }
            return moved.map_err(|e| {
                // A rename onto a file open elsewhere says "access denied"; opening it to be
                // renamed tells that it is in use.
                use std::os::windows::fs::OpenOptionsExt;
                const DELETE: u32 = 0x0001_0000;
                let open = File::options().access_mode(DELETE).open(target);
                describe(&open.err().unwrap_or(e), target)
            });
        }
        last = unsafe { GetLastError() };
        match last {
            // ERROR_UNABLE_TO_MOVE_REPLACEMENT_2: original was moved to the backup name. Restore it.
            1177 => {
                let _ = fs::rename(&bak, replaced);
                break;
            }
            // Sharing violation, access denied (scanners), unable to remove replaced, mapped file.
            32 | 5 | 1175 | 1224 if attempt < 39 => {
                std::thread::sleep(std::time::Duration::from_millis(50))
            }
            _ => break,
        }
    }
    restore_readonly(target);
    if linked {
        let _ = fs::remove_file(&link);
    }
    Err(failed(last))
}

#[cfg(windows)]
fn rename_retry(from: &Path, to: &Path) -> io::Result<()> {
    let mut last = None;
    for _ in 0..40 {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) if matches!(e.raw_os_error(), Some(32) | Some(5)) => {
                last = Some(e);
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| io::Error::other("rename failed")))
}

#[cfg(not(windows))]
fn finalize_impl(temp: &Path, target: &Path, backup: bool) -> Result<(), String> {
    if let Ok(meta) = fs::metadata(target) {
        if let Ok(f) = File::open(temp) {
            take_access(&f, &meta);
        }
        if backup {
            let bak = backup_path_for(target);
            let _ = fs::remove_file(&bak);
            if fs::hard_link(target, &bak).is_err() {
                fs::copy(target, &bak).map_err(|e| describe(&e, &bak))?;
            }
        }
    }
    fs::rename(temp, target).map_err(|e| describe(&e, target))?;
    if let Some(dir) = target.parent() {
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{OpenMode, Source};
    use crate::index;
    use crate::search::Query;
    use std::sync::Arc;

    fn open(path: &Path, codec: Codec) -> TextBuf {
        let src = Arc::new(Source::open(path, OpenMode::Auto).unwrap());
        let idx = index::build_blocking(&src, codec);
        let mut t = TextBuf::new(src, idx, codec);
        t.blocking = true;
        t
    }

    /// A save renames a new file over the target, which the target's own read-only mark does not
    /// stop, so the mark is something the caller has to read for itself.
    #[test]
    fn a_read_only_file_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("nope.txt");
        assert!(
            !read_only(&gone),
            "a file that is not there is not protected"
        );
        let open = dir.path().join("open.txt");
        fs::write(&open, "x\n").unwrap();
        assert!(!read_only(&open));
        let locked = dir.path().join("locked.txt");
        fs::write(&locked, "x\n").unwrap();
        let mut p = fs::metadata(&locked).unwrap().permissions();
        p.set_readonly(true);
        fs::set_permissions(&locked, p).unwrap();
        assert!(read_only(&locked), "the mark a rename would step over");
    }

    /// A refusal says what the file is in the words a person looks for, and the same words on the
    /// side of the interface that only has the operating system's number to go on.
    #[test]
    fn a_refusal_is_said_in_words_not_in_errno() {
        for raw in [21, 20, 13, 2, 28] {
            let said = reason(&io::Error::from_raw_os_error(raw));
            assert!(!said.contains("os error"), "the number leaked: {said}");
            assert!(!said.is_empty());
        }
        assert_eq!(reason(&io::Error::from_raw_os_error(21)), "is a directory");
        assert_eq!(
            reason(&io::Error::from(io::ErrorKind::PermissionDenied)),
            "permission denied"
        );
        assert_eq!(
            reason(&io::Error::from(io::ErrorKind::NotFound)),
            "is not there"
        );
        // What the program has no words for is not made up: the system's own text stands.
        let odd = io::Error::other("the drive went away");
        assert_eq!(reason(&odd), "the drive went away");
    }

    #[test]
    fn save_roundtrip_with_edits_and_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, b"hello world\n").unwrap();
        let mut t = open(&path, Codec::utf8());
        t.replace(0..5, b"HELLO");
        let (temp, _) = write_temp(
            &t,
            &path,
            Transform::Identity,
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        drop(t); // release the mapping before replacing (required on Windows)
        finalize(&temp, &path, true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"HELLO world\n");
        assert_eq!(fs::read(backup_path_for(&path)).unwrap(), b"hello world\n");
        assert!(!temp.exists());
    }

    #[test]
    fn cancelled_save_leaves_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("b.txt");
        fs::write(&path, b"original").unwrap();
        let t = open(&path, Codec::utf8());
        let c = CancelFlag::new();
        c.cancel();
        assert!(matches!(
            write_temp(&t, &path, Transform::Identity, &c, &Counter::default()),
            Err(SaveError::Cancelled)
        ));
        drop(t);
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            1,
            "temp file left behind"
        );
    }

    /// A disk that is full and a volume that takes no writes are the two failures a save cannot be
    /// argued with, and each has a way out the user can take, so both are named for the file they
    /// were asked about rather than as an operating system's own words.
    #[test]
    fn a_volume_that_refuses_says_what_is_out() {
        let path = Path::new("/folder/report.csv");
        let m = describe(&io::Error::from_raw_os_error(28), path);
        assert!(m.starts_with("Not enough disk space"), "{m}");
        assert!(m.contains("report.csv"), "{m}");
        if cfg!(windows) {
            // ERROR_HANDLE_DISK_FULL and ERROR_DISK_FULL, the two numbers Windows gives for a full
            // disk. A save asked about them says so whatever the drive's own text was.
            for code in [39, 112] {
                let m = describe(&io::Error::from_raw_os_error(code), path);
                assert!(m.starts_with("Not enough disk space"), "{code}: {m}");
                assert!(m.contains("report.csv"), "{code}: {m}");
            }
        } else {
            // The same two numbers mean other things here (39 is ENOTCONN on macOS and ENOTEMPTY on
            // Linux), and reading them as Windows numbers told a person their disk was full when an
            // unrelated I/O error had happened, which is the mistake this keeps from coming back.
            for code in [39, 112] {
                let m = describe(&io::Error::from_raw_os_error(code), path);
                assert!(!m.starts_with("Not enough disk space"), "{code}: {m}");
            }
        }
        let m = describe(&io::Error::from_raw_os_error(30), path);
        assert!(
            m.contains("read-only volume") || m.contains("takes no writes"),
            "{m}"
        );
        assert!(m.contains("report.csv"), "{m}");
        // Save As onto a folder name is a mistake the user can correct in the dialog.
        let m = describe(&io::Error::from_raw_os_error(21), path);
        assert!(m.contains("folder") || m.contains("directory"), "{m}");
        assert!(m.contains("report.csv"), "{m}");
    }

    /// The two calls a save makes, in the order the app and the command line make them.
    fn save_to(t: &TextBuf, path: &Path, backup: bool) -> Result<(), String> {
        let (temp, _) = write_temp(
            t,
            path,
            Transform::Identity,
            &CancelFlag::new(),
            &Counter::default(),
        )
        .map_err(|e| e.to_string())?;
        finalize(&temp, path, backup)
    }

    /// The temp files a save left in a folder, which a dot hides but a listing does not.
    fn left_behind(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".verilume.tmp"))
            .collect()
    }

    // A temp file is named after the file it stands for, with a dot, a process id and an
    // extension added. A name already at the filesystem's limit has no room for that, and a save
    // that cannot name its temp file gives up on a file it could have written.
    #[test]
    fn a_name_at_the_filesystems_limit_still_saves() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["k".repeat(255), "中".repeat(85)] {
            let path = dir.path().join(&name);
            fs::write(&path, b"original\n").expect("a name this long is creatable here");
            let t = open(&path, Codec::utf8());
            save_to(&t, &path, false).unwrap_or_else(|e| panic!("{name}: {e}"));
            drop(t);
            assert_eq!(fs::read(&path).unwrap(), b"original\n", "{name}");
            assert!(
                left_behind(dir.path()).is_empty(),
                "left: {:?}",
                left_behind(dir.path())
            );
        }
    }

    /// A folder is not a file to replace, and the two moments it can be in the way are refused in
    /// different places: before anything is written when it is there to begin with, and at the
    /// rename when a folder takes the name while the save is running. Neither leaves a file of ours
    /// beside it, and neither touches what the folder holds.
    #[test]
    fn a_replace_that_cannot_happen_leaves_the_folder_and_no_temp() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("in-the-way");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("inside.txt"), b"keep me\n").unwrap();
        let temp = temp_path_for(&path);
        // The first moment: a folder was there before the save started.
        let e = create_temp(&temp, &path).expect_err("a folder is not a file to write over");
        assert!(
            !temp.exists(),
            "a temp file was made for a folder: {temp:?}"
        );
        // The engine's own words carry the word a person looks for, in the line the repair report
        // and the command line both print.
        assert_eq!(e.kind(), io::ErrorKind::IsADirectory, "{e}");
        assert!(e.to_string().contains("directory"), "{e}");
        let m = describe(&e, &path);
        assert!(
            m.contains("in-the-way") && m.contains("is a folder"),
            "a folder's refusal names the folder: {m}"
        );
        // The second: the name became a folder while the bytes were on their way.
        fs::remove_dir_all(&path).unwrap();
        fs::write(&path, b"gone\n").unwrap();
        let temp = temp_path_for(&path);
        fs::write(&temp, b"new text\n").unwrap();
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        fs::write(path.join("inside.txt"), b"keep me\n").unwrap();
        let e = finalize(&temp, &path, false).expect_err("a folder is not a file to replace");
        assert!(e.contains("in-the-way"), "{e}");
        assert!(
            !e.contains(".verilume.tmp"),
            "the user was named a temp file: {e}"
        );
        assert!(!temp.exists(), "the temp file survived the failed replace");
        assert!(
            left_behind(dir.path()).is_empty(),
            "left: {:?}",
            left_behind(dir.path())
        );
        assert_eq!(fs::read(path.join("inside.txt")).unwrap(), b"keep me\n");
    }

    /// A file another program removed while the save was running is written again, and there is
    /// nothing to keep of it, so a save asked for a backup makes none out of thin air.
    #[test]
    fn a_file_removed_between_the_steps_is_written_without_a_stray_backup() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("gone.txt");
        fs::write(&path, b"original\n").unwrap();
        let t = open(&path, Codec::utf8());
        fs::remove_file(&path).unwrap();
        save_to(&t, &path, true).unwrap();
        drop(t);
        assert_eq!(fs::read(&path).unwrap(), b"original\n");
        assert!(
            !backup_path_for(&path).exists(),
            "a backup of a file that was not there"
        );
        assert!(
            left_behind(dir.path()).is_empty(),
            "left: {:?}",
            left_behind(dir.path())
        );
    }

    /// One backup, kept current: the second save takes the file as the first save left it, which
    /// is the state a user would go back to, and the older `.bak` is gone rather than doubled.
    #[test]
    fn a_second_save_moves_the_previous_backup_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("twice.txt");
        fs::write(&path, b"one\n").unwrap();
        let mut t = open(&path, Codec::utf8());
        t.replace(0..3, b"ONE");
        save_to(&t, &path, true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"ONE\n");
        assert_eq!(fs::read(backup_path_for(&path)).unwrap(), b"one\n");
        t.replace(0..3, b"two");
        save_to(&t, &path, true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two\n");
        assert_eq!(
            fs::read(backup_path_for(&path)).unwrap(),
            b"ONE\n",
            "the last saved state, not the state before the first save"
        );
        assert!(
            left_behind(dir.path()).is_empty(),
            "left: {:?}",
            left_behind(dir.path())
        );
    }

    /// A temp file a killed process left behind is a half-written text that belongs to nobody:
    /// the next save names its own and neither reads nor rewrites that one.
    #[test]
    fn a_temp_file_left_by_a_crash_is_not_the_next_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("crash.txt");
        fs::write(&path, b"original\n").unwrap();
        let stale = dir.path().join(".crash.txt.999-1a2.verilume.tmp");
        fs::write(&stale, b"half a file").unwrap();
        // Every save names its own, which is what makes a leftover nobody's business.
        let (one, two) = (temp_path_for(&path), temp_path_for(&path));
        assert_ne!(one, two, "two saves sharing one temp file: {one:?}");
        let t = open(&path, Codec::utf8());
        save_to(&t, &path, false).unwrap();
        drop(t);
        assert_eq!(fs::read(&path).unwrap(), b"original\n");
        assert_eq!(fs::read(&stale).unwrap(), b"half a file");
        assert_eq!(
            left_behind(dir.path()).len(),
            1,
            "{:?}",
            left_behind(dir.path())
        );
    }

    /// A folder that refuses a new file stops a save before any of it is written, which is the
    /// one case where the message has to name the file rather than the folder.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_refuses_a_file_leaves_it_alone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("locked.txt");
        fs::write(&path, b"original\n").unwrap();
        let t = open(&path, Codec::utf8());
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o500)).unwrap();
        let r = save_to(&t, &path, false);
        // Ask whether the bits stopped this user while they are still on: a folder opened again
        // writes anything, and the test would report a save it never looked at.
        let probe = dir.path().join("probe");
        let refused = fs::write(&probe, b"x").is_err();
        fs::set_permissions(dir.path(), fs::Permissions::from_mode(0o700)).unwrap();
        let _ = fs::remove_file(&probe);
        if !refused {
            // A user those bits do not stop (root) has nothing to check here.
            return;
        }
        let e = r.expect_err("a folder nobody may write to has to stop the save");
        assert!(e.contains("Access denied writing"), "{e}");
        assert!(
            !e.contains(".verilume.tmp"),
            "the user was named a temp file: {e}"
        );
        assert_eq!(fs::read(&path).unwrap(), b"original\n");
        assert!(
            left_behind(dir.path()).is_empty(),
            "left: {:?}",
            left_behind(dir.path())
        );
        drop(t);
    }

    /// A link is a way of reaching a file, not a file of its own. Renaming over the link takes
    /// away the way and leaves the file behind it with the old text, which a user who opens the
    /// link again reads as their own work lost, so the save writes where the link leads.
    #[cfg(unix)]
    #[test]
    fn a_save_through_a_link_writes_the_file_it_points_at() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        fs::create_dir(&sub).unwrap();
        // One link spelled as an absolute path, one as a name in the folder beside it: both stand
        // for the same file, and a save that read only the name it was given would miss one.
        for kind in ["abs", "rel"] {
            let real = sub.join(format!("real-{kind}.txt"));
            fs::write(&real, b"original\n").unwrap();
            let link = dir.path().join(format!("link-{kind}.txt"));
            let to = if kind == "abs" {
                real.clone()
            } else {
                PathBuf::from(format!("sub/real-{kind}.txt"))
            };
            std::os::unix::fs::symlink(&to, &link).unwrap();
            let mut t = open(&link, Codec::utf8());
            t.replace(0..8, b"UPDATED");
            save_to(&t, &link, true).unwrap();
            drop(t);
            assert!(link.is_symlink(), "{kind}: the save took the link away");
            assert_eq!(fs::read(&real).unwrap(), b"UPDATED\n", "{kind}");
            assert_eq!(fs::read(backup_path_for(&real)).unwrap(), b"original\n");
            // The temp belongs to the real file's folder, which is the volume the rename needs.
            assert!(
                left_behind(&sub).is_empty(),
                "left: {:?}",
                left_behind(&sub)
            );
            assert!(
                left_behind(dir.path()).is_empty(),
                "left: {:?}",
                left_behind(dir.path())
            );
        }
    }

    #[test]
    fn eol_conversion() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("c.txt");
        fs::write(&path, b"a\r\nb\nc\rd\r\n").unwrap();
        let t = open(&path, Codec::utf8());
        let (temp, _) = write_temp(
            &t,
            &path,
            Transform::Eol(LineEnding::Lf, false),
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(fs::read(&temp).unwrap(), b"a\nb\nc\rd\n");
        let (temp2, _) = write_temp(
            &t,
            &path,
            Transform::Eol(LineEnding::CrLf, false),
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(fs::read(&temp2).unwrap(), b"a\r\nb\r\nc\rd\r\n");
        // Lone CRs become line breaks too when asked.
        let (temp_lone, _) = write_temp(
            &t,
            &path,
            Transform::Eol(LineEnding::CrLf, true),
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(fs::read(&temp_lone).unwrap(), b"a\r\nb\r\nc\r\nd\r\n");
        let u16c = Codec::new(Encoding::Utf16Le, crate::encoding::NlByte::Lf, 0);
        let p2 = dir.path().join("d.txt");
        fs::write(&p2, u16c.encode("x\r\ny\nz")).unwrap();
        let t2 = open(&p2, u16c);
        let (temp3, _) = write_temp(
            &t2,
            &p2,
            Transform::Eol(LineEnding::CrLf, false),
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(fs::read(&temp3).unwrap(), u16c.encode("x\r\ny\r\nz"));
    }

    /// "Convert to LF/CRLF" changes a file whose line breaks are CR (old Mac style): every CR
    /// is a line break there, whatever the lone-CR choice.
    #[test]
    fn eol_conversion_of_a_cr_file() {
        let dir = tempfile::tempdir().unwrap();
        let save = |t: &TextBuf, target: &Path, style, lone| {
            let (temp, _) = write_temp(
                t,
                target,
                Transform::Eol(style, lone),
                &CancelFlag::new(),
                &Counter::default(),
            )
            .unwrap();
            let out = fs::read(&temp).unwrap();
            fs::remove_file(temp).unwrap();
            out
        };
        let path = dir.path().join("mac.txt");
        fs::write(&path, b"a\rb\r\rc").unwrap();
        let t = open(&path, Codec::new(Encoding::Utf8, NlByte::Cr, 0));
        for lone in [false, true] {
            assert_eq!(save(&t, &path, LineEnding::Lf, lone), b"a\nb\n\nc");
            assert_eq!(save(&t, &path, LineEnding::CrLf, lone), b"a\r\nb\r\n\r\nc");
            assert_eq!(save(&t, &path, LineEnding::Cr, lone), b"a\rb\r\rc");
        }
        // UTF-16, with a CR as the last character.
        let u16c = Codec::new(Encoding::Utf16Le, NlByte::Cr, 0);
        let p2 = dir.path().join("mac16.txt");
        fs::write(&p2, u16c.encode("x\ry\r")).unwrap();
        let t2 = open(&p2, u16c);
        assert_eq!(
            save(&t2, &p2, LineEnding::CrLf, false),
            u16c.encode("x\r\ny\r\n")
        );
        assert_eq!(save(&t2, &p2, LineEnding::Lf, false), u16c.encode("x\ny\n"));
    }

    #[test]
    fn only_some_lines_keeping_the_bom() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("l.txt");
        fs::write(&path, b"\xEF\xBB\xBFkeep 1\ndrop\nkeep 2\ndrop\nkeep 3").unwrap();
        let mut codec = Codec::utf8();
        codec.bom_len = 3;
        let t = open(&path, codec);
        let keep = |l: &[u8]| l.starts_with(b"keep");
        let (temp, stats) = write_temp(
            &t,
            &path,
            Transform::Lines { keep: &keep },
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(stats.count, 3);
        drop(t);
        finalize(&temp, &path, false).unwrap();
        assert_eq!(
            fs::read(&path).unwrap(),
            b"\xEF\xBB\xBFkeep 1\nkeep 2\nkeep 3"
        );
    }

    #[test]
    fn streaming_replace_to_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("e.txt");
        fs::write(&path, b"one two one two").unwrap();
        let t = open(&path, Codec::utf8());
        let q = Query {
            pattern: "one".into(),
            case_sensitive: true,
            ..Default::default()
        };
        let m = Matcher::new(&q, Codec::utf8()).unwrap();
        let tpl = Template::new("1", false);
        let (temp, stats) = write_temp(
            &t,
            &path,
            Transform::Replace {
                matcher: &m,
                template: &tpl,
                range: 0..t.len(),
            },
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(stats.count, 2);
        drop(t);
        finalize(&temp, &path, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"1 two 1 two");
        assert!(!backup_path_for(&path).exists());
    }

    #[test]
    fn delete_columns_on_disk_with_edits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f.csv");
        fs::write(&path, b"id,name,age\n1,ann,30\n2,bob,41\n").unwrap();
        let mut t = open(&path, Codec::utf8());
        t.replace(12..13, b"7"); // unsaved edit: id 1 -> 7
        let cols = [1];
        let (temp, stats) = write_temp(
            &t,
            &path,
            Transform::DeleteColumns {
                dialect: Dialect::new(b','),
                cols: &cols,
            },
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(stats.count, 3);
        drop(t);
        finalize(&temp, &path, true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"id,age\n7,30\n2,41\n");
        assert_eq!(
            fs::read(backup_path_for(&path)).unwrap(),
            b"id,name,age\n1,ann,30\n2,bob,41\n"
        );
    }

    #[test]
    fn transcode_between_encodings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.txt");
        let u16 = Codec::new(Encoding::Utf16Le, crate::encoding::NlByte::Lf, 2);
        let mut data = vec![0xFF, 0xFE];
        data.extend(u16.encode("Привет\r\nмир € 😀\r\n"));
        fs::write(&path, &data).unwrap();
        let t = open(&path, u16);
        let run = |enc, bom, eol| {
            let mut out = Vec::new();
            let s = transcode_to(&t, enc, bom, eol, &mut out, &CancelFlag::new(), None)
                .unwrap()
                .unwrap();
            (out, s.count)
        };
        assert_eq!(
            run(Encoding::Utf8, false, None),
            ("Привет\r\nмир € 😀\r\n".as_bytes().to_vec(), 0)
        );
        let (with_bom, _) = run(Encoding::Utf8, true, Some((LineEnding::Lf, false)));
        assert_eq!(
            with_bom,
            [&[0xEF, 0xBB, 0xBF][..], "Привет\nмир € 😀\n".as_bytes()].concat()
        );
        // Windows-1251 has the euro sign (0x88) but no emoji: one '?'.
        let (cp, missing) = run(Encoding::Windows1251, false, None);
        assert_eq!(missing, 1);
        assert_eq!(
            Codec::new(Encoding::Windows1251, crate::encoding::NlByte::Lf, 0).decode_lossy(&cp),
            "Привет\r\nмир € ?\r\n"
        );
        // Through the save protocol, with a CRLF split across steps never doubled.
        let (temp, stats) = write_temp(
            &t,
            &path,
            Transform::Transcode {
                enc: Encoding::Utf16Be,
                bom: true,
                eol: Some((LineEnding::CrLf, false)),
            },
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        let be = Codec::new(Encoding::Utf16Be, crate::encoding::NlByte::Lf, 2);
        assert_eq!(
            fs::read(&temp).unwrap(),
            [&[0xFE, 0xFF][..], &be.encode("Привет\r\nмир € 😀\r\n")].concat()
        );
        assert_eq!(stats.count, 0);
        // A CRLF across the step boundary becomes exactly one LF.
        let p2 = dir.path().join("u.txt");
        let mut big = vec![b'a'; TRANSCODE_STEP as usize - 1];
        big.extend_from_slice(b"\r\nz");
        fs::write(&p2, &big).unwrap();
        let t2 = open(&p2, Codec::utf8());
        let mut out = Vec::new();
        transcode_to(
            &t2,
            Encoding::Utf8,
            false,
            Some((LineEnding::Lf, false)),
            &mut out,
            &CancelFlag::new(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(&out[out.len() - 3..], b"a\nz");
        assert_eq!(out.len(), big.len() - 1);
    }

    #[test]
    fn transcode_chinese_encodings() {
        let dir = tempfile::tempdir().unwrap();
        let run = |t: &TextBuf, enc| {
            let mut out = Vec::new();
            let s = transcode_to(t, enc, false, None, &mut out, &CancelFlag::new(), None)
                .unwrap()
                .unwrap();
            (out, s.count)
        };
        // GBK text saved as UTF-8 and as GB18030.
        let gbk = Codec::new(Encoding::Gbk, NlByte::Lf, 0);
        let text = "用户登录成功\r\n第二行：完成\n";
        let p = dir.path().join("gbk.log");
        fs::write(&p, gbk.encode(text)).unwrap();
        let t = open(&p, gbk);
        let (utf8, missing) = run(&t, Encoding::Utf8);
        assert_eq!((utf8.as_slice(), missing), (text.as_bytes(), 0));
        let (gb_bytes, missing) = run(&t, Encoding::Gb18030);
        let gb = Codec::new(Encoding::Gb18030, NlByte::Lf, 0);
        assert_eq!((gb.decode_lossy(&gb_bytes), missing), (text.to_string(), 0));
        // A Unicode source into GBK and GB18030: the emoji is '?' in GBK and four bytes in
        // GB18030; the Big5 text stays readable in both.
        let unicode = "中文日志：用户登录成功 😀\n繁體中文測試\n";
        let p2 = dir.path().join("u8.log");
        fs::write(&p2, unicode).unwrap();
        let t2 = open(&p2, Codec::utf8());
        let (out, missing) = run(&t2, Encoding::Gbk);
        assert_eq!(missing, 1);
        assert_eq!(
            gbk.decode_lossy(&out),
            "中文日志：用户登录成功 ?\n繁體中文測試\n"
        );
        let (out, missing) = run(&t2, Encoding::Gb18030);
        assert_eq!(missing, 0);
        assert_eq!(gb.decode_lossy(&out), unicode);
        let big5 = Codec::new(Encoding::Big5, NlByte::Lf, 0);
        let traditional = "繁體中文測試：使用者登入成功\n";
        let p3 = dir.path().join("big5.log");
        fs::write(&p3, big5.encode(traditional)).unwrap();
        let t3 = open(&p3, big5);
        let (utf8, missing) = run(&t3, Encoding::Utf8);
        assert_eq!((utf8.as_slice(), missing), (traditional.as_bytes(), 0));
        // The invalid bytes of a legacy source become '?' in GBK and are counted.
        let p4 = dir.path().join("bad-gbk.log");
        fs::write(
            &p4,
            [gbk.encode("好"), vec![0xFF], gbk.encode("坏")].concat(),
        )
        .unwrap();
        let t4 = open(&p4, gbk);
        let (out, missing) = run(&t4, Encoding::Gbk);
        assert_eq!(missing, 1);
        assert_eq!(gbk.decode_lossy(&out), "好?坏");
    }

    /// Bytes not valid in the document's encoding are written as U+FFFD, as the view shows
    /// them, and counted; a U+FFFD really in the text is not counted. A target without U+FFFD
    /// writes both as '?', counted with the characters it lacks.
    #[test]
    fn transcode_counts_invalid_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.txt");
        // Two stray bytes, a cut-off sequence and a real U+FFFD.
        fs::write(&path, b"ok \xFF\xFE end \xC3( \xEF\xBF\xBD").unwrap();
        let t = open(&path, Codec::utf8());
        let run = |t: &TextBuf, enc| {
            let mut out = Vec::new();
            let s = transcode_to(t, enc, false, None, &mut out, &CancelFlag::new(), None)
                .unwrap()
                .unwrap();
            (Codec::new(enc, NlByte::Lf, 0).decode_lossy(&out), s.count)
        };
        assert_eq!(
            run(&t, Encoding::Utf16Le),
            ("ok \u{FFFD}\u{FFFD} end \u{FFFD}( \u{FFFD}".to_string(), 3)
        );
        assert_eq!(
            run(&t, Encoding::Utf8),
            ("ok \u{FFFD}\u{FFFD} end \u{FFFD}( \u{FFFD}".to_string(), 3)
        );
        // Windows-1251 has no U+FFFD either: four '?', each counted once.
        assert_eq!(
            run(&t, Encoding::Windows1251),
            ("ok ?? end ?( ?".to_string(), 4)
        );
        // A lone surrogate in UTF-16.
        let u16c = Codec::new(Encoding::Utf16Le, NlByte::Lf, 0);
        let p2 = dir.path().join("bad16.txt");
        fs::write(
            &p2,
            [u16c.encode("a"), vec![0x00, 0xD8], u16c.encode("b\u{FFFD}")].concat(),
        )
        .unwrap();
        let t2 = open(&p2, u16c);
        assert_eq!(
            run(&t2, Encoding::Utf8),
            ("a\u{FFFD}b\u{FFFD}".to_string(), 1)
        );
        // Through the save protocol.
        let (temp, stats) = write_temp(
            &t,
            &path,
            Transform::Transcode {
                enc: Encoding::Utf16Be,
                bom: false,
                eol: None,
            },
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(stats.count, 3);
        fs::remove_file(temp).unwrap();
    }

    /// The line-break choices of a save apply when it changes the encoding too: a lone CR in
    /// an LF file stays unless asked, and in a CR file every CR is a line break.
    #[test]
    fn transcode_converts_line_breaks_like_a_save() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("mixed.txt");
        fs::write(&path, b"a\r\nb\nc\rd\r\n").unwrap();
        let t = open(&path, Codec::utf8());
        let u16c = Codec::new(Encoding::Utf16Le, NlByte::Lf, 0);
        let run = |t: &TextBuf, eol| {
            let mut out = Vec::new();
            transcode_to(
                t,
                Encoding::Utf16Le,
                false,
                Some(eol),
                &mut out,
                &CancelFlag::new(),
                None,
            )
            .unwrap()
            .unwrap();
            u16c.decode_lossy(&out)
        };
        assert_eq!(run(&t, (LineEnding::Lf, false)), "a\nb\nc\rd\n");
        assert_eq!(run(&t, (LineEnding::CrLf, false)), "a\r\nb\r\nc\rd\r\n");
        assert_eq!(run(&t, (LineEnding::Lf, true)), "a\nb\nc\nd\n");
        assert_eq!(run(&t, (LineEnding::CrLf, true)), "a\r\nb\r\nc\r\nd\r\n");
        // The same as a save that keeps the encoding.
        let (temp, _) = write_temp(
            &t,
            &path,
            Transform::Eol(LineEnding::CrLf, false),
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(fs::read(&temp).unwrap(), b"a\r\nb\r\nc\rd\r\n");
        fs::remove_file(temp).unwrap();
        // A file whose line breaks are CR.
        let p2 = dir.path().join("mac.txt");
        fs::write(&p2, b"x\ry\rz").unwrap();
        let mac = open(&p2, Codec::new(Encoding::Utf8, NlByte::Cr, 0));
        assert_eq!(run(&mac, (LineEnding::CrLf, false)), "x\r\ny\r\nz");
        // A lone CR at the end of a step waits for the next one and stays a CR.
        let p3 = dir.path().join("step.txt");
        let mut big = vec![b'a'; TRANSCODE_STEP as usize - 1];
        big.extend_from_slice(b"\rz\n");
        fs::write(&p3, &big).unwrap();
        let t3 = open(&p3, Codec::utf8());
        let mut out = Vec::new();
        transcode_to(
            &t3,
            Encoding::Utf8,
            false,
            Some((LineEnding::CrLf, false)),
            &mut out,
            &CancelFlag::new(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(&out[out.len() - 5..], b"a\rz\r\n");
        assert_eq!(out.len(), big.len() + 1);
    }

    /// A save keeps a file's permission bits, and the temp file has them before any text is
    /// written to it (a private file is never readable by others while it is saved).
    #[cfg(unix)]
    #[test]
    fn temp_file_takes_the_original_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o7777;
        let set = |p: &Path, m: u32| fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("private.txt");
        fs::write(&path, b"secret\n").unwrap();
        // With an execute bit: a new file's default mode (0o666 less the umask) never has one,
        // so a temp file that did not take these bits cannot pass by chance.
        set(&path, 0o700);
        let temp = temp_path_for(&path);
        let f = create_temp(&temp, &path).unwrap();
        assert_eq!((mode(&temp), f.metadata().unwrap().len()), (0o700, 0));
        drop(f);
        fs::remove_file(&temp).unwrap();
        // Save (and CLI --in-place, which writes the same way).
        let mut t = open(&path, Codec::utf8());
        t.replace(0..6, b"SECRET");
        let (temp, _) = write_temp(
            &t,
            &path,
            Transform::Identity,
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(mode(&temp), 0o700);
        finalize(&temp, &path, false).unwrap();
        assert_eq!(mode(&path), 0o700);
        assert_eq!(fs::read(&path).unwrap(), b"SECRET\n");
        // Save As over another existing file takes that file's bits.
        let other = dir.path().join("other.txt");
        fs::write(&other, b"old").unwrap();
        set(&other, 0o710);
        let (temp, _) = write_temp(
            &t,
            &other,
            Transform::Identity,
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(mode(&temp), 0o710);
        finalize(&temp, &other, false).unwrap();
        assert_eq!(mode(&other), 0o710);
        // Save As to a new file keeps the default mode.
        let new = dir.path().join("new.txt");
        let (temp, _) = write_temp(
            &t,
            &new,
            Transform::Identity,
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        assert_eq!(mode(&temp) & 0o111, 0);
        fs::remove_file(&temp).unwrap();
    }

    /// What a file has besides its text (creation time, attributes, streams) stays, nothing is
    /// left beside it, and a file that is read-only or open elsewhere is not touched.
    #[cfg(windows)]
    #[test]
    fn windows_replace_keeps_the_rest_of_the_file() {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        let stream = dir.path().join("a.txt:note");
        let files = || fs::read_dir(dir.path()).unwrap().count();
        fs::write(&path, b"old").unwrap();
        let streams = fs::write(&stream, b"kept").is_ok();
        std::thread::sleep(std::time::Duration::from_millis(30));
        let before = fs::metadata(&path).unwrap();
        let put = |text: &[u8], backup| {
            let temp = temp_path_for(&path);
            fs::write(&temp, text).unwrap();
            finalize(&temp, &path, backup)
        };
        put(b"new", false).unwrap();
        assert_eq!((fs::read(&path).unwrap(), files()), (b"new".to_vec(), 1));
        let now = fs::metadata(&path).unwrap();
        assert_eq!(now.creation_time(), before.creation_time());
        assert_eq!(now.file_attributes(), before.file_attributes());
        if streams {
            assert_eq!(fs::read(&stream).unwrap(), b"kept");
        }
        // With a backup, twice: the second one replaces the first.
        put(b"new 2", true).unwrap();
        put(b"new 3", true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new 3");
        assert_eq!(fs::read(backup_path_for(&path)).unwrap(), b"new 2");
        assert_eq!(files(), 2);
        // Open in a program that shares it only for reading.
        let held = File::options()
            .read(true)
            .share_mode(1)
            .open(&path)
            .unwrap();
        let e = put(b"lost", false).unwrap_err();
        assert!(e.contains("in use"), "{e}");
        drop(held);
        // A read-only target is not refused here, because a forced save is what `--force` promises
        // the user. What the save owes them instead is that the mark outlives the swap.
        let mut perm = fs::metadata(&path).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(&path, perm).unwrap();
        put(b"forced", false).unwrap();
        assert_eq!((fs::read(&path).unwrap(), files()), (b"forced".to_vec(), 2));
        assert!(
            fs::metadata(&path).unwrap().permissions().readonly(),
            "the swap left the file writable"
        );
    }

    /// A save through a symbolic link (also a chain, a relative one, one to a missing file)
    /// writes the linked file, and the link stays.
    #[test]
    fn save_through_a_symlink_keeps_the_link() {
        #[cfg(unix)]
        use std::os::unix::fs::symlink;
        #[cfg(windows)]
        use std::os::windows::fs::symlink_file as symlink;
        let dir = tempfile::tempdir().unwrap();
        let at = |n: &str| dir.path().join(n);
        fs::create_dir(at("real")).unwrap();
        fs::write(at("real/a.txt"), b"old text\n").unwrap();
        let rel = Path::new("real").join("a.txt");
        if symlink(rel, at("link")).is_err() {
            return; // Windows without the right to make links
        }
        symlink(at("link"), at("link2")).unwrap();
        symlink(Path::new("real").join("new.txt"), at("dangling")).unwrap();
        let mut t = open(&at("real/a.txt"), Codec::utf8());
        t.replace(0..3, b"new");
        // Windows does not replace a file that is mapped.
        let copy = at("copy");
        let (c, p) = (CancelFlag::new(), Counter::default());
        let (temp, _) = write_temp(&t, &copy, Transform::Identity, &c, &p).unwrap();
        finalize(&temp, &copy, false).unwrap();
        drop(t);
        let t = open(&copy, Codec::utf8());
        for (link, file, backup) in [
            ("link", "real/a.txt", false),
            ("link2", "real/a.txt", true),
            ("dangling", "real/new.txt", false),
        ] {
            if at(file).exists() {
                fs::write(at(file), b"old text\n").unwrap();
            }
            let (temp, _) = write_temp(&t, &at(link), Transform::Identity, &c, &p).unwrap();
            assert!(temp.starts_with(at("real")), "{temp:?}");
            finalize(&temp, &at(link), backup).unwrap();
            assert!(fs::symlink_metadata(at(link)).unwrap().is_symlink());
            assert_eq!(fs::read(at(file)).unwrap(), b"new text\n");
        }
        assert_eq!(fs::read(at("real/a.txt.bak")).unwrap(), b"old text\n");
        // The two files and the backup, nothing else.
        assert_eq!(fs::read_dir(at("real")).unwrap().count(), 3);
    }

    /// A folder or a device is not replaced by a file.
    #[cfg(unix)]
    #[test]
    fn only_a_regular_file_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("sub");
        fs::create_dir(&sub).unwrap();
        for target in [sub.as_path(), Path::new("/dev/null")] {
            // In the test's folder, should the check fail.
            let temp = dir.path().join("temp");
            assert!(create_temp(&temp, target).is_err());
            assert!(!temp.exists());
        }
    }

    /// Saved by root, a file stays its user's. (Runs only as root, as in CI's Linux container.)
    #[cfg(unix)]
    #[test]
    fn root_keeps_the_owner_of_a_file() {
        use std::os::unix::fs::{chown, MetadataExt};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, b"text").unwrap();
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o4640)).unwrap();
        if chown(&path, Some(1234), Some(2345)).is_err() {
            return;
        }
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o4640)).unwrap();
        let t = open(&path, Codec::utf8());
        let (c, p) = (CancelFlag::new(), Counter::default());
        let (temp, _) = write_temp(&t, &path, Transform::Identity, &c, &p).unwrap();
        finalize(&temp, &path, false).unwrap();
        let m = fs::metadata(&path).unwrap();
        assert_eq!((m.uid(), m.gid(), m.mode() & 0o7777), (1234, 2345, 0o4640));
    }

    /// A save that goes ahead with a read-only target leaves the mark where it found it, which is
    /// the promise the window and `--in-place` make when they ask first and `--force` answers.
    #[cfg(unix)]
    #[test]
    fn a_forced_save_keeps_the_read_only_mark() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ro.txt");
        fs::write(&path, b"keep me\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        if File::options().write(true).open(&path).is_ok() {
            return; // root may write to any file
        }
        // The refusal a user sees rests on this answer, so it has to be the mark itself.
        assert!(
            read_only(&path),
            "the mark the caller was meant to ask about"
        );
        let mut t = open(&path, Codec::utf8());
        t.replace(0..4, b"LOSE");
        let (temp, _) = write_temp(
            &t,
            &path,
            Transform::Identity,
            &CancelFlag::new(),
            &Counter::default(),
        )
        .expect("a forced save is what --force means");
        finalize(&temp, &path, false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"LOSE me\n");
        assert!(
            read_only(&path),
            "the swap wrote the file writable, which takes protection away"
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn save_as_new_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("src.txt");
        fs::write(&path, b"data").unwrap();
        let t = open(&path, Codec::utf8());
        let target = dir.path().join("новый файл.txt");
        let (temp, _) = write_temp(
            &t,
            &target,
            Transform::Identity,
            &CancelFlag::new(),
            &Counter::default(),
        )
        .unwrap();
        finalize(&temp, &target, false).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"data");
        assert_eq!(fs::read(&path).unwrap(), b"data");
    }
}
