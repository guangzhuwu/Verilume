//! The append-only journal for line-level JSON Lines and CSV repairs.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde_json::{json, Map, Value};
use sha2::{Digest as _, Sha256};

pub const MARKER: &str = "verilume.line-fix";
pub const VERSION: u64 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Jsonl,
    Csv,
}

impl Format {
    pub fn as_str(self) -> &'static str {
        match self {
            Format::Jsonl => "jsonl",
            Format::Csv => "csv",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "jsonl" => Some(Format::Jsonl),
            "csv" => Some(Format::Csv),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Digest {
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counts {
    pub records: u64,
    pub repaired: u64,
    pub unrepaired: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub at: u64,
    pub line: u64,
    pub before: Vec<u8>,
    pub after: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quarantine {
    pub file: String,
    pub bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixEntry {
    pub at: u64,
    pub format: Format,
    pub file: String,
    pub before: Digest,
    pub after: Digest,
    pub counts: Counts,
    pub edits: Vec<Edit>,
    pub quarantine: Option<Quarantine>,
    /// The entry point that applied the round, absent for older or hand-written records.
    pub origin: Option<String>,
    /// The caller's audit label for the campaign or task, absent when none was supplied.
    pub actor: Option<String>,
    /// Whether the staged replacement read back as written before it was published, absent for
    /// records written before this member existed.
    pub confirmed: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedFix {
    pub line: u64,
    pub ordinal: u64,
    pub entry: FixEntry,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoadedUndo {
    pub line: u64,
    pub at: u64,
    pub ordinal: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoadedRecord {
    Fix(Box<LoadedFix>),
    Undo(LoadedUndo),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Journal {
    pub records: Vec<LoadedRecord>,
}

impl Journal {
    pub fn fix_count(&self) -> u64 {
        self.records
            .iter()
            .filter(|r| matches!(r, LoadedRecord::Fix(_)))
            .count() as u64
    }

    pub fn undone(&self) -> BTreeSet<u64> {
        self.records
            .iter()
            .filter_map(|r| match r {
                LoadedRecord::Undo(u) => Some(u.ordinal),
                _ => None,
            })
            .collect()
    }
}

pub fn digest_bytes(bytes: &[u8]) -> Digest {
    let mut hash = Sha256::new();
    hash.update(bytes);
    Digest {
        bytes: bytes.len() as u64,
        sha256: hex(&hash.finalize()),
    }
}

pub fn digest_file(path: &Path) -> Result<Digest, String> {
    let mut file = File::open(path).map_err(|e| path_error(path, &e))?;
    let mut hash = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf).map_err(|e| path_error(path, &e))?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        total += n as u64;
    }
    Ok(Digest {
        bytes: total,
        sha256: hex(&hash.finalize()),
    })
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn valid_sha256(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn validate_relative(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("relative path is empty".into());
    }
    let parsed = Path::new(path);
    if parsed.is_absolute() {
        return Err(format!("path `{path}` must be relative"));
    }
    let mut normal = false;
    for component in parsed.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => {
                return Err(format!("path `{path}` must be relative"));
            }
            Component::Normal(_) => normal = true,
            Component::CurDir | Component::ParentDir => {}
        }
    }
    if !normal {
        return Err(format!("path `{path}` does not name a file"));
    }
    Ok(())
}

pub fn relative_path(target: &Path, journal: &Path) -> Result<String, String> {
    let cwd = std::env::current_dir().map_err(|e| format!("cannot read working directory: {e}"))?;
    let target_abs = lexical_absolute(target, &cwd);
    let journal_abs = lexical_absolute(journal, &cwd);
    let base = journal_abs
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("journal `{}` has no parent directory", journal.display()))?;
    let target_parts: Vec<_> = target_abs.components().collect();
    let base_parts: Vec<_> = base.components().collect();
    if target_parts.first().map(|c| c.as_os_str()) != base_parts.first().map(|c| c.as_os_str()) {
        return Err(format!(
            "target `{}` cannot be expressed relative to the journal directory",
            target.display()
        ));
    }
    let mut common = 0;
    while common < target_parts.len()
        && common < base_parts.len()
        && target_parts[common] == base_parts[common]
    {
        common += 1;
    }
    let mut rel = PathBuf::new();
    for _ in common..base_parts.len() {
        rel.push("..");
    }
    for component in &target_parts[common..] {
        rel.push(component.as_os_str());
    }
    let text = rel.to_str().ok_or_else(|| {
        format!(
            "target `{}` is not valid UTF-8 and cannot be stored in the journal",
            target.display()
        )
    })?;
    validate_relative(text)?;
    Ok(text.to_string())
}

fn lexical_absolute(path: &Path, cwd: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let mut out = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub fn resolve_target(journal: &Path, relative: &str) -> Result<PathBuf, String> {
    validate_relative(relative)?;
    match journal.parent().filter(|p| !p.as_os_str().is_empty()) {
        Some(base) => Ok(base.join(relative)),
        None => Ok(PathBuf::from(relative)),
    }
}

pub fn validate_entry(entry: &FixEntry) -> Result<(), String> {
    validate_relative(&entry.file)?;
    validate_digest(&entry.before, "before")?;
    validate_digest(&entry.after, "after")?;
    if entry.edits.is_empty() && (entry.before != entry.after || entry.quarantine.is_none()) {
        return Err("edit list is empty without an unchanged target and quarantine sidecar".into());
    }
    let expected_after = validate_edits_for_before(&entry.edits, entry.before.bytes)?;
    if expected_after != entry.after.bytes {
        return Err(format!(
            "edit sizes produce {expected_after} bytes but the after digest records {}",
            entry.after.bytes
        ));
    }
    if let Some(q) = &entry.quarantine {
        validate_relative(&q.file)?;
        if !valid_sha256(&q.sha256) {
            return Err("quarantine sha256 is not 64 lowercase hex digits".into());
        }
    }
    Ok(())
}

fn edit_sums(edits: &[Edit]) -> Result<(u64, u64), String> {
    let mut before_total = 0u64;
    let mut after_total = 0u64;
    for edit in edits {
        before_total = before_total
            .checked_add(edit.before.len() as u64)
            .ok_or_else(|| "edit before sizes overflow".to_string())?;
        after_total = after_total
            .checked_add(edit.after.len() as u64)
            .ok_or_else(|| "edit after sizes overflow".to_string())?;
    }
    Ok((before_total, after_total))
}

fn validate_edit_spans(edits: &[Edit], before_bytes: u64) -> Result<(u64, u64), String> {
    let mut last_at: Option<u64> = None;
    let mut last_end = 0u64;
    let mut before_total = 0u64;
    let mut after_total = 0u64;
    for (index, edit) in edits.iter().enumerate() {
        if edit.line == 0 {
            return Err(format!("edit {} has a zero line number", index + 1));
        }
        if let Some(prev) = last_at {
            if edit.at <= prev {
                return Err(format!(
                    "edit {} at byte {} is out of order or overlaps the previous edit",
                    index + 1,
                    edit.at
                ));
            }
        }
        let end = edit
            .at
            .checked_add(edit.before.len() as u64)
            .ok_or_else(|| format!("edit {} offset overflows", index + 1))?;
        if edit.at > before_bytes || end > before_bytes {
            return Err(format!(
                "edit {} at byte {}..{} is outside the before file ({} bytes)",
                index + 1,
                edit.at,
                end,
                before_bytes
            ));
        }
        if edit.at < last_end {
            return Err(format!(
                "edit {} at byte {} overlaps the previous edit ending at byte {}",
                index + 1,
                edit.at,
                last_end
            ));
        }
        before_total = before_total
            .checked_add(edit.before.len() as u64)
            .ok_or_else(|| "edit before sizes overflow".to_string())?;
        after_total = after_total
            .checked_add(edit.after.len() as u64)
            .ok_or_else(|| "edit after sizes overflow".to_string())?;
        last_at = Some(edit.at);
        last_end = end;
    }
    Ok((before_total, after_total))
}

fn validate_edits_for_before(edits: &[Edit], before_bytes: u64) -> Result<u64, String> {
    let (before_total, after_total) = validate_edit_spans(edits, before_bytes)?;
    before_bytes
        .checked_sub(before_total)
        .and_then(|n| n.checked_add(after_total))
        .ok_or_else(|| "edit sizes do not fit the before file".to_string())
}

fn validate_digest(digest: &Digest, which: &str) -> Result<(), String> {
    if !valid_sha256(&digest.sha256) {
        return Err(format!("{which} sha256 is not 64 lowercase hex digits"));
    }
    Ok(())
}

struct HashWriter<W: Write> {
    inner: W,
    hash: Sha256,
    bytes: u64,
}

impl<W: Write> HashWriter<W> {
    fn new(inner: W) -> Self {
        HashWriter {
            inner,
            hash: Sha256::new(),
            bytes: 0,
        }
    }

    fn finish(self) -> Digest {
        Digest {
            bytes: self.bytes,
            sha256: hex(&self.hash.finalize()),
        }
    }
}

impl<W: Write> Write for HashWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hash.update(&buf[..n]);
        self.bytes += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

struct HashReader<R> {
    inner: R,
    hash: Sha256,
    bytes: u64,
}

impl<R: Read> HashReader<R> {
    fn new(inner: R) -> Self {
        HashReader {
            inner,
            hash: Sha256::new(),
            bytes: 0,
        }
    }

    fn finish(self) -> Digest {
        Digest {
            bytes: self.bytes,
            sha256: hex(&self.hash.finalize()),
        }
    }
}

impl<R: Read> Read for HashReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.hash.update(&buf[..n]);
        self.bytes += n as u64;
        Ok(n)
    }
}

fn copy_unchanged<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    mut remaining: u64,
) -> Result<(), String> {
    let mut buf = [0u8; 64 * 1024];
    while remaining > 0 {
        let want = remaining.min(buf.len() as u64) as usize;
        let n = reader
            .read(&mut buf[..want])
            .map_err(|e| format!("cannot read current file: {e}"))?;
        if n == 0 {
            return Err("current file ended before the recorded edit offset".into());
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| format!("cannot write reconstructed bytes: {e}"))?;
        remaining -= n as u64;
    }
    Ok(())
}

fn expect_exact<R: Read>(reader: &mut R, expected: &[u8], at: u64) -> Result<(), String> {
    let mut buf = [0u8; 64 * 1024];
    let mut pos = 0usize;
    while pos < expected.len() {
        let want = (expected.len() - pos).min(buf.len());
        let n = reader
            .read(&mut buf[..want])
            .map_err(|e| format!("cannot read current file: {e}"))?;
        if n == 0 {
            return Err(format!(
                "current file ended inside the recorded edit at byte {at}"
            ));
        }
        if buf[..n] != expected[pos..pos + n] {
            return Err(format!(
                "current bytes do not match the recorded edit at byte {at}"
            ));
        }
        pos += n;
    }
    Ok(())
}

fn copy_rest<R: Read, W: Write>(reader: &mut R, writer: &mut W) -> Result<(), String> {
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("cannot read current file: {e}"))?;
        if n == 0 {
            break;
        }
        writer
            .write_all(&buf[..n])
            .map_err(|e| format!("cannot write reconstructed bytes: {e}"))?;
    }
    Ok(())
}

fn forward_stream<R: Read, W: Write>(
    reader: &mut R,
    edits: &[Edit],
    writer: &mut W,
) -> Result<Digest, String> {
    let mut out = HashWriter::new(writer);
    let mut cursor = 0u64;
    for edit in edits {
        let gap = edit
            .at
            .checked_sub(cursor)
            .ok_or_else(|| "edits overlap or are out of order".to_string())?;
        copy_unchanged(reader, &mut out, gap)?;
        expect_exact(reader, &edit.before, edit.at)?;
        out.write_all(&edit.after)
            .map_err(|e| format!("cannot write reconstructed bytes: {e}"))?;
        cursor = edit
            .at
            .checked_add(edit.before.len() as u64)
            .ok_or_else(|| "edit offset overflows".to_string())?;
    }
    copy_rest(reader, &mut out)?;
    Ok(out.finish())
}

fn reverse_stream<R: Read, W: Write>(
    reader: &mut R,
    edits: &[Edit],
    writer: &mut W,
) -> Result<Digest, String> {
    let mut out = HashWriter::new(writer);
    let mut cursor = 0u64;
    let mut delta = 0i128;
    for edit in edits {
        let after_at = edit.at as i128 + delta;
        if after_at < 0 {
            return Err("reverse edit offset underflows".into());
        }
        let after_at =
            u64::try_from(after_at).map_err(|_| "reverse edit offset overflows".to_string())?;
        let gap = after_at
            .checked_sub(cursor)
            .ok_or_else(|| "reverse edits overlap or are out of order".to_string())?;
        copy_unchanged(reader, &mut out, gap)?;
        expect_exact(reader, &edit.after, after_at)?;
        out.write_all(&edit.before)
            .map_err(|e| format!("cannot write reconstructed bytes: {e}"))?;
        cursor = after_at
            .checked_add(edit.after.len() as u64)
            .ok_or_else(|| "reverse edit offset overflows".to_string())?;
        delta += edit.after.len() as i128 - edit.before.len() as i128;
    }
    copy_rest(reader, &mut out)?;
    Ok(out.finish())
}

pub fn apply_forward(before: &[u8], edits: &[Edit]) -> Result<Vec<u8>, String> {
    validate_edits_for_before(edits, before.len() as u64)?;
    let mut out = Vec::new();
    forward_stream(&mut io::Cursor::new(before), edits, &mut out)?;
    Ok(out)
}

pub fn apply_reverse(after: &[u8], edits: &[Edit]) -> Result<Vec<u8>, String> {
    let (before_total, after_total) = edit_sums(edits)?;
    let after_bytes = after.len() as u64;
    let before_bytes = after_bytes
        .checked_sub(after_total)
        .and_then(|n| n.checked_add(before_total))
        .ok_or_else(|| "edit sizes do not fit the after bytes".to_string())?;
    let expected_after = validate_edits_for_before(edits, before_bytes)?;
    if expected_after != after_bytes {
        return Err(format!(
            "edit sizes produce {expected_after} bytes but the input has {after_bytes} bytes"
        ));
    }
    let mut out = Vec::new();
    reverse_stream(&mut io::Cursor::new(after), edits, &mut out)?;
    Ok(out)
}

pub fn forward_checked<R: Read, W: Write>(
    reader: R,
    expected_before: &Digest,
    expected_after: &Digest,
    edits: &[Edit],
    writer: W,
) -> Result<(), String> {
    let produced = validate_edits_for_before(edits, expected_before.bytes)?;
    if produced != expected_after.bytes {
        return Err(format!(
            "edit sizes produce {produced} bytes but the after digest records {}",
            expected_after.bytes
        ));
    }
    let mut input = HashReader::new(reader);
    let mut out = HashWriter::new(writer);
    forward_stream(&mut input, edits, &mut out)?;
    let actual_before = input.finish();
    let actual_after = out.finish();
    if actual_before.bytes != expected_before.bytes
        || actual_before.sha256 != expected_before.sha256
    {
        return Err(format!(
            "current bytes do not match the recorded before digest: {} bytes, expected {}",
            actual_before.bytes, expected_before.bytes
        ));
    }
    if actual_after.bytes != expected_after.bytes || actual_after.sha256 != expected_after.sha256 {
        return Err(format!(
            "forward edits do not reproduce the recorded after digest: {} bytes, expected {}",
            actual_after.bytes, expected_after.bytes
        ));
    }
    Ok(())
}

pub fn reverse_checked<R: Read, W: Write>(
    reader: R,
    expected_after: &Digest,
    expected_before: &Digest,
    edits: &[Edit],
    writer: W,
) -> Result<(), String> {
    let produced = validate_edits_for_before(edits, expected_before.bytes)?;
    if produced != expected_after.bytes {
        return Err(format!(
            "edit sizes produce {produced} bytes but the after digest records {}",
            expected_after.bytes
        ));
    }
    let mut input = HashReader::new(reader);
    let mut out = HashWriter::new(writer);
    reverse_stream(&mut input, edits, &mut out)?;
    let actual_after = input.finish();
    let actual_before = out.finish();
    if actual_after.bytes != expected_after.bytes || actual_after.sha256 != expected_after.sha256 {
        return Err(format!(
            "current bytes do not match the recorded after digest: {} bytes, expected {}",
            actual_after.bytes, expected_after.bytes
        ));
    }
    if actual_before.bytes != expected_before.bytes
        || actual_before.sha256 != expected_before.sha256
    {
        return Err(format!(
            "reverse edits do not reproduce the recorded before digest: {} bytes, expected {}",
            actual_before.bytes, expected_before.bytes
        ));
    }
    Ok(())
}

pub fn encode_fix(entry: &FixEntry) -> Result<String, String> {
    validate_entry(entry)?;
    let edits: Vec<Value> = entry
        .edits
        .iter()
        .map(|edit| {
            json!({
                "at": edit.at,
                "line": edit.line,
                "before": STANDARD.encode(&edit.before),
                "after": STANDARD.encode(&edit.after),
            })
        })
        .collect();
    let mut map = Map::new();
    map.insert("journal".into(), MARKER.into());
    map.insert("version".into(), VERSION.into());
    map.insert("type".into(), "fix".into());
    map.insert("at".into(), entry.at.into());
    map.insert("format".into(), entry.format.as_str().into());
    map.insert("file".into(), entry.file.clone().into());
    map.insert(
        "before".into(),
        json!({"bytes": entry.before.bytes, "sha256": entry.before.sha256}),
    );
    map.insert(
        "after".into(),
        json!({"bytes": entry.after.bytes, "sha256": entry.after.sha256}),
    );
    map.insert(
        "counts".into(),
        json!({
            "records": entry.counts.records,
            "repaired": entry.counts.repaired,
            "unrepaired": entry.counts.unrepaired,
        }),
    );
    map.insert("edits".into(), Value::Array(edits));
    if let Some(origin) = &entry.origin {
        map.insert("origin".into(), origin.clone().into());
    }
    if let Some(actor) = &entry.actor {
        map.insert("actor".into(), actor.clone().into());
    }
    if let Some(confirmed) = entry.confirmed {
        map.insert("confirmed".into(), confirmed.into());
    }
    if let Some(q) = &entry.quarantine {
        map.insert(
            "quarantine".into(),
            json!({"file": q.file, "bytes": q.bytes, "sha256": q.sha256}),
        );
    }
    serde_json::to_string(&Value::Object(map)).map_err(|e| format!("cannot encode fix entry: {e}"))
}

pub fn encode_undo(at: u64, ordinal: u64) -> Result<String, String> {
    if ordinal == 0 {
        return Err("undo entry must be one-based".into());
    }
    let mut map = Map::new();
    map.insert("journal".into(), MARKER.into());
    map.insert("version".into(), VERSION.into());
    map.insert("type".into(), "undo".into());
    map.insert("at".into(), at.into());
    map.insert("entry".into(), ordinal.into());
    serde_json::to_string(&Value::Object(map)).map_err(|e| format!("cannot encode undo: {e}"))
}

pub fn append_line(path: &Path, line: &str) -> Result<(), String> {
    if line.contains('\n') || line.contains('\r') {
        return Err("journal line must not contain a line break".into());
    }
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|e| path_error(path, &e))?;
    let mut bytes = Vec::with_capacity(line.len() + 1);
    bytes.extend_from_slice(line.as_bytes());
    bytes.push(b'\n');
    let mut out = crate::decompress::guarded(path, &file);
    out.write_all(&bytes).map_err(|e| path_error(path, &e))?;
    out.flush().map_err(|e| path_error(path, &e))?;
    file.sync_all().map_err(|e| path_error(path, &e))
}

pub fn append_fix(path: &Path, entry: &FixEntry) -> Result<(), String> {
    let line = encode_fix(entry)?;
    append_line(path, &line)
}

pub fn append_undo(path: &Path, at: u64, ordinal: u64) -> Result<(), String> {
    let line = encode_undo(at, ordinal)?;
    append_line(path, &line)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoStatus {
    Restored,
    AlreadyRestored,
    WouldRestore,
    Refused,
    Blocked,
}

impl UndoStatus {
    pub fn is_refused(self) -> bool {
        matches!(self, UndoStatus::Refused | UndoStatus::Blocked)
    }

    pub fn is_restored(self) -> bool {
        matches!(self, UndoStatus::Restored | UndoStatus::AlreadyRestored)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QuarantineOutcome {
    Removed,
    WouldRemove,
    AlreadyAbsent,
    KeptModified,
    KeptError(String),
    KeptTargetRefused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QuarantineReport {
    pub file: String,
    pub outcome: QuarantineOutcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoRow {
    pub line: u64,
    pub ordinal: u64,
    pub file: String,
    pub status: UndoStatus,
    pub reason: Option<String>,
    pub quarantine: Option<QuarantineReport>,
}

/// The result of undoing, or checking an undo of, a line-fix journal.
///
/// ```
/// use std::fs;
/// use verilume_repair::{repair, undo, CancelFlag, Mode, Repair};
///
/// let dir = tempfile::tempdir().unwrap();
/// let file = dir.path().join("data.jsonl");
/// fs::write(&file, "{\"a\":1,}\n").unwrap();
/// let journal = dir.path().join("repair.journal.jsonl");
/// repair(
///     &Repair {
///         inputs: vec![file],
///         mode: Mode::Apply,
///         journal: Some(journal.clone()),
///         ..Repair::default()
///     },
///     &CancelFlag::new(),
/// )
/// .unwrap();
/// let checked = undo(&journal, true).unwrap();
/// assert!(checked.dry_run);
/// assert_eq!(checked.rows.len(), 1);
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UndoReport {
    pub rows: Vec<UndoRow>,
    pub skipped: u64,
    pub dry_run: bool,
}

impl UndoReport {
    pub fn refused_count(&self) -> usize {
        self.rows.iter().filter(|r| r.status.is_refused()).count()
    }

    pub fn restored_count(&self) -> usize {
        self.rows.iter().filter(|r| r.status.is_restored()).count()
    }

    pub fn ok(&self) -> bool {
        self.refused_count() == 0
    }
}

pub fn undo_journal(journal_path: &Path, dry_run: bool) -> Result<UndoReport, String> {
    let journal = load(journal_path)?;
    let undone = journal.undone();
    let mut skipped = 0u64;
    let mut pending: Vec<&LoadedFix> = Vec::new();
    for record in &journal.records {
        if let LoadedRecord::Fix(fix) = record {
            if undone.contains(&fix.ordinal) {
                skipped += 1;
            } else {
                pending.push(fix);
            }
        }
    }
    if pending.is_empty() {
        return Ok(UndoReport {
            rows: Vec::new(),
            skipped,
            dry_run,
        });
    }
    let mut rows = Vec::new();
    let mut blocked_targets: BTreeSet<PathBuf> = BTreeSet::new();
    for fix in pending.into_iter().rev() {
        let entry = &fix.entry;
        let target = match resolve_target(journal_path, &entry.file) {
            Ok(target) => target,
            Err(e) => {
                rows.push(UndoRow {
                    line: fix.line,
                    ordinal: fix.ordinal,
                    file: entry.file.clone(),
                    status: UndoStatus::Refused,
                    reason: Some(e),
                    quarantine: kept_sidecar(entry),
                });
                continue;
            }
        };
        if blocked_targets.contains(&target) {
            rows.push(UndoRow {
                line: fix.line,
                ordinal: fix.ordinal,
                file: entry.file.clone(),
                status: UndoStatus::Blocked,
                reason: Some("blocked by a later refused entry for this target".into()),
                quarantine: kept_sidecar(entry),
            });
            continue;
        }
        let status = match undo_target(&target, entry, dry_run) {
            Ok(status) => status,
            Err(reason) => {
                blocked_targets.insert(target);
                rows.push(UndoRow {
                    line: fix.line,
                    ordinal: fix.ordinal,
                    file: entry.file.clone(),
                    status: UndoStatus::Refused,
                    reason: Some(reason),
                    quarantine: kept_sidecar(entry),
                });
                continue;
            }
        };
        if !dry_run {
            if let Err(e) = append_undo(journal_path, now_ms(), fix.ordinal) {
                blocked_targets.insert(target);
                rows.push(UndoRow {
                    line: fix.line,
                    ordinal: fix.ordinal,
                    file: entry.file.clone(),
                    status: UndoStatus::Refused,
                    reason: Some(format!("cannot append undo record: {e}")),
                    quarantine: kept_sidecar(entry),
                });
                continue;
            }
        }
        let quarantine = entry
            .quarantine
            .as_ref()
            .map(|q| cleanup_quarantine(journal_path, q, dry_run));
        rows.push(UndoRow {
            line: fix.line,
            ordinal: fix.ordinal,
            file: entry.file.clone(),
            status,
            reason: None,
            quarantine,
        });
    }
    Ok(UndoReport {
        rows,
        skipped,
        dry_run,
    })
}

fn kept_sidecar(entry: &FixEntry) -> Option<QuarantineReport> {
    entry.quarantine.as_ref().map(|q| QuarantineReport {
        file: q.file.clone(),
        outcome: QuarantineOutcome::KeptTargetRefused,
    })
}

fn undo_target(target: &Path, entry: &FixEntry, dry_run: bool) -> Result<UndoStatus, String> {
    let meta = match fs::metadata(target) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(format!(
                "target is missing: {}",
                crate::file::display_path(target)
            ));
        }
        Err(e) => {
            return Err(format!(
                "cannot read target {}: {e}",
                crate::file::display_path(target)
            ));
        }
    };
    if !meta.is_file() {
        return Err(format!(
            "target is not a regular file: {}",
            crate::file::display_path(target)
        ));
    }
    let current = digest_file(target).map_err(|e| format!("cannot read target: {e}"))?;
    if current == entry.before {
        return Ok(UndoStatus::AlreadyRestored);
    }
    if current != entry.after {
        return Err(format!(
            "target bytes match neither the before nor the after digest: {}",
            crate::file::display_path(target)
        ));
    }
    if dry_run {
        let source = File::open(target).map_err(|e| {
            format!(
                "cannot read target {}: {e}",
                crate::file::display_path(target)
            )
        })?;
        reverse_checked(
            source,
            &entry.after,
            &entry.before,
            &entry.edits,
            io::sink(),
        )
        .map_err(|e| format!("cannot reconstruct target: {e}"))?;
        Ok(UndoStatus::WouldRestore)
    } else {
        restore_file(target, entry)?;
        Ok(UndoStatus::Restored)
    }
}

fn restore_file(target: &Path, entry: &FixEntry) -> Result<(), String> {
    let temp = crate::save::temp_path_for(target);
    let outcome = (|| -> Result<(), String> {
        let source = File::open(target).map_err(|e| {
            format!(
                "cannot read target {}: {e}",
                crate::file::display_path(target)
            )
        })?;
        let temp_file = crate::save::create_temp(&temp, target).map_err(|e| {
            format!(
                "cannot create a temporary file for {}: {}",
                crate::file::display_path(target),
                crate::save::reason(&e)
            )
        })?;
        let mut out = crate::decompress::guarded(&temp, temp_file);
        reverse_checked(source, &entry.after, &entry.before, &entry.edits, &mut out)?;
        out.flush().map_err(|e| {
            format!(
                "cannot write the restored file {}: {e}",
                crate::file::display_path(&temp)
            )
        })?;
        out.inner().sync_all().map_err(|e| {
            format!(
                "cannot sync the restored file {}: {e}",
                crate::file::display_path(&temp)
            )
        })?;
        drop(out);
        crate::save::finalize(&temp, target, false)?;
        Ok(())
    })();
    if outcome.is_err() {
        let _ = fs::remove_file(&temp);
    }
    outcome
}

fn cleanup_quarantine(journal_path: &Path, q: &Quarantine, dry_run: bool) -> QuarantineReport {
    let outcome = match resolve_target(journal_path, &q.file) {
        Err(e) => QuarantineOutcome::KeptError(e),
        Ok(path) => match fs::metadata(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => QuarantineOutcome::AlreadyAbsent,
            Err(e) => {
                QuarantineOutcome::KeptError(format!("{}: {e}", crate::file::display_path(&path)))
            }
            Ok(meta) if !meta.is_file() => QuarantineOutcome::KeptError(format!(
                "{} is not a regular file",
                crate::file::display_path(&path)
            )),
            Ok(_) => match digest_file(&path) {
                Err(e) => QuarantineOutcome::KeptError(e),
                Ok(digest) if digest.bytes == q.bytes && digest.sha256 == q.sha256 => {
                    if dry_run {
                        QuarantineOutcome::WouldRemove
                    } else {
                        match fs::remove_file(&path) {
                            Ok(()) => QuarantineOutcome::Removed,
                            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                                QuarantineOutcome::AlreadyAbsent
                            }
                            Err(e) => QuarantineOutcome::KeptError(format!(
                                "{}: {e}",
                                crate::file::display_path(&path)
                            )),
                        }
                    }
                }
                Ok(_) => QuarantineOutcome::KeptModified,
            },
        },
    };
    QuarantineReport {
        file: q.file.clone(),
        outcome,
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn parse(text: &str) -> Result<Journal, String> {
    parse_reader(io::Cursor::new(text.as_bytes()))
}

pub fn parse_reader<R: BufRead>(reader: R) -> Result<Journal, String> {
    let mut records = Vec::new();
    let mut fixes = 0u64;
    let mut undone = BTreeSet::new();
    for (index, raw) in reader.lines().enumerate() {
        let line = index as u64 + 1;
        let text = raw.map_err(|e| line_error(line, &format!("cannot read line: {e}")))?;
        if text.trim().is_empty() {
            return Err(line_error(line, "blank line is not a journal record"));
        }
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| line_error(line, &format!("invalid JSON: {e}")))?;
        let obj = value
            .as_object()
            .ok_or_else(|| line_error(line, "record is not a JSON object"))?;
        match obj.get("journal").and_then(Value::as_str) {
            Some(MARKER) => {}
            Some(other) => {
                return Err(line_error(
                    line,
                    &format!("unknown journal marker `{other}`"),
                ));
            }
            None => {
                return Err(line_error(line, "missing field `journal`"));
            }
        }
        let version = obj
            .get("version")
            .ok_or_else(|| line_error(line, "missing field `version`"))?;
        if version.as_u64() != Some(VERSION) {
            return Err(line_error(
                line,
                &format!("unsupported journal version {}", version),
            ));
        }
        let kind = string_field(obj, "type", line)?;
        match kind {
            "fix" => {
                let entry = parse_fix(obj, line)?;
                validate_entry(&entry).map_err(|e| line_error(line, &e))?;
                fixes += 1;
                records.push(LoadedRecord::Fix(Box::new(LoadedFix {
                    line,
                    ordinal: fixes,
                    entry,
                })));
            }
            "undo" => {
                let at = u64_field(obj, "at", line)?;
                let entry = u64_field(obj, "entry", line)?;
                if entry == 0 {
                    return Err(line_error(line, "undo entry must be one-based"));
                }
                if entry > fixes {
                    return Err(line_error(
                        line,
                        &format!("undo entry {entry} refers to a fix that has not appeared yet"),
                    ));
                }
                if !undone.insert(entry) {
                    return Err(line_error(line, &format!("fix {entry} is already undone")));
                }
                records.push(LoadedRecord::Undo(LoadedUndo {
                    line,
                    at,
                    ordinal: entry,
                }));
            }
            other => {
                return Err(line_error(
                    line,
                    &format!("unsupported record type `{other}`"),
                ));
            }
        }
    }
    Ok(Journal { records })
}

pub fn load(path: &Path) -> Result<Journal, String> {
    let file = File::open(path).map_err(|e| path_error(path, &e))?;
    parse_reader(BufReader::new(file))
        .map_err(|e| format!("{}: {e}", crate::file::display_path(path)))
}

fn parse_fix(obj: &Map<String, Value>, line: u64) -> Result<FixEntry, String> {
    let format_text = string_field(obj, "format", line)?;
    let format = Format::parse(format_text)
        .ok_or_else(|| line_error(line, &format!("unsupported repair format `{format_text}`")))?;
    let file = string_field(obj, "file", line)?.to_string();
    validate_relative(&file).map_err(|e| line_error(line, &e))?;
    let before = digest_field(obj, "before", line)?;
    let after = digest_field(obj, "after", line)?;
    let counts_value = obj
        .get("counts")
        .ok_or_else(|| line_error(line, "missing field `counts`"))?;
    let counts_obj = counts_value
        .as_object()
        .ok_or_else(|| line_error(line, "field `counts` is not an object"))?;
    let counts = Counts {
        records: u64_field(counts_obj, "records", line)?,
        repaired: u64_field(counts_obj, "repaired", line)?,
        unrepaired: u64_field(counts_obj, "unrepaired", line)?,
    };
    let edits_value = obj
        .get("edits")
        .ok_or_else(|| line_error(line, "missing field `edits`"))?;
    let edit_values = edits_value
        .as_array()
        .ok_or_else(|| line_error(line, "field `edits` is not an array"))?;
    let mut edits = Vec::with_capacity(edit_values.len());
    for (index, value) in edit_values.iter().enumerate() {
        let edit_obj = value
            .as_object()
            .ok_or_else(|| line_error(line, &format!("edit {} is not an object", index + 1)))?;
        let at = u64_field(edit_obj, "at", line)?;
        let edit_line = u64_field(edit_obj, "line", line)?;
        let before = base64_field(edit_obj, "before", line)?;
        let after = base64_field(edit_obj, "after", line)?;
        edits.push(Edit {
            at,
            line: edit_line,
            before,
            after,
        });
    }
    let quarantine = match obj.get("quarantine") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let q = value
                .as_object()
                .ok_or_else(|| line_error(line, "field `quarantine` is not an object"))?;
            let file = string_field(q, "file", line)?.to_string();
            validate_relative(&file).map_err(|e| line_error(line, &e))?;
            let bytes = u64_field(q, "bytes", line)?;
            let sha256 = string_field(q, "sha256", line)?.to_string();
            if !valid_sha256(&sha256) {
                return Err(line_error(
                    line,
                    "quarantine sha256 is not 64 lowercase hex digits",
                ));
            }
            Some(Quarantine {
                file,
                bytes,
                sha256,
            })
        }
    };
    let optional_string = |key: &str| -> Result<Option<String>, String> {
        match obj.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err(line_error(line, &format!("field `{key}` is not a string"))),
        }
    };
    let origin = optional_string("origin")?;
    let actor = optional_string("actor")?;
    let confirmed = match obj.get("confirmed") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(b)) => Some(*b),
        Some(_) => return Err(line_error(line, "field `confirmed` is not a boolean")),
    };
    Ok(FixEntry {
        at: u64_field(obj, "at", line)?,
        format,
        file,
        before,
        after,
        counts,
        edits,
        quarantine,
        origin,
        actor,
        confirmed,
    })
}

fn digest_field(obj: &Map<String, Value>, key: &str, line: u64) -> Result<Digest, String> {
    let value = obj
        .get(key)
        .ok_or_else(|| line_error(line, &format!("missing field `{key}`")))?;
    let digest = value
        .as_object()
        .ok_or_else(|| line_error(line, &format!("field `{key}` is not an object")))?;
    let bytes = u64_field(digest, "bytes", line)?;
    let sha256 = string_field(digest, "sha256", line)?.to_string();
    if !valid_sha256(&sha256) {
        return Err(line_error(
            line,
            &format!("{key} sha256 is not 64 lowercase hex digits"),
        ));
    }
    Ok(Digest { bytes, sha256 })
}

fn base64_field(obj: &Map<String, Value>, key: &str, line: u64) -> Result<Vec<u8>, String> {
    let text = string_field(obj, key, line)?;
    STANDARD
        .decode(text)
        .map_err(|e| line_error(line, &format!("field `{key}` is not valid base64: {e}")))
}

fn string_field<'a>(obj: &'a Map<String, Value>, key: &str, line: u64) -> Result<&'a str, String> {
    let value = obj
        .get(key)
        .ok_or_else(|| line_error(line, &format!("missing field `{key}`")))?;
    value
        .as_str()
        .ok_or_else(|| line_error(line, &format!("field `{key}` is not a string")))
}

fn u64_field(obj: &Map<String, Value>, key: &str, line: u64) -> Result<u64, String> {
    let value = obj
        .get(key)
        .ok_or_else(|| line_error(line, &format!("missing field `{key}`")))?;
    value
        .as_u64()
        .ok_or_else(|| line_error(line, &format!("field `{key}` is not an unsigned integer")))
}

fn line_error(line: u64, message: &str) -> String {
    format!("line {line}: {message}")
}

fn path_error(path: &Path, error: &io::Error) -> String {
    format!("{}: {}", crate::file::display_path(path), error)
}

pub fn journal_exists(path: &Path) -> bool {
    fs::metadata(path).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA_EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    fn fix_entry() -> FixEntry {
        FixEntry {
            at: 1_700_000_000_000,
            format: Format::Jsonl,
            file: "data/a.jsonl".into(),
            before: Digest {
                bytes: 9,
                sha256: SHA_EMPTY.into(),
            },
            after: Digest {
                bytes: 8,
                sha256: SHA_EMPTY.into(),
            },
            counts: Counts {
                records: 1,
                repaired: 1,
                unrepaired: 0,
            },
            edits: vec![Edit {
                at: 6,
                line: 1,
                before: b",}".to_vec(),
                after: b"}".to_vec(),
            }],
            quarantine: None,
            origin: None,
            actor: None,
            confirmed: None,
        }
    }

    fn raw_fix(edits: &str, file: &str, quarantine: &str) -> String {
        format!(
            concat!(
                r#"{{"journal":"verilume.line-fix","version":1,"type":"fix","at":1,"#,
                r#""format":"jsonl","file":"{file}","#,
                r#""before":{{"bytes":2,"sha256":"{sha}"}},"#,
                r#""after":{{"bytes":2,"sha256":"{sha}"}},"#,
                r#""counts":{{"records":1,"repaired":1,"unrepaired":0}},"#,
                r#""edits":[{edits}]{quarantine}}}"#
            ),
            sha = SHA_EMPTY,
            file = file,
            edits = edits,
            quarantine = quarantine,
        )
    }

    #[test]
    fn fix_record_round_trips() {
        let entry = fix_entry();
        let line = encode_fix(&entry).unwrap();
        assert!(!line.contains('\n'));
        let journal = parse(&format!("{line}\n")).unwrap();
        assert_eq!(
            journal.records,
            vec![LoadedRecord::Fix(Box::new(LoadedFix {
                line: 1,
                ordinal: 1,
                entry,
            }))]
        );
    }

    #[test]
    fn undo_record_names_one_based_fix_ordinal() {
        let first = encode_fix(&fix_entry()).unwrap();
        let mut second = fix_entry();
        second.file = "data/b.jsonl".into();
        let second = encode_fix(&second).unwrap();
        let undo = encode_undo(1_700_000_000_001, 1).unwrap();
        let journal = parse(&format!("{first}\n{second}\n{undo}\n")).unwrap();
        assert_eq!(journal.records.len(), 3);
        assert_eq!(
            journal.records[0],
            LoadedRecord::Fix(Box::new(LoadedFix {
                line: 1,
                ordinal: 1,
                entry: fix_entry(),
            }))
        );
        match &journal.records[1] {
            LoadedRecord::Fix(f) => assert_eq!(f.ordinal, 2),
            _ => panic!("second record is not a fix"),
        }
        assert_eq!(
            journal.records[2],
            LoadedRecord::Undo(LoadedUndo {
                line: 3,
                at: 1_700_000_000_001,
                ordinal: 1,
            })
        );
    }

    #[test]
    fn undo_ordinal_must_exist_and_zero_is_rejected() {
        assert!(encode_undo(1, 0).is_err());
        let first = encode_fix(&fix_entry()).unwrap();
        let undo = encode_undo(2, 2).unwrap();
        let err = parse(&format!("{first}\n{undo}\n")).unwrap_err();
        assert!(err.contains("line 2"), "{err}");
        let early = encode_undo(2, 1).unwrap();
        let err = parse(&format!("{early}\n{first}\n")).unwrap_err();
        assert!(err.contains("line 1"), "{err}");
    }

    #[test]
    fn duplicate_undo_is_rejected() {
        let first = encode_fix(&fix_entry()).unwrap();
        let undo = encode_undo(2, 1).unwrap();
        let err = parse(&format!("{first}\n{undo}\n{undo}\n")).unwrap_err();
        assert!(err.contains("line 3"), "{err}");
    }

    #[test]
    fn unknown_marker_version_or_type_is_rejected() {
        let line = encode_fix(&fix_entry()).unwrap();
        for bad in [
            line.replace("verilume.line-fix", "other.line-fix"),
            line.replace("\"version\":1", "\"version\":2"),
            line.replace("\"type\":\"fix\"", "\"type\":\"redo\""),
        ] {
            let err = parse(&format!("{bad}\n")).unwrap_err();
            assert!(err.contains("line 1"), "{err}");
        }
    }

    #[test]
    fn malformed_json_names_its_line() {
        let first = encode_fix(&fix_entry()).unwrap();
        let err = parse(&format!("{first}\nnot json\n")).unwrap_err();
        assert!(err.contains("line 2"), "{err}");
        let err = parse("not json\n").unwrap_err();
        assert!(err.contains("line 1"), "{err}");
    }

    #[test]
    fn missing_fields_are_rejected_with_line_number() {
        let line = encode_fix(&fix_entry()).unwrap();
        let bad = line.replace(",\"edits\":[", ",\"edited\":[");
        assert!(bad != line);
        let err = parse(&format!("{bad}\n")).unwrap_err();
        assert!(err.contains("line 1"), "{err}");
        let no_sha = line.replace(SHA_EMPTY, "");
        let err = parse(&format!("{no_sha}\n")).unwrap_err();
        assert!(err.contains("line 1"), "{err}");
    }

    #[test]
    fn out_of_order_overlapping_and_out_of_bounds_edits_are_rejected() {
        let same_at = raw_fix(
            concat!(
                r#"{"at":1,"line":1,"before":"YQ==","after":"Yg=="},"#,
                r#"{"at":1,"line":2,"before":"YQ==","after":"Yg=="}"#
            ),
            "a.jsonl",
            "",
        );
        let err = parse(&format!("{same_at}\n")).unwrap_err();
        assert!(err.contains("line 1"), "{err}");

        let overlap = raw_fix(
            concat!(
                r#"{"at":0,"line":1,"before":"YWJj","after":"eA=="},"#,
                r#"{"at":2,"line":2,"before":"YQ==","after":"Yg=="}"#
            ),
            "a.jsonl",
            "",
        );
        let err = parse(&format!("{overlap}\n")).unwrap_err();
        assert!(err.contains("line 1"), "{err}");

        let past_end = raw_fix(
            r#"{"at":2,"line":1,"before":"YQ==","after":"YQ=="}"#,
            "a.jsonl",
            "",
        );
        let err = parse(&format!("{past_end}\n")).unwrap_err();
        assert!(err.contains("line 1"), "{err}");

        let mut bad = fix_entry();
        bad.edits[0].at = 20;
        let err = encode_fix(&bad).unwrap_err();
        assert!(err.contains("edit"), "{err}");
    }

    #[test]
    fn size_mismatch_between_digests_and_edits_is_rejected() {
        let wrong_after = raw_fix(
            r#"{"at":0,"line":1,"before":"YQ==","after":"YmI="}"#,
            "a.jsonl",
            "",
        );
        let err = parse(&format!("{wrong_after}\n")).unwrap_err();
        assert!(err.contains("line 1"), "{err}");
    }

    #[test]
    fn absolute_target_and_quarantine_paths_are_rejected() {
        let mut entry = fix_entry();
        entry.file = "/tmp/a.jsonl".into();
        assert!(encode_fix(&entry).is_err());
        let absolute = raw_fix(
            r#"{"at":0,"line":1,"before":"YQ==","after":"Yg=="}"#,
            "/tmp/a.jsonl",
            "",
        );
        let err = parse(&format!("{absolute}\n")).unwrap_err();
        assert!(err.contains("line 1"), "{err}");
        let q_abs = raw_fix(
            r#"{"at":0,"line":1,"before":"YQ==","after":"Yg=="}"#,
            "a.jsonl",
            concat!(
                r#","quarantine":{"file":"/tmp/q.jsonl","#,
                r#""bytes":1,"sha256":""#,
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
                r#""}"#
            ),
        );
        let err = parse(&format!("{q_abs}\n")).unwrap_err();
        assert!(err.contains("line 1"), "{err}");
    }

    #[test]
    fn valid_quarantine_sidecar_round_trips() {
        let mut entry = fix_entry();
        entry.quarantine = Some(Quarantine {
            file: "q/data/a.jsonl".into(),
            bytes: 12,
            sha256: SHA_EMPTY.into(),
        });
        let line = encode_fix(&entry).unwrap();
        let journal = parse(&format!("{line}\n")).unwrap();
        match &journal.records[0] {
            LoadedRecord::Fix(f) => assert_eq!(f.entry.quarantine, entry.quarantine),
            _ => panic!("expected fix"),
        }
    }

    fn slice_edit(at: usize, line: u64, before: &[u8], after: &[u8]) -> Edit {
        Edit {
            at: at as u64,
            line,
            before: before.to_vec(),
            after: after.to_vec(),
        }
    }

    #[test]
    fn forward_and_reverse_preserve_crlf() {
        let before = b"{\"a\":1,}\r\n{\"b\":2}\r\n".to_vec();
        let at = before.windows(2).position(|w| w == &b",}"[..]).unwrap();
        let edits = vec![slice_edit(at, 1, b",}", b"}")];
        let after = b"{\"a\":1}\r\n{\"b\":2}\r\n".to_vec();
        assert_eq!(apply_forward(&before, &edits).unwrap(), after);
        assert_eq!(apply_reverse(&after, &edits).unwrap(), before);
    }

    #[test]
    fn edits_use_byte_offsets_for_multibyte_text() {
        let before = "{\"名字\":\"张三\",}\n".as_bytes().to_vec();
        let at = before.windows(2).position(|w| w == &b",}"[..]).unwrap();
        let edits = vec![slice_edit(at, 1, b",}", b"}")];
        let after = "{\"名字\":\"张三\"}\n".as_bytes().to_vec();
        assert_eq!(apply_forward(&before, &edits).unwrap(), after);
        assert_eq!(apply_reverse(&after, &edits).unwrap(), before);
    }

    #[test]
    fn bom_stays_outside_the_edit_and_survives_reverse() {
        let mut before = vec![0xEF, 0xBB, 0xBF];
        before.extend_from_slice(b"{\"a\":1,}\n");
        let at = before.windows(2).position(|w| w == &b",}"[..]).unwrap();
        let edits = vec![slice_edit(at, 1, b",}", b"}")];
        let mut after = vec![0xEF, 0xBB, 0xBF];
        after.extend_from_slice(b"{\"a\":1}\n");
        assert_eq!(apply_forward(&before, &edits).unwrap(), after);
        assert_eq!(apply_reverse(&after, &edits).unwrap(), before);
    }

    #[test]
    fn insertions_and_deletions_round_trip() {
        let before = b"{\"a\":1}\n".to_vec();
        let after = b"{\"a\":1,\"b\":2}\n".to_vec();
        let insertion = vec![Edit {
            at: 6,
            line: 1,
            before: Vec::new(),
            after: b",\"b\":2".to_vec(),
        }];
        assert_eq!(apply_forward(&before, &insertion).unwrap(), after);
        assert_eq!(apply_reverse(&after, &insertion).unwrap(), before);

        let deletion = vec![Edit {
            at: 6,
            line: 1,
            before: b",\"b\":2".to_vec(),
            after: Vec::new(),
        }];
        assert_eq!(apply_forward(&after, &deletion).unwrap(), before);
        assert_eq!(apply_reverse(&before, &deletion).unwrap(), after);
    }

    #[test]
    fn reverse_restores_a_removed_quarantine_record() {
        let before = b"{\"ok\":1}\r\nnot-json\r\n{\"ok\":2}\r\n".to_vec();
        let removed = b"not-json\r\n";
        let at = before
            .windows(removed.len())
            .position(|w| w == removed)
            .unwrap();
        let edits = vec![slice_edit(at, 2, removed, b"")];
        let after = b"{\"ok\":1}\r\n{\"ok\":2}\r\n".to_vec();
        assert_eq!(apply_forward(&before, &edits).unwrap(), after);
        assert_eq!(apply_reverse(&after, &edits).unwrap(), before);
    }

    #[test]
    fn large_file_journal_stores_only_changed_regions() {
        let mut before = String::new();
        let mut after = String::new();
        let mut edits = Vec::new();
        for i in 0..10_000 {
            let line = format!("{{\"id\":{i},\"payload\":\"UNCHANGED_REGION\",\"v\":1,}}\n");
            if i == 12 || i == 9000 {
                let fixed = format!("{{\"id\":{i},\"payload\":\"UNCHANGED_REGION\",\"v\":1}}\n");
                let at = before.len() + line.find(",}").unwrap();
                edits.push(slice_edit(at, i as u64 + 1, b",}", b"}"));
                before.push_str(&line);
                after.push_str(&fixed);
            } else {
                before.push_str(&line);
                after.push_str(&line);
            }
        }
        let before = before.into_bytes();
        let after = after.into_bytes();
        assert_eq!(apply_forward(&before, &edits).unwrap(), after);
        assert_eq!(apply_reverse(&after, &edits).unwrap(), before);
        let entry = FixEntry {
            at: 1,
            format: Format::Jsonl,
            file: "data/large.jsonl".into(),
            before: digest_bytes(&before),
            after: digest_bytes(&after),
            counts: Counts {
                records: 10_000,
                repaired: 2,
                unrepaired: 0,
            },
            edits,
            quarantine: None,
            origin: None,
            actor: None,
            confirmed: None,
        };
        let line = encode_fix(&entry).unwrap();
        assert!(
            line.len() < 2_000,
            "journal line grew to {} bytes",
            line.len()
        );
        assert!(!line.contains("UNCHANGED_REGION"));
        match &parse(&format!("{line}\n")).unwrap().records[0] {
            LoadedRecord::Fix(f) => {
                assert_eq!(f.entry.edits.len(), 2);
                assert!(f
                    .entry
                    .edits
                    .iter()
                    .all(|e| e.before.len() <= 2 && e.after.len() <= 1));
            }
            _ => panic!("expected fix"),
        }
    }

    #[test]
    fn streaming_reconstruction_verifies_both_digests() {
        let before = b"{\"a\":1,}\n".to_vec();
        let after = b"{\"a\":1}\n".to_vec();
        let edits = vec![slice_edit(6, 1, b",}", b"}")];
        let before_digest = digest_bytes(&before);
        let after_digest = digest_bytes(&after);
        let mut out = Vec::new();
        reverse_checked(
            std::io::Cursor::new(&after),
            &after_digest,
            &before_digest,
            &edits,
            &mut out,
        )
        .unwrap();
        assert_eq!(out, before);
        let mut out = Vec::new();
        forward_checked(
            std::io::Cursor::new(&before),
            &before_digest,
            &after_digest,
            &edits,
            &mut out,
        )
        .unwrap();
        assert_eq!(out, after);
        let mut sink = Vec::new();
        let wrong = Digest {
            bytes: after_digest.bytes,
            sha256: "0".repeat(64),
        };
        let err = reverse_checked(
            std::io::Cursor::new(&after),
            &wrong,
            &before_digest,
            &edits,
            &mut sink,
        )
        .unwrap_err();
        assert!(err.contains("after"), "{err}");
        let wrong_before = Digest {
            bytes: before_digest.bytes,
            sha256: "0".repeat(64),
        };
        let err = reverse_checked(
            std::io::Cursor::new(&after),
            &after_digest,
            &wrong_before,
            &edits,
            &mut sink,
        )
        .unwrap_err();
        assert!(err.contains("before"), "{err}");
    }

    fn line_pair() -> (Vec<u8>, Vec<u8>, Vec<Edit>) {
        let before = b"{\"a\":1,}\n".to_vec();
        let edits = vec![slice_edit(6, 1, b",}", b"}")];
        let after = apply_forward(&before, &edits).unwrap();
        (before, after, edits)
    }

    fn entry_for(file: &str, before: &[u8], after: &[u8], edits: Vec<Edit>) -> FixEntry {
        FixEntry {
            at: 1,
            format: Format::Jsonl,
            file: file.into(),
            before: digest_bytes(before),
            after: digest_bytes(after),
            counts: Counts {
                records: 1,
                repaired: 1,
                unrepaired: 0,
            },
            edits,
            quarantine: None,
            origin: None,
            actor: None,
            confirmed: None,
        }
    }

    #[test]
    fn append_survives_reopen_and_reads_back_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("line-fix.jsonl");
        let entry = fix_entry();
        append_fix(&journal, &entry).unwrap();
        let first = std::fs::read(&journal).unwrap();
        append_undo(&journal, 1_700_000_000_001, 1).unwrap();
        let reopened = load(&journal).unwrap();
        assert_eq!(reopened.records.len(), 2);
        assert_eq!(
            reopened.records[0],
            LoadedRecord::Fix(Box::new(LoadedFix {
                line: 1,
                ordinal: 1,
                entry,
            }))
        );
        assert_eq!(
            reopened.records[1],
            LoadedRecord::Undo(LoadedUndo {
                line: 2,
                at: 1_700_000_000_001,
                ordinal: 1,
            })
        );
        let bytes = std::fs::read(&journal).unwrap();
        assert!(bytes.starts_with(&first));
        let text = String::from_utf8(bytes).unwrap();
        assert!(text.ends_with('\n'));
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn append_failure_surfaces_as_error_and_writes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let err = append_fix(dir.path(), &fix_entry()).unwrap_err();
        assert!(!err.is_empty());
        let journal = dir.path().join("line-fix.jsonl");
        let err = append_line(&journal, "line one\nline two").unwrap_err();
        assert!(err.contains("line break"), "{err}");
        assert!(!journal.exists());
    }

    #[test]
    fn write_ahead_bookkeeping_leaves_target_untouched_and_appends_undo() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        let target = dir.path().join("data").join("a.jsonl");
        std::fs::write(&target, &before).unwrap();
        let journal = dir.path().join("line-fix.jsonl");
        let file = relative_path(&target, &journal).unwrap();
        assert_eq!(file.replace('\\', "/"), "data/a.jsonl");
        let entry = entry_for(&file, &before, &after, edits);
        append_fix(&journal, &entry).unwrap();
        let mtime = std::fs::metadata(&target).unwrap().modified().unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert!(!report.dry_run);
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.rows[0].status, UndoStatus::AlreadyRestored);
        assert_eq!(std::fs::read(&target).unwrap(), before);
        assert_eq!(
            std::fs::metadata(&target).unwrap().modified().unwrap(),
            mtime
        );
        let reopened = load(&journal).unwrap();
        assert_eq!(reopened.records.len(), 2);
        assert_eq!(
            reopened.records[0],
            LoadedRecord::Fix(Box::new(LoadedFix {
                line: 1,
                ordinal: 1,
                entry,
            }))
        );
        assert!(matches!(
            &reopened.records[1],
            LoadedRecord::Undo(u) if u.ordinal == 1 && u.line == 2
        ));
    }

    #[test]
    fn failed_restore_appends_no_undo_record() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        let target = dir.path().join("data").join("a.jsonl");
        std::fs::write(&target, &after).unwrap();
        let journal = dir.path().join("line-fix.jsonl");
        let mut entry = entry_for("data/a.jsonl", &before, &after, edits);
        entry.before.sha256 = "0".repeat(64);
        append_fix(&journal, &entry).unwrap();
        let journal_before = std::fs::read(&journal).unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.rows[0].status, UndoStatus::Refused);
        let reason = report.rows[0].reason.as_deref().unwrap();
        assert!(reason.contains("before"), "{reason}");
        assert_eq!(std::fs::read(&target).unwrap(), after);
        assert_eq!(std::fs::read(&journal).unwrap(), journal_before);
        assert_eq!(load(&journal).unwrap().records.len(), 1);
        let names: Vec<_> = std::fs::read_dir(dir.path().join("data"))
            .unwrap()
            .map(|e| e.unwrap().file_name())
            .collect();
        assert_eq!(names.len(), 1);
    }

    #[test]
    fn successful_restore_appends_undo_only_after_target_changes() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("data")).unwrap();
        let target = dir.path().join("data").join("a.jsonl");
        std::fs::write(&target, &after).unwrap();
        let journal = dir.path().join("line-fix.jsonl");
        let entry = entry_for("data/a.jsonl", &before, &after, edits);
        append_fix(&journal, &entry).unwrap();
        let journal_before = std::fs::read(&journal).unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.rows[0].status, UndoStatus::Restored);
        assert_eq!(std::fs::read(&target).unwrap(), before);
        let journal_after = std::fs::read(&journal).unwrap();
        assert!(journal_after.starts_with(&journal_before));
        assert_eq!(
            String::from_utf8(journal_after.clone())
                .unwrap()
                .lines()
                .count(),
            2
        );
        let reopened = load(&journal).unwrap();
        match &reopened.records[1] {
            LoadedRecord::Undo(u) => assert_eq!(u.ordinal, 1),
            _ => panic!("expected undo record"),
        }
    }

    fn quarantine_for(file: &str, bytes: &[u8]) -> Quarantine {
        Quarantine {
            file: file.into(),
            bytes: bytes.len() as u64,
            sha256: digest_bytes(bytes).sha256,
        }
    }

    fn write_target(dir: &std::path::Path, relative: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn two_rounds_on_one_target_unwind_newest_first() {
        let before1 = b"{\"a\":1,}\n".to_vec();
        let edits1 = vec![slice_edit(6, 1, b",}", b"}")];
        let after1 = apply_forward(&before1, &edits1).unwrap();
        let edits2 = vec![slice_edit(5, 1, b"1", b"2")];
        let after2 = apply_forward(&after1, &edits2).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let target = write_target(dir.path(), "data/a.jsonl", &after2);
        let journal = dir.path().join("line-fix.jsonl");
        append_fix(
            &journal,
            &entry_for("data/a.jsonl", &before1, &after1, edits1),
        )
        .unwrap();
        append_fix(
            &journal,
            &entry_for("data/a.jsonl", &after1, &after2, edits2),
        )
        .unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert!(report.ok());
        assert_eq!(report.rows.len(), 2);
        assert_eq!(report.rows[0].ordinal, 2);
        assert_eq!(report.rows[0].status, UndoStatus::Restored);
        assert_eq!(report.rows[1].ordinal, 1);
        assert_eq!(report.rows[1].status, UndoStatus::Restored);
        assert_eq!(std::fs::read(&target).unwrap(), before1);
        let reopened = load(&journal).unwrap();
        assert_eq!(reopened.records.len(), 4);
        match &reopened.records[2] {
            LoadedRecord::Undo(u) => assert_eq!(u.ordinal, 2),
            _ => panic!("expected undo for round 2"),
        }
        match &reopened.records[3] {
            LoadedRecord::Undo(u) => assert_eq!(u.ordinal, 1),
            _ => panic!("expected undo for round 1"),
        }
    }

    #[test]
    fn later_refusal_blocks_earlier_round_on_same_target() {
        let before1 = b"{\"a\":1,}\n".to_vec();
        let edits1 = vec![slice_edit(6, 1, b",}", b"}")];
        let after1 = apply_forward(&before1, &edits1).unwrap();
        let edits2 = vec![slice_edit(5, 1, b"1", b"2")];
        let after2 = apply_forward(&after1, &edits2).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let drifted = b"{\"a\":9}\n".to_vec();
        let target = write_target(dir.path(), "data/a.jsonl", &drifted);
        let journal = dir.path().join("line-fix.jsonl");
        append_fix(
            &journal,
            &entry_for("data/a.jsonl", &before1, &after1, edits1),
        )
        .unwrap();
        append_fix(
            &journal,
            &entry_for("data/a.jsonl", &after1, &after2, edits2),
        )
        .unwrap();
        let journal_before = std::fs::read(&journal).unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert!(!report.ok());
        assert_eq!(report.rows.len(), 2);
        assert_eq!(report.rows[0].ordinal, 2);
        assert_eq!(report.rows[0].status, UndoStatus::Refused);
        assert_eq!(report.rows[1].ordinal, 1);
        assert_eq!(report.rows[1].status, UndoStatus::Blocked);
        assert_eq!(std::fs::read(&target).unwrap(), drifted);
        assert_eq!(std::fs::read(&journal).unwrap(), journal_before);
    }

    #[test]
    fn modified_target_is_refused_without_touching_it() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        let drifted = b"{\"a\":3}\n".to_vec();
        let target = write_target(dir.path(), "data/a.jsonl", &drifted);
        let journal = dir.path().join("line-fix.jsonl");
        append_fix(&journal, &entry_for("data/a.jsonl", &before, &after, edits)).unwrap();
        let journal_before = std::fs::read(&journal).unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.rows[0].status, UndoStatus::Refused);
        let reason = report.rows[0].reason.as_deref().unwrap();
        assert!(reason.contains("neither"), "{reason}");
        assert_eq!(std::fs::read(&target).unwrap(), drifted);
        assert_eq!(std::fs::read(&journal).unwrap(), journal_before);
    }

    #[test]
    fn missing_target_is_refused_without_writing_journal() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        let journal = dir.path().join("line-fix.jsonl");
        append_fix(
            &journal,
            &entry_for("data/gone.jsonl", &before, &after, edits),
        )
        .unwrap();
        let journal_before = std::fs::read(&journal).unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.rows[0].status, UndoStatus::Refused);
        let reason = report.rows[0].reason.as_deref().unwrap();
        assert!(reason.contains("missing"), "{reason}");
        assert!(!dir.path().join("data/gone.jsonl").exists());
        assert_eq!(std::fs::read(&journal).unwrap(), journal_before);
    }

    #[test]
    fn dry_run_reports_all_outcomes_without_writing() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        let restorable = write_target(dir.path(), "data/restore.jsonl", &after);
        let already = write_target(dir.path(), "data/already.jsonl", &before);
        let drifted = write_target(dir.path(), "data/drifted.jsonl", b"{\"a\":9}\n");
        let sidecar_bytes = b"bad-line\n";
        let sidecar = write_target(dir.path(), "q/data/restore.jsonl", sidecar_bytes);
        let journal = dir.path().join("line-fix.jsonl");
        let mut entry = entry_for("data/restore.jsonl", &before, &after, edits.clone());
        entry.quarantine = Some(quarantine_for("q/data/restore.jsonl", sidecar_bytes));
        append_fix(&journal, &entry).unwrap();
        append_fix(
            &journal,
            &entry_for("data/already.jsonl", &before, &after, edits.clone()),
        )
        .unwrap();
        append_fix(
            &journal,
            &entry_for("data/drifted.jsonl", &before, &after, edits),
        )
        .unwrap();
        let journal_before = std::fs::read(&journal).unwrap();
        let report = undo_journal(&journal, true).unwrap();
        assert!(report.dry_run);
        assert_eq!(report.rows.len(), 3);
        let row = |file: &str| report.rows.iter().find(|r| r.file == file).unwrap();
        assert_eq!(row("data/restore.jsonl").status, UndoStatus::WouldRestore);
        assert_eq!(
            row("data/restore.jsonl")
                .quarantine
                .as_ref()
                .unwrap()
                .outcome,
            QuarantineOutcome::WouldRemove
        );
        assert_eq!(
            row("data/already.jsonl").status,
            UndoStatus::AlreadyRestored
        );
        assert_eq!(row("data/drifted.jsonl").status, UndoStatus::Refused);
        assert_eq!(std::fs::read(&restorable).unwrap(), after);
        assert_eq!(std::fs::read(&already).unwrap(), before);
        assert_eq!(std::fs::read(&drifted).unwrap(), b"{\"a\":9}\n");
        assert_eq!(std::fs::read(&sidecar).unwrap(), sidecar_bytes);
        assert_eq!(std::fs::read(&journal).unwrap(), journal_before);
        for path in [restorable, already, drifted, sidecar] {
            let names: Vec<_> = std::fs::read_dir(path.parent().unwrap())
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            assert!(!names.iter().any(|n| n.to_string_lossy().contains(".tmp")));
        }
    }

    #[test]
    fn second_undo_is_a_no_op_success() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        let target = write_target(dir.path(), "data/a.jsonl", &after);
        let journal = dir.path().join("line-fix.jsonl");
        append_fix(&journal, &entry_for("data/a.jsonl", &before, &after, edits)).unwrap();
        let first = undo_journal(&journal, false).unwrap();
        assert!(first.ok());
        assert_eq!(first.restored_count(), 1);
        let journal_after = std::fs::read(&journal).unwrap();
        let second = undo_journal(&journal, false).unwrap();
        assert!(second.ok());
        assert!(second.rows.is_empty());
        assert_eq!(second.skipped, 1);
        assert_eq!(second.restored_count(), 0);
        assert_eq!(std::fs::read(&journal).unwrap(), journal_after);
        assert_eq!(std::fs::read(&target).unwrap(), before);
    }

    #[test]
    fn unchanged_quarantine_sidecar_is_removed_on_restore() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        let target = write_target(dir.path(), "data/a.jsonl", &after);
        let q_bytes = b"bad-line\r\n";
        let sidecar = write_target(dir.path(), "q/data/a.jsonl", q_bytes);
        let journal = dir.path().join("line-fix.jsonl");
        let mut entry = entry_for("data/a.jsonl", &before, &after, edits);
        entry.quarantine = Some(quarantine_for("q/data/a.jsonl", q_bytes));
        append_fix(&journal, &entry).unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert_eq!(report.rows[0].status, UndoStatus::Restored);
        assert_eq!(
            report.rows[0].quarantine.as_ref().unwrap().outcome,
            QuarantineOutcome::Removed
        );
        assert_eq!(std::fs::read(&target).unwrap(), before);
        assert!(!sidecar.exists());
    }

    #[test]
    fn modified_quarantine_sidecar_is_preserved_and_reported() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        let target = write_target(dir.path(), "data/a.jsonl", &after);
        let q_bytes = b"bad-line\n";
        let sidecar = write_target(dir.path(), "q/data/a.jsonl", q_bytes);
        let journal = dir.path().join("line-fix.jsonl");
        let mut entry = entry_for("data/a.jsonl", &before, &after, edits);
        entry.quarantine = Some(quarantine_for("q/data/a.jsonl", q_bytes));
        append_fix(&journal, &entry).unwrap();
        let edited = b"bad-line changed\n";
        std::fs::write(&sidecar, edited).unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert_eq!(report.rows[0].status, UndoStatus::Restored);
        assert_eq!(
            report.rows[0].quarantine.as_ref().unwrap().outcome,
            QuarantineOutcome::KeptModified
        );
        assert_eq!(std::fs::read(&target).unwrap(), before);
        assert_eq!(std::fs::read(&sidecar).unwrap(), edited);
    }

    #[test]
    fn refused_target_keeps_matching_quarantine_sidecar() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        let drifted = b"{\"a\":9}\n".to_vec();
        write_target(dir.path(), "data/a.jsonl", &drifted);
        let q_bytes = b"bad-line\n";
        let sidecar = write_target(dir.path(), "q/data/a.jsonl", q_bytes);
        let journal = dir.path().join("line-fix.jsonl");
        let mut entry = entry_for("data/a.jsonl", &before, &after, edits);
        entry.quarantine = Some(quarantine_for("q/data/a.jsonl", q_bytes));
        append_fix(&journal, &entry).unwrap();
        let journal_before = std::fs::read(&journal).unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert_eq!(report.rows[0].status, UndoStatus::Refused);
        assert_eq!(
            report.rows[0].quarantine.as_ref().unwrap().outcome,
            QuarantineOutcome::KeptTargetRefused
        );
        assert_eq!(std::fs::read(&sidecar).unwrap(), q_bytes);
        assert_eq!(std::fs::read(&journal).unwrap(), journal_before);
    }

    #[test]
    fn absent_quarantine_sidecar_is_reported_without_error() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        let target = write_target(dir.path(), "data/a.jsonl", &after);
        let journal = dir.path().join("line-fix.jsonl");
        let mut entry = entry_for("data/a.jsonl", &before, &after, edits);
        entry.quarantine = Some(quarantine_for("q/data/a.jsonl", b"bad-line\n"));
        append_fix(&journal, &entry).unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert_eq!(report.rows[0].status, UndoStatus::Restored);
        assert_eq!(
            report.rows[0].quarantine.as_ref().unwrap().outcome,
            QuarantineOutcome::AlreadyAbsent
        );
        assert_eq!(std::fs::read(&target).unwrap(), before);
    }

    #[test]
    fn write_ahead_bookkeeping_removes_matching_quarantine_sidecar() {
        let (before, after, edits) = line_pair();
        let dir = tempfile::tempdir().unwrap();
        let target = write_target(dir.path(), "data/a.jsonl", &before);
        let q_bytes = b"bad-line\n";
        let sidecar = write_target(dir.path(), "q/data/a.jsonl", q_bytes);
        let journal = dir.path().join("line-fix.jsonl");
        let mut entry = entry_for("data/a.jsonl", &before, &after, edits);
        entry.quarantine = Some(quarantine_for("q/data/a.jsonl", q_bytes));
        append_fix(&journal, &entry).unwrap();
        let report = undo_journal(&journal, false).unwrap();
        assert_eq!(report.rows[0].status, UndoStatus::AlreadyRestored);
        assert_eq!(
            report.rows[0].quarantine.as_ref().unwrap().outcome,
            QuarantineOutcome::Removed
        );
        assert_eq!(std::fs::read(&target).unwrap(), before);
        assert!(!sidecar.exists());
        assert_eq!(load(&journal).unwrap().records.len(), 2);
    }
}
