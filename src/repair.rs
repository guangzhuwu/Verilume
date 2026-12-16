//! Merging corrected records back into a records file by key.
//!
//! A repair takes two JSON Lines files: the records and a patch file with one corrected record
//! per key. Only the fields a patch record names are written, and only inside the record whose
//! key matches, so every other byte — key order, spacing, escaping, the records nobody
//! corrected — comes out as it went in. A patch record is a statement about a key rather than a
//! diff, which makes the merge idempotent: running it again finds nothing to change.
//!
//! The loop a repair campaign needs: load (an inconsistent patch is refused, not guessed),
//! merge (streamed into a temp file), verify (read the result back and prove every correction
//! landed), ledger (one line per record changed, holding the values that were there before),
//! and revert (merge a ledger backwards).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::codec::json_escape;
use crate::jobs::{CancelToken, Progress};
use crate::json::{object_fields, unescape};

/// The field records are matched on when nothing says otherwise.
pub const DEFAULT_KEY: &str = "id";

/// What a patch says about one field of a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// Write this raw JSON text as the value, adding the field when the record lacks it.
    Set(Vec<u8>),
    /// Take the field out of the record. Only undoing a repair needs this.
    Remove,
}

/// One corrected record: the key that finds it and the fields to write over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    /// The line of the patch file it came from, for messages.
    pub line: u64,
    /// The patch file it came from, or None when a ledger wrote it. Two files that disagree about
    /// a field of one record name themselves rather than a bare line number.
    pub from: Option<PathBuf>,
    /// The key values as the tokens that match records, in `--key` order.
    pub key: Vec<String>,
    /// The key as JSON text, for reports and for the ledger an undo is read from.
    pub key_json: String,
    /// Whether the records file held this key when the correction was written. A patch file says
    /// nothing about what the records file holds, so a loaded fix starts with false; a ledger
    /// entry was made for a record that was there, so an undo says so when it is gone.
    pub present: bool,
    /// Field name and what the record should say about it.
    pub fields: Vec<(String, Value)>,
}

/// One field of one record: what it said and what it says now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub field: String,
    /// The raw JSON text of the old value, or None when the record had no such field.
    pub before: Option<Vec<u8>>,
    /// The raw JSON text of the new value, empty when the field was taken out.
    pub after: Vec<u8>,
}

/// A record whose bytes were rewritten.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applied {
    /// The line of the records file, counting from 1.
    pub line: u64,
    pub key_json: String,
    pub edits: Vec<Edit>,
}

/// What a merge did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Lines that were read as records.
    pub records: u64,
    /// Records whose bytes were rewritten, in file order.
    pub applied: Vec<Applied>,
    /// Records that already said what the patch says.
    pub already: u64,
    /// Patch keys with no record in the file.
    pub missing: Vec<String>,
    /// Patch keys that matched more than one record, so neither one was written.
    pub ambiguous: Vec<String>,
    /// Lines left alone because they were not an object or lacked a key field.
    pub untouched: u64,
    /// Matched lines left alone because they named one of the corrected fields twice.
    pub repeated: u64,
}

/// What a ledger holds: the corrections that put a file back, and the key they were made with.
#[derive(Debug)]
pub struct Undo {
    pub fixes: Vec<Fix>,
    pub key: Vec<String>,
    /// The file the ledger says it wrote, when it names one.
    pub target: Option<PathBuf>,
}

/// A key's value in a form that compares equal only to the same JSON value: `s` marks a string,
/// so the text `"7"` and the number `7` cannot match each other.
fn token(raw: &[u8]) -> String {
    let t = raw.trim_ascii();
    if t.first() == Some(&b'"') {
        format!("s{}", unescape(t))
    } else {
        format!("n{}", String::from_utf8_lossy(t))
    }
}

/// The key fields of a record as tokens, or None when the record lacks one of them.
fn key_of(fields: &[(String, Range<usize>)], line: &[u8], key: &[String]) -> Option<Vec<String>> {
    let mut out = Vec::with_capacity(key.len());
    for k in key {
        let at = fields
            .iter()
            .find(|(name, _)| name == k)
            .map(|(_, at)| at.clone())?;
        out.push(token(line.get(at)?));
    }
    Some(out)
}

/// The key of a record as JSON text, taken from the record so an undo reads back the same key.
fn key_json(fields: &[(String, Range<usize>)], line: &[u8], key: &[String]) -> String {
    let mut out = String::from("{");
    for (i, k) in key.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&name(k));
        out.push(':');
        match fields.iter().find(|(n, _)| n == k) {
            Some((_, at)) => out.push_str(&String::from_utf8_lossy(&line[at.clone()])),
            None => out.push_str("null"),
        }
    }
    out.push('}');
    out
}

/// A JSON object key's text, escaped the way JSON wants it.
fn name(s: &str) -> String {
    format!("\"{}\"", json_escape(s))
}

/// One record line at a time, with the bytes of its line break kept for the writer. UTF-16 is
/// refused here, in the one place every file of a repair is opened: a repair copies the lines it
/// does not correct back byte for byte, and in UTF-16 the newlines it would copy are not
/// newlines. Other encodings cannot hold JSON text at all, so they fail as a line that is not an
/// object instead.
fn lines(path: &Path) -> Result<BufReader<std::fs::File>, String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("opening “{}”: {e}", path.display()))?;
    let mut file = BufReader::new(file);
    let head = file
        .fill_buf()
        .map_err(|e| format!("reading “{}”: {e}", path.display()))?;
    if utf16(head) {
        return Err(format!(
            "“{}” is UTF-16, whose lines cannot be written back as they stand",
            path.display()
        ));
    }
    Ok(file)
}

/// Whether a file begins with UTF-16 text, which a records file cannot be written in: an object
/// starts with a brace and a zero, on either side of it, with or without a byte order mark.
fn utf16(head: &[u8]) -> bool {
    matches!(
        head,
        [0xff, 0xfe, ..] | [0xfe, 0xff, ..] | [b'{', 0, ..] | [0, b'{', ..]
    )
}

/// Reads the patch file. Two records for one key are merged field by field; two that disagree
/// about a field are an error rather than a guess about which one wins.
pub fn load(patches: &Path, key: &[String]) -> Result<Vec<Fix>, String> {
    let mut fixes = Vec::new();
    read_patch(patches, key, &mut fixes, &mut BTreeMap::new())?;
    Ok(fixes)
}

/// Reads the patch files in the order they are given and folds them into one set of corrections,
/// so several rounds of a campaign are merged with a single pass over the records file. The same
/// key across two files is merged field by field, and two files that disagree about a field are
/// an error naming both of them: nothing is decided by the order they happened to be read in.
pub fn load_many(patches: &[PathBuf], key: &[String]) -> Result<Vec<Fix>, String> {
    let mut fixes = Vec::new();
    let mut index: BTreeMap<Vec<String>, usize> = BTreeMap::new();
    for one in patches {
        read_patch(one, key, &mut fixes, &mut index)?;
    }
    Ok(fixes)
}

/// Reads one patch file into the corrections gathered so far.
fn read_patch(
    patches: &Path,
    key: &[String],
    fixes: &mut Vec<Fix>,
    index: &mut BTreeMap<Vec<String>, usize>,
) -> Result<(), String> {
    let mut file = lines(patches)?;
    let mut line = Vec::new();
    let mut at = 0u64;
    loop {
        line.clear();
        let n = read_line(&mut file, patches, &mut line)?;
        if n == 0 {
            break;
        }
        at += 1;
        let body = strip_break(&line);
        if body.trim_ascii().is_empty() {
            continue;
        }
        let Some(fields) = object_fields(body) else {
            return Err(format!(
                "“{}” line {at} is not a JSON object, so it cannot be matched",
                patches.display()
            ));
        };
        let token = match key_of(&fields, body, key) {
            Some(t) => t,
            None => {
                let gone = key.iter().find(|k| !fields.iter().any(|(n, _)| n == *k));
                return Err(format!(
                    "“{}” line {at} has no key field {}",
                    patches.display(),
                    gone.map(|k| name(k)).unwrap_or_default()
                ));
            }
        };
        let shown = key_json(&fields, body, key);
        let sets: Vec<(String, Value)> = fields
            .iter()
            .filter(|(n, _)| !key.contains(n))
            .map(|(n, r)| (n.clone(), Value::Set(body[r.clone()].to_vec())))
            .collect();
        if sets.is_empty() {
            return Err(format!(
                "“{}” line {at} names no field to correct besides the key",
                patches.display()
            ));
        }
        add(
            fixes,
            index,
            Fix {
                line: at,
                from: Some(patches.to_path_buf()),
                key: token,
                key_json: shown,
                present: false,
                fields: sets,
            },
            patches,
        )?;
    }
    Ok(())
}

/// Inserts a correction, merging it into the one already held for that key.
fn add(
    fixes: &mut Vec<Fix>,
    index: &mut BTreeMap<Vec<String>, usize>,
    fix: Fix,
    where_: &Path,
) -> Result<(), String> {
    match index.get(&fix.key) {
        None => {
            index.insert(fix.key.clone(), fixes.len());
            fixes.push(fix);
            Ok(())
        }
        Some(&i) => {
            let shown = fix.key_json.clone();
            let first = fixes[i].line;
            let was = fixes[i]
                .from
                .clone()
                .unwrap_or_else(|| where_.to_path_buf());
            let old = &mut fixes[i];
            for (field, want) in fix.fields {
                match old.fields.iter_mut().find(|(n, _)| *n == field) {
                    None => old.fields.push((field, want)),
                    Some(slot) if slot.1 == want => {}
                    Some(_) => {
                        let field = name(&field);
                        return Err(if was == where_ {
                            format!(
                                "“{}” says two different things about {field} of the record {shown} (lines {first} and {})",
                                where_.display(),
                                fix.line
                            )
                        } else {
                            format!(
                                "“{}” line {first} and “{}” line {} say two different things about {field} of the record {shown}",
                                was.display(),
                                where_.display(),
                                fix.line
                            )
                        });
                    }
                }
            }
            Ok(())
        }
    }
}

/// The corrections that put a file back, read from the ledger of an earlier repair. A change
/// whose field had no value before (`"added":true`) is undone by taking it out again; every
/// other change writes back what `before` recorded, including a field the repair took out.
pub fn from_ledger(ledger: &Path) -> Result<Undo, String> {
    Ok(read_ledger(ledger)?.undo)
}

/// The corrections that put a file back after several repairs, read from the ledgers of all of
/// them. The entries are folded oldest round first, which the `at` time in each ledger says, so the
/// result does not depend on the order the files were named in: for a field two rounds changed, the
/// file goes back to what the oldest round found there. Ledgers written with different key fields
/// cannot be undone together, because no single match would find the records both rounds moved, and
/// neither can ledgers that repaired two different files, since one write puts one file back.
pub fn from_ledgers(ledgers: &[PathBuf]) -> Result<Undo, String> {
    let mut rounds = Vec::new();
    for one in ledgers {
        let round = read_ledger(one)?;
        // The stamp in the entries says when the round was written, and the file's own timestamp
        // breaks a tie, which is what a campaign needs when two rounds land in the same tick. A
        // ledger that cannot say either way is taken as the newest round.
        rounds.push((
            round.stamp.unwrap_or(u64::MAX),
            file_time(one).unwrap_or(u64::MAX),
            round,
        ));
    }
    // Oldest round first, and a tie keeps the order the files were named in: nothing on disk says
    // which of two ledgers written at the same instant came first.
    rounds.sort_by_key(|(stamp, mtime, _)| (*stamp, *mtime));
    let mut undo = Undo {
        fixes: Vec::new(),
        key: Vec::new(),
        target: None,
    };
    let mut index: BTreeMap<Vec<String>, usize> = BTreeMap::new();
    for (n, (_, _, round)) in rounds.iter().enumerate() {
        if n > 0 && round.undo.key != undo.key {
            return Err(format!(
                "“{}” was written with another key than “{}”, so neither one's records can be found by both",
                round.file.display(),
                rounds[0].2.file.display()
            ));
        }
        undo.key.clone_from(&round.undo.key);
        match &round.undo.target {
            None => {}
            Some(where_) => match &undo.target {
                None => undo.target = Some(where_.clone()),
                Some(have) if have != where_ => {
                    return Err(format!(
                        "“{}” repaired {} and “{}” repaired {}, so one write cannot put both files back",
                        rounds[0].2.file.display(),
                        have.display(),
                        round.file.display(),
                        where_.display()
                    ));
                }
                Some(_) => {}
            },
        }
        for want in &round.undo.fixes {
            match index.get(&want.key) {
                None => {
                    index.insert(want.key.clone(), undo.fixes.len());
                    undo.fixes.push(want.clone());
                }
                Some(&i) => {
                    let old = &mut undo.fixes[i];
                    for (field, value) in &want.fields {
                        if !old.fields.iter().any(|(n, _)| n == field) {
                            old.fields.push((field.clone(), value.clone()));
                        }
                    }
                }
            }
        }
    }
    Ok(undo)
}

/// One field a ledger recorded, with how often it was written and how it came about.
#[derive(Debug)]
pub struct FieldStat {
    pub name: String,
    /// The entries that named this field, a record twice when two rounds changed it again.
    pub changes: u64,
    /// Changes that put the field in a record that did not hold it.
    pub added: u64,
    /// Changes that took the field out again.
    pub removed: u64,
}

/// What a ledger says about the round it recorded: which file was repaired, what key its records
/// were found by, which fields were changed, and which lines an undo would not trust.
#[derive(Debug)]
pub struct Audit {
    pub path: PathBuf,
    /// The lines that hold an entry, empty lines aside.
    pub entries: u64,
    /// The records an undo would write back, each counted once.
    pub records: u64,
    /// The field changes recorded, counting a field again when a later entry changed it.
    pub changes: u64,
    pub fields: Vec<FieldStat>,
    /// The key's field names, from the entries that hold one.
    pub key: Vec<String>,
    pub target: Option<PathBuf>,
    /// The times of the earliest and latest entry, or the ledger's own date when none was stamped.
    pub first_at: Option<u64>,
    pub last_at: Option<u64>,
    /// Whether those times came from the file rather than from its entries.
    pub dated_from_file: bool,
    /// Records another entry changed after it, so an undo chooses the oldest value.
    pub repeated: u64,
    /// The lines an undo would refuse, with what each one lacks.
    pub refused: Vec<String>,
}

/// Reads a ledger for what it holds, which is a different question from the one [`from_ledger`]
/// asks: a campaign inspects its rounds before it merges, audits or cleans them up, so the lines
/// that cannot be applied are reported instead of ending the read. Only the ledger is opened, and
/// nothing is written.
pub fn audit(ledger: &Path) -> Result<Audit, String> {
    let mut file = lines(ledger)?;
    let mut out = Audit {
        path: ledger.to_path_buf(),
        entries: 0,
        records: 0,
        changes: 0,
        fields: Vec::new(),
        key: Vec::new(),
        target: None,
        first_at: None,
        last_at: None,
        dated_from_file: false,
        repeated: 0,
        refused: Vec::new(),
    };
    let mut counts: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    let mut seen: BTreeMap<Vec<String>, u64> = BTreeMap::new();
    let mut line = Vec::new();
    let mut at = 0u64;
    loop {
        line.clear();
        if read_line(&mut file, ledger, &mut line)? == 0 {
            break;
        }
        at += 1;
        let body = strip_break(&line);
        if body.trim_ascii().is_empty() {
            continue;
        }
        out.entries += 1;
        let oops = |what: &str| format!("line {at} {what}");
        let Some(fields) = object_fields(body) else {
            out.refused.push(oops("is not a JSON object"));
            continue;
        };
        let field = |want: &str| -> Option<&[u8]> {
            fields
                .iter()
                .find(|(k, _)| k == want)
                .map(|(_, r)| &body[r.clone()])
        };
        if let Some(ms) =
            field("at").and_then(|v| String::from_utf8_lossy(v).trim_ascii().parse::<u64>().ok())
        {
            out.first_at = Some(out.first_at.map_or(ms, |f| f.min(ms)));
            out.last_at = Some(out.last_at.map_or(ms, |l| l.max(ms)));
        }
        if out.target.is_none() {
            out.target = field("file")
                .filter(|v| !v.trim_ascii().is_empty())
                .map(|v| PathBuf::from(unescape(v)));
        }
        let Some(raw_key) = field("key") else {
            out.refused.push(oops("holds no key"));
            continue;
        };
        let Some(key_fields) = object_fields(raw_key) else {
            out.refused.push(oops("holds a key that is not an object"));
            continue;
        };
        let names: Vec<String> = key_fields.iter().map(|(k, _)| k.clone()).collect();
        if out.key.is_empty() {
            out.key.clone_from(&names);
        } else if out.key != names {
            out.refused.push(oops("was written with another key"));
            continue;
        }
        let Some(changes) = field("changes") else {
            out.refused.push(oops("holds no changes"));
            continue;
        };
        let mut cells = 0u64;
        for cell in object_entries(changes) {
            let Some(entry) = object_fields(cell) else {
                out.refused
                    .push(oops("holds a change entry that is not an object"));
                cells = 0;
                break;
            };
            let value = |want: &str| -> Option<&[u8]> {
                entry
                    .iter()
                    .find(|(k, _)| k == want)
                    .map(|(_, r)| &cell[r.clone()][..])
            };
            let Some(raw) = value("field") else { continue };
            let added = value("added") == Some(&b"true"[..]);
            let gone = match value("gone") {
                Some(v) => v.trim_ascii() == b"true",
                // A ledger written before the flag carried it marked a removal with the text "!"
                // in the new value, which a field set to that one character cannot tell apart.
                None => value("after") == Some(&b"\"!\""[..]),
            };
            let count = counts.entry(unescape(raw)).or_default();
            count.0 += 1;
            if added {
                count.1 += 1;
            } else if gone {
                count.2 += 1;
            }
            cells += 1;
        }
        if cells == 0 {
            out.refused.push(oops("holds no changes"));
            continue;
        }
        let tokens: Vec<String> = names
            .iter()
            .map(|n| {
                let (_, r) = key_fields.iter().find(|(k, _)| k == n).expect("just read");
                token(&raw_key[r.clone()])
            })
            .collect();
        let times = seen.entry(tokens).or_insert(0);
        *times += 1;
        if *times > 1 {
            out.repeated += 1;
        }
        out.changes += cells;
    }
    out.records = seen.len() as u64;
    let mut fields: Vec<FieldStat> = counts
        .into_iter()
        .map(|(name, (changes, added, removed))| FieldStat {
            name,
            changes,
            added,
            removed,
        })
        .collect();
    fields.sort_by(|a, b| b.changes.cmp(&a.changes).then_with(|| a.name.cmp(&b.name)));
    out.fields = fields;
    if out.first_at.is_none() {
        if let Some(ms) = file_time(ledger) {
            out.first_at = Some(ms);
            out.last_at = Some(ms);
            out.dated_from_file = true;
        }
    }
    Ok(out)
}

/// When a file was last written, in the same unit the ledger stamps use, or None when the file
/// cannot say. A ledger copied into place keeps the timestamp of the copy, which is the best
/// available guess about a round whose own entries carry no time.
fn file_time(path: &Path) -> Option<u64> {
    std::fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
}

/// One ledger's round: the corrections that put the file back, and when it was written.
struct Round {
    /// The ledger it was read from, so a complaint about it can name the file and not a slot.
    file: PathBuf,
    /// The `at` of its first entry, which is how two ledgers know which round came first.
    stamp: Option<u64>,
    undo: Undo,
}

/// Reads one ledger into the round it describes.
fn read_ledger(ledger: &Path) -> Result<Round, String> {
    let mut fixes: Vec<Fix> = Vec::new();
    let mut index: BTreeMap<Vec<String>, usize> = BTreeMap::new();
    let mut key: Option<Vec<String>> = None;
    let mut target: Option<PathBuf> = None;
    let mut stamp: Option<u64> = None;
    let mut bad: Vec<String> = Vec::new();
    let mut file = lines(ledger)?;
    let mut line = Vec::new();
    let mut at = 0u64;
    loop {
        line.clear();
        if read_line(&mut file, ledger, &mut line)? == 0 {
            break;
        }
        at += 1;
        let body = strip_break(&line);
        if body.trim_ascii().is_empty() {
            continue;
        }
        let oops = |what: &str| format!("“{}” line {at} {what}", ledger.display());
        let Some(fields) = object_fields(body) else {
            bad.push(oops("is not a JSON object"));
            continue;
        };
        let field = |want: &str| -> Option<&[u8]> {
            fields
                .iter()
                .find(|(k, _)| k == want)
                .map(|(_, r)| &body[r.clone()])
        };
        let Some(raw_key) = field("key") else {
            bad.push(oops("holds no key"));
            continue;
        };
        let Some(key_fields) = object_fields(raw_key) else {
            bad.push(oops("holds a key that is not an object"));
            continue;
        };
        let names: Vec<String> = key_fields.iter().map(|(k, _)| k.clone()).collect();
        match &key {
            None => key = Some(names.clone()),
            Some(have) if *have != names => bad.push(oops("was written with another key")),
            _ => {}
        }
        if target.is_none() {
            target = field("file")
                .filter(|v| !v.trim_ascii().is_empty())
                .map(|v| PathBuf::from(unescape(v)));
        }
        if stamp.is_none() {
            stamp = field("at")
                .and_then(|v| String::from_utf8_lossy(v).trim_ascii().parse::<u64>().ok());
        }
        let Some(changes) = field("changes") else {
            bad.push(oops("holds no changes"));
            continue;
        };
        let mut back = Vec::new();
        for cell in object_entries(changes) {
            let Some(entry) = object_fields(cell) else {
                bad.push(oops("holds a change entry that is not an object"));
                continue;
            };
            let value = |want: &str| -> Option<&[u8]> {
                entry
                    .iter()
                    .find(|(k, _)| k == want)
                    .map(|(_, r)| &cell[r.clone()][..])
            };
            let Some(raw) = value("field") else { continue };
            let added = value("added") == Some(&b"true"[..]);
            // A field the repair took out still has its old value recorded in `before`, which is
            // what an undo writes back; only one that was not there before has nothing to return.
            let back_value = match value("before") {
                Some(before) if !added => Value::Set(before.to_vec()),
                _ => Value::Remove,
            };
            back.push((unescape(raw), back_value));
        }
        if back.is_empty() {
            continue;
        }
        let tokens: Vec<String> = names
            .iter()
            .map(|n| {
                let (_, r) = key_fields.iter().find(|(k, _)| k == n).expect("just read");
                token(&raw_key[r.clone()])
            })
            .collect();
        // A ledger appended to over several rounds states a key more than once. The first entry
        // holds the oldest values, and those are what an undo should write back.
        if let Some(&i) = index.get(&tokens) {
            let old = &mut fixes[i];
            for (field, value) in back {
                if !old.fields.iter().any(|(n, _)| *n == field) {
                    old.fields.push((field, value));
                }
            }
            continue;
        }
        index.insert(tokens.clone(), fixes.len());
        fixes.push(Fix {
            line: at,
            from: None,
            key: tokens,
            key_json: String::from_utf8_lossy(raw_key).into_owned(),
            present: true,
            fields: back,
        });
    }
    if !bad.is_empty() {
        return Err(bad.join("\n"));
    }
    let Some(key) = key else {
        return Err(format!("“{}” holds nothing to undo", ledger.display()));
    };
    Ok(Round {
        file: ledger.to_path_buf(),
        stamp,
        undo: Undo { fixes, key, target },
    })
}

/// The objects of a JSON array, found by their braces so a nested object stays inside the entry
/// it belongs to.
fn object_entries(list: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start: Option<usize> = None;
    let mut in_string = false;
    let mut escaped = false;
    for (i, b) in list.iter().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if *b == b'\\' {
                escaped = true;
            } else if *b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' => {
                if depth == 0 {
                    start = Some(i);
                }
                depth += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    if let Some(s) = start.take() {
                        out.push(&list[s..=i]);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn read_line<R: BufRead>(file: &mut R, path: &Path, buf: &mut Vec<u8>) -> Result<usize, String> {
    file.read_until(b'\n', buf)
        .map_err(|e| format!("reading “{}”: {e}", path.display()))
}

fn strip_break(line: &[u8]) -> &[u8] {
    let mut end = line.len();
    while end > 0 && matches!(line[end - 1], b'\n' | b'\r') {
        end -= 1;
    }
    &line[..end]
}

/// A line's bytes split into the mark at its start, its content and its line break, so the file
/// can be written back with the breaks it came with. A byte order mark is kept in the first part,
/// which is also what a record cannot begin with, so parsing sees the object either way.
fn parts(line: &[u8]) -> (&[u8], &[u8], &[u8]) {
    let mut body = line;
    let mut mark: &[u8] = &[];
    if body.starts_with(&[0xef, 0xbb, 0xbf]) {
        mark = &body[..3];
        body = &body[3..];
    }
    let text = strip_break(body);
    (mark, text, &body[text.len()..])
}

/// Where a record's entry starts: the opening quote of its key, walking back from its value.
fn entry_start(body: &[u8], value: usize) -> Option<usize> {
    let mut i = value;
    while i > 0 && body[i - 1].is_ascii_whitespace() {
        i -= 1;
    }
    if i == 0 || body[i - 1] != b':' {
        return None;
    }
    i -= 1;
    while i > 0 && body[i - 1].is_ascii_whitespace() {
        i -= 1;
    }
    if i == 0 || body[i - 1] != b'"' {
        return None;
    }
    let close = i - 1;
    if close == 0 {
        return None;
    }
    let mut k = close - 1;
    loop {
        if body[k] == b'"' && !escaped(body, k) {
            return Some(k);
        }
        if k == 0 {
            return None;
        }
        k -= 1;
    }
}

/// Whether the quote at `i` is preceded by an odd number of backslashes.
fn escaped(body: &[u8], i: usize) -> bool {
    let mut n = 0;
    let mut k = i;
    while k > 0 && body[k - 1] == b'\\' {
        n += 1;
        k -= 1;
    }
    n % 2 == 1
}

/// What a record can do with a patch.
enum Rewritten {
    /// Every field already said what the patch says.
    Same,
    /// The record cannot be corrected without risk: a field named twice, or an entry whose
    /// bounds cannot be found. Left as it is.
    Refused,
    /// The new bytes of the record and the fields that moved.
    Wrote(Vec<u8>, Vec<Edit>),
}

/// Applies a patch to one record, keeping the bytes it does not mention as they stand.
fn rewrite(body: &[u8], fields: &[(String, Range<usize>)], fix: &Fix) -> Rewritten {
    let mut cuts: Vec<(Range<usize>, Vec<u8>)> = Vec::new();
    let mut edits: Vec<Edit> = Vec::new();
    let mut adds: Vec<u8> = Vec::new();
    for (field, want) in &fix.fields {
        let hits: Vec<&Range<usize>> = fields
            .iter()
            .filter(|(n, _)| n == field)
            .map(|(_, r)| r)
            .collect();
        if hits.len() > 1 {
            return Rewritten::Refused;
        }
        match want {
            Value::Set(raw) => match hits.first() {
                None => {
                    if !adds.is_empty() || !fields.is_empty() {
                        adds.push(b',');
                    }
                    adds.extend_from_slice(name(field).as_bytes());
                    adds.push(b':');
                    adds.extend_from_slice(raw);
                    edits.push(Edit {
                        field: field.clone(),
                        before: None,
                        after: raw.clone(),
                    });
                }
                Some(at) => {
                    let old = &body[(*at).clone()];
                    if old.trim_ascii() == raw.trim_ascii() {
                        continue;
                    }
                    cuts.push(((*at).clone(), raw.clone()));
                    edits.push(Edit {
                        field: field.clone(),
                        before: Some(old.to_vec()),
                        after: raw.clone(),
                    });
                }
            },
            Value::Remove => {
                let Some(at) = hits.first() else { continue };
                let Some(mut start) = entry_start(body, at.start) else {
                    return Rewritten::Refused;
                };
                let mut end = at.end;
                // Take the comma that would otherwise dangle, on whichever side of the entry it is.
                let mut k = end;
                while k < body.len() && body[k].is_ascii_whitespace() {
                    k += 1;
                }
                if body.get(k) == Some(&b',') {
                    end = k + 1;
                } else {
                    let mut j = start;
                    while j > 0 && body[j - 1].is_ascii_whitespace() {
                        j -= 1;
                    }
                    if j > 0 && body[j - 1] == b',' {
                        start = j - 1;
                    }
                }
                cuts.push((start..end, Vec::new()));
                edits.push(Edit {
                    field: field.clone(),
                    before: Some(body[(*at).clone()].to_vec()),
                    after: Vec::new(),
                });
            }
        }
    }
    if edits.is_empty() {
        return Rewritten::Same;
    }
    if !adds.is_empty() {
        // After the last entry that survived, which is where a new field still fits.
        let mut at = match fields.last() {
            Some((_, r)) => r.end,
            None => body
                .iter()
                .position(|b| *b == b'{')
                .map(|i| i + 1)
                .unwrap_or(body.len()),
        };
        if let Some((_, end)) = cuts.iter().map(|(r, _)| (r.start, r.end)).max() {
            at = at.max(end);
        }
        cuts.push((at..at, adds));
    }
    cuts.sort_by_key(|(r, _)| r.start);
    let mut out = Vec::with_capacity(body.len() + 16);
    let mut done = 0;
    for (r, text) in cuts {
        if r.start < done {
            return Rewritten::Refused;
        }
        out.extend_from_slice(&body[done..r.start]);
        out.extend_from_slice(&text);
        done = r.end;
    }
    out.extend_from_slice(&body[done..]);
    Rewritten::Wrote(out, edits)
}

/// Merges `fixes` into the records of `target`, writing the whole file to `sink`. Nothing is
/// moved into place and nothing is checked afterwards: the caller owns the temp file, the
/// witness and the ledger, so a dry run is this function with a sink that goes nowhere.
pub fn merge<W: Write>(
    target: &Path,
    fixes: &[Fix],
    key: &[String],
    sink: &mut W,
) -> Result<Outcome, String> {
    let want: BTreeMap<Vec<String>, ()> = fixes.iter().map(|f| (f.key.clone(), ())).collect();
    if want.len() != fixes.len() {
        return Err("two corrections are keyed alike".into());
    }
    let seen = counts(target, &want, key)?;
    let held: BTreeMap<Vec<String>, &Fix> = fixes.iter().map(|f| (f.key.clone(), f)).collect();
    let mut file = lines(target)?;
    let mut out = Outcome::default();
    let mut line = Vec::new();
    let mut at = 0u64;
    loop {
        line.clear();
        if read_line(&mut file, target, &mut line)? == 0 {
            break;
        }
        at += 1;
        let (mark, text, term) = parts(&line);
        if text.trim_ascii().is_empty() {
            emit(sink, mark, text, term)?;
            continue;
        }
        let Some(fields) = object_fields(text) else {
            out.untouched += 1;
            emit(sink, mark, text, term)?;
            continue;
        };
        out.records += 1;
        let Some(token) = key_of(&fields, text, key) else {
            out.untouched += 1;
            emit(sink, mark, text, term)?;
            continue;
        };
        match seen.get(&token).copied().unwrap_or(0) {
            0 => emit(sink, mark, text, term)?,
            n if n > 1 => {
                let shown = key_json(&fields, text, key);
                if !out.ambiguous.contains(&shown) {
                    out.ambiguous.push(shown);
                }
                emit(sink, mark, text, term)?;
            }
            _ => {
                let fix = held.get(&token).expect("counted from the same keys");
                match rewrite(text, &fields, fix) {
                    Rewritten::Same => {
                        out.already += 1;
                        emit(sink, mark, text, term)?;
                    }
                    Rewritten::Refused => {
                        out.repeated += 1;
                        emit(sink, mark, text, term)?;
                    }
                    Rewritten::Wrote(body, edits) => {
                        out.applied.push(Applied {
                            line: at,
                            key_json: key_json(&fields, text, key),
                            edits,
                        });
                        emit(sink, mark, &body, term)?;
                    }
                }
            }
        }
    }
    out.missing = fixes
        .iter()
        .filter(|f| !seen.contains_key(&f.key))
        .map(|f| f.key_json.clone())
        .collect();
    Ok(out)
}

/// The line as it stands, or as the patch rewrote it, with its mark and its break kept.
fn emit<W: Write>(sink: &mut W, mark: &[u8], body: &[u8], term: &[u8]) -> Result<(), String> {
    sink.write_all(mark)
        .and_then(|_| sink.write_all(body))
        .and_then(|_| sink.write_all(term))
        .map_err(|e| format!("writing the repaired file: {e}"))
}

/// How many times each corrected key appears in the file. A key that appears twice is
/// ambiguous, and that is only known by reading as far as the second one, so this pass exists.
fn counts(
    target: &Path,
    want: &BTreeMap<Vec<String>, ()>,
    key: &[String],
) -> Result<BTreeMap<Vec<String>, u32>, String> {
    let mut seen: BTreeMap<Vec<String>, u32> = BTreeMap::new();
    let mut file = lines(target)?;
    let mut line = Vec::new();
    loop {
        line.clear();
        if read_line(&mut file, target, &mut line)? == 0 {
            break;
        }
        let (_, text, _) = parts(&line);
        if text.trim_ascii().is_empty() {
            continue;
        }
        let Some(fields) = object_fields(text) else {
            continue;
        };
        let Some(token) = key_of(&fields, text, key) else {
            continue;
        };
        if want.contains_key(&token) {
            *seen.entry(token).or_default() += 1;
        }
    }
    Ok(seen)
}

/// What a file still fails to say after a repair. Both lists empty means every correction holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// The key of each record that disagrees with its correction.
    pub wrong: Vec<String>,
    /// Each correction whose key the file does not hold once, with the key's own history: a fix
    /// from a ledger knows the record was there, which is worth saying out loud.
    pub absent: Vec<Fix>,
}

impl Check {
    /// Whether the file says what every correction says.
    pub fn is_ok(&self) -> bool {
        self.wrong.is_empty() && self.absent.is_empty()
    }

    /// The refusal, in the words a campaign reads: the keys that still disagree, because a file of
    /// a hundred thousand records is checked by eye and the values would bury the list.
    pub fn words(&self) -> String {
        format!(
            "the file still does not say what the corrections said: {}",
            self.wrong.join(", ")
        )
    }
}

/// The corrections a file is still missing, which is how a repair proves itself: on the temp file
/// before it replaces anything, and on the file again once it is in place.
pub fn verify(target: &Path, fixes: &[Fix], key: &[String]) -> Result<Check, String> {
    let mut want: BTreeMap<Vec<String>, &Fix> = fixes.iter().map(|f| (f.key.clone(), f)).collect();
    let mut file = lines(target)?;
    let mut line = Vec::new();
    let mut out = Check::default();
    loop {
        line.clear();
        if read_line(&mut file, target, &mut line)? == 0 {
            break;
        }
        let (_, text, _) = parts(&line);
        if text.trim_ascii().is_empty() {
            continue;
        }
        let Some(fields) = object_fields(text) else {
            continue;
        };
        let Some(token) = key_of(&fields, text, key) else {
            continue;
        };
        let Some(fix) = want.get(&token).map(|f| (*f).clone()) else {
            continue;
        };
        for (field, value) in &fix.fields {
            let hits: Vec<&Range<usize>> = fields
                .iter()
                .filter(|(n, _)| n == field)
                .map(|(_, r)| r)
                .collect();
            let ok = match value {
                Value::Set(raw) => {
                    hits.len() == 1 && text[hits[0].clone()].trim_ascii() == raw.trim_ascii()
                }
                Value::Remove => hits.is_empty(),
            };
            if !ok {
                out.wrong.push(fix.key_json.clone());
                break;
            }
        }
        want.remove(&token);
    }
    out.absent = fixes
        .iter()
        .filter(|f| want.contains_key(&f.key))
        .cloned()
        .collect();
    Ok(out)
}

/// One ledger line: what was written, where, and the values that were there before it. `added`
/// is what tells an undo to take a field out rather than write a null back into it, and `gone`
/// marks the fields the repair took out, whose old value `before` still holds — a marker in
/// `after` alone cannot tell that off against a field set to the single character `!`. `at`
/// counts milliseconds since the epoch because a campaign's rounds land inside one second, and
/// undoing them together needs to know which of two ledgers was written first.
pub fn ledger_line(repaired: &Path, a: &Applied, at: u64) -> String {
    let mut changes = String::new();
    for (i, e) in a.edits.iter().enumerate() {
        if i > 0 {
            changes.push(',');
        }
        let added = e.before.is_none();
        let gone = e.after.is_empty();
        let before = match &e.before {
            Some(v) => String::from_utf8_lossy(v).into_owned(),
            None => "null".into(),
        };
        let after = if gone {
            "\"!\"".into()
        } else {
            String::from_utf8_lossy(&e.after).into_owned()
        };
        changes.push_str(&format!(
            "{{\"field\":{},\"before\":{before},\"after\":{after},\"added\":{added},\"gone\":{gone}}}",
            name(&e.field)
        ));
    }
    format!(
        "{{\"at\":{at},\"file\":{},\"line\":{},\"key\":{},\"changes\":[{changes}]}}",
        name(&repaired.display().to_string()),
        a.line,
        a.key_json
    )
}

/// How an in-place repair is watched from outside: a progress bar and a way to stop. Both are
/// `None` for a script that waits for nothing, which is how the command line runs it.
#[derive(Default)]
pub struct Watch<'a> {
    pub progress: Option<&'a Progress>,
    pub cancel: Option<&'a CancelToken>,
}

/// The temp file with the watching done on the way through: every byte written counts, and a write
/// that finds the flag set refuses the rest of the file. Nothing has moved when that happens, so
/// stopping costs the old file nothing.
struct Watched<'a, W> {
    w: W,
    watch: &'a Watch<'a>,
}

impl<W: Write> Watched<'_, W> {
    fn stopped(&self) -> bool {
        self.watch.cancel.is_some_and(|c| c.is_cancelled())
    }
}

impl<W: Write> Write for Watched<'_, W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.stopped() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "cancelled",
            ));
        }
        let n = self.w.write(buf)?;
        if let Some(p) = self.watch.progress {
            p.add(n as u64);
        }
        Ok(n)
    }

    fn write_all(&mut self, buf: &[u8]) -> std::io::Result<()> {
        if self.stopped() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Interrupted,
                "cancelled",
            ));
        }
        self.w.write_all(buf)?;
        if let Some(p) = self.watch.progress {
            p.add(buf.len() as u64);
        }
        Ok(())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.w.flush()
    }
}

/// A sink that counts what passes through it and refuses the rest once asked to stop, so a run that
/// writes nothing anywhere — the dry run of a preview — still fills a progress bar and still answers
/// the Cancel button.
pub fn watched<'a, W: Write + 'a>(sink: W, watch: &'a Watch<'a>) -> impl Write + 'a {
    Watched { w: sink, watch }
}

/// Appends the run's changes to the ledger — the file an undo reads back — and says how long it was
/// beforehand, which is where a repair whose write never landed has to take it back to. A caller
/// writing a new file rather than replacing one records the changes the same way, after the fact.
pub fn record(path: &Path, repaired: &Path, outcome: &Outcome) -> Result<u64, String> {
    let body: String = outcome
        .applied
        .iter()
        .map(|x| {
            format!(
                "{}\n",
                ledger_line(
                    repaired,
                    x,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0)
                )
            )
        })
        .collect();
    if body.is_empty() {
        return Ok(0);
    }
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .map_err(|e| format!("opening “{}”: {e}", path.display()))?;
    let had = f.metadata().map(|m| m.len()).unwrap_or(0);
    f.write_all(body.as_bytes())
        .and_then(|()| f.flush())
        .map_err(|e| format!("writing “{}”: {e}", path.display()))?;
    Ok(had)
}

/// Takes back the lines written for a change that did not happen: a record of values that are still
/// in the file would make the next undo answer to a repair nobody ran.
fn ledger_rollback(path: &Path, had: u64) {
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_len(had);
    }
}

/// Repairs a file where it stands, in the order that keeps a campaign recoverable: merge into a temp
/// file beside it, read that back and prove every correction landed, ask `refused` whether the file
/// may still be replaced, write the changes into the ledger, move the new file in, then prove the
/// corrections again where the next reader will look. A run that finds nothing to change leaves the
/// file untouched. Failure at any step leaves the old file where it is, and a swap that fails after
/// the ledger was written takes its lines back out.
///
/// A stop through [`Watch::cancel`] arrives as an error naming it, which is what a caller wants to
/// report as cancelled rather than failed.
pub fn in_place(
    target: &Path,
    fixes: &[Fix],
    key: &[String],
    ledger: Option<&Path>,
    backup: bool,
    watch: &Watch,
    mut refused: impl FnMut() -> Option<String>,
) -> Result<Outcome, String> {
    if let Some(p) = watch.progress {
        p.set_total(std::fs::metadata(target).map(|m| m.len()).unwrap_or(0));
    }
    let temp = crate::save::temp_path_for(target);
    let done = (|| -> Result<Outcome, String> {
        let file = crate::save::create_temp(&temp, target)
            .map_err(|e| format!("creating “{}”: {e}", temp.display()))?;
        let mut w = Watched {
            w: std::io::BufWriter::new(file),
            watch,
        };
        let outcome = merge(target, fixes, key, &mut w)?;
        w.flush()
            .map_err(|e| format!("writing “{}”: {e}", temp.display()))?;
        drop(w);
        if outcome.applied.is_empty() {
            return Ok(outcome);
        }
        // Read the new file back before anything moves: a correction that did not land must never be
        // allowed to become the user's data.
        let check = verify(&temp, fixes, key)?;
        if !check.wrong.is_empty() {
            return Err(check.words());
        }
        if let Some(why) = refused() {
            return Err(why);
        }
        let had = match ledger {
            Some(l) => Some((l.to_path_buf(), record(l, target, &outcome)?)),
            None => None,
        };
        match crate::save::finalize(&temp, target, backup) {
            Ok(()) => Ok(outcome),
            Err(e) => {
                if let Some((l, had)) = &had {
                    ledger_rollback(l, *had);
                }
                Err(e)
            }
        }
    })();
    // After a swap the name is gone, so this only clears the temp file of an attempt that stopped
    // short of one.
    let _ = std::fs::remove_file(&temp);
    let outcome = done?;
    let check = verify(target, fixes, key)?;
    if !check.wrong.is_empty() {
        return Err(check.words());
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn put(path: &Path, body: &str) {
        std::fs::write(path, body).unwrap();
    }

    fn fixes(patches: &Path) -> Vec<Fix> {
        load(patches, &[DEFAULT_KEY.into()]).unwrap()
    }

    fn merged(target: &Path, patches: &Path) -> (String, Outcome) {
        let mut out = Vec::new();
        let o = merge(target, &fixes(patches), &[DEFAULT_KEY.into()], &mut out).unwrap();
        (String::from_utf8(out).unwrap(), o)
    }

    /// The whole loop as a program with a user runs it: the file moves into place, the ledger holds
    /// what was there, and undoing from the ledger gives the first bytes back exactly.
    #[test]
    fn an_in_place_repair_swaps_the_file_and_can_be_undone() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let ledger = d.path().join("l.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\r\n{\"id\":2,\"q\":\"y\"}");
        put(&patches, "{\"id\":1,\"q\":\"b\"}\n");
        let original = std::fs::read(&target).unwrap();
        let o = in_place(
            &target,
            &fixes(&patches),
            &[DEFAULT_KEY.into()],
            Some(&ledger),
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!(o.applied.len(), 1);
        assert_eq!(
            std::fs::read(&target).unwrap(),
            b"{\"id\":1,\"q\":\"b\"}\r\n{\"id\":2,\"q\":\"y\"}",
            "the break of the line survives the swap"
        );
        assert_eq!(
            std::fs::read_to_string(&ledger).unwrap().lines().count(),
            1,
            "one record changed, one line recorded"
        );
        let stamp: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&ledger).unwrap()).unwrap();
        assert!(
            stamp["at"].as_u64().unwrap_or(0) > 1_000_000_000_000,
            "the stamp counts milliseconds, so two rounds in one second still order"
        );
        let undo = from_ledger(&ledger).unwrap();
        in_place(
            &target,
            &undo.fixes,
            &undo.key,
            Some(&ledger),
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!(
            std::fs::read(&target).unwrap(),
            original,
            "undoing a repair gives the bytes back, not an approximation"
        );
    }

    /// The question the caller asks is the one about the file having changed underneath: a refusal
    /// arrives with the new file written and checked, so refusing must cost the old file nothing.
    #[test]
    fn a_refused_swap_changes_nothing() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let ledger = d.path().join("l.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n");
        put(&patches, "{\"id\":1,\"q\":\"b\"}\n");
        let e = in_place(
            &target,
            &fixes(&patches),
            &[DEFAULT_KEY.into()],
            Some(&ledger),
            false,
            &Watch::default(),
            || Some("another program wrote the file".into()),
        )
        .unwrap_err();
        assert!(e.contains("another program"), "{e}");
        assert_eq!(std::fs::read(&target).unwrap(), b"{\"id\":1,\"q\":\"a\"}\n");
        assert!(
            !ledger.exists(),
            "a change that did not happen has no record"
        );
        assert_eq!(
            std::fs::read_dir(d.path()).unwrap().count(),
            2,
            "the temp file goes with the attempt"
        );
    }

    /// A repair the user stopped is not one that failed: the file stands where it was, nothing is
    /// recorded, and the error says so in a word the caller can look for.
    #[test]
    fn a_stopped_repair_leaves_the_file_alone() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let mut body = String::new();
        for i in 0..2000 {
            body.push_str(&format!("{{\"id\":{i},\"q\":\"a\"}}\n"));
        }
        put(&target, &body);
        put(&patches, "{\"id\":1999,\"q\":\"c\"}\n");
        let cancel = CancelToken::new();
        cancel.cancel();
        let progress = Progress::default();
        let watch = Watch {
            progress: Some(&progress),
            cancel: Some(&cancel),
        };
        let e = in_place(
            &target,
            &fixes(&patches),
            &[DEFAULT_KEY.into()],
            None,
            false,
            &watch,
            || None,
        )
        .unwrap_err();
        assert!(e.contains("cancelled"), "{e}");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), body);
        assert_eq!(progress.total(), body.len() as u64);
        assert_eq!(
            std::fs::read_dir(d.path()).unwrap().count(),
            2,
            "a stopped run leaves no file behind"
        );
    }

    #[test]
    fn one_field_of_a_record_moves_and_nothing_else_does() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(
            &target,
            "{\"id\":1,\"q\":\"old\",\"tags\":[\"a\",\"b\"]}\n{\"id\":2,\"q\":\"keep\"}\n",
        );
        put(&patches, "{\"id\":1,\"q\":\"new\"}\n");
        let (text, o) = merged(&target, &patches);
        assert_eq!(
            text,
            "{\"id\":1,\"q\":\"new\",\"tags\":[\"a\",\"b\"]}\n{\"id\":2,\"q\":\"keep\"}\n"
        );
        assert_eq!(o.records, 2);
        assert_eq!(o.applied.len(), 1);
        assert_eq!(
            o.applied[0].edits[0].before.as_deref(),
            Some(&b"\"old\""[..])
        );
        assert_eq!(o.missing, Vec::<String>::new());
        // The merge wrote to a sink, not to the file, so the record is still there unrepaired.
        let check = verify(&target, &fixes(&patches), &[DEFAULT_KEY.into()]).unwrap();
        assert_eq!(check.wrong, vec![String::from("{\"id\":1}")]);
        assert!(check.absent.is_empty());
        // A key the file never had is reported as absent; a patch record cannot claim it was there.
        let gone = d.path().join("g.jsonl");
        put(&gone, "{\"id\":\"other\"}\n");
        let check = verify(&gone, &fixes(&patches), &[DEFAULT_KEY.into()]).unwrap();
        assert_eq!(check.absent.len(), 1);
        assert_eq!(check.absent[0].key_json, "{\"id\":1}");
        assert!(!check.absent[0].present);
    }

    #[test]
    fn a_written_file_verifies_itself() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(&target, "{\"id\":\"a\",\"x\":1}\n{\"id\":\"b\",\"x\":2}\n");
        put(&patches, "{\"id\":\"a\",\"x\":9}\n{\"id\":\"b\",\"x\":8}\n");
        let (text, o) = merged(&target, &patches);
        std::fs::write(&target, &text).unwrap();
        assert_eq!((o.applied.len(), o.already), (2, 0));
        assert!(verify(&target, &fixes(&patches), &[DEFAULT_KEY.into()])
            .unwrap()
            .is_ok());
        // Running it again changes nothing, which is what makes a repair safe to repeat.
        let (again, o2) = merged(&target, &patches);
        assert_eq!(again, text);
        assert_eq!((o2.applied.len(), o2.already), (0, 2));
    }

    #[test]
    fn a_field_the_record_lacks_is_added_at_the_end() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(&target, "{\"id\":1,\"a\":true}\n");
        put(&patches, "{\"id\":1,\"b\":\"两\",\"c\":null}\n");
        let (text, o) = merged(&target, &patches);
        assert_eq!(text, "{\"id\":1,\"a\":true,\"b\":\"两\",\"c\":null}\n");
        assert_eq!(o.applied[0].edits.len(), 2);
        assert!(o.applied[0].edits.iter().all(|e| e.before.is_none()));
    }

    #[test]
    fn spacing_and_order_survive() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(
            &target,
            "{ \"id\" : 1 ,  \"q\" :  \"old\"  , \"z\": [ 1 , 2 ] }\r\n",
        );
        put(&patches, "{\"id\":1,\"q\":42}\n");
        let (text, _) = merged(&target, &patches);
        // The spacing around the value is not part of it, so it stays where it was.
        assert_eq!(
            text,
            "{ \"id\" : 1 ,  \"q\" :  42  , \"z\": [ 1 , 2 ] }\r\n"
        );
    }

    #[test]
    fn a_key_is_typed_so_text_and_number_do_not_match() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(
            &target,
            "{\"id\":\"7\",\"q\":\"old\"}\n{\"id\":7,\"q\":\"old\"}\n",
        );
        put(&patches, "{\"id\":7,\"q\":\"new\"}\n");
        let (text, o) = merged(&target, &patches);
        assert_eq!(o.applied.len(), 1, "only the number is the same key");
        assert_eq!(
            text,
            "{\"id\":\"7\",\"q\":\"old\"}\n{\"id\":7,\"q\":\"new\"}\n"
        );
    }

    #[test]
    fn a_key_shared_by_two_records_is_left_to_the_reader() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n{\"id\":1,\"q\":\"b\"}\n");
        put(&patches, "{\"id\":1,\"q\":\"c\"}\n");
        let (text, o) = merged(&target, &patches);
        assert_eq!(text, "{\"id\":1,\"q\":\"a\"}\n{\"id\":1,\"q\":\"b\"}\n");
        assert!(o.applied.is_empty());
        assert_eq!(o.ambiguous, vec![String::from("{\"id\":1}")]);
    }

    #[test]
    fn a_patch_that_disagrees_with_itself_is_refused() {
        let d = dir();
        let patches = d.path().join("p.jsonl");
        put(&patches, "{\"id\":1,\"q\":\"a\"}\n{\"id\":1,\"q\":\"b\"}\n");
        let e = load(&patches, &[DEFAULT_KEY.into()]).unwrap_err();
        assert!(e.contains("two different things"), "{e}");
    }

    #[test]
    fn two_patch_records_about_one_key_are_merged() {
        let d = dir();
        let patches = d.path().join("p.jsonl");
        put(&patches, "{\"id\":1,\"a\":1}\n{\"id\":1,\"b\":2}\n");
        let f = fixes(&patches);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].fields.len(), 2);
    }

    /// The reason a campaign asks for two patches at once: one pass over a records file that would
    /// otherwise be read, written and checked again for every round of corrections.
    #[test]
    fn two_patch_files_become_one_set_of_corrections() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let first = d.path().join("p1.jsonl");
        let second = d.path().join("p2.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n");
        put(&first, "{\"id\":1,\"q\":\"A\"}\n");
        put(
            &second,
            "{\"id\":1,\"note\":\"watch\"}\n{\"id\":2,\"q\":\"B\"}\n",
        );
        let f = load_many(&[first, second], &[DEFAULT_KEY.into()]).unwrap();
        assert_eq!(f.len(), 2, "one correction per record, not per patch line");
        assert_eq!(f[0].fields.len(), 2);
        let mut out = Vec::new();
        let o = merge(&target, &f, &[DEFAULT_KEY.into()], &mut out).unwrap();
        assert_eq!(o.applied.len(), 2);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "{\"id\":1,\"q\":\"A\",\"note\":\"watch\"}\n{\"id\":2,\"q\":\"B\"}\n"
        );
    }

    #[test]
    fn two_patch_files_that_disagree_name_themselves() {
        let d = dir();
        let first = d.path().join("p1.jsonl");
        let second = d.path().join("p2.jsonl");
        put(&first, "{\"id\":1,\"q\":\"A\"}\n");
        put(&second, "{\"id\":1,\"q\":\"B\"}\n");
        let e = load_many(&[first, second], &[DEFAULT_KEY.into()]).unwrap_err();
        assert!(e.contains("p1.jsonl” line 1"), "{e}");
        assert!(e.contains("p2.jsonl” line 1"), "{e}");
        assert!(e.contains("two different things"), "{e}");
    }

    /// Two rounds of a campaign each leave a ledger, and the oldest one is the only one that
    /// knows what the file said before any of them. The rounds are ordered by the time in the
    /// ledger rather than by how the files happened to be named.
    #[test]
    fn several_ledgers_are_undone_from_the_oldest_round() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n");
        let line = |at: u64, before: &str, after: &str| {
            format!(
                "{{\"at\":{at},\"file\":\"r.jsonl\",\"line\":1,\"key\":{{\"id\":1}},\"changes\":[{{\"field\":\"q\",\"before\":\"{before}\",\"after\":\"{after}\",\"added\":false}}]}}\n"
            )
        };
        let older = d.path().join("l1.jsonl");
        let newer = d.path().join("l2.jsonl");
        put(&older, &line(10, "a", "b"));
        put(&newer, &line(20, "b", "c"));
        let undo = from_ledgers(&[newer.clone(), older.clone()]).unwrap();
        assert_eq!(undo.fixes[0].fields[0].1, Value::Set(b"\"a\"".to_vec()));
        in_place(
            &target,
            &undo.fixes,
            &undo.key,
            None,
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            "{\"id\":1,\"q\":\"a\"}\n",
            "one write undoes both rounds back to the first value"
        );

        // Two rounds about different fields both go back, each from its own ledger.
        put(&target, "{\"id\":1,\"q\":\"a\",\"n\":0}\n");
        put(&older, &line(30, "a", "b"));
        let second = "{\"at\":40,\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"n\",\"before\":0,\"after\":9,\"added\":false}]}\n";
        put(&newer, second);
        let undo = from_ledgers(&[older, newer]).unwrap();
        assert_eq!(undo.fixes.len(), 1);
        assert_eq!(undo.fixes[0].fields.len(), 2);
    }

    /// Rounds written in the same tick carry the same stamp, and then the ledger files themselves
    /// say which repair came first, so an undo does not fall back to how they happened to be named.
    #[test]
    fn ledgers_from_the_same_tick_are_dated_by_their_files() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n");
        let line = |before: &str, after: &str| {
            format!(
                "{{\"at\":44,\"file\":\"r.jsonl\",\"line\":1,\"key\":{{\"id\":1}},\"changes\":[{{\"field\":\"q\",\"before\":\"{before}\",\"after\":\"{after}\",\"added\":false}}]}}\n"
            )
        };
        let first = d.path().join("l1.jsonl");
        let second = d.path().join("l2.jsonl");
        put(&first, &line("a", "b"));
        put(&second, &line("b", "c"));
        for (p, ms) in [(&first, 1u64), (&second, 2u64)] {
            let f = std::fs::OpenOptions::new().append(true).open(p).unwrap();
            let times = std::fs::FileTimes::new()
                .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_millis(ms));
            f.set_times(times).unwrap();
        }
        let undo = from_ledgers(&[second, first]).unwrap();
        assert_eq!(
            undo.fixes[0].fields[0].1,
            Value::Set(b"\"a\"".to_vec()),
            "the older file wins even though it was named last"
        );
    }

    #[test]
    fn ledgers_that_do_not_belong_together_are_refused() {
        let d = dir();
        let same_time = |at: u64, file: &str, before: &str| {
            format!(
                "{{\"at\":{at},\"file\":\"{file}\",\"line\":1,\"key\":{{\"id\":1}},\"changes\":[{{\"field\":\"q\",\"before\":\"{before}\",\"after\":\"z\",\"added\":false}}]}}\n"
            )
        };
        let one = d.path().join("l1.jsonl");
        let two = d.path().join("l2.jsonl");
        put(&one, &same_time(5, "r.jsonl", "a"));
        put(&two, &same_time(6, "other.jsonl", "b"));
        let e = from_ledgers(&[one.clone(), two.clone()]).unwrap_err();
        assert!(e.contains("one write"), "{e}");
        assert!(e.contains("other.jsonl"), "{e}");

        let other_key = "{\"at\":7,\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"exam\":\"2025\"},\"changes\":[{\"field\":\"q\",\"before\":\"c\",\"after\":\"z\",\"added\":false}]}\n";
        put(&two, other_key);
        let e = from_ledgers(&[one, two]).unwrap_err();
        assert!(e.contains("another key"), "{e}");
    }

    #[test]
    fn a_record_that_names_a_field_twice_is_not_touched() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\",\"q\":\"b\"}\n");
        put(&patches, "{\"id\":1,\"q\":\"c\"}\n");
        let (text, o) = merged(&target, &patches);
        assert_eq!(text, "{\"id\":1,\"q\":\"a\",\"q\":\"b\"}\n");
        assert_eq!((o.repeated, o.applied.len()), (1, 0));
    }

    #[test]
    fn a_repair_can_be_undone_from_its_ledger() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let ledger = d.path().join("l.jsonl");
        put(
            &target,
            "{\"id\":1,\"q\":\"old\"}\n{\"id\":2,\"q\":\"x\"}\n",
        );
        put(&patches, "{\"id\":1,\"q\":\"new\",\"added\":\"y\"}\n");
        let (text, o) = merged(&target, &patches);
        assert_eq!(
            text,
            "{\"id\":1,\"q\":\"new\",\"added\":\"y\"}\n{\"id\":2,\"q\":\"x\"}\n"
        );
        std::fs::write(&target, &text).unwrap();
        let body: String = o
            .applied
            .iter()
            .map(|a| format!("{}\n", ledger_line(&target, a, 1700000000)))
            .collect();
        put(&ledger, &body);
        let undo = from_ledger(&ledger).unwrap();
        assert_eq!(undo.key, vec![String::from("id")]);
        assert_eq!(undo.target.as_deref(), Some(target.as_path()));
        let mut out = Vec::new();
        let back = merge(&target, &undo.fixes, &undo.key, &mut out).unwrap();
        assert_eq!(back.applied.len(), 1);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "{\"id\":1,\"q\":\"old\"}\n{\"id\":2,\"q\":\"x\"}\n"
        );
        assert!(
            body.contains(
                "{\"field\":\"added\",\"before\":null,\"after\":\"y\",\"added\":true,\"gone\":false}"
            ),
            "{body}"
        );
        // A ledger entry knows the record was in the file, and an undo says so when it is gone.
        let other = d.path().join("o.jsonl");
        put(&other, "{\"id\":9}\n");
        let check = verify(&other, &undo.fixes, &undo.key).unwrap();
        assert_eq!(check.absent.len(), 1);
        assert_eq!(check.absent[0].key_json, "{\"id\":1}");
        assert!(check.absent[0].present);
    }

    #[test]
    fn a_file_of_another_encoding_is_refused() {
        let d = dir();
        let utf16 = d.path().join("u.jsonl");
        let mut body: Vec<u8> = vec![0xff, 0xfe];
        for u in "{\"id\":1,\"q\":\"x\"}\n".encode_utf16() {
            body.extend_from_slice(&u.to_le_bytes());
        }
        std::fs::write(&utf16, &body).unwrap();
        let e = load(&utf16, &[DEFAULT_KEY.into()]).unwrap_err();
        assert!(e.contains("UTF-16"), "{e}");
        let utf8 = d.path().join("s.jsonl");
        put(&utf8, "this is not json at all\n");
        assert!(load(&utf8, &[DEFAULT_KEY.into()])
            .unwrap_err()
            .contains("not a JSON object"));
    }

    #[test]
    fn a_ledger_written_twice_undoes_to_the_oldest_values() {
        let d = dir();
        let ledger = d.path().join("l.jsonl");
        put(
            &ledger,
            "{\"at\":1,\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"first\",\"after\":\"second\",\"added\":false}]}\n\
             {\"at\":2,\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"second\",\"after\":\"third\",\"added\":false},{\"field\":\"note\",\"before\":null,\"after\":\"x\",\"added\":true}]}\n",
        );
        let undo = from_ledger(&ledger).unwrap();
        assert_eq!(
            undo.fixes[0].fields,
            vec![
                (String::from("q"), Value::Set(b"\"first\"".to_vec())),
                (String::from("note"), Value::Remove),
            ]
        );
    }

    #[test]
    fn a_removal_is_marked_in_the_ledger() {
        let a = Applied {
            line: 4,
            key_json: String::from("{\"id\":1}"),
            edits: vec![Edit {
                field: String::from("tmp"),
                before: Some(b"\"y\"".to_vec()),
                after: Vec::new(),
            }],
        };
        let line = ledger_line(Path::new("r.jsonl"), &a, 17);
        assert_eq!(
            line,
            "{\"at\":17,\"file\":\"r.jsonl\",\"line\":4,\"key\":{\"id\":1},\"changes\":[{\"field\":\"tmp\",\"before\":\"y\",\"after\":\"!\",\"added\":false,\"gone\":true}]}"
        );
        let d = dir();
        let ledger = d.path().join("l.jsonl");
        put(&ledger, &format!("{line}\n"));
        let undo = from_ledger(&ledger).unwrap();
        assert_eq!(
            undo.fixes[0].fields,
            vec![(String::from("tmp"), Value::Set(b"\"y\"".to_vec()))]
        );
    }

    #[test]
    fn a_ledger_audit_says_what_it_can_put_back() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n");
        let patches = d.path().join("p.jsonl");
        put(
            &patches,
            "{\"id\":1,\"q\":\"A\",\"note\":\"new\"}\n{\"id\":2,\"q\":\"b\"}\n",
        );
        let ledger = d.path().join("l.jsonl");
        let key = vec![String::from("id")];
        let want = load(&patches, &key).unwrap();
        in_place(
            &target,
            &want,
            &key,
            Some(&ledger),
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        let got = audit(&ledger).unwrap();
        assert_eq!(
            (got.entries, got.records, got.changes, got.repeated),
            (1, 1, 2, 0),
            "{got:?}"
        );
        assert_eq!(got.key, key);
        assert_eq!(got.target.as_deref(), Some(target.as_path()));
        assert_eq!(
            got.fields
                .iter()
                .map(|f| (f.name.as_str(), f.changes, f.added, f.removed))
                .collect::<Vec<_>>(),
            vec![("note", 1, 1, 0), ("q", 1, 0, 0)]
        );
        assert!(got.first_at.is_some() && !got.dated_from_file, "{got:?}");
        assert!(got.refused.is_empty(), "{:?}", got.refused);
    }

    #[test]
    fn a_ledger_audit_reads_the_lines_an_undo_would_refuse() {
        let d = dir();
        let ledger = d.path().join("l.jsonl");
        put(
            &ledger,
            "{\"at\":5,\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"A\",\"added\":false,\"gone\":false}]}\n\
             not json at all\n\
             {\"at\":9,\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"n\",\"before\":1,\"after\":2,\"added\":false,\"gone\":false}]}\n\
             {\"at\":9,\"file\":\"r.jsonl\",\"line\":2,\"changes\":[{\"field\":\"q\",\"before\":\"b\",\"after\":\"B\",\"added\":false,\"gone\":false}]}\n",
        );
        let got = audit(&ledger).unwrap();
        // Two rounds touched one record, and the record whose key was left out is a report, not a
        // reason to stop reading the file: its change counts nowhere, because nothing can be
        // written back for a record no key was stated for.
        assert_eq!(
            (got.entries, got.records, got.changes, got.repeated),
            (4, 1, 2, 1),
            "{got:?}"
        );
        assert_eq!(
            got.refused,
            vec!["line 2 is not a JSON object", "line 4 holds no key"]
        );
        assert_eq!((got.first_at, got.last_at), (Some(5), Some(9)));
        assert_eq!(
            got.fields
                .iter()
                .map(|f| (f.name.as_str(), f.changes))
                .collect::<Vec<_>>(),
            vec![("n", 1), ("q", 1)]
        );
        // The undo of the same file reads only what it can apply and names every line it had to leave
        // out, with the file in front of it.
        let refused = from_ledger(&ledger).unwrap_err();
        for want in ["line 2 is not a JSON object", "line 4 holds no key"] {
            assert!(refused.contains(want), "{refused}");
        }
    }

    #[test]
    fn a_ledger_audit_tells_a_taken_out_field_from_an_exclamation_mark() {
        let d = dir();
        let entry = |gone: &str| {
            format!(
                "{{\"at\":3,\"file\":\"r.jsonl\",\"line\":1,\"key\":{{\"id\":1}},\"changes\":[{{\"field\":\"mark\",\"before\":\"x\",\"after\":\"!\",\"added\":false{gone}}}]}}\n"
            )
        };
        let now = d.path().join("l.jsonl");
        put(&now, &entry(",\"gone\":false"));
        let set = audit(&now).unwrap();
        assert_eq!((set.fields[0].changes, set.fields[0].removed), (1, 0));
        // A ledger written before the flag carried it said the same thing with the text alone.
        let before = d.path().join("old.jsonl");
        put(&before, &entry(""));
        assert_eq!(audit(&before).unwrap().fields[0].removed, 1);
        put(&now, &entry(",\"gone\":true"));
        assert_eq!(audit(&now).unwrap().fields[0].removed, 1);
    }

    #[test]
    fn a_bom_and_a_missing_final_break_survive() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(
            &target,
            "\u{feff}{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}",
        );
        put(&patches, "{\"id\":2,\"q\":\"c\"}\n");
        let (text, o) = merged(&target, &patches);
        assert_eq!(
            text,
            "\u{feff}{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"c\"}"
        );
        assert_eq!(o.records, 2);
    }

    #[test]
    fn lines_that_are_not_records_pass_through_and_are_counted() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(
            &target,
            "not json\n{\"other\":1}\n\n{\"id\":1,\"q\":\"a\"}\n",
        );
        put(&patches, "{\"id\":1,\"q\":\"b\"}\n");
        let (text, o) = merged(&target, &patches);
        assert_eq!(text, "not json\n{\"other\":1}\n\n{\"id\":1,\"q\":\"b\"}\n");
        assert_eq!((o.records, o.untouched, o.applied.len()), (2, 2, 1));
    }

    #[test]
    fn a_composite_key_needs_every_field_to_match() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let key = vec![String::from("exam"), String::from("qid")];
        put(
            &target,
            "{\"exam\":\"2024\",\"qid\":7,\"a\":1}\n{\"exam\":\"2025\",\"qid\":7,\"a\":1}\n",
        );
        put(&patches, "{\"exam\":\"2025\",\"qid\":7,\"a\":2}\n");
        let mut out = Vec::new();
        let o = merge(&target, &load(&patches, &key).unwrap(), &key, &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "{\"exam\":\"2024\",\"qid\":7,\"a\":1}\n{\"exam\":\"2025\",\"qid\":7,\"a\":2}\n"
        );
        assert_eq!(o.applied[0].key_json, "{\"exam\":\"2025\",\"qid\":7}");
    }

    #[test]
    fn a_removed_field_loses_its_comma_and_nothing_else() {
        let body = br#"{"id":1,"a":1,"b":2,"c":3}"#;
        let fields = object_fields(body).unwrap();
        let fix = Fix {
            line: 1,
            from: None,
            key: vec![String::from("n1")],
            key_json: String::from("{\"id\":1}"),
            present: true,
            fields: vec![(String::from("b"), Value::Remove)],
        };
        let Rewritten::Wrote(new, edits) = rewrite(body, &fields, &fix) else {
            panic!("the field is there to take out");
        };
        assert_eq!(new, br#"{"id":1,"a":1,"c":3}"#.to_vec());
        assert_eq!(edits[0].after, Vec::<u8>::new());
        for only in ["id", "c"] {
            let f = Fix {
                fields: vec![(only.into(), Value::Remove)],
                ..fix.clone()
            };
            let Rewritten::Wrote(new, _) = rewrite(body, &fields, &f) else {
                panic!("{only}")
            };
            assert!(
                serde_json::from_slice::<serde_json::Value>(&new).is_ok(),
                "{:?}",
                String::from_utf8_lossy(&new)
            );
        }
    }

    #[test]
    fn a_patch_without_a_key_or_without_a_field_is_an_error() {
        let d = dir();
        let no_key = d.path().join("a.jsonl");
        let no_field = d.path().join("b.jsonl");
        put(&no_key, "{\"other\":1}\n");
        put(&no_field, "{\"id\":1}\n");
        assert!(load(&no_key, &[DEFAULT_KEY.into()])
            .unwrap_err()
            .contains("no key field"));
        assert!(load(&no_field, &[DEFAULT_KEY.into()])
            .unwrap_err()
            .contains("no field"));
    }
}
