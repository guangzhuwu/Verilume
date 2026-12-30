//! Merging corrected records back into a records file by key.
//!
//! A repair takes two JSON Lines files: the records and a patch file with one corrected record
//! per key. Only the fields a patch record names are written, and only inside the record whose
//! key matches, so every other byte — key order, spacing, escaping, the records nobody
//! corrected — comes out as it went in. A patch record is a statement about a key rather than a
//! diff, which makes the merge idempotent: running it again finds nothing to change. A patch read as
//! a merge patch instead, which is what [`load_removals`] and [`load_many_removals`] do, says a
//! field with a null and means the record is to stop holding it.
//!
//! The loop a repair campaign needs: load (an inconsistent patch is refused, not guessed),
//! merge (streamed into a temp file), verify (read the result back and prove every correction
//! landed), ledger (one line per record changed, holding the values that were there before),
//! and revert (merge a ledger backwards).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use crate::codec::json_escape;
use crate::encoding::Codec;
use crate::file::display_path;
use crate::jobs::{CancelToken, Progress};
use crate::json::{object_fields, unescape};
use crate::readback::{
    check_touched, ExpectedRange, NotConfirmed, ProofCheck, ProofStatus, TargetLabel, TouchedRange,
};

/// The field records are matched on when nothing says otherwise.
pub const DEFAULT_KEY: &str = "id";

/// How many disagreements one report names before it counts the rest. A campaign with a hundred of them
/// learns the shape of the damage from the first twenty and the size from the count; naming all of them
/// in prose buries both.
pub const NAMED: usize = 20;

/// What a patch says about one field of a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    /// Write this raw JSON text as the value, adding the field when the record lacks it.
    Set(Vec<u8>),
    /// Take the field out of the record. Undoing a repair needs this, and a patch written as a merge
    /// patch asks for it with a null, which is what [`load_many_removals`] reads.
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
    /// Where each field was said, by field name, as `(line, patch file)`. A fix carries the rounds that
    /// spoke of one record merged into one, and the line the fix was born with is where the *record* was
    /// first named — which need not be where this *field* was. A refusal that quotes the record's first
    /// mention sends a reader to a patch file that never asked for the field, so a field that arrived in
    /// a later round carries its own mention.
    pub spoke: BTreeMap<String, (u64, Option<PathBuf>)>,
}

impl Fix {
    /// The patch file and line to name about `field`: the round that said something about this field,
    /// or the round that first said something about the record when nothing finer was recorded.
    pub fn spoke_of(&self, field: &str) -> (u64, Option<PathBuf>) {
        match self.spoke.get(field) {
            Some((line, at)) => (*line, at.clone()),
            None => (self.line, self.from.clone()),
        }
    }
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

/// A field a correction named that the record does not have, which a run that will not grow the
/// records refuses to write. The misspelling of a field name looks exactly like a new field, and a
/// records file quietly gaining `explaintion` beside `explanation` is the one damage a patch can do
/// that no later read points out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Novel {
    pub key_json: String,
    pub field: String,
    /// The line of the patch file that named it.
    pub line: u64,
    /// Which patch file, since the rounds of a campaign are read together and a line number means
    /// nothing on its own.
    pub patch: Option<PathBuf>,
    /// The field of the record this one is closest to, which is how a refusal says "this looks like
    /// that, spelled differently" instead of leaving the reader to compare the two by eye.
    pub near: Option<String>,
}

/// A correction the records file has no record for, named by the patch file and line that asked for
/// it — which is the difference between one round having gone stale and all of them being wrong.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unfound {
    pub key_json: String,
    /// The line of the patch file that named it.
    pub line: u64,
    /// Which patch file, as [`Novel`] says it, or None when a ledger wrote the correction.
    pub patch: Option<PathBuf>,
}

/// A field a correction named that the run was told to protect. The record is repaired in the
/// fields nobody protected, so one wrong column in a patch costs that field and not the round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub key_json: String,
    pub field: String,
    /// The line of the patch file that named it.
    pub line: u64,
    /// Which patch file, as [`Novel`] says it.
    pub patch: Option<PathBuf>,
}

/// One round's answer about a field: what it wants there and where it said so. The value travels with
/// the place because a campaign settles a disagreement by choosing among the values, and a report that
/// names only the files sends a reader to open every one of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Side {
    /// The patch file that said it, or the file the walk was reading when a ledger wrote the fix.
    pub patch: PathBuf,
    /// The line of that file it was said on.
    pub line: u64,
    /// The raw JSON text it wanted, which is empty when the field is to go.
    pub value: String,
    /// Whether this round asked for the field to be taken out rather than written.
    pub removes: bool,
}

/// One field of one record that the rounds would not agree about. Two rounds wanting different values is
/// the common shape and three rounds wanting three is not rare, so the sides are a list: which field is
/// unsettled is what a campaign counts, and a field said four ways is one field to settle, not three.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Disagree {
    /// The record whose field was said twice, as JSON text.
    pub key_json: String,
    /// The field the rounds said differently.
    pub field: String,
    /// What each round wanted, in the order they said it, beginning with the value the run held.
    pub sides: Vec<Side>,
}

impl Disagree {
    /// The value a side wanted, said the way a report says the absence of one.
    fn shown(side: &Side) -> String {
        if side.removes {
            "the field is to go".to_string()
        } else {
            side.value.clone()
        }
    }

    /// The line that names the field and the record and counts the ways it was said, followed by one line
    /// per side naming its file, its line and its value. A field of one record is the unit a reader fixes,
    /// so it is the unit the report groups by, and the places alone would leave the choice unmade.
    pub fn said(&self) -> String {
        let field = name(&self.field);
        let mut out = format!(
            "{field} of the record {} was said {} different ways",
            self.key_json,
            how_many(self.sides.len())
        );
        for side in &self.sides {
            out.push_str(&format!(
                "\n    “{}” line {}: {}",
                side.patch.display(),
                side.line,
                Self::shown(side)
            ));
        }
        out
    }
}

/// How many, in the word a sentence would use. Reports of a quarrel meet twos and threes daily and larger
/// numbers rarely, and a reader scans "three different ways" faster than "3 different ways".
fn how_many(n: usize) -> String {
    match n {
        2 => "two".to_string(),
        3 => "three".to_string(),
        4 => "four".to_string(),
        5 => "five".to_string(),
        _ => n.to_string(),
    }
}

/// The disagreements one walk collected, in the order the rounds first quarrelled, with each field of each
/// record found once so that a further round adds a side to it instead of a second entry. Grouping is what
/// keeps the count a report leads with honest about the fields there are.
#[derive(Default)]
struct Apart {
    groups: Vec<Disagree>,
    at: HashMap<(String, String), usize>,
}

impl Apart {
    fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// Take note that `field` of this record was asked for in a way the held value does not agree to,
    /// naming the value the run holds and the one this round wants.
    fn note(&mut self, key_json: &str, field: &str, held: Side, wanted: Side) {
        let id = (key_json.to_string(), field.to_string());
        match self.at.get(&id) {
            Some(&i) => self.groups[i].sides.push(wanted),
            None => {
                self.at.insert(id.clone(), self.groups.len());
                self.groups.push(Disagree {
                    key_json: id.0,
                    field: id.1,
                    sides: vec![held, wanted],
                });
            }
        }
    }
}

/// Why a set of patch files could not be read at all, which the loaders carry instead of a bare
/// sentence so that a caller can tell the two kinds apart rather than matching on their wording.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// A file that is not there, is not readable, or is not written in bytes a records file can keep,
    /// or a line of it that is not a patch. One bad line stops the run, because a patch read as though
    /// the line were not there corrects less than the round asked for and says nothing about it.
    Cannot(String),
    /// Fields the patch lines said differently, in the order the rounds first quarrelled, each naming
    /// every value the rounds wanted. All of them, not the first: a campaign whose reader fixes one
    /// disagreement only to meet the next on the next run spends an hour on what one report tells them.
    Disagree(Vec<Disagree>),
}

impl Refusal {
    /// The disagreements among them, which a hard refusal has none of.
    pub fn disagreements(&self) -> &[Disagree] {
        match self {
            Refusal::Cannot(_) => &[],
            Refusal::Disagree(v) => v,
        }
    }

    /// The refusal in one sentence: a hard refusal says itself, and a disagreement counts the fields and
    /// the records they belong to — fields, not pairs of rounds that disagree, because a field three rounds
    /// want three ways is one thing to settle. This is what a run reports when it has already handed over
    /// every disagreement in some other form, so that the count and the list cannot disagree with each other.
    pub fn head(&self) -> String {
        match self {
            Refusal::Cannot(e) => e.clone(),
            Refusal::Disagree(v) => {
                let records = v
                    .iter()
                    .map(|d| &d.key_json)
                    .collect::<BTreeSet<&String>>()
                    .len();
                let plural = |n: usize| if n == 1 { "" } else { "s" };
                format!(
                    "The patches disagree about {} field{} of {} record{}: the run writes nothing",
                    v.len(),
                    plural(v.len()),
                    records,
                    plural(records)
                )
            }
        }
    }

    /// What the run says to a reader: the whole of a hard refusal, or the count of the disagreements
    /// followed by up to `named` of them named and the rest counted. A campaign with a hundred of them
    /// needs the number and the first few shapes more than it needs a wall of quotes.
    pub fn summary(&self, named: usize) -> String {
        let mut out = self.head();
        if let Refusal::Disagree(v) = self {
            for one in v.iter().take(named) {
                out.push_str("\n  ");
                out.push_str(&one.said());
            }
            if let Some(more) = v.len().checked_sub(named) {
                out.push_str(&format!("\n  … and {more} more"));
            }
        }
        out
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.summary(NAMED))
    }
}

impl From<String> for Refusal {
    fn from(e: String) -> Self {
        Refusal::Cannot(e)
    }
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
    /// Corrections whose key the file does not hold, each with the round that named it. A campaign
    /// reads six patch files at once, and a bare key cannot say which of them has gone stale.
    pub missing: Vec<Unfound>,
    /// Patch keys that matched more than one record, so neither one was written.
    pub ambiguous: Vec<String>,
    /// Lines left alone because they were not an object or lacked a key field.
    pub untouched: u64,
    /// Matched lines left alone because they named one of the corrected fields twice.
    pub repeated: u64,
    /// Fields refused because the record has no such field, which is what [`Rule::no_add`] is for.
    pub novel: Vec<Novel>,
    /// Fields refused because the run was told to keep them, which is what [`Rule::keep`] is for.
    pub kept: Vec<Kept>,
    /// How the records file's bytes read as text, taken from the first record it held. The values a
    /// run shows were cut from those bytes, so a file in a legacy code page lists the characters the
    /// editor shows rather than a replacement mark for every one above ASCII.
    pub codec: Codec,
    /// Records whose written bytes were read back and agreed on disk.
    pub confirmed: u64,
    /// Records whose written bytes were not found on disk after the write.
    pub unconfirmed: u64,
    /// Targets whose bytes changed underneath the round before they were replaced.
    pub drifted: u64,
    /// Non-confirmed write targets, up to [`NOT_CONFIRMED_MAX`].
    pub not_confirmed: Vec<NotConfirmed>,
    /// Whether the non-confirmed list stopped at [`NOT_CONFIRMED_MAX`].
    pub not_confirmed_capped: bool,
    /// Non-confirmed targets beyond [`NOT_CONFIRMED_MAX`] that were not listed.
    pub skipped_not_confirmed: u64,
    #[doc(hidden)]
    pub touched: Vec<TouchedRange>,
    #[doc(hidden)]
    pub expected_bytes: u64,
    /// Where this run's ledger entries were appended, when it wrote a ledger.
    pub ledger: Option<LedgerWritten>,
}

/// The ledger a round was appended to, with how many bytes stood before its entries. The entry line
/// is counted from those bytes only when a report asks for it, so a campaign that writes no report
/// does not read its ledger back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerWritten {
    pub path: PathBuf,
    pub before: u64,
    pub entries: u64,
}

/// How many non-confirmed write targets a report names before it counts the rest.
pub const NOT_CONFIRMED_MAX: usize = 10_000;

impl Outcome {
    /// Reads this run's touched ranges back from `path` opened afresh.
    pub fn proof_on_disk(&self, path: &Path) -> ProofCheck {
        check_touched(path, &self.touched, Some(self.expected_bytes))
    }

    /// Records a read-back result, naming failures up to [`NOT_CONFIRMED_MAX`].
    pub fn record_proof(&mut self, check: &ProofCheck) {
        self.confirmed += check.agreed_weight;
        self.unconfirmed += check.failed_weight;
        self.push_not_confirmed(&check.failures);
    }

    fn push_not_confirmed(&mut self, failures: &[NotConfirmed]) {
        for failure in failures {
            if self.not_confirmed.len() < NOT_CONFIRMED_MAX {
                self.not_confirmed.push(failure.clone());
            } else {
                self.not_confirmed_capped = true;
                self.skipped_not_confirmed += 1;
            }
        }
    }

    /// Records the semantic verification result for a packed container whose bytes cannot be
    /// range-read without unpacking the whole stream.
    pub fn record_semantic_proof(&mut self, check: &Check) {
        let wrong: BTreeSet<&str> = check.wrong.iter().map(String::as_str).collect();
        let mut failures = Vec::new();
        let mut failed = 0u64;
        for a in &self.applied {
            if !wrong.contains(a.key_json.as_str()) {
                continue;
            }
            failed += 1;
            let drifted = check.drifted.iter().find(|d| d.key == a.key_json);
            let fields: Vec<String> = match drifted {
                Some(d) => vec![d.field.clone()],
                None => a.edits.iter().map(|e| e.field.clone()).collect(),
            };
            failures.push(NotConfirmed {
                target: TargetLabel::Named(format!(
                    "record {} at line {} (field {})",
                    a.key_json,
                    a.line,
                    fields.join(", ")
                ))
                .words(),
                status: ProofStatus::Unconfirmed,
                expected: drifted.map(|d| d.meant.clone()).unwrap_or_default(),
                observed: drifted.map(|d| d.says.clone()).unwrap_or_default(),
                reason: "the file does not say what the correction says".to_string(),
            });
        }
        self.confirmed += self.applied.len() as u64 - failed;
        self.unconfirmed += failed;
        self.push_not_confirmed(&failures);
    }

    /// The corrections this file would not take because its records disagree with them: a field the
    /// record never had, a key that stands for more than one record, a key the file does not hold, and a
    /// line that named one of the corrected fields twice. A field the run's own rule held back is not
    /// one of these — holding it is what the rule asked for. `handed` says a key this file does not hold
    /// was left for a wider run to answer, which is the one case where a missing key is not this file's
    /// finding: a campaign reading several files at once cannot call a sibling's record a defect of this
    /// one.
    pub fn unwritten(&self, handed: bool) -> usize {
        self.novel.len()
            + self.ambiguous.len()
            + self.repeated as usize
            + match handed {
                true => 0,
                false => self.missing.len(),
            }
    }

    /// Whether the run has nothing to show for this file: it wrote no change, and it found nothing
    /// already saying what the corrections say. A file of a campaign is counted by what it did rather
    /// than by the code its run returned, because a run that wrote its corrections and refused one of
    /// them is not one that took nothing.
    pub fn took_nothing(&self) -> bool {
        self.applied.is_empty() && self.already == 0
    }
}

/// What a run takes from its ledgers: the corrections to write and the key they were made with, read back
/// for an undo and forward for a replay.
#[derive(Debug)]
pub struct Undo {
    pub fixes: Vec<Fix>,
    pub key: Vec<String>,
    /// The file the ledger says it wrote, when it names one.
    pub target: Option<PathBuf>,
    /// The other files the same entries named. A campaign keeps its rounds in the ledger it chose
    /// rather than in one a file owns, so one ledger can speak for several records files, and one
    /// write puts one of them back. Folding the rounds of two files into one set of corrections is
    /// not a smaller number of the same thing: the record `{"id":1}` of one file and of another are
    /// two records, and writing the first one's old value into the second is the damage an undo does
    /// that it then reports as verified.
    pub others: Vec<PathBuf>,
}

/// The corrections one ledger holds for one file, with the record's key as the field that finds it.
#[derive(Debug)]
struct Group {
    /// The file the entries named, or None when they did not say, which is the file the round was
    /// written for and so belongs with whichever file the caller is putting back.
    target: Option<PathBuf>,
    fixes: Vec<Fix>,
    /// Where each key of `fixes` lives, so a later round about the same record adds the fields it
    /// says nothing about instead of becoming a second correction of it.
    index: BTreeMap<Vec<String>, usize>,
}

impl Group {
    /// Folds a correction into the group, oldest value winning: the first entry to speak of a field of
    /// a record holds what the file had before the campaign touched it, which is what an undo returns
    /// to. A field no earlier entry named is added, since that round changed it too.
    fn fold(&mut self, from: &Fix) {
        match self.index.get(&from.key) {
            Some(&i) => {
                let old = &mut self.fixes[i];
                for (field, value) in &from.fields {
                    if !old.fields.iter().any(|(n, _)| *n == *field) {
                        let asked = from.spoke_of(field);
                        old.spoke.insert(field.clone(), asked);
                        old.fields.push((field.clone(), value.clone()));
                    }
                }
            }
            None => {
                self.index.insert(from.key.clone(), self.fixes.len());
                self.fixes.push(from.clone());
            }
        }
    }

    /// Folds a correction in with the newest value winning, which is what a record is expected to say
    /// after the round that spoke of it last: an undo asks for the oldest value the campaign recorded,
    /// and a reconciliation of the file asks for the newest, so a field two rounds wrote is checked
    /// against the state the campaign left rather than against a value no round ended on.
    fn fold_last(&mut self, from: &Fix) {
        match self.index.get(&from.key) {
            Some(&i) => {
                let old = &mut self.fixes[i];
                for (field, value) in &from.fields {
                    let asked = from.spoke_of(field);
                    match old.fields.iter_mut().find(|(n, _)| *n == *field) {
                        Some(have) => *have = (field.clone(), value.clone()),
                        None => old.fields.push((field.clone(), value.clone())),
                    }
                    // The round that last wrote the field is the one a reconciliation is about, so its
                    // mention travels with the value rather than the first round's staying behind.
                    old.spoke.insert(field.clone(), asked);
                }
            }
            None => {
                self.index.insert(from.key.clone(), self.fixes.len());
                self.fixes.push(from.clone());
            }
        }
    }
}

/// The correction one entry of a ledger stands for, read the way the caller means it. Backwards is what
/// an undo writes: the value the field had before the round, and nothing when the round brought it, which
/// is why a field the repair took out still has its old value recorded as what to write back. Forwards is
/// what the file was left saying, which is what a reconciliation asks it: the value the entry wrote, and
/// nothing when the entry took the field out or recorded no value for it at all, since a record holding
/// no such field is the state an added field being removed leaves.
fn correction(ledger: &Path, cell: &Cell, forward: bool) -> Fix {
    let fields = cell
        .changes
        .iter()
        .map(|want| {
            let value = if forward {
                match &want.after {
                    Some(after) if !want.gone => Value::Set(after.clone()),
                    _ => Value::Remove,
                }
            } else {
                match &want.before {
                    Some(before) if !want.added => Value::Set(before.clone()),
                    _ => Value::Remove,
                }
            };
            (want.field.clone(), value)
        })
        .collect();
    Fix {
        line: cell.line,
        // A correction read out of a ledger names that ledger, so a report about it names a file a
        // person can open, which is what a patch file would have been.
        from: Some(ledger.to_path_buf()),
        key: cell.tokens.clone(),
        key_json: cell.key_json.clone(),
        present: true,
        fields,
        spoke: Default::default(),
    }
}

/// Whether a ledger's spelling of a records file names the file an undo was asked to put back. A
/// ledger keeps the path the way the run was given it, so a campaign that ran on the bare name answers
/// for `/data/rec.jsonl` too. Two names that each bring a folder and disagree are two files, and the
/// entries of one must not be folded into a write to the other: the record `{"id":1}` of one file and
/// of another are two records, and the cross-write is exactly what an undo then reports as verified.
fn same_target(have: &Path, want: &Path) -> bool {
    if have == want {
        return true;
    }
    let (here, there) = match (have.file_name(), want.file_name()) {
        (Some(h), Some(w)) if h == w => (have.parent(), want.parent()),
        _ => return false,
    };
    let bare =
        |dir: Option<&Path>| dir.is_none_or(|d| d.as_os_str().is_empty() || d == Path::new("."));
    bare(here) || bare(there) || here == there
}

/// Which of the files a ledger speaks of an entry means, remembered by spelling. A campaign keeps the
/// rounds of a folder of records files in one ledger, so every entry names its file, and asking which
/// one it means by walking the files already met costs time that grows with the entries *and* the files:
/// the same answer looked up a hundred thousand times. The spellings that resolved are kept instead, so
/// a file named two ways still lands on one row and the second entry for it costs a hash.
#[derive(Default)]
struct Seen {
    /// The files named so far, in the order the entries first named them, with None for the entries
    /// that did not say which file they came from.
    named: Vec<Option<PathBuf>>,
    /// Each spelling already resolved to a row.
    by_spelling: HashMap<PathBuf, usize>,
    /// The row of the entries that named no file, which no spelling can be mistaken for.
    nameless: Option<usize>,
}

impl Seen {
    /// The row a file belongs in, giving it a new one when its spelling and its name have neither been
    /// met before.
    fn at(&mut self, target: Option<&Path>) -> usize {
        let Some(want) = target else {
            if let Some(at) = self.nameless {
                return at;
            }
            self.named.push(None);
            let at = self.named.len() - 1;
            self.nameless = Some(at);
            return at;
        };
        if let Some(&at) = self.by_spelling.get(want) {
            return at;
        }
        let at = match self
            .named
            .iter()
            .position(|have| have.as_ref().is_some_and(|have| same_target(have, want)))
        {
            Some(at) => at,
            None => {
                self.named.push(Some(want.to_path_buf()));
                self.named.len() - 1
            }
        };
        self.by_spelling.insert(want.to_path_buf(), at);
        at
    }
}

/// The corrections an ordered list of entries holds for one file, folded oldest round first. Read back,
/// the field a later round also changed keeps the value the file held before the campaign touched it,
/// which is what an undo returns to; read forward, it keeps the value the newest round left there and
/// takes out the field the newest round took out, which is what a replay puts back. The entries of one
/// file are folded together and no further, because the record `{"id":1}` of two files is two records, and
/// writing the first one's value into the second is the damage a run then reports as verified.
fn walked(
    rounds: &[Round],
    home: Option<PathBuf>,
    others: Vec<PathBuf>,
    cells: impl Iterator<Item = (usize, usize)>,
    forward: bool,
) -> Undo {
    let mut fixes = Group {
        target: home.clone(),
        fixes: Vec::new(),
        index: BTreeMap::new(),
    };
    for (n, at) in cells {
        let round = &rounds[n];
        let one = correction(&round.rows.file, &round.rows.cells[at], forward);
        if forward {
            fixes.fold_last(&one);
        } else {
            fixes.fold(&one);
        }
    }
    Undo {
        fixes: fixes.fixes,
        key: rounds
            .first()
            .map(|r| r.rows.key.clone())
            .unwrap_or_default(),
        target: home,
        others,
    }
}

/// The corrections the rounds hold for one file, found by walking every entry: those of the file `home`
/// names, and the names of the other files the same ledgers spoke of. Entries that name no file belong to
/// the file being put back, which is all a single repair's ledger holds. A campaign keeps its rounds in the
/// ledger it chose rather than in one each file owns, so one ledger can speak for several records files,
/// and one write puts one of them back. [`Rounds`] gathers the entries of a campaign by file instead, which
/// is what a folder of them costs to walk a second time.
fn walked_all(rounds: &[Round], home: Option<PathBuf>, forward: bool) -> Undo {
    let mut mine: Vec<(usize, usize)> = Vec::new();
    let mut others: Vec<PathBuf> = Vec::new();
    let mut rest = Seen::default();
    for (n, round) in rounds.iter().enumerate() {
        for (at, cell) in round.rows.cells.iter().enumerate() {
            match (&cell.target, &home) {
                (None, _) | (Some(_), None) => mine.push((n, at)),
                (Some(have), Some(want)) => {
                    if same_target(have, want) {
                        mine.push((n, at));
                    } else {
                        let row = rest.at(Some(have));
                        if row == others.len() {
                            others.push(have.clone());
                        }
                    }
                }
            }
        }
    }
    walked(rounds, home, others, mine.into_iter(), forward)
}

/// A key's value in a form that compares equal only to the same JSON value: `s` marks a string,
/// so the text `"7"` and the number `7` cannot match each other.
pub(crate) fn token(raw: &[u8]) -> String {
    let t = raw.trim_ascii();
    if t.first() == Some(&b'"') {
        format!("s{}", unescape(t))
    } else {
        format!("n{}", String::from_utf8_lossy(t))
    }
}

/// The key fields of a record as tokens, or None when the record lacks one of them.
pub(crate) fn key_of(
    fields: &[(String, Range<usize>)],
    line: &[u8],
    key: &[String],
) -> Option<Vec<String>> {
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
pub(crate) fn key_json(fields: &[(String, Range<usize>)], line: &[u8], key: &[String]) -> String {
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

/// One record line at a time, with the bytes of its line break kept for the writer. Every file a
/// repair opens goes through here, so that a packed one is read as the records it holds rather than
/// as the bytes of its container — a `.jsonl.gz` is a records file with a wrapper, and the run that
/// writes one back packs what it wrote — and so that UTF-16 is refused once for all of them: a repair
/// copies the lines it does not correct back byte for byte, and in UTF-16 the newlines it would copy
/// are not newlines. Other encodings cannot hold JSON text at all, so they fail as a line that is not
/// an object instead.
/// The head of the records file, for the run to know what its own output means: the old values
/// it prints were cut from bytes read in this encoding. A file it cannot open reads as UTF-8,
/// which is what it read as before it was asked.
fn head_of(target: &Path) -> Vec<u8> {
    use std::io::Read;
    let mut buf = Vec::new();
    if let Ok(mut file) = lines(target) {
        let _ = file.by_ref().take(64 * 1024).read_to_end(&mut buf);
    }
    buf
}

fn lines(path: &Path) -> Result<Box<dyn BufRead>, String> {
    // The file is named as the person named it, and the refusal is the engine's own phrase rather
    // than the errno's text, so a folder reads as a folder on either side of the interface.
    let said = |e: &std::io::Error| format!("“{}”: {}", display_path(path), crate::save::reason(e));
    let open = || std::fs::File::open(path).map_err(|e| format!("opening {}", said(&e)));
    let mut file: Box<dyn BufRead> = match crate::decompress::detect(path) {
        Some(kind) => {
            crate::decompress::unpacked(path, kind).map_err(|e| format!("opening {}", said(&e)))?
        }
        None => Box::new(BufReader::new(open()?)),
    };
    let head = file
        .fill_buf()
        .map_err(|e| format!("reading {}", said(&e)))?;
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
pub fn load(patches: &Path, key: &[String]) -> Result<Vec<Fix>, Refusal> {
    read_one(patches, key, false)
}

/// [`load`], with a field whose patch value is `null` read as the field to take out of the record
/// rather than as a value to write. A merge patch says what a record is to stop holding; the plain
/// reading is the one a file of values needs, because a column of a corpus can hold nulls that mean
/// the value and nothing more.
pub fn load_removals(patches: &Path, key: &[String]) -> Result<Vec<Fix>, Refusal> {
    read_one(patches, key, true)
}

/// Reads the patch files in the order they are given and folds them into one set of corrections,
/// so several rounds of a campaign are merged with a single pass over the records file. The same
/// key across two files is merged field by field, and two files that disagree about a field are
/// an error naming both of them: nothing is decided by the order they happened to be read in.
/// Every disagreement in the set is named, not the first the walk happened to find, so that a
/// campaign fixes them in one sitting instead of rerunning to meet the next.
pub fn load_many(patches: &[PathBuf], key: &[String]) -> Result<Vec<Fix>, Refusal> {
    read_files(patches, key, false)
}

/// [`load_many`] reading the nulls of the patches as the fields to take out, which is what a round
/// that left a record holding less than it was asked to say needs a patch to answer. A null and a
/// value for one field of one key, in one file or across two, are the disagreement the merge already
/// refuses rather than a later round quietly emptying what an earlier one wrote.
pub fn load_many_removals(patches: &[PathBuf], key: &[String]) -> Result<Vec<Fix>, Refusal> {
    read_files(patches, key, true)
}

fn read_files(patches: &[PathBuf], key: &[String], removals: bool) -> Result<Vec<Fix>, Refusal> {
    let mut fixes = Vec::new();
    let mut index: BTreeMap<Vec<String>, usize> = BTreeMap::new();
    let mut apart = Apart::default();
    for one in patches {
        read_patch(one, key, removals, &mut fixes, &mut index, &mut apart)?;
    }
    if apart.is_empty() {
        return Ok(fixes);
    }
    Err(Refusal::Disagree(apart.groups))
}

fn read_one(patches: &Path, key: &[String], removals: bool) -> Result<Vec<Fix>, Refusal> {
    let mut fixes = Vec::new();
    let mut apart = Apart::default();
    read_patch(
        patches,
        key,
        removals,
        &mut fixes,
        &mut BTreeMap::new(),
        &mut apart,
    )?;
    if apart.is_empty() {
        return Ok(fixes);
    }
    Err(Refusal::Disagree(apart.groups))
}

/// Reads one patch file into the corrections gathered so far. A field two lines of this one file, or
/// this one and an earlier one, want differently is recorded in `apart` and left to the caller: the
/// walk keeps going so that the report holds every disagreement rather than the first.
fn read_patch(
    patches: &Path,
    key: &[String],
    removals: bool,
    fixes: &mut Vec<Fix>,
    index: &mut BTreeMap<Vec<String>, usize>,
    apart: &mut Apart,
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
            .map(|(n, r)| (n.clone(), said(body, r, removals)))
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
                // One line of one file named every field of this fix, which is what `Fix::spoke_of`
                // falls back to, so nothing finer is worth recording here.
                spoke: Default::default(),
            },
            patches,
            apart,
        );
    }
    Ok(())
}

/// What the bytes a patch line holds for one field say about it. A merge patch says "this field is
/// to go" with a null, and the four bytes of a null are what any other patch means by the field:
/// reading them one way or the other is the run's decision, because a records file can hold a column
/// whose values are nulls, and a loader that guessed would empty it.
fn said(body: &[u8], at: &Range<usize>, removals: bool) -> Value {
    let raw = &body[at.clone()];
    match (removals, raw.trim_ascii()) {
        (true, b"null") => Value::Remove,
        _ => Value::Set(raw.to_vec()),
    }
}

/// Inserts a correction, merging it into the one already held for that key. A field the two say
/// differently about is recorded in `apart` and keeps the value the earlier line gave it: the run that
/// finds any disagreement writes nothing at all, so which of the two survived is never acted on, and a
/// merge that quietly chose one is the thing the refusal exists to make impossible.
fn add(
    fixes: &mut Vec<Fix>,
    index: &mut BTreeMap<Vec<String>, usize>,
    mut fix: Fix,
    where_: &Path,
    apart: &mut Apart,
) {
    match index.get(&fix.key) {
        None => {
            index.insert(fix.key.clone(), fixes.len());
            fixes.push(fix);
        }
        Some(&i) => {
            let old = &mut fixes[i];
            let mine = std::mem::take(&mut fix.fields);
            for (field, want) in mine {
                // Both sides are quoted where *this field* was said, which is not always where the
                // record was first taken up: a campaign merges its rounds, and a reader sent to a line
                // that never mentioned the field learns nothing from it.
                let said = old.spoke_of(&field);
                let asked = fix.spoke_of(&field);
                match old.fields.iter_mut().find(|(n, _)| *n == field) {
                    None => {
                        old.spoke.insert(field.clone(), asked);
                        old.fields.push((field, want));
                    }
                    Some(slot) if slot.1 == want => {}
                    Some(slot) => {
                        let (was, now) = (told(said, where_, &slot.1), told(asked, where_, &want));
                        apart.note(&fix.key_json, &field, was, now);
                    }
                }
            }
        }
    }
}

/// The side one round makes about a field: the line and patch file it said it on, and the value it wanted
/// there. A correction a ledger speaks of has no patch file of its own, so the file the walk is reading
/// stands in, and a removal has no value to show beyond the fact of asking for it.
fn told(said: (u64, Option<PathBuf>), where_: &Path, value: &Value) -> Side {
    Side {
        patch: said.1.unwrap_or_else(|| where_.to_path_buf()),
        line: said.0,
        value: match value {
            Value::Set(raw) => String::from_utf8_lossy(raw).into_owned(),
            Value::Remove => String::new(),
        },
        removes: matches!(value, Value::Remove),
    }
}

/// The corrections that put a file back, read from the ledger of an earlier repair. A change
/// whose field had no value before (`"added":true`) is undone by taking it out again; every
/// other change writes back what `before` recorded, including a field the repair took out.
pub fn from_ledger(ledger: &Path) -> Result<Undo, String> {
    let round = read_ledger(ledger)?;
    let home = round.rows.target.clone();
    Ok(walked_all(std::slice::from_ref(&round), home, false))
}

/// The rounds a campaign's ledgers describe, read once. A run over a folder of records files asks every
/// file the same questions of the same ledgers — which files it holds rounds of, what puts each one back,
/// what the rounds add up to — and a campaign's ledger read once per file costs more minutes than the
/// writes those answers are there to plan.
pub struct Rounds {
    rounds: Vec<Round>,
    /// Every records file the entries name, each spelled once, in the order the entries first named them.
    files: Vec<PathBuf>,
    /// The entries that spoke of each file, as its round and their place in it, in the order the rounds
    /// wrote them. Putting a folder of files back asks each one which entries are its own, and a campaign
    /// of two hundred files would else walk four hundred thousand entries to find two thousand of them —
    /// two hundred times over, which is more minutes than the writes it is planning.
    rows: Vec<Vec<(usize, usize)>>,
    /// The entries that named no file, which belong to whichever file is being put back.
    nameless: Vec<(usize, usize)>,
}

impl Rounds {
    /// Read a campaign's ledgers and order their rounds oldest first, which is where every question about
    /// them starts. Ledgers written with different key fields cannot be read together, because no single
    /// match would find the records both rounds moved, and a ledger holding a line that cannot be read is
    /// refused whole, because half an undo leaves a campaign in a state no round of it describes.
    pub fn read(ledgers: &[PathBuf]) -> Result<Rounds, String> {
        let rounds = rounds(ledgers)?;
        let mut got = Rounds {
            rounds,
            files: Vec::new(),
            rows: Vec::new(),
            nameless: Vec::new(),
        };
        // The rows are gathered as the entries are met, so a file keeps the order its rounds wrote it in
        // and two rounds that spelled its name differently still land on one row.
        let mut seen = Seen::default();
        for (n, round) in got.rounds.iter().enumerate() {
            for (m, cell) in round.rows.cells.iter().enumerate() {
                match &cell.target {
                    Some(name) => {
                        // A new spelling opens the row at the end, and every older one is already there,
                        // so the row a naming is met with is either the last or one before it.
                        let at = seen.at(Some(name));
                        if at == got.rows.len() {
                            got.files.push(name.clone());
                            got.rows.push(Vec::new());
                        }
                        got.rows[at].push((n, m));
                    }
                    None => got.nameless.push((n, m)),
                }
            }
        }
        // A ledger whose entries name no file at all is the ordinary single repair, with one row that is
        // all of them; one that names some files and leaves other entries unnamed is the hand-written
        // thing, and its nameless entries belong to whichever file is put back, so they join every row.
        if !got.nameless.is_empty() && !got.files.is_empty() {
            let rest = got.nameless.clone();
            for row in got.rows.iter_mut() {
                row.extend(rest.iter().copied());
                row.sort_unstable();
            }
        }
        Ok(got)
    }

    /// The ledgers themselves, oldest round first, which is where the file an entry names is looked for
    /// beside the ledger that recorded it.
    pub fn ledgers(&self) -> Vec<PathBuf> {
        self.rounds
            .iter()
            .map(|round| round.rows.file.clone())
            .collect()
    }

    /// Every records file the rounds name, each spelled once: oldest round first, and within a round in
    /// the order its entries were written, which is the order the campaign worked through its files. One
    /// write puts one file back, so this is the list a run walks when it is asked to undo a whole
    /// campaign rather than the one file named on the command line.
    pub fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// The corrections one file's entries hold, folded oldest round first, and the names of the other
    /// files the same ledgers spoke of. `forward` decides which end of the campaign they are read from:
    /// an undo wants what the oldest round found, a replay what the newest left.
    fn fold(&self, home: Option<PathBuf>, forward: bool) -> Undo {
        let at = home
            .as_ref()
            .and_then(|have| self.files.iter().position(|f| same_target(f, have)));
        let Some(at) = at else {
            // Nothing named a file, so every entry is the file's own, and only a walk of them can say so.
            return walked_all(&self.rounds, home, forward);
        };
        let others = self
            .files
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != at)
            .map(|(_, name)| name.clone())
            .collect();
        walked(
            &self.rounds,
            home,
            others,
            self.rows[at].iter().copied(),
            forward,
        )
    }

    /// The corrections that put `want` back, folded from the entries that named it, and the names of the
    /// other files the same ledgers spoke of. Entries that name no file belong to the file being put back.
    /// A ledger that repaired several files and names none of them for the file asked about is refused:
    /// restoring nothing and calling it verified is worse than saying the run was pointed at a file the
    /// campaign never repaired.
    pub fn undo(&self, want: &Path, lone_file_speaks_for_it: bool) -> Result<Undo, String> {
        Ok(self.fold(self.home(want, lone_file_speaks_for_it)?, false))
    }

    /// The corrections that leave `want` as its rounds left it: the same entries an undo reads, folded the
    /// other way, so a file an older copy went back over is put back to what the campaign ended on — with
    /// the fields the last round took out taken out again, which is the half a patch file cannot say.
    /// The key comes from the ledgers, as an undo takes it from them, because a run that finds the record
    /// by one field and checks it by another writes into the wrong records.
    pub fn replay(&self, want: &Path, lone_file_speaks_for_it: bool) -> Result<Undo, String> {
        Ok(self.fold(self.home(want, lone_file_speaks_for_it)?, true))
    }

    /// Which file the rounds hold `want`'s entries under, which is the question an undo and a replay ask
    /// and answer alike. `None` is an answer too: a ledger whose entries name no file at all is the
    /// ordinary single repair, and its entries belong to whichever file the run is writing.
    fn home(&self, want: &Path, lone_file_speaks_for_it: bool) -> Result<Option<PathBuf>, String> {
        let files = self.files();
        Ok(match files.iter().find(|have| same_target(have, want)) {
            Some(have) => Some(have.clone()),
            // When the run means a single file, a ledger holding the rounds of exactly one of them is
            // read as speaking of it under another name, which is how a file answers to the ledger it
            // was renamed away from; a ledger naming no file at all is the ordinary single repair.
            // Whether a caller may take that reading is [`Rounds::undo_written`].
            None => match (files, lone_file_speaks_for_it) {
                ([], _) | ([_], true) => files.first().cloned(),
                (many, _) => {
                    let elsewhere: Vec<String> =
                        many.iter().map(|p| format!("“{}”", p.display())).collect();
                    let asked: Vec<String> = self
                        .ledgers()
                        .iter()
                        .map(|p| format!("“{}”", p.display()))
                        .collect();
                    let surplus = asked.len().saturating_sub(3);
                    let which = match surplus {
                        0 => asked.join(", "),
                        1 => format!("{}, and 1 more", asked[..3].join(", ")),
                        n => format!("{}, and {n} more", asked[..3].join(", ")),
                    };
                    let here = want.display().to_string();
                    let verb = if asked.len() == 1 { "holds" } else { "hold" };
                    return Err(format!(
                        "{which} {verb} the rounds of {}, but none of those is {here}, \
                         so nothing here writes this file",
                        elsewhere.join(", ")
                    ));
                }
            },
        })
    }

    /// Where a file an entry named can still be opened: the name as the ledger spelled it, then that
    /// name's own file beside each ledger that recorded rounds of it. Finding nothing is the ordinary
    /// outcome of a records file that was renamed or moved, which is why a lone name is worth reading
    /// leniently at all.
    fn found(&self, named: &Path) -> Option<PathBuf> {
        if named.exists() {
            return Some(named.to_path_buf());
        }
        let base = named.file_name()?;
        self.rounds.iter().find_map(|round| {
            round
                .rows
                .file
                .parent()
                .filter(|dir| !dir.as_os_str().is_empty())
                .map(|dir| dir.join(base))
                .filter(|beside| beside.exists())
        })
    }

    /// The corrections that put `want` back, for a pairing of a ledger with a file that nobody chose in
    /// full. [`Rounds::undo`] with the lenient flag reads a lone name as speaking of the file asked
    /// about, which is what puts a renamed records file back, and a command line that types both names
    /// has made that decision itself. The window has not: its ledger field is filled by the run before
    /// this one, so the pairing it is asked to write is as often a leftover as a choice, and a guess is
    /// safe to ask about and not safe to write on. While the name the ledger spells still opens a file,
    /// those rounds are that file's values, and writing them into another one puts back what the other
    /// never lost — a change the file cannot point out afterwards, because it now says exactly what the
    /// rounds say. So a lone name answers for the file written only while it is nowhere to be found.
    pub fn undo_written(&self, want: &Path) -> Result<Undo, String> {
        self.written(want, false)
    }

    /// The same corrections read forward, which is what the window's replay writes: the file left as the
    /// rounds left it, with the caution a leftover ledger name needs just as an undo does.
    pub fn replay_written(&self, want: &Path) -> Result<Undo, String> {
        self.written(want, true)
    }

    /// An undo or a replay of one file, with the leniency a leftover name may or may not have; see
    /// [`Rounds::undo_written`] for the hazard and [`Rounds::replay`] for the direction.
    fn written(&self, want: &Path, forward: bool) -> Result<Undo, String> {
        let folds = |lenient: bool| match forward {
            true => self.replay(want, lenient),
            false => self.undo(want, lenient),
        };
        let lone = match self.files() {
            [one] if !same_target(one, want) => one,
            _ => return folds(false),
        };
        match self.found(lone) {
            Some(at) if !same_file(&at, want) => Err(format!(
                "the ledgers hold the rounds of “{}”, which is still there to be put back itself, so {}",
                at.display(),
                match forward {
                    false => format!("those are not the values “{}” lost", want.display()),
                    true => format!(
                        "those are not the rounds “{}” was written from",
                        want.display()
                    ),
                }
            )),
            // The name leads nowhere else, so it is this file's older name, or the ledger named no file
            // at all and the run is the ordinary single repair.
            _ => folds(true),
        }
    }

    /// One direction's answer for a whole campaign, read as the answer for one file and taking the file the
    /// ledgers spoke of first. The entries are folded oldest round first, which the `at` time in each ledger
    /// says, so the result does not depend on the order the files were named in: read back, a field two
    /// rounds changed goes back to what the oldest round found there, and read forward it stays with what
    /// the newest left.
    pub fn whole(&self, forward: bool) -> Undo {
        self.fold(self.files.first().cloned(), forward)
    }

    /// What the rounds add up to, file by file, which is the question [`audit`] does not ask: an audit
    /// judges a round by what it recorded, while a reconciliation asks what the rounds leave and, in the
    /// caller, whether the file still says so. The entries are folded twice, once each way: newest value
    /// winning for what the campaign left, oldest for what it found, so two rounds that both wrote one
    /// field leave one expectation apiece rather than a contradiction. Files whose entries name no file are
    /// left out, as an undo of the whole campaign leaves them out: the ledger cannot say which file it was
    /// run on.
    pub fn state(&self) -> Campaign {
        let mut got = Files::default();
        // The counts come from the entries rather than from the fold, which states each record once: a
        // campaign that corrected one record in three rounds is three entries about one record, and the
        // number a person compares against the rounds they ran.
        for round in &self.rounds {
            for cell in &round.rows.cells {
                let at = got.at(cell.target.as_deref());
                got.left[at].fold_last(&correction(&round.rows.file, cell, true));
                got.back[at].fold(&correction(&round.rows.file, cell, false));
                got.entries[at] += 1;
                got.changes[at] += cell.changes.len() as u64;
            }
            // A round that corrected one record of a file wrote the file once, which is why the rounds are
            // counted from the files each ledger names rather than from its entries.
            for file in &round.rows.targets {
                let at = got.at(Some(file));
                got.rounds[at] += 1;
            }
        }
        let mut files: Vec<FileState> = Vec::new();
        let Files {
            left,
            mut back,
            rounds: wrote,
            entries,
            changes,
            ..
        } = got;
        for (at, group) in left.into_iter().enumerate() {
            let Some(file) = group.target else { continue };
            let records = group.fixes.len() as u64;
            files.push(FileState {
                file,
                rounds: wrote[at],
                entries: entries[at],
                records,
                changes: changes[at],
                left: group.fixes,
                before: std::mem::take(&mut back[at].fixes),
            });
        }
        Campaign {
            key: self
                .rounds
                .first()
                .map(|r| r.rows.key.clone())
                .unwrap_or_default(),
            files,
        }
    }
}

/// The corrections that put `want` back, read from every ledger that speaks of it, with the caution a
/// pairing needs when nobody typed both names — which is what the window is restoring. A campaign keeps
/// the rounds of several records files in the ledger it chose rather than in one each file owns, and the
/// entries name which file they came from, so an undo of a shared ledger answers for one file and names
/// the rest in [`Undo::others`] rather than folding them in. Each file of such a run is the one its
/// rounds name, and a lone name stands for the file written only while it is nowhere else to be found;
/// see [`Rounds::undo_written`] for why writing another file's values is the way an undo goes wrong
/// quietly, and [`Rounds::undo`] for the lenience a command line that named both files keeps.
pub fn undo_written(ledgers: &[PathBuf], want: &Path) -> Result<Undo, String> {
    Rounds::read(ledgers)?.undo_written(want)
}

/// The corrections that leave `want` as the rounds of these ledgers left it, with the same caution a
/// leftover ledger name needs: the window's ledger box holds the file the run before this one wrote,
/// which is a pairing as often inherited as chosen.
pub fn replay_written(ledgers: &[PathBuf], want: &Path) -> Result<Undo, String> {
    Rounds::read(ledgers)?.replay_written(want)
}

/// The corrections that put a file back after several repairs, read from the ledgers of all of
/// them, taking the file the ledger spoke of first.
pub fn from_ledgers(ledgers: &[PathBuf]) -> Result<Undo, String> {
    Ok(Rounds::read(ledgers)?.whole(false))
}

/// Every records file the ledgers of a campaign hold rounds of, each spelled once.
pub fn campaign_files(ledgers: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    Ok(Rounds::read(ledgers)?.files().to_vec())
}

/// What [`campaign_state`] says about a campaign's ledgers: the one key its records were found by and
/// what the campaign left each records file saying.
#[derive(Debug)]
pub struct Campaign {
    /// The key's field names, shared by every round the ledgers described.
    pub key: Vec<String>,
    pub files: Vec<FileState>,
}

/// What [`campaign_state`] says about one records file a campaign's rounds spoke of: the counts its
/// entries add up to and the state those entries left the file in.
#[derive(Debug)]
pub struct FileState {
    /// The file as the oldest round that spoke of it spelled it.
    pub file: PathBuf,
    /// How many of the rounds wrote into it.
    pub rounds: u64,
    /// The entries those rounds held about it, counting a record again when a later round changed it.
    pub entries: u64,
    /// The records those entries spoke about, each counted once.
    pub records: u64,
    /// The field changes those entries recorded, counting a field again when a later round changed it.
    pub changes: u64,
    /// What the rounds left the file saying: every record they touched, with the value the newest
    /// round that wrote the field gave it, which is what a reconciliation asks the file.
    pub left: Vec<Fix>,
    /// What the file said before the oldest round spoke of it, which is the second question a drifted
    /// file is asked: a file that says this instead of either is a campaign a person undid rather than
    /// one someone edited after it.
    pub before: Vec<Fix>,
}

/// The rows a campaign's reconciliation reads: one per records file its entries name, in the order the
/// entries first named them, with the two folds and the counts kept in step. A campaign keeps the rounds
/// of a folder of files in one ledger, so every entry says which file it came from; the rows are found by
/// that name through [`Seen`], which is what keeps four hundred thousand entries about two hundred files
/// from costing a walk of two hundred names per entry.
#[derive(Default)]
struct Files {
    /// Which row each spelling of a file's name belongs to.
    seen: Seen,
    /// What the entries left each file saying, the newest value of a field winning.
    left: Vec<Group>,
    /// What each file said before the oldest entry that spoke of it, the oldest value winning.
    back: Vec<Group>,
    /// How many rounds wrote the file, how many entries spoke of it, and how many fields they changed.
    rounds: Vec<u64>,
    entries: Vec<u64>,
    changes: Vec<u64>,
}

impl Files {
    /// The row of a records file, opening one when neither its name nor its spelling has been met. The
    /// two rounds of a campaign that spelled a file two ways share a row, since their entries describe
    /// the same records; one row apart would ask the second one's file about values no round left there.
    fn at(&mut self, target: Option<&Path>) -> usize {
        let at = self.seen.at(target);
        while self.left.len() <= at {
            let named = self.seen.named[at].clone();
            self.left.push(Group {
                target: named.clone(),
                fixes: Vec::new(),
                index: BTreeMap::new(),
            });
            self.back.push(Group {
                target: named,
                fixes: Vec::new(),
                index: BTreeMap::new(),
            });
            self.rounds.push(0);
            self.entries.push(0);
            self.changes.push(0);
        }
        at
    }
}

/// What a campaign's ledgers say about each records file they hold rounds of, oldest round first.
pub fn campaign_state(ledgers: &[PathBuf]) -> Result<Campaign, String> {
    Ok(Rounds::read(ledgers)?.state())
}

/// Where a file the ledger names can still be found: where the ledger spelled it, then under the
/// folder of the ledger that recorded its rounds, then by its own name in the folder the command runs
/// in. A ledger written from the root of a repository is read back from beside the records it logged
/// more often than not, and one write can only name the file it is sure of.
pub fn campaign_target(named: &Path, ledgers: &[PathBuf]) -> Option<PathBuf> {
    if named.exists() {
        return Some(named.to_path_buf());
    }
    let base = named.file_name()?;
    for ledger in ledgers {
        if let Some(dir) = ledger.parent().filter(|d| !d.as_os_str().is_empty()) {
            let beside = dir.join(base);
            if beside.exists() {
                return Some(beside);
            }
        }
    }
    let here = Path::new(base);
    here.exists().then(|| here.to_path_buf())
}

/// One records file a campaign's ledgers hold rounds of, with where it stands now. The name the ledger
/// spelled is kept beside the file it resolves to, because a report of a campaign has to say which file
/// it means even about the one nobody can open.
#[derive(Debug)]
pub struct CampaignFile {
    /// The file as the oldest round that spoke of it spelled it.
    pub named: PathBuf,
    /// The file to write, found the way [`campaign_target`] finds it. `None` is a campaign that archived
    /// or deleted its output: the rounds still stand in the ledger, and there is nothing to write back.
    pub at: Option<PathBuf>,
}

/// The files a campaign's ledgers hold rounds of, in the order they were first named, each with where it
/// stands. Both the command line's `--all-files` walk and the window's campaign run read this one plan,
/// so a folder of rounds cannot be put back one way in a terminal and another way in a window — which is
/// the difference between a campaign and a campaign someone believes they undid.
pub fn campaign_plan(rounds: &Rounds) -> Vec<CampaignFile> {
    let ledgers = rounds.ledgers();
    rounds
        .files()
        .iter()
        .map(|named| CampaignFile {
            named: named.clone(),
            at: campaign_target(named, &ledgers),
        })
        .collect()
}

/// The corrections one file of a campaign takes, read in the direction the run reads its rounds. A
/// campaign's ledgers name the file each round was written on, so the pairing of a round with a file is
/// never a guess: the leniency a lone ledger name is given in [`Rounds::undo_written`] is refused here,
/// which is also what the command line does when it named both itself.
pub fn campaign_corrections(rounds: &Rounds, at: &Path, forward: bool) -> Result<Undo, String> {
    match forward {
        true => rounds.replay(at, false),
        false => rounds.undo(at, false),
    }
}

/// What a run over a whole campaign came to, counted in files rather than in records. A folder of rounds
/// leaves a person with one question — is the campaign settled — and forty per-file reports answer it only
/// by example, so the rule lives here and both the exit code and the window's sentence read it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CampaignCounts {
    /// Files that took a change or already said what the rounds said.
    pub settled: usize,
    /// Files that were reached and took nothing.
    pub nothing: usize,
    /// Files the ledgers name that nobody can open.
    pub missing: usize,
    /// Files whose repair refused what it was handed.
    pub refused: usize,
    /// The corrections the files would not take because their records disagree with them, summed over the
    /// files rather than counted once for the campaign.
    pub unwritten: usize,
}

impl CampaignCounts {
    /// Whether the campaign is left standing after the walk. A write and a check read a per-file answer
    /// the other way round: a write says nothing about a file that had nothing left to change, where the
    /// files it did put back outvote that, while a check says nothing about a file that still disagrees,
    /// where one of those is enough for the campaign not to be clean. Either way a file the ledgers name
    /// and nobody can find leaves its rounds standing, and a file that would not take a correction is a
    /// campaign only a `--strict` run calls unfinished.
    pub fn stands(&self, checking: bool, strict: bool) -> bool {
        if checking {
            self.nothing + self.missing > 0
        } else {
            self.settled == 0 || self.missing > 0 || (strict && self.unwritten > 0)
        }
    }

    /// What the walk says the campaign is: 2 when a file refused what it was handed, 1 when the campaign
    /// is left standing, 0 when every file of it was settled.
    pub fn code(&self, checking: bool, strict: bool) -> i32 {
        if self.refused > 0 {
            return 2;
        }
        i32::from(self.stands(checking, strict))
    }

    /// How many files the walk was asked about, which is the denominator its counts are read against.
    pub fn total(&self) -> usize {
        self.settled + self.nothing + self.missing + self.refused
    }
}

/// The name a records file is answered by: its own file name without its extension, or the name of the
/// records inside it when it is kept packed. The patch folder writes a patch under this name and the
/// repair run reads a folder back by it, so a campaign's patch folder needs no list saying which
/// patch belongs to which file.
pub(crate) fn patch_stem(named: &Path) -> String {
    let inner = match crate::decompress::detect(named) {
        Some(_) => crate::decompress::inner_name(named),
        None => named
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    };
    Path::new(&inner)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The name a patch takes in the folder: the records file's own name with `patch` in it, so `e.jsonl`
/// gives `e.patch.jsonl`. A records file kept packed gives a plain patch rather than a file whose name
/// promises a container it does not hold, and two records files of one name in two folders are two
/// records files, so the second gets `-2` instead of writing over the first.
pub(crate) fn patch_name(named: &Path, used: &mut std::collections::HashSet<String>) -> String {
    let stem = patch_stem(named);
    let mut name = format!("{stem}.patch.jsonl");
    let mut k = 2;
    while !used.insert(name.to_lowercase()) {
        name = format!("{stem}.patch-{k}.jsonl");
        k += 1;
    }
    name
}

/// The records a campaign left behind, as the patch file that would put them right: the key the record
/// is found by, and each field spelled as the newest round that wrote it spelled it. The spelling is
/// kept rather than parsed and written again because a patch is checked against the file byte for byte,
/// and a value that reads alike but is spelled otherwise (`1.5` for `1.50`) would be a finding the next
/// audit makes again. A field the rounds took out of the record is left off, because a patch says what
/// a field should say and never that it should be gone, and a line with nothing left to say is no line
/// at all.
fn patch_line(key_json: &str, fields: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    let inner = key_json.trim().strip_prefix('{')?.strip_suffix('}')?.trim();
    let mut parts: Vec<Vec<u8>> = Vec::new();
    for (name, raw) in fields {
        let raw = raw.as_slice().trim_ascii();
        if raw.is_empty() {
            continue;
        }
        let mut one = serde_json::to_string(name).unwrap_or_default().into_bytes();
        one.extend_from_slice(b":");
        one.extend_from_slice(raw);
        parts.push(one);
    }
    // A patch line of nothing but a key is a line --patch refuses, and it would say nothing anyway.
    if parts.is_empty() {
        return None;
    }
    if !inner.is_empty() {
        parts.insert(0, inner.as_bytes().to_vec());
    }
    let mut line = Vec::from(&b"{"[..]);
    for (at, part) in parts.iter().enumerate() {
        if at > 0 {
            line.push(b',');
        }
        line.extend_from_slice(part);
    }
    line.push(b'}');
    Some(line)
}

/// What [`cut_patch`] wrote about one drifted file, with the two counts that say how much narrower the
/// patch is than the rounds: the fields it held back because an ordinary patch cannot say a field is to
/// go, and the nulls it carries for the run told to read them as taking one out.
pub struct Patch {
    pub at: PathBuf,
    pub records: usize,
    pub held_back: usize,
    pub removals: usize,
}

/// Brings a temporary file to the disk before it is moved onto the file a person opened, which is
/// what makes the move a promise: a renamed file whose bytes were still in the kernel comes back a
/// name with nothing in it after a crash, and a repair that reports the records it wrote reads as
/// the data being there. The writer is taken by value so that nothing can write to the handle after
/// it was synced.
fn sync_temp(
    mut file: std::io::BufWriter<crate::decompress::SpaceGuard<std::fs::File>>,
) -> std::io::Result<()> {
    file.flush()?;
    let guard = file.into_inner().map_err(|e| e.into_error())?;
    let r = guard.inner().sync_all();
    drop(guard);
    r
}

/// The patch a drifted records file needs, written into the folder: one record for each the file
/// disagrees about, saying what the newest round that wrote the field left there, and — when `merge` was
/// asked — taking out the fields the rounds took out by naming each with a null, which is the reading
/// `repair --patches P --merge-patch` gives those bytes. Two counts come back with the file: the fields
/// the patch holds back because an ordinary patch has no way to say them, and the nulls it carries. A
/// record the file no longer holds is beyond any patch, which finds its record by key, so a file whose
/// drift is made of nothing a patch can carry gets no patch file.
pub fn cut_patch(
    dir: &Path,
    state: &crate::repair::FileState,
    wrong: &[String],
    used: &mut std::collections::HashSet<String>,
    force: bool,
    merge: bool,
) -> Result<Option<Patch>, String> {
    let wanted: std::collections::HashSet<&str> = wrong.iter().map(String::as_str).collect();
    let mut lines: Vec<Vec<u8>> = Vec::new();
    let mut mute = 0usize;
    let mut nulls = 0usize;
    for fix in state
        .left
        .iter()
        .filter(|f| wanted.contains(f.key_json.as_str()))
    {
        let mut held: Vec<(String, Vec<u8>)> = Vec::new();
        for (field, value) in &fix.fields {
            match value {
                crate::repair::Value::Set(raw) => held.push((field.clone(), raw.clone())),
                crate::repair::Value::Remove if merge => {
                    held.push((field.clone(), b"null".to_vec()));
                    nulls += 1;
                }
                crate::repair::Value::Remove => mute += 1,
            }
        }
        if let Some(line) = patch_line(&fix.key_json, &held) {
            lines.push(line);
        }
    }
    if lines.is_empty() {
        return Ok(None);
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("“{}”: {e}", display_path(dir)))?;
    let at = dir.join(patch_name(&state.file, used));
    if at.exists() && !force {
        return Err(format!(
            "“{}” is already there, which --force writes over",
            display_path(&at)
        ));
    }
    let temp = crate::save::temp_path_for(&at);
    let wrote = (|| -> Result<(), String> {
        let file = crate::save::create_temp(&temp, &at)
            .map_err(|e| format!("creating “{}”: {e}", display_path(&at)))?;
        // A patch of a big records file is as large as the records it holds, and the temp is
        // written before a byte of the original is replaced.
        let mut file = std::io::BufWriter::new(crate::decompress::guarded(&temp, file));
        for line in &lines {
            file.write_all(line)
                .and_then(|()| file.write_all(b"\n"))
                .map_err(|e| format!("writing “{}”: {e}", display_path(&at)))?;
        }
        sync_temp(file).map_err(|e| format!("writing “{}”: {e}", display_path(&at)))?;
        Ok(())
    })();
    let moved = wrote.and_then(|()| crate::save::finalize(&temp, &at, false));
    // A patch cut short corrects some of the records and reads as the whole of them.
    let _ = std::fs::remove_file(&temp);
    moved.map_err(|e| format!("writing “{}”: {e}", display_path(&at)))?;
    Ok(Some(Patch {
        at,
        records: lines.len(),
        held_back: mute,
        removals: nulls,
    }))
}

/// What asking one records file of a campaign about its rounds came to, which is the finding a report
/// is written from: the file the walk found, whether it still says what its rounds left, whether what
/// it says instead is what the rounds *found* there, and the patch cut from the drift when a folder was
/// named to cut into.
pub struct Recon {
    /// The file as it was found, which is where [`campaign_target`] put it, or None when the records
    /// file is not there at all — a campaign that archived its outputs leaves its ledger behind.
    pub target: Option<PathBuf>,
    /// Why the file could not be asked, which is a different finding from a file that answers
    /// differently: a file this run cannot open is a file this run cannot vouch for.
    pub refused: Option<String>,
    /// What the file says against what its newest round left, once it was read. None when there was no
    /// file to read or it could not be opened.
    pub check: Option<Check>,
    /// Whether the file says what the rounds found there rather than what they left, which is what an
    /// undo leaves. Asked only of a file that drifted, because it means reading the file a second time.
    pub undone: bool,
    /// The patch cut from the drift, absent when no folder was asked for. `Err` says why nothing was
    /// written and `Ok(None)` that the drift is made of nothing a patch carries — a record the file
    /// lost, or the fields an ordinary patch has no way to name.
    pub patch: Option<Result<Option<Patch>, String>>,
}

/// What a walk of a campaign asks of each of its records files: the ledgers the rounds came from, the
/// key their records are found by, and the three rules that decide how much of the finding is named and
/// what a cut patch may do. One value of it serves every file of the campaign, which is why the
/// question is asked through it rather than through eight arguments that a window would rebuild per file.
pub struct ReconAsk<'a> {
    pub ledgers: &'a [PathBuf],
    pub key: &'a [String],
    /// Cut a patch of the drift into this folder, when one was named.
    pub into: Option<&'a Path>,
    /// Write a patch over the one already in the folder of that name.
    pub force: bool,
    /// Say a removed field with a null, which is the patch a merge run reads back as taking it out.
    pub merge: bool,
    /// Name every record that drifted rather than the first few of them.
    pub every: bool,
}

/// Ask one records file of a campaign whether it still says what its newest round left there, cutting
/// the patch that answers the drift into the folder the ask names. Split out of the walk that reports a
/// whole campaign so that a window can ask the files one at a time, with the progress and the cancelling
/// of a task of its own, and so that both readings of a campaign's drift go through the one question
/// rather than through two that may drift apart. `used` holds the patch names the folder has taken, so
/// that two records files of one name get two patches instead of one written over the other.
pub fn reconcile_file(
    state: &FileState,
    ask: &ReconAsk<'_>,
    used: &mut std::collections::HashSet<String>,
) -> Recon {
    let ReconAsk {
        ledgers,
        key,
        into,
        force,
        merge,
        every,
    } = *ask;
    let none = |target: Option<PathBuf>, refused: Option<String>| Recon {
        target,
        refused,
        check: None,
        undone: false,
        patch: None,
    };
    let Some(at) = campaign_target(&state.file, ledgers) else {
        return none(None, None);
    };
    // The ledger is what a round was willing to sign for, so the file is asked the newest value of
    // every field the rounds wrote, under no rule: a run that was told not to add a field never
    // recorded one, so nothing here blames the file for the run's choice.
    let rule = Rule::default();
    let check = match if every {
        verify_every(&at, &state.left, key, rule)
    } else {
        verify(&at, &state.left, key, rule)
    } {
        Ok(check) => check,
        Err(why) => return none(Some(at), Some(why)),
    };
    if check.is_ok() {
        return Recon {
            target: Some(at),
            refused: None,
            check: Some(check),
            undone: false,
            patch: None,
        };
    }
    // A file that says what the oldest round found rather than what the newest left is a campaign
    // someone undid, which is a different finding from a value nobody wrote: knowing which of the two
    // it is decides whether the rounds need rerunning or the ledger needs trusting.
    let undone = !state.before.is_empty()
        && verify(&at, &state.before, key, rule).is_ok_and(|earlier| earlier.is_ok());
    // Asked for, the drift comes with its correction: the newest value of every field of every drifting
    // record, in the shape a patch takes, so a file whose edits were thrown away can be put back
    // without reading the ledger by hand.
    let patch = into.map(|dir| cut_patch(dir, state, &check.wrong, used, force, merge));
    Recon {
        target: Some(at),
        refused: None,
        check: Some(check),
        undone,
        patch,
    }
}

/// The rounds several ledgers describe, oldest first and checked against each other, which is what
/// both reverting a campaign and merging its ledgers need. Ledgers written with different key
/// fields cannot be undone together, because no single match would find the records both rounds
/// moved; ledgers about different files can, since each file's entries are folded on their own.
fn rounds(ledgers: &[PathBuf]) -> Result<Vec<Round>, String> {
    let mut rounds = Vec::new();
    for (n, one) in ledgers.iter().enumerate() {
        let round = read_ledger(one)?;
        rounds.push((round_key(round.stamp, one, n), n, round));
    }
    rounds.sort_by_key(|(order, _, _)| *order);
    let Some(lead) = rounds.first().map(|(_, _, round)| round) else {
        return Ok(Vec::new());
    };
    // The rounds of a campaign may well speak of several records files, since the ledger is the one
    // a person chose rather than the one a file owns; what no two rounds may disagree about is the
    // key, because a revert finds the records of every round with one list of fields.
    for (_, _, round) in rounds.iter().skip(1) {
        if round.rows.key != lead.rows.key {
            return Err(other_key(&round.rows.file, &lead.rows.file));
        }
    }
    Ok(rounds.into_iter().map(|(_, _, round)| round).collect())
}

/// Where a ledger takes its place among a campaign's rounds: oldest round first, and a tie keeps the
/// order the files were named in, because nothing on disk says which of two ledgers written at the
/// same instant came first. The stamp the entries carry says when a round was written, and the file's
/// own timestamp breaks a tie, which is what a campaign needs when two rounds land in the same tick.
/// A ledger that cannot say either way is taken as the newest round.
fn round_key(stamp: Option<u64>, ledger: &Path, at: usize) -> (u64, u64, usize) {
    (
        stamp.unwrap_or(u64::MAX),
        file_time(ledger).unwrap_or(u64::MAX),
        at,
    )
}

/// What is said when two ledgers cannot be read as one campaign's rounds, which both a revert and a
/// browser of the entries has to agree on, since both refuse to mix them.
fn other_key(have: &Path, want: &Path) -> String {
    format!(
        "“{}” was written with another key than “{}”, so neither one's records can be found by both",
        have.display(),
        want.display()
    )
}

/// What [`merge_ledgers`] wrote: the round the ledgers add up to, counted from the entries they
/// held, so a campaign can see that one file says everything its rounds said before they are
/// archived.
#[derive(Debug)]
pub struct Merged {
    pub records: u64,
    pub changes: u64,
    /// Records more than one round spoke about, which the merged file holds as a single entry.
    pub folded: u64,
    /// Folded records whose entries named different entry points.
    pub cross_origin: u64,
    pub key: Vec<String>,
    pub target: Option<PathBuf>,
    /// Every records file the merged entries name, in the order the rounds first spoke of them. One
    /// campaign ledger can hold the rounds of a folder of files, so an undo writes one of them.
    pub files: Vec<PathBuf>,
    pub first_at: Option<u64>,
    pub last_at: Option<u64>,
    /// The ledgers it was folded from, oldest round first.
    pub from: Vec<PathBuf>,
}

/// Whether two names reach one file, which is how a pattern and the plain name of the same file
/// differ. A file that cannot be looked up is compared by its name.
pub(crate) fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Folds a campaign's ledgers into one ledger written to `out`, so the round files can be archived
/// once a single file puts the records back. The merged entry for a record holds what the oldest
/// round found there and what the newest round left there, which is the pair an undo of the whole
/// campaign writes back and a verify of its last round expects; the result is an ordinary ledger, so
/// `--revert` and [`audit`] read it without knowing it was merged. Nothing is decided by the order
/// the files were named in, and the rounds themselves are left alone. Like a repair, the file is
/// built beside its name and moved onto it at the end: a merge that cannot finish leaves whatever
/// `out` held standing, because a ledger cut short would answer for only part of a campaign.
pub fn merge_ledgers(ledgers: &[PathBuf], out: &Path, force: bool) -> Result<Merged, String> {
    // The same file by another name is still the same file: a campaign that merges `*.jsonl` into
    // one of the files the pattern matched would lose the rounds that file holds.
    if ledgers.iter().any(|one| same_file(one, out)) {
        return Err(format!(
            "“{}” is one of the ledgers being merged, which would lose the rounds it has already recorded",
            out.display()
        ));
    }
    if let Ok(md) = std::fs::metadata(out) {
        if md.len() > 0 && !force {
            return Err(format!(
                "“{}” already holds {} bytes, which merging would lose; pass --force to write over it",
                out.display(),
                md.len()
            ));
        }
    }
    let rounds = rounds(ledgers)?;
    // The merged entries are folded per file, not per key alone: the record `{"id":1}` of one records
    // file and of another are two records, and one entry standing for both would make a revert of
    // either write the other's old values.
    let mut homes: Vec<PathBuf> = Vec::new();
    let mut seen = Seen::default();
    let mut cells: Vec<Cell> = Vec::new();
    let mut index: BTreeMap<(Option<PathBuf>, Vec<String>), usize> = BTreeMap::new();
    let mut folded = 0u64;
    for round in &rounds {
        for cell in &round.rows.cells {
            let home = cell.target.as_ref().map(|want| {
                let at = seen.at(Some(want));
                if at == homes.len() {
                    homes.push(want.clone());
                }
                homes[at].clone()
            });
            let want = (home, cell.tokens.clone());
            let Some(&i) = index.get(&want) else {
                index.insert(want, cells.len());
                cells.push(cell.clone());
                continue;
            };
            let old = &mut cells[i];
            for want in &cell.changes {
                match old.changes.iter_mut().find(|have| have.field == want.field) {
                    // The oldest round is what an undo returns to, so its `before` and its verdict
                    // about whether the field was there at all stay; the newest round is what the
                    // file says now, which is what a verify after the merge expects to find.
                    Some(have) => {
                        have.after.clone_from(&want.after);
                        have.gone = want.gone;
                    }
                    None => old.changes.push(want.clone()),
                }
            }
            if old.at.is_none() {
                old.at = cell.at;
            }
            if old.history.is_empty() {
                old.history.push(FoldMark::of(old));
            }
            if cell.history.is_empty() {
                old.history.push(FoldMark::of(cell));
            } else {
                old.history.extend(cell.history.iter().cloned());
            }
            if cell.origin.is_some() {
                old.origin.clone_from(&cell.origin);
            }
            if cell.actor.is_some() {
                old.actor.clone_from(&cell.actor);
            }
            if cell.confirmed.is_some() {
                old.confirmed = cell.confirmed;
            }
            folded += 1;
        }
    }
    // A folded entry whose rounds came through different entry points: both origins stay in its
    // history, so the report counts each record once rather than each fold that met a new origin.
    let cross_origin = cells
        .iter()
        .filter(|cell| {
            let origins: BTreeSet<&str> = cell
                .history
                .iter()
                .filter_map(|mark| mark.origin.as_deref())
                .collect();
            origins.len() > 1
        })
        .count() as u64;
    let target = rounds.iter().find_map(|r| r.rows.target.clone());
    let key = rounds
        .first()
        .map(|r| r.rows.key.clone())
        .unwrap_or_default();
    let first_at = rounds.iter().filter_map(|r| r.rows.first_at).min();
    let last_at = rounds.iter().filter_map(|r| r.rows.last_at).max();
    let temp = crate::save::temp_path_for(out);
    let wrote = (|| -> Result<(), String> {
        // A merged ledger named as a packed file is written packed, which is how the rounds of a
        // finished campaign get archived; nothing appends to it afterwards, which is what a ledger
        // written plain is for.
        let file = crate::save::create_temp(&temp, out)
            .map_err(|e| format!("creating “{}”: {e}", display_path(out)))?;
        let mut file = crate::decompress::Packer::new(
            std::io::BufWriter::new(crate::decompress::guarded(&temp, file)),
            crate::decompress::target_kind(out),
        )
        .map_err(|e| format!("creating “{}”: {e}", display_path(out)))?;
        for cell in &cells {
            writeln!(file, "{}", merged_line(target.as_deref(), cell))
                .map_err(|e| format!("writing “{}”: {e}", display_path(out)))?;
        }
        file.flush()
            .map_err(|e| format!("writing “{}”: {e}", display_path(out)))?;
        let file = file
            .finish()
            .map_err(|e| format!("writing “{}”: {e}", display_path(out)))?;
        sync_temp(file).map_err(|e| format!("writing “{}”: {e}", display_path(out)))
    })();
    let moved = wrote.and_then(|()| crate::save::finalize(&temp, out, false));
    // A merge that stopped has no business leaving a half-written file behind it.
    let _ = std::fs::remove_file(&temp);
    moved.map_err(|e| format!("writing “{}”: {e}", out.display()))?;
    Ok(Merged {
        records: cells.len() as u64,
        changes: cells.iter().map(|c| c.changes.len() as u64).sum(),
        folded,
        cross_origin,
        key,
        target,
        files: homes,
        first_at,
        last_at,
        from: rounds.iter().map(|r| r.rows.file.clone()).collect(),
    })
}

/// One merged entry, in the shape [`ledger_line`] writes, so a ledger built from several rounds
/// reads back like one a single repair wrote. Each entry keeps the file its own round named, since a
/// campaign's merged ledger speaks for more than one records file; `target` stands for the entries
/// that named none. A record whose rounds carried no time is entered without one, which is what
/// leaves its date to the file.
fn merged_line(target: Option<&Path>, cell: &Cell) -> String {
    let where_ = cell.target.as_deref().or(target);
    let value = |raw: &Option<Vec<u8>>| match raw {
        Some(v) => String::from_utf8_lossy(v).into_owned(),
        None => "null".into(),
    };
    let mut changes = String::new();
    for (i, c) in cell.changes.iter().enumerate() {
        if i > 0 {
            changes.push(',');
        }
        let after = match (c.gone, &c.after) {
            (true, _) => "\"!\"".to_string(),
            (false, Some(v)) => String::from_utf8_lossy(v).into_owned(),
            (false, None) => "null".into(),
        };
        changes.push_str(&format!(
            "{{\"field\":{},\"before\":{},\"after\":{after},\"added\":{},\"gone\":{}}}",
            name(&c.field),
            value(&c.before),
            c.added,
            c.gone
        ));
    }
    let mut out = String::from("{");
    if let Some(ms) = cell.at {
        out.push_str(&format!("\"at\":{ms},"));
    }
    if let Some(where_) = where_ {
        out.push_str(&format!(
            "\"file\":{},",
            name(&where_.display().to_string())
        ));
    }
    let mut out = format!(
        "{}\"line\":{},\"key\":{},\"changes\":[{changes}]",
        out, cell.line, cell.key_json
    );
    if let Some(origin) = &cell.origin {
        out.push_str(&format!(",\"origin\":{}", name(origin)));
    }
    if let Some(actor) = &cell.actor {
        out.push_str(&format!(",\"actor\":{}", name(actor)));
    }
    if let Some(confirmed) = cell.confirmed {
        out.push_str(&format!(",\"confirmed\":{confirmed}"));
    }
    if !cell.history.is_empty() {
        let new_shape = cell
            .history
            .iter()
            .any(|m| m.origin.is_some() || m.actor.is_some() || m.confirmed.is_some());
        if new_shape {
            let strings = |pick: fn(&FoldMark) -> Option<String>| -> Option<Vec<Option<String>>> {
                let mut any = false;
                let values: Vec<Option<String>> = cell
                    .history
                    .iter()
                    .map(|m| {
                        let v = pick(m);
                        any |= v.is_some();
                        v
                    })
                    .collect();
                any.then_some(values)
            };
            if let Some(origins) = strings(|m| m.origin.clone()) {
                out.push_str(",\"origins\":[");
                for (i, value) in origins.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    match value {
                        Some(v) => out.push_str(&name(v)),
                        None => out.push_str("null"),
                    }
                }
                out.push(']');
            }
            if let Some(actors) = strings(|m| m.actor.clone()) {
                out.push_str(",\"actors\":[");
                for (i, value) in actors.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    match value {
                        Some(v) => out.push_str(&name(v)),
                        None => out.push_str("null"),
                    }
                }
                out.push(']');
            }
            if cell.history.iter().any(|m| m.confirmed.is_some()) {
                out.push_str(",\"proofs\":[");
                for (i, m) in cell.history.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    match m.confirmed {
                        Some(v) => out.push_str(if v { "true" } else { "false" }),
                        None => out.push_str("null"),
                    }
                }
                out.push(']');
            }
            if cell.history.iter().any(|m| m.at.is_some()) {
                out.push_str(",\"times\":[");
                for (i, m) in cell.history.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    match m.at {
                        Some(v) => out.push_str(&v.to_string()),
                        None => out.push_str("null"),
                    }
                }
                out.push(']');
            }
        }
    }
    out.push('}');
    out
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
    /// Every records file the entries name. A campaign that keeps its rounds in the ledger it chose,
    /// rather than in one each file owns, has an audit that speaks for more than the first of them.
    pub files: Vec<PathBuf>,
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

/// One field in one ledger entry: the text the file held before and after it, as the ledger wrote
/// it, with the two ways a change can come about.
#[derive(Clone)]
struct Change {
    field: String,
    /// What was there, or None when the entry recorded nothing.
    before: Option<Vec<u8>>,
    /// What was written, or None when the entry recorded nothing.
    after: Option<Vec<u8>>,
    /// The field was not in the record before this entry wrote it, so an undo takes it out again.
    added: bool,
    /// The entry took the field out of the record.
    gone: bool,
}

/// One entry's attribution and proof, kept when two rounds are folded into one merged entry.
#[derive(Clone, Default)]
struct FoldMark {
    at: Option<u64>,
    origin: Option<String>,
    actor: Option<String>,
    confirmed: Option<bool>,
}

impl FoldMark {
    fn of(cell: &Cell) -> FoldMark {
        FoldMark {
            at: cell.at,
            origin: cell.origin.clone(),
            actor: cell.actor.clone(),
            confirmed: cell.confirmed,
        }
    }
}

/// One ledger entry: the record it speaks for and what it says happened to it.
#[derive(Clone)]
struct Cell {
    /// The line of the records file the entry recorded, or its own place in the ledger when the
    /// entry did not say. Only messages read it, so a merged ledger may name a line no round held.
    line: u64,
    /// When the entry was written, which is how the rounds of a campaign know their order.
    at: Option<u64>,
    /// The record's key as JSON text, which is what an undo matches on.
    key_json: String,
    tokens: Vec<String>,
    /// The file the entry says it recorded, which is how one ledger can hold the rounds of a folder
    /// of records files without their records being read as each other's.
    target: Option<PathBuf>,
    /// Where the entry was read: the ledger it came from and its line there.
    ledger: PathBuf,
    entry_line: u64,
    changes: Vec<Change>,
    /// Entry point, caller label and read-back result, absent on entries written before they existed.
    origin: Option<String>,
    actor: Option<String>,
    confirmed: Option<bool>,
    /// Per-entry marks kept when a merge folded several rounds into this one.
    history: Vec<FoldMark>,
}

/// Reads the arrays a merged entry keeps for its folded rounds, so merging a merged ledger again
/// does not lose the per-entry origin, time or proof status it carries.
fn folded_marks(
    origins: Option<&[u8]>,
    actors: Option<&[u8]>,
    proofs: Option<&[u8]>,
    times: Option<&[u8]>,
) -> Result<Vec<FoldMark>, &'static str> {
    let parse = |raw: Option<&[u8]>| -> Result<Option<Vec<serde_json::Value>>, &'static str> {
        let Some(raw) = raw else { return Ok(None) };
        let value: serde_json::Value = serde_json::from_slice(raw.trim_ascii())
            .map_err(|_| "holds folded fields that are not JSON arrays")?;
        match value {
            serde_json::Value::Null => Ok(None),
            serde_json::Value::Array(items) => Ok(Some(items)),
            _ => Err("holds folded fields that are not JSON arrays"),
        }
    };
    let origins = parse(origins)?;
    let actors = parse(actors)?;
    let proofs = parse(proofs)?;
    let times = parse(times)?;
    let len = [&origins, &actors, &proofs, &times]
        .into_iter()
        .filter_map(|a| a.as_ref().map(Vec::len))
        .next();
    let Some(len) = len else {
        return Ok(Vec::new());
    };
    for array in [&origins, &actors, &proofs, &times].into_iter().flatten() {
        if array.len() != len {
            return Err("holds folded fields of different lengths");
        }
    }
    let text = |array: &Option<Vec<serde_json::Value>>,
                i: usize|
     -> Result<Option<String>, &'static str> {
        match array.as_ref().map(|a| &a[i]) {
            None | Some(serde_json::Value::Null) => Ok(None),
            Some(serde_json::Value::String(s)) => Ok(Some(s.clone())),
            Some(_) => Err("holds folded fields with an unexpected type"),
        }
    };
    let mut out = Vec::with_capacity(len);
    for i in 0..len {
        let confirmed = match proofs.as_ref().map(|a| &a[i]) {
            None | Some(serde_json::Value::Null) => None,
            Some(serde_json::Value::Bool(b)) => Some(*b),
            Some(_) => return Err("holds folded fields with an unexpected type"),
        };
        let at = match times.as_ref().map(|a| &a[i]) {
            None | Some(serde_json::Value::Null) => None,
            Some(v) => match v.as_u64() {
                Some(ms) => Some(ms),
                None => return Err("holds folded fields with an unexpected type"),
            },
        };
        out.push(FoldMark {
            at,
            origin: text(&origins, i)?,
            actor: text(&actors, i)?,
            confirmed,
        });
    }
    Ok(out)
}

/// What one ledger holds, read before deciding whether it can be applied: the entries that could
/// be used, apart from the lines that could not be read at all. [`audit`] turns this into counts,
/// [`walked`] folds it into the corrections of an undo and [`Rounds::read`] gathers several ledgers
/// into the campaign they add up to, so a campaign inspects, reverts and merges its rounds with one
/// reader that agrees about what an entry says.
struct Rows {
    file: PathBuf,
    cells: Vec<Cell>,
    /// The lines that hold an entry, empty lines aside, usable or not.
    entries: u64,
    /// The lines an undo would refuse, with what each one lacks.
    refused: Vec<String>,
    key: Vec<String>,
    target: Option<PathBuf>,
    /// Every records file the entries named, each spelled once, in the order the ledger spoke of them.
    targets: Vec<PathBuf>,
    first_at: Option<u64>,
    last_at: Option<u64>,
}

/// Reads a ledger line by line, handing every readable entry to `keep` and stopping when it says no.
/// A line that is not an entry, or that holds no key or no change, is reported rather than fatal: a
/// campaign wants to know what a round holds even when its file was truncated, and only the undo
/// itself refuses to go on. The second value says the walk ended before the file did.
fn walk(ledger: &Path, mut keep: impl FnMut(Cell) -> bool) -> Result<(Rows, bool), String> {
    let mut file = lines(ledger)?;
    let mut out = Rows {
        file: ledger.to_path_buf(),
        cells: Vec::new(),
        entries: 0,
        refused: Vec::new(),
        key: Vec::new(),
        target: None,
        targets: Vec::new(),
        first_at: None,
        last_at: None,
    };
    let mut line = Vec::new();
    // Each records file the entries name, once, however many ways the rounds spelled it, so that the
    // `targets` list below grows with the files rather than with the entries about them.
    let mut files = Seen::default();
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
        let time = |what: &[u8]| -> Option<u64> {
            String::from_utf8_lossy(what).trim_ascii().parse().ok()
        };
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
        let stamped = field("at").and_then(time);
        if let Some(ms) = stamped {
            out.first_at = Some(out.first_at.map_or(ms, |f| f.min(ms)));
            out.last_at = Some(out.last_at.map_or(ms, |l| l.max(ms)));
        }
        let named = field("file")
            .filter(|v| !v.trim_ascii().is_empty())
            .map(|v| PathBuf::from(unescape(v)))
            // One records file holds one name in this read, however differently the rounds of a
            // campaign spelled it: the entries of `/data/rec.jsonl` and of the bare name it was given
            // are one file's records, and folding them apart would lose half of an undo.
            .map(|want| {
                let at = files.at(Some(&want));
                if at == out.targets.len() {
                    out.targets.push(want.clone());
                }
                out.targets[at].clone()
            });
        if out.target.is_none() {
            out.target = named.clone();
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
        let mut held: Vec<Change> = Vec::new();
        let mut rough = false;
        for cell in object_entries(changes) {
            let Some(entry) = object_fields(cell) else {
                out.refused
                    .push(oops("holds a change entry that is not an object"));
                rough = true;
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
            held.push(Change {
                field: unescape(raw),
                before: value("before").map(<[u8]>::to_vec),
                after: value("after").map(<[u8]>::to_vec),
                added,
                gone,
            });
        }
        if held.is_empty() {
            if !rough {
                out.refused.push(oops("holds no changes"));
            }
            continue;
        }
        let tokens: Vec<String> = names
            .iter()
            .map(|n| {
                let (_, r) = key_fields.iter().find(|(k, _)| k == n).expect("just read");
                token(&raw_key[r.clone()])
            })
            .collect();
        let optional_text = |want: &str| -> Result<Option<String>, ()> {
            match field(want).map(|v| v.trim_ascii()) {
                None | Some(b"null") => Ok(None),
                Some(v) if v.first() == Some(&b'"') => Ok(Some(unescape(v))),
                Some(_) => Err(()),
            }
        };
        let Ok(origin) = optional_text("origin") else {
            out.refused
                .push(oops("holds an origin that is not a string"));
            continue;
        };
        let Ok(actor) = optional_text("actor") else {
            out.refused
                .push(oops("holds an actor that is not a string"));
            continue;
        };
        let confirmed = match field("confirmed").map(|v| v.trim_ascii()) {
            None | Some(b"null") => None,
            Some(b"true") => Some(true),
            Some(b"false") => Some(false),
            Some(_) => {
                out.refused
                    .push(oops("holds a confirmed that is not a boolean"));
                continue;
            }
        };
        let history = match folded_marks(
            field("origins"),
            field("actors"),
            field("proofs"),
            field("times"),
        ) {
            Ok(h) => h,
            Err(what) => {
                out.refused.push(oops(what));
                continue;
            }
        };
        if !keep(Cell {
            line: field("line").and_then(time).unwrap_or(at),
            at: stamped,
            key_json: String::from_utf8_lossy(raw_key).into_owned(),
            tokens,
            target: named,
            ledger: ledger.to_path_buf(),
            entry_line: at,
            changes: held,
            origin,
            actor,
            confirmed,
            history,
        }) {
            return Ok((out, true));
        }
    }
    Ok((out, false))
}

/// Everything one ledger holds, with its entries kept. This is what an undo, an audit and a merge
/// need, and what [`for_each_entry`] does without: a browser of a campaign's rounds is asked about a
/// screenful of them, not about all of them.
fn rows(ledger: &Path) -> Result<Rows, String> {
    let mut held: Vec<Cell> = Vec::new();
    let (mut out, _) = walk(ledger, |cell| {
        held.push(cell);
        true
    })?;
    out.cells = held;
    Ok(out)
}

/// One field one ledger entry says it changed, with the two ways a change comes about: the record had
/// no such field before this entry (`added`), or the entry took the field out (`gone`). The values are
/// the text the ledger wrote for them, so a browser shows what a round recorded rather than a reading
/// put on top of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerChange {
    pub field: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub added: bool,
    pub gone: bool,
    /// The later entry that changed the same field of the same record again, when one exists.
    pub superseded_by: Option<LedgerSource>,
}

/// Where a ledger row came from: the ledger file and the entry's line within it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerSource {
    pub round: usize,
    pub ledger: PathBuf,
    pub line: u64,
}

/// One ledger entry as a browser of the rounds reads it: the record it speaks for and what it says
/// happened to that record. `round` is where the ledger that wrote it stands among the campaign's
/// rounds, oldest first, which is the only place a round number comes from, since a ledger line names
/// no round of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LedgerEntry {
    pub round: usize,
    pub line: u64,
    /// The ledger file this entry was read from and its line within it.
    pub ledger: PathBuf,
    pub entry_line: u64,
    pub at: Option<u64>,
    /// The record's key as the ledger wrote it, which is what a later write matches the record with.
    pub key: String,
    /// The records file the entry names, absent when it names none.
    pub file: Option<PathBuf>,
    pub changes: Vec<LedgerChange>,
    /// Entry point and caller label, absent on entries written before they existed.
    pub origin: Option<String>,
    pub actor: Option<String>,
    /// Whether the round's staged read-back agreed, absent on older entries.
    pub confirmed: Option<bool>,
}

impl LedgerEntry {
    /// The entry a browser is shown, made from the entry the ledger was read into. `last` maps each
    /// record field to the last entry that touched it, so an earlier row says which later round
    /// superseded it for that field.
    fn read(
        round: usize,
        cell: Cell,
        group: usize,
        last: &HashMap<(usize, Vec<String>, String), (usize, u64)>,
        meta: &[Meta],
    ) -> LedgerEntry {
        let tokens = cell.tokens;
        let entry_line = cell.entry_line;
        let changes = cell
            .changes
            .into_iter()
            .map(|c| {
                let key = (group, tokens.clone(), c.field.clone());
                let superseded_by = last.get(&key).and_then(|&(r, l)| {
                    if (r, l) == (round, entry_line) {
                        None
                    } else {
                        Some(LedgerSource {
                            round: r,
                            ledger: meta[r].rows.file.clone(),
                            line: l,
                        })
                    }
                });
                LedgerChange {
                    field: c.field,
                    before: c.before.map(|v| String::from_utf8_lossy(&v).into_owned()),
                    after: c.after.map(|v| String::from_utf8_lossy(&v).into_owned()),
                    added: c.added,
                    gone: c.gone,
                    superseded_by,
                }
            })
            .collect();
        LedgerEntry {
            round,
            line: cell.line,
            ledger: cell.ledger,
            entry_line,
            at: cell.at,
            key: cell.key_json,
            file: cell.target,
            changes,
            origin: cell.origin,
            actor: cell.actor,
            confirmed: cell.confirmed,
        }
    }
}

/// What a walk over a campaign's ledgers counted, whether or not every entry was asked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryWalk {
    /// Lines holding an entry, blank lines aside, readable or not.
    pub entries: u64,
    /// The entries handed over before the walk ended.
    pub shown: u64,
    /// Whether the entries ran out before the ledgers did, which is what a window with a bounded
    /// list needs in order to say "showing 200 of 40,000" rather than "these are all of them".
    pub stopped: bool,
    /// The lines that could not be read, each named with the ledger it came from.
    pub refused: Vec<String>,
    /// The key fields the rounds agree on, which is what an undo finds the records with.
    pub key: Vec<String>,
    /// Every records file the entries named, each spelled once, in the order they were first named.
    pub files: Vec<PathBuf>,
    /// The times of the earliest and latest entry the ledgers carry.
    pub first_at: Option<u64>,
    pub last_at: Option<u64>,
}

/// One ledger read for what it says about itself: the counts its lines carry, and the place those
/// facts give it among the campaign's rounds.
struct Meta {
    order: (u64, u64, usize),
    rows: Rows,
    /// The last line of this ledger that touched each record field, keyed by the records file group.
    marks: HashMap<(usize, Vec<String>, String), u64>,
}

/// Read a campaign's ledgers entry by entry, oldest round first, without holding the entries: a
/// browser asks for a screenful of a campaign's rounds and stops, and a campaign whose rounds are
/// counted in the hundreds of thousands has no other shape it can be shown in. `keep` says whether to
/// go on. The counts come back either way.
///
/// The order the rounds take is read before their entries are, from what each ledger says about
/// itself, which is the same rule [`rounds`] sorts a revert by: a window must not say that the round
/// which wrote a value is a different one from the round the undo puts back. That costs reading the
/// bytes twice, since the earliest stamp a ledger holds is a fact about all of its entries rather
/// than about its first line, and a second read is the cheaper wrong to make. The same agreement a
/// revert asks for is refused here too: ledgers written with different key fields cannot be one
/// campaign. Only the ledgers are opened, and nothing is written.
pub fn for_each_entry(
    ledgers: &[PathBuf],
    watch: &Watch,
    mut keep: impl FnMut(&LedgerEntry) -> bool,
) -> Result<EntryWalk, String> {
    let mut out = EntryWalk::default();
    if ledgers.is_empty() {
        return Ok(out);
    }
    // Each ledger read once for what it says about itself, holding nothing of its entries: the
    // counts and the order come from this read, and the entries themselves from the next one.
    let mut meta: Vec<Meta> = Vec::new();
    // Groups spellings of one records file together once for both reads, so a supersession found in
    // the first pass names the same file in the second.
    let mut groups = Seen::default();
    for (n, one) in ledgers.iter().enumerate() {
        if watch.stopped() {
            return Err("cancelled".into());
        }
        // A ledger is read once for its counts and the last line of each field, and its entries are
        // read again below to stream them: a browser stops early and still knows every count.
        let mut marks: HashMap<(usize, Vec<String>, String), u64> = HashMap::new();
        let (got, _) = walk(one, |cell| {
            let group = groups.at(cell.target.as_deref());
            for change in &cell.changes {
                marks.insert(
                    (group, cell.tokens.clone(), change.field.clone()),
                    cell.entry_line,
                );
            }
            true
        })?;
        if got.key.is_empty() {
            return Err(nothing_to_undo(one));
        }
        if let Some(lead) = meta.first() {
            if got.key != lead.rows.key {
                return Err(other_key(&got.file, &lead.rows.file));
            }
        }
        meta.push(Meta {
            order: round_key(got.first_at, one, n),
            rows: got,
            marks,
        });
    }
    meta.sort_by_key(|m| m.order);
    out.key
        .clone_from(&meta.first().expect("a ledger that says its key").rows.key);
    let mut last: HashMap<(usize, Vec<String>, String), (usize, u64)> = HashMap::new();
    for (round, one) in meta.iter().enumerate() {
        for (key, line) in &one.marks {
            last.insert(key.clone(), (round, *line));
        }
    }
    // One records file is one row however many ways its rounds spelled it, which is the folding
    // `Rounds::read` does for the same reason.
    let mut seen = Seen::default();
    for Meta { rows: got, .. } in meta.iter() {
        out.entries += got.entries;
        let named = got.file.display().to_string();
        out.refused
            .extend(got.refused.iter().map(|line| format!("“{named}” {line}")));
        out.first_at = match (out.first_at, got.first_at) {
            (Some(have), Some(want)) => Some(have.min(want)),
            (None, want) => want,
            (have, None) => have,
        };
        out.last_at = match (out.last_at, got.last_at) {
            (Some(have), Some(want)) => Some(have.max(want)),
            (None, want) => want,
            (have, None) => have,
        };
        for want in got.targets.iter() {
            let at = seen.at(Some(want));
            if at == out.files.len() {
                out.files.push(want.to_path_buf());
            }
        }
    }
    // The rounds stream in the order just settled on, so a window's round numbers and an undo's are
    // the same count of the same files.
    for (round, Meta { rows: got, .. }) in meta.iter().enumerate() {
        let ledger = got.file.clone();
        let mut cut = false;
        let (_, early) = walk(&ledger, |cell| {
            if watch.stopped() {
                cut = true;
                return false;
            }
            let group = groups.at(cell.target.as_deref());
            let entry = LedgerEntry::read(round, cell, group, &last, &meta);
            out.shown += 1;
            keep(&entry)
        })?;
        if cut {
            return Err("cancelled".into());
        }
        if early {
            out.stopped = true;
            break;
        }
    }
    Ok(out)
}

/// How one recorded field stands against the file as it is now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReconStatus {
    /// The file still says what this entry left for the field.
    StillMatching,
    /// A later round changed the same field of the same record, so this entry no longer owns it.
    Superseded,
    /// The file says something else for the field, or the record is gone.
    Drifted,
    /// The entry names a file that cannot be found, or names none at all.
    MissingTarget,
}

impl ReconStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            ReconStatus::StillMatching => "still matching",
            ReconStatus::Superseded => "superseded",
            ReconStatus::Drifted => "drifted",
            ReconStatus::MissingTarget => "missing target",
        }
    }
}

/// One entry's field in a reconciliation, with the ledger source it was read from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReconRow {
    pub ledger: PathBuf,
    pub entry_line: u64,
    pub round: usize,
    /// The record's line in the records file when the round was written.
    pub line: u64,
    pub key: String,
    pub file: Option<PathBuf>,
    pub field: String,
    pub status: ReconStatus,
    /// What the entry left the field saying; `None` means the field was taken out or absent.
    pub expected: Option<String>,
    /// What the file says for the field now; `None` means absent or no record.
    pub observed: Option<String>,
    pub reason: String,
    /// The later entry that superseded this one, when one did.
    pub superseded_by: Option<LedgerSource>,
}

/// What a reconciliation over one ledger or a campaign's rounds came to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    pub entries: u64,
    pub still_matching: u64,
    pub superseded: u64,
    pub drifted: u64,
    pub missing_targets: u64,
    /// Records files the walk saw, each named once in the order the rounds first named them.
    pub files: Vec<PathBuf>,
    pub rows: Vec<ReconRow>,
}

type FieldValues = HashMap<String, Vec<String>>;
type RecordFields = HashMap<Vec<String>, FieldValues>;

/// The fields of one records file as they stand now, keyed by the record's key tokens.
fn current_fields(path: &Path, key: &[String]) -> Result<RecordFields, String> {
    let mut file = lines(path)?;
    let mut line = Vec::new();
    let mut out: RecordFields = HashMap::new();
    loop {
        line.clear();
        if read_line(&mut file, path, &mut line)? == 0 {
            break;
        }
        let (_, text, _) = parts(&line);
        if text.trim_ascii().is_empty() {
            continue;
        }
        let Some(fields) = object_fields(text) else {
            continue;
        };
        let Some(tokens) = key_of(&fields, text, key) else {
            continue;
        };
        let record = out.entry(tokens).or_default();
        for (name, range) in fields {
            let raw = String::from_utf8_lossy(&text[range])
                .trim_ascii()
                .to_string();
            record.entry(name).or_default().push(raw);
        }
    }
    Ok(out)
}

/// Compares each recorded entry against the files as they are now. The order is the one an undo
/// walks — oldest `at` first, ties in the order the rounds were named, entries in ledger order — so a
/// reconciliation and a revert never disagree about which round came first. A missing file is reported
/// against every entry that named it and the walk goes on over the other files.
pub fn reconcile_entries(ledgers: &[PathBuf]) -> Result<Reconciled, String> {
    let rounds = rounds(ledgers)?;
    let mut out = Reconciled::default();
    if rounds.is_empty() {
        return Ok(out);
    }
    let key = rounds[0].rows.key.clone();
    let mut seen_files = Seen::default();
    let mut groups = Seen::default();
    let mut last: HashMap<(usize, Vec<String>, String), (usize, u64)> = HashMap::new();
    for (round, one) in rounds.iter().enumerate() {
        for cell in &one.rows.cells {
            if let Some(named) = &cell.target {
                let at = seen_files.at(Some(named));
                if at == out.files.len() {
                    out.files.push(named.clone());
                }
            }
            let group = groups.at(cell.target.as_deref());
            out.entries += 1;
            for change in &cell.changes {
                last.insert(
                    (group, cell.tokens.clone(), change.field.clone()),
                    (round, cell.entry_line),
                );
            }
        }
    }
    let mut snaps: HashMap<PathBuf, RecordFields> = HashMap::new();
    for (round, one) in rounds.iter().enumerate() {
        for cell in &one.rows.cells {
            let group = groups.at(cell.target.as_deref());
            let resolved = cell.target.as_ref().and_then(|named| {
                if named.exists() {
                    return Some(named.clone());
                }
                let base = named.file_name()?;
                rounds.iter().find_map(|round| {
                    round
                        .rows
                        .file
                        .parent()
                        .filter(|dir| !dir.as_os_str().is_empty())
                        .map(|dir| dir.join(base))
                        .filter(|beside| beside.exists())
                })
            });
            let snap_key = resolved
                .as_ref()
                .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()));
            if let (Some(path), Some(key_path)) = (&resolved, &snap_key) {
                if !snaps.contains_key(key_path) {
                    let got = current_fields(path, &key)?;
                    snaps.insert(key_path.clone(), got);
                }
            }
            for change in &cell.changes {
                let tuple = (group, cell.tokens.clone(), change.field.clone());
                let superseded = last.get(&tuple).and_then(|&(r, l)| {
                    if (r, l) == (round, cell.entry_line) {
                        None
                    } else {
                        Some(LedgerSource {
                            round: r,
                            ledger: rounds[r].rows.file.clone(),
                            line: l,
                        })
                    }
                });
                let expected = if change.gone {
                    None
                } else {
                    change
                        .after
                        .as_ref()
                        .map(|v| String::from_utf8_lossy(v).trim_ascii().to_string())
                };
                let mut observed: Option<String> = None;
                let reason: String;
                let status = if resolved.is_none() {
                    reason = match &cell.target {
                        Some(named) => {
                            format!("the target file {} is missing", display_path(named))
                        }
                        None => "the entry names no target file".to_string(),
                    };
                    ReconStatus::MissingTarget
                } else if let Some(by) = &superseded {
                    reason = format!(
                        "superseded by round {} at {} line {}",
                        by.round,
                        display_path(&by.ledger),
                        by.line
                    );
                    ReconStatus::Superseded
                } else {
                    let snap = snap_key
                        .as_ref()
                        .and_then(|sk| snaps.get(sk))
                        .expect("the file was read before its entries were compared");
                    match snap.get(&cell.tokens) {
                        None => {
                            reason =
                                format!("the record {} is no longer in the file", cell.key_json);
                            ReconStatus::Drifted
                        }
                        Some(record) => {
                            let held = record.get(&change.field);
                            observed = held.map(|values| {
                                if values.len() == 1 {
                                    values[0].clone()
                                } else {
                                    values.join(" ")
                                }
                            });
                            match (expected.as_deref(), held) {
                                (None, None) => {
                                    reason = "the field is absent as the entry left it".to_string();
                                    ReconStatus::StillMatching
                                }
                                (Some(want), Some(values))
                                    if values.len() == 1
                                        && values[0].trim_ascii() == want.trim_ascii() =>
                                {
                                    reason = "the file says what the entry left".to_string();
                                    ReconStatus::StillMatching
                                }
                                (Some(want), Some(values)) if values.len() > 1 => {
                                    reason = format!(
                                        "the field is named more than once, expected {want}"
                                    );
                                    ReconStatus::Drifted
                                }
                                (Some(want), None) => {
                                    reason = format!("the field is absent, expected {want}");
                                    ReconStatus::Drifted
                                }
                                (Some(want), Some(_)) => {
                                    reason = format!(
                                        "holds {}, expected {want}",
                                        observed.as_deref().unwrap_or("nothing")
                                    );
                                    ReconStatus::Drifted
                                }
                                (None, Some(_)) => {
                                    reason = format!(
                                        "holds {}, expected nothing",
                                        observed.as_deref().unwrap_or("nothing")
                                    );
                                    ReconStatus::Drifted
                                }
                            }
                        }
                    }
                };
                match status {
                    ReconStatus::StillMatching => out.still_matching += 1,
                    ReconStatus::Superseded => out.superseded += 1,
                    ReconStatus::Drifted => out.drifted += 1,
                    ReconStatus::MissingTarget => out.missing_targets += 1,
                }
                out.rows.push(ReconRow {
                    ledger: cell.ledger.clone(),
                    entry_line: cell.entry_line,
                    round,
                    line: cell.line,
                    key: cell.key_json.clone(),
                    file: resolved.clone().or_else(|| cell.target.clone()),
                    field: change.field.clone(),
                    status,
                    expected,
                    observed,
                    reason,
                    superseded_by: superseded,
                });
            }
        }
    }
    Ok(out)
}

/// What a ledger is when it says nothing an undo could apply: no entry holds a key, so no record can
/// be found by it. Both a revert and a browser of the rounds refuse such a file rather than reporting
/// a round that changed nothing.
fn nothing_to_undo(ledger: &Path) -> String {
    format!("“{}” holds nothing to undo", ledger.display())
}

/// Reads a ledger for what it holds, which is a different question from the one [`from_ledger`]
/// asks: a campaign inspects its rounds before it merges, audits or cleans them up, so the lines
/// that cannot be applied are reported instead of ending the read. Only the ledger is opened, and
/// nothing is written.
pub fn audit(ledger: &Path) -> Result<Audit, String> {
    let got = rows(ledger)?;
    let mut counts: BTreeMap<String, (u64, u64, u64)> = BTreeMap::new();
    let mut seen: BTreeMap<(&Option<PathBuf>, &Vec<String>), u64> = BTreeMap::new();
    let mut changes = 0u64;
    let mut repeated = 0u64;
    for cell in &got.cells {
        for want in &cell.changes {
            changes += 1;
            let count = counts.entry(want.field.clone()).or_default();
            count.0 += 1;
            if want.added {
                count.1 += 1;
            } else if want.gone {
                count.2 += 1;
            }
        }
        // A record is counted per file, since the key `{"id":1}` of two records files stands for two
        // records an undo writes back.
        let times = seen.entry((&cell.target, &cell.tokens)).or_insert(0);
        *times += 1;
        if *times > 1 {
            repeated += 1;
        }
    }
    let records = seen.len() as u64;
    drop(seen);
    let mut fields: Vec<FieldStat> = counts
        .into_iter()
        .map(|(name, (turns, added, removed))| FieldStat {
            name,
            changes: turns,
            added,
            removed,
        })
        .collect();
    fields.sort_by(|a, b| b.changes.cmp(&a.changes).then_with(|| a.name.cmp(&b.name)));
    let mut out = Audit {
        path: got.file,
        entries: got.entries,
        records,
        changes,
        fields,
        key: got.key,
        target: got.target,
        files: got.targets,
        first_at: got.first_at,
        last_at: got.last_at,
        dated_from_file: false,
        repeated,
        refused: got.refused,
    };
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

/// One ledger's round: the entries it holds and when it was written. The corrections an undo or a
/// reconciliation is made of are folded from the entries where they are asked for, since a ledger read
/// to be counted or merged need neither, and a folder-scale campaign pays for a fold in memory and time.
struct Round {
    /// The `at` of the ledger's first entry, which is how two ledgers know which round came first.
    stamp: Option<u64>,
    /// The entries themselves, with the file each one named.
    rows: Rows,
}

/// Reads one ledger into the round it describes: its entries and when the round was written. A ledger
/// with a line it cannot read is refused whole, because half an undo leaves a campaign in a state no
/// round of it describes.
fn read_ledger(ledger: &Path) -> Result<Round, String> {
    let got = rows(ledger)?;
    if !got.refused.is_empty() {
        let name = ledger.display();
        return Err(got
            .refused
            .iter()
            .map(|line| format!("“{name}” {line}"))
            .collect::<Vec<_>>()
            .join("\n"));
    }
    if got.key.is_empty() {
        return Err(nothing_to_undo(ledger));
    }
    Ok(Round {
        stamp: got.first_at,
        rows: got,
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

/// A patch field the run would not write, with the record's own nearest name beside it and the
/// reason the report gives: the record lacked the field, or the run was told to protect it.
struct Refused {
    field: String,
    near: Option<String>,
    protected: bool,
}

/// What a record can do with a patch.
enum Rewritten {
    /// Every field already said what the patch says.
    Same,
    /// The record cannot be corrected without risk: a field named twice, or an entry whose
    /// bounds cannot be found. Left as it is.
    Refused,
    /// Nothing was written because every field the patch named is one the rule would not touch.
    Grew(Vec<Refused>),
    /// The new bytes of the record, the fields that moved, and the fields the rule refused.
    Wrote(Vec<u8>, Vec<Edit>, Vec<Refused>),
}

/// The record's own field name a refused one reads as a misspelling of: `explaintion` beside
/// `explanation` is the mistake worth naming, and a field like no other in the record is the new
/// field the patch really did mean.
fn near(field: &str, have: &[(String, Range<usize>)]) -> Option<String> {
    let mut best: Option<(usize, &String)> = None;
    for (name, _) in have {
        if let Some(d) = crate::similarity::looks_like(field, name) {
            if !best.is_some_and(|(was, _)| d >= was) {
                best = Some((d, name));
            }
        }
    }
    best.map(|(_, name)| name.clone())
}

/// How this record writes a member beside another one: the space it leaves after a comma and around a
/// colon. A field a patch adds has to be written somehow, and the answer is the record's own, because a
/// repair that used its own spelling would leave one line whose last column is written differently from
/// every column before it. A record with nothing to copy is written compact, which is the style the
/// engine is sure a file can hold.
fn member_style(body: &[u8], fields: &[(String, Range<usize>)]) -> (Vec<u8>, Vec<u8>) {
    let mut style = (vec![b','], vec![b':']);
    let Some(last) = fields.last().map(|(_, at)| at) else {
        return style;
    };
    let Some(name) = entry_start(body, last.start) else {
        return style;
    };
    let mut at = name;
    while at > 0 && body[at - 1].is_ascii_whitespace() {
        at -= 1;
    }
    if at > 0 && body[at - 1] == b',' {
        // The gap a member sits in is the whitespace on both sides of its comma, which is what the new
        // field has to be written with; taking only the run after it would crowd the member before it.
        let comma = at - 1;
        let mut head = comma;
        while head > 0 && body[head - 1].is_ascii_whitespace() {
            head -= 1;
        }
        style.0 = body[head..name].to_vec();
    }
    let mut after = last.start;
    while after > name && body[after - 1].is_ascii_whitespace() {
        after -= 1;
    }
    if after == 0 || body[after - 1] != b':' {
        return style;
    }
    let colon = after - 1;
    let mut head = colon;
    while head > name && body[head - 1].is_ascii_whitespace() {
        head -= 1;
    }
    if head > name && body[head - 1] == b'"' {
        style.1 = body[head..colon]
            .iter()
            .chain(std::iter::once(&b':'))
            .chain(body[colon + 1..last.start].iter())
            .copied()
            .collect();
    }
    style
}

/// Applies a patch to one record, keeping the bytes it does not mention as they stand.
fn rewrite(body: &[u8], fields: &[(String, Range<usize>)], fix: &Fix, rule: Rule<'_>) -> Rewritten {
    let mut cuts: Vec<(Range<usize>, Vec<u8>)> = Vec::new();
    let mut edits: Vec<Edit> = Vec::new();
    let mut adds: Vec<u8> = Vec::new();
    let mut style: Option<(Vec<u8>, Vec<u8>)> = None;
    let mut novel: Vec<Refused> = Vec::new();
    for (field, want) in &fix.fields {
        let hits: Vec<&Range<usize>> = fields
            .iter()
            .filter(|(n, _)| n == field)
            .map(|(_, r)| r)
            .collect();
        if hits.len() > 1 {
            return Rewritten::Refused;
        }
        // A protected field is off limits whatever the record holds, and the patch is not argued
        // with: the reason it named the field belongs to the campaign that set the rule.
        if !rule.writes(field) {
            novel.push(Refused {
                field: field.clone(),
                near: None,
                protected: true,
            });
            continue;
        }
        match want {
            Value::Set(raw) => match hits.first() {
                None => {
                    // A field the record does not have is the one thing a patch cannot prove it
                    // meant: a new field and a misspelling of an old one are the same bytes here.
                    if rule.no_add {
                        novel.push(Refused {
                            near: near(field, fields),
                            field: field.clone(),
                            protected: false,
                        });
                        continue;
                    }
                    let (sep, colon) = style.get_or_insert_with(|| member_style(body, fields));
                    if !adds.is_empty() || !fields.is_empty() {
                        adds.extend_from_slice(sep);
                    }
                    adds.extend_from_slice(name(field).as_bytes());
                    adds.extend_from_slice(colon);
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
                let Some(start) = entry_start(body, at.start) else {
                    return Rewritten::Refused;
                };
                // The entry's own bytes only: the comma that would dangle once they are gone is
                // chosen later, when it is known which entries go to the same place.
                cuts.push((start..at.end, Vec::new()));
                edits.push(Edit {
                    field: field.clone(),
                    before: Some(body[(*at).clone()].to_vec()),
                    after: Vec::new(),
                });
            }
        }
    }
    if edits.is_empty() {
        return match novel.is_empty() {
            true => Rewritten::Same,
            false => Rewritten::Grew(novel),
        };
    }
    cuts.sort_by_key(|(r, _)| r.start);
    // Two entries removed one after another are one gap rather than two, because the comma between
    // them belongs to neither. Reading them as two is what made a round that added two fields to a
    // record impossible to undo — and an undo is not the only reader that removes: a merge patch names
    // the field with a null.
    let nothing_between = |mut at: usize, until: usize| {
        while at < until {
            if body[at] != b',' && !body[at].is_ascii_whitespace() {
                return false;
            }
            at += 1;
        }
        true
    };
    let mut gaps: Vec<(Range<usize>, Vec<u8>)> = Vec::new();
    for (cut, text) in cuts {
        match gaps.last_mut() {
            Some((gap, kept))
                if kept.is_empty()
                    && text.is_empty()
                    && (cut.start <= gap.end || nothing_between(gap.end, cut.start)) =>
            {
                gap.end = gap.end.max(cut.end);
            }
            _ => gaps.push((cut, text)),
        }
    }
    // One comma per gap, on whichever side the removal leaves it dangling.
    for (gap, kept) in &mut gaps {
        if !kept.is_empty() {
            continue;
        }
        let mut after = gap.end;
        while body.get(after).is_some_and(|b| b.is_ascii_whitespace()) {
            after += 1;
        }
        if body.get(after) == Some(&b',') {
            // The space the file leaves after that comma stands between the entry that went and the one
            // that stays, so it goes with the entry that went rather than crowding the one that stays.
            let mut next = after + 1;
            while body.get(next).is_some_and(|b| b.is_ascii_whitespace()) {
                next += 1;
            }
            gap.end = next;
            continue;
        }
        let mut before = gap.start;
        while before > 0 && body[before - 1].is_ascii_whitespace() {
            before -= 1;
        }
        if before > 0 && body[before - 1] == b',' {
            let comma = before - 1;
            let mut head = comma;
            while head > 0 && body[head - 1].is_ascii_whitespace() {
                head -= 1;
            }
            gap.start = head;
        }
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
        if let Some(end) = gaps.iter().map(|(r, _)| r.end).max() {
            at = at.max(end);
        }
        gaps.push((at..at, adds));
        gaps.sort_by_key(|(r, _)| r.start);
    }
    let mut out = Vec::with_capacity(body.len() + 16);
    let mut done = 0;
    for (r, text) in gaps {
        if r.start < done {
            return Rewritten::Refused;
        }
        out.extend_from_slice(&body[done..r.start]);
        out.extend_from_slice(&text);
        done = r.end;
    }
    out.extend_from_slice(&body[done..]);
    Rewritten::Wrote(out, edits, novel)
}

/// Merges `fixes` into the records of `target`, writing the whole file to `sink`. Nothing is
/// moved into place and nothing is checked afterwards: the caller owns the temp file, the witness
/// and the ledger, so a dry run is this function with a sink that goes nowhere. `rule` decides what
/// a correction may do to a record's shape; a field it refuses to add is reported, not written.
pub fn merge<W: Write>(
    target: &Path,
    fixes: &[Fix],
    key: &[String],
    rule: Rule<'_>,
    sink: &mut W,
) -> Result<Outcome, String> {
    let want: BTreeMap<Vec<String>, ()> = fixes.iter().map(|f| (f.key.clone(), ())).collect();
    if want.len() != fixes.len() {
        return Err("two corrections are keyed alike".into());
    }
    let seen = counts(target, &want, key)?;
    let held: BTreeMap<Vec<String>, &Fix> = fixes.iter().map(|f| (f.key.clone(), f)).collect();
    let mut file = lines(target)?;
    let mut out = Outcome {
        codec: crate::encoding::detect(&head_of(target), false).codec,
        ..Default::default()
    };
    let mut line = Vec::new();
    let mut at = 0u64;
    let mut out_pos = 0u64;
    loop {
        line.clear();
        if read_line(&mut file, target, &mut line)? == 0 {
            break;
        }
        at += 1;
        let (mark, text, term) = parts(&line);
        if text.trim_ascii().is_empty() {
            out_pos += emit(sink, mark, text, term)?;
            continue;
        }
        let Some(fields) = object_fields(text) else {
            out.untouched += 1;
            out_pos += emit(sink, mark, text, term)?;
            continue;
        };
        out.records += 1;
        let Some(token) = key_of(&fields, text, key) else {
            out.untouched += 1;
            out_pos += emit(sink, mark, text, term)?;
            continue;
        };
        match seen.get(&token).copied().unwrap_or(0) {
            0 => out_pos += emit(sink, mark, text, term)?,
            n if n > 1 => {
                let shown = key_json(&fields, text, key);
                if !out.ambiguous.contains(&shown) {
                    out.ambiguous.push(shown);
                }
                out_pos += emit(sink, mark, text, term)?;
            }
            _ => {
                let fix = held.get(&token).expect("counted from the same keys");
                let shown = key_json(&fields, text, key);
                match rewrite(text, &fields, fix, rule) {
                    Rewritten::Same => {
                        out.already += 1;
                        out_pos += emit(sink, mark, text, term)?;
                    }
                    Rewritten::Refused => {
                        out.repeated += 1;
                        out_pos += emit(sink, mark, text, term)?;
                    }
                    // The record goes back as it stood; only the fields the rule would not add are
                    // said, with the patch file and line that named them and the nearest name the
                    // record does have.
                    Rewritten::Grew(refused) => {
                        out.novel
                            .extend(refused.iter().filter(|r| !r.protected).map(|r| {
                                let (line, patch) = fix.spoke_of(&r.field);
                                Novel {
                                    key_json: shown.clone(),
                                    field: r.field.clone(),
                                    line,
                                    patch,
                                    near: r.near.clone(),
                                }
                            }));
                        out.kept
                            .extend(refused.iter().filter(|r| r.protected).map(|r| {
                                let (line, patch) = fix.spoke_of(&r.field);
                                Kept {
                                    key_json: shown.clone(),
                                    field: r.field.clone(),
                                    line,
                                    patch,
                                }
                            }));
                        out_pos += emit(sink, mark, text, term)?;
                    }
                    Rewritten::Wrote(body, edits, refused) => {
                        for r in refused {
                            let (line, patch) = fix.spoke_of(&r.field);
                            if r.protected {
                                out.kept.push(Kept {
                                    key_json: shown.clone(),
                                    field: r.field,
                                    line,
                                    patch,
                                });
                            } else {
                                out.novel.push(Novel {
                                    key_json: shown.clone(),
                                    near: r.near,
                                    field: r.field,
                                    line,
                                    patch,
                                });
                            }
                        }
                        let fields: Vec<String> = edits.iter().map(|e| e.field.clone()).collect();
                        let body_at = out_pos;
                        out_pos += emit(sink, mark, &body, term)?;
                        out.touched.push(TouchedRange {
                            target: TargetLabel::Named(format!(
                                "record {} at line {} (field {})",
                                shown,
                                at,
                                fields.join(", ")
                            )),
                            range: ExpectedRange::of(body_at + mark.len() as u64, &body),
                            weight: 1,
                        });
                        out.applied.push(Applied {
                            line: at,
                            key_json: shown,
                            edits,
                        });
                    }
                }
            }
        }
    }
    out.missing = fixes
        .iter()
        .filter(|f| !seen.contains_key(&f.key))
        .map(|f| Unfound {
            key_json: f.key_json.clone(),
            line: f.line,
            patch: f.from.clone(),
        })
        .collect();
    out.expected_bytes = out_pos;
    Ok(out)
}

/// The line as it stands, or as the patch rewrote it, with its mark and its break kept.
fn emit<W: Write>(sink: &mut W, mark: &[u8], body: &[u8], term: &[u8]) -> Result<u64, String> {
    sink.write_all(mark)
        .and_then(|_| sink.write_all(body))
        .and_then(|_| sink.write_all(term))
        .map_err(|e| format!("writing the repaired file: {e}"))?;
    Ok((mark.len() + body.len() + term.len()) as u64)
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

/// How many findings of one kind a report names before it counts the rest, which is as much of a drift
/// as an audit keeps: a corpus that drifted whole is read by its count and a sample, not by a page.
pub const SAMPLED: usize = 20;

/// One record the file holds differently from what its correction said, at the first field where the
/// two disagree. The value is what a key alone cannot say: `q: "HACKED", not "fixed"` is a file someone
/// edited after the round, and `q: nothing, not "fixed"` is a field a later run took out of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drift {
    /// The record's key, spelled as the correction spelled it.
    pub key: String,
    /// The field the two say differently.
    pub field: String,
    /// What the file holds there, or `nothing` where it does not hold the field.
    pub says: String,
    /// What the correction left there, or `nothing` where it took the field out.
    pub meant: String,
}

/// What a file still fails to say after a repair. Both lists empty means every correction holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    /// The key of each record that disagrees with its correction.
    pub wrong: Vec<String>,
    /// Those records with the value each side holds: the first [`SAMPLED`] from [`verify`], every one from
    /// [`verify_every`]. Past the sample the records are counted in [`Check::wrong`] rather than kept,
    /// because the count is what a whole folder needs and the pairs are what a named run answers with.
    pub drifted: Vec<Drift>,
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
/// before it replaces anything, and on the file again once it is in place. The same `rule` it was
/// repaired under, or a field the run was told not to add is held against the file forever. Every
/// record that disagrees is named by key, and the first [`SAMPLED`] of them say which field and what each
/// side holds there, which is what an audit needs to tell an edit from an older copy of the file.
pub fn verify(
    target: &Path,
    fixes: &[Fix],
    key: &[String],
    rule: Rule<'_>,
) -> Result<Check, String> {
    verify_sampled(target, fixes, key, rule, SAMPLED)
}

/// [`verify`], keeping the value of every record that disagrees rather than the first [`SAMPLED`]. The
/// sample is what lets a report of a corpus that drifted whole be read at all, and it is what leaves a
/// run holding a count with no list under it; a report told to name every finding needs the pairs to say
/// with, and the only other way to get them is a patch file standing in for a list.
pub fn verify_every(
    target: &Path,
    fixes: &[Fix],
    key: &[String],
    rule: Rule<'_>,
) -> Result<Check, String> {
    verify_sampled(target, fixes, key, rule, usize::MAX)
}

fn verify_sampled(
    target: &Path,
    fixes: &[Fix],
    key: &[String],
    rule: Rule<'_>,
    sample: usize,
) -> Result<Check, String> {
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
        let Some(fix) = want.get(&token).copied() else {
            continue;
        };
        for (field, value) in &fix.fields {
            // The record's own hold on the field: nothing, once, or more than the once a record is
            // meant to have, which a file written by something else can hold.
            let mut hold: Option<&Range<usize>> = None;
            let mut twice = false;
            for (held, range) in &fields {
                if held == field {
                    if hold.is_some() {
                        twice = true;
                        break;
                    }
                    hold = Some(range);
                }
            }
            let ok = match value {
                // A field the rule kept from the run is one the file was never allowed to change, to
                // set it or to take it out, so an audit that blamed it would blame the file for the
                // run's rule.
                _ if !rule.writes(field) => true,
                // A field the record never had is what a run that will not add one leaves out, so
                // the file says everything it was allowed to say about this correction.
                Value::Set(_) if rule.no_add && hold.is_none() => true,
                Value::Set(raw) => match (hold, twice) {
                    (Some(range), false) => text[range.clone()].trim_ascii() == raw.trim_ascii(),
                    _ => false,
                },
                Value::Remove => hold.is_none(),
            };
            if !ok {
                out.wrong.push(fix.key_json.clone());
                if out.drifted.len() < sample {
                    let says = match hold {
                        None => "nothing".to_string(),
                        Some(_) if twice => "named twice".to_string(),
                        Some(range) => String::from_utf8_lossy(&text[range.start..range.end])
                            .trim_ascii()
                            .to_string(),
                    };
                    let meant = match value {
                        Value::Set(raw) => String::from_utf8_lossy(raw).trim_ascii().to_string(),
                        Value::Remove => "nothing".to_string(),
                    };
                    out.drifted.push(Drift {
                        key: fix.key_json.clone(),
                        field: field.clone(),
                        says,
                        meant,
                    });
                }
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
    ledger_line_marked(repaired, a, at, &crate::attribution::Mark::default())
}

fn ledger_line_marked(
    repaired: &Path,
    a: &Applied,
    at: u64,
    mark: &crate::attribution::Mark,
) -> String {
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
    let mut out = format!(
        "{{\"at\":{at},\"file\":{},\"line\":{},\"key\":{},\"changes\":[{changes}]",
        name(&repaired.display().to_string()),
        a.line,
        a.key_json
    );
    if let Some(origin) = &mark.origin {
        out.push_str(&format!(",\"origin\":{}", name(origin)));
    }
    if let Some(actor) = &mark.actor {
        out.push_str(&format!(",\"actor\":{}", name(actor)));
    }
    if let Some(confirmed) = mark.confirmed {
        out.push_str(&format!(",\"confirmed\":{confirmed}"));
    }
    out.push('}');
    out
}

/// What a run may do to the shape of a record. A patch file says what a field should say, and a
/// field the record does not have is the one thing it cannot mean safely: that field is either new
/// or a misspelling of one the record already had, and only the records file knows which.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rule<'a> {
    /// Write only the fields the record already has. A correction of any other is refused, counted
    /// in [`Outcome::novel`] and said by name, so a campaign finds a typo in its patch instead of
    /// carrying two fields of one truth.
    pub no_add: bool,
    /// Fields the run never writes, whatever the record holds and whatever the patch says. A column
    /// a person decides — an answer key, a source line — is the one a patch must not reach, and a
    /// campaign wants to be told which lines tried rather than to trust the patch's author.
    pub keep: &'a [String],
    /// The fields a run writes, when the campaign named any: every other field a patch carries is
    /// protected along with them. A patch of whole records — a regenerated corpus with the old
    /// columns still in it — says more than a round was asked to change, and a list of what to write
    /// is the rule that survives a column nobody thought about, which naming the leftovers does not.
    /// Empty means the run writes whatever is not in [`Rule::keep`].
    pub only: &'a [String],
}

impl Rule<'_> {
    /// Whether a run may write this field at all. A named protection wins over the list: a field the
    /// campaign both protects and asks for is a field it does not want written, and saying so in the
    /// report is better than picking one rule.
    fn writes(&self, field: &str) -> bool {
        !self.keep.iter().any(|k| k == field)
            && (self.only.is_empty() || self.only.iter().any(|k| k == field))
    }
}

/// Whether a repair reads its written bytes back from disk before and after publication. On is
/// the default; Off exists so the benchmark can measure what the read-back costs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Proof {
    #[default]
    On,
    Off,
}

/// How an in-place repair is watched from outside: a progress bar, a way to stop, and whether its
/// written bytes are proven on disk. The first two are `None` for a script that waits for nothing,
/// which is how the command line runs it.
#[derive(Default)]
pub struct Watch<'a> {
    pub progress: Option<&'a Progress>,
    pub cancel: Option<&'a CancelToken>,
    pub proof: Proof,
}

impl Watch<'_> {
    /// Whether the run holding this watch has been told to stop, which both a write and a read of a
    /// campaign's rounds ask the same way.
    pub fn stopped(&self) -> bool {
        self.cancel.is_some_and(|c| c.is_cancelled())
    }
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
        self.watch.stopped()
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
/// A ledger named or written as a packed file is refused: the round appended past its trailer would
/// be the one an undo cannot find.
pub fn record(path: &Path, repaired: &Path, outcome: &Outcome) -> Result<u64, String> {
    let mark = crate::attribution::mark(Some(true));
    let body: String = outcome
        .applied
        .iter()
        .map(|x| {
            format!(
                "{}\n",
                ledger_line_marked(
                    repaired,
                    x,
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as u64)
                        .unwrap_or(0),
                    &mark
                )
            )
        })
        .collect();
    if body.is_empty() {
        return Ok(0);
    }
    if crate::decompress::detect(path).is_some() || crate::decompress::target_kind(path).is_some() {
        return Err(format!(
            "“{}” is a packed file: a ledger takes each round by appending, which a packed file cannot hold",
            path.display()
        ));
    }
    let file = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(path)
        .map_err(|e| format!("opening “{}”: {e}", path.display()))?;
    let had = file.metadata().map(|m| m.len()).unwrap_or(0);
    // A long campaign leaves a round on every line of the ledger, which is room the volume is asked
    // about rather than told about afterwards.
    let mut f = crate::decompress::guarded(path, &file);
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

/// The bytes a repair passes over: what a packed file holds rather than the smaller container on
/// disk, which is what the counting of a line-at-a-time run measures.
pub fn work_size(path: &Path) -> u64 {
    match crate::decompress::detect(path) {
        Some(kind) => crate::decompress::estimate_unpacked(path, kind),
        None => std::fs::metadata(path).map(|m| m.len()).unwrap_or(0),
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
/// report as cancelled rather than failed. Both proofs run under `rule` too, so a correction the run
/// refused to add is not later held against the file it left alone.
#[allow(clippy::too_many_arguments)]
pub fn in_place(
    target: &Path,
    fixes: &[Fix],
    key: &[String],
    rule: Rule<'_>,
    ledger: Option<&Path>,
    backup: bool,
    watch: &Watch,
    mut refused: impl FnMut() -> Option<String>,
) -> Result<Outcome, String> {
    // A packed records file is repaired packed: the container is how the person chose to keep the
    // file, and a run that wrote plain bytes into a `.jsonl.gz` would leave a file that opens as
    // nothing. The kind comes from the bytes rather than the name, because a repair of records is not
    // a repack job: a file whose name promises a container it does not have keeps the bytes it has.
    let kind = crate::decompress::detect(target);
    if let Some(p) = watch.progress {
        // The count below is of the bytes a run hands the packer, so a packed file is measured by what
        // it holds rather than by the smaller file on disk.
        p.set_total(work_size(target));
    }
    let temp = crate::save::temp_path_for(target);
    let done = (|| -> Result<Outcome, String> {
        let file = crate::save::create_temp(&temp, target)
            .map_err(|e| format!("creating “{}”: {e}", display_path(target)))?;
        // A repair writes the whole of the file it corrects rather than only the records it
        // changed, so the copy it builds under the original is as large as that file was.
        let writer = crate::decompress::Packer::new(
            std::io::BufWriter::new(crate::decompress::guarded(&temp, file)),
            kind,
        )
        .map_err(|e| format!("writing “{}”: {e}", display_path(target)))?;
        let mut w = Watched { w: writer, watch };
        let mut outcome = merge(target, fixes, key, rule, &mut w)?;
        w.flush()
            .map_err(|e| format!("writing “{}”: {e}", display_path(target)))?;
        // A packed stream is not a file until its trailer is written, and nothing may move before it.
        let file =
            w.w.finish()
                .map_err(|e| format!("writing “{}”: {e}", display_path(target)))?;
        sync_temp(file).map_err(|e| format!("writing “{}”: {e}", display_path(target)))?;
        if outcome.applied.is_empty() {
            return Ok(outcome);
        }
        // Read the new file back before anything moves: a correction that did not land must never be
        // allowed to become the user's data.
        let check = verify(&temp, fixes, key, rule)?;
        if !check.wrong.is_empty() {
            return Err(check.words());
        }
        if kind.is_none() && watch.proof == Proof::On {
            let pre = outcome.proof_on_disk(&temp);
            if !pre.agrees() {
                return Err(format!(
                    "the new file did not read back as written: {}",
                    pre.words()
                ));
            }
        }
        if let Some(why) = refused() {
            return Err(why);
        }
        let had = match ledger {
            Some(l) => {
                let before = record(l, target, &outcome)?;
                if before > 0 || !outcome.applied.is_empty() {
                    outcome.ledger = Some(LedgerWritten {
                        path: l.to_path_buf(),
                        before,
                        entries: outcome.applied.len() as u64,
                    });
                }
                Some((l.to_path_buf(), before))
            }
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
    let mut outcome = done?;
    if outcome.applied.is_empty() {
        return Ok(outcome);
    }
    if watch.proof == Proof::On {
        match kind {
            None => {
                let check = outcome.proof_on_disk(target);
                outcome.record_proof(&check);
            }
            Some(_) => {
                let check = verify(target, fixes, key, rule)?;
                outcome.record_semantic_proof(&check);
            }
        }
    }
    Ok(outcome)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decompress::{Kind, Packer};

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
        let o = merge(
            target,
            &fixes(patches),
            &[DEFAULT_KEY.into()],
            Rule::default(),
            &mut out,
        )
        .unwrap();
        (String::from_utf8(out).unwrap(), o)
    }

    /// A records file written in a legacy code page. The old values a run prints were cut from those
    /// bytes, so a run that reads them as UTF-8 reports a corpus as broken because it is Chinese.
    #[test]
    fn a_preview_of_a_code_page_shows_the_characters_the_records_hold() {
        let d = dir();
        let target = d.path().join("records.jsonl");
        // "中文" in GBK, three records deep so the head of the file says what the file is.
        let mut body = Vec::new();
        for id in 1..=3 {
            body.extend_from_slice(b"{\"id\":");
            body.extend_from_slice(id.to_string().as_bytes());
            body.extend_from_slice(b",\"note\":\"");
            body.extend([0xD6, 0xD0, 0xCE, 0xC4]);
            body.extend_from_slice(b"\"}\n");
        }
        std::fs::write(&target, &body).unwrap();
        let patches = d.path().join("fix.jsonl");
        put(&patches, "{\"id\":2,\"note\":\"repaired\"}\n");

        let mut sink = Vec::new();
        let o = merge(
            &target,
            &fixes(&patches),
            &[DEFAULT_KEY.into()],
            Rule::default(),
            &mut sink,
        )
        .unwrap();
        assert_eq!(
            o.codec.enc,
            crate::encoding::Encoding::Gbk,
            "the records file says what it is"
        );
        assert_eq!(o.applied.len(), 1);
        let before = o.applied[0].edits[0]
            .before
            .as_ref()
            .expect("the record held the field");
        let shown = o.codec.decode_lossy(before);
        assert_eq!(
            shown, "\"中文\"",
            "a preview of a code page names its characters"
        );
        // The reading this replaces: the same four bytes, and a mark for each of them.
        assert_eq!(
            String::from_utf8_lossy(before).matches('\u{fffd}').count(),
            4,
            "read as UTF-8, the file looks corrupt instead of Chinese"
        );
    }

    fn put_packed(path: &Path, body: &[u8]) {
        let file = std::fs::File::create(path).unwrap();
        let mut w = Packer::new(std::io::BufWriter::new(file), Some(Kind::Gzip)).unwrap();
        w.write_all(body).unwrap();
        w.flush().unwrap();
        w.finish().unwrap().flush().unwrap();
    }

    /// The records of a packed file as a gzip reader that shares nothing with the writer sees them:
    /// a file the repair calls packed but no other program can open fails here rather than in the
    /// read the repair itself does.
    fn read_plain(path: &Path) -> Vec<u8> {
        let mut out = Vec::new();
        let mut gz = flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap());
        std::io::Read::read_to_end(&mut gz, &mut out).unwrap();
        out
    }

    /// A patch file kept packed is read through its container like any other records file, so a
    /// campaign whose corrections were archived is used as it stands rather than unpacked first.
    #[test]
    fn a_packed_patch_file_is_read_as_the_corrections_it_holds() {
        let d = dir();
        let patches = d.path().join("p.jsonl.gz");
        put_packed(
            &patches,
            b"{\"id\":1,\"q\":\"b\"}\n{\"id\":2,\"q\":\"y\",\"add\":true}\n",
        );
        assert_eq!(
            fixes(&patches).len(),
            2,
            "both corrections came out of the gzip"
        );
        let target = d.path().join("r.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n");
        let (text, o) = merged(&target, &patches);
        assert_eq!(text, "{\"id\":1,\"q\":\"b\"}\n");
        assert_eq!((o.applied.len(), o.novel.len()), (1, 0), "{o:?}");
    }

    /// A records file the person keeps packed is still the same records: the run reads through the
    /// container and writes the file back packed, so keeping the archive costs the repair nothing and
    /// the undo still gives the first bytes back.
    #[test]
    fn a_packed_file_is_repaired_where_it_stands_and_undone() {
        let d = dir();
        let target = d.path().join("r.jsonl.gz");
        let patches = d.path().join("p.jsonl");
        let ledger = d.path().join("l.jsonl");
        let body = b"{\"id\":1,\"q\":\"a\"}\r\n{\"id\":2,\"q\":\"y\"}";
        put_packed(&target, body);
        put(&patches, "{\"id\":1,\"q\":\"b\"}\n");
        let o = in_place(
            &target,
            &fixes(&patches),
            &[DEFAULT_KEY.into()],
            Rule::default(),
            Some(&ledger),
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!(o.applied.len(), 1, "{o:?}");
        assert!(
            std::fs::read(&target).unwrap().starts_with(b"\x1f\x8b"),
            "the file keeps its container"
        );
        assert_eq!(
            read_plain(&target),
            b"{\"id\":1,\"q\":\"b\"}\r\n{\"id\":2,\"q\":\"y\"}",
            "and holds the repaired records, line break and all"
        );
        let undo = from_ledger(&ledger).unwrap();
        in_place(
            &target,
            &undo.fixes,
            &undo.key,
            Rule::default(),
            None,
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!(
            read_plain(&target),
            body,
            "undoing a packed repair gives the records back packed as they came"
        );
        assert!(
            std::fs::read(&target).unwrap().starts_with(b"\x1f\x8b"),
            "an undo does not unpack the file it was asked to restore"
        );
    }

    /// A ledger is appended to, so a packed one would bury the newer rounds past a trailer nothing
    /// reads; a merge writes a whole file, so a packed merge is the way to archive a campaign.
    #[test]
    fn a_packed_ledger_is_refused_and_a_merged_one_is_written_packed() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n");
        put(&patches, "{\"id\":1,\"q\":\"b\"}\n");
        let fix = fixes(&patches);
        let key: Vec<String> = vec![DEFAULT_KEY.into()];
        let buried = d.path().join("l.jsonl.gz");
        let e = in_place(
            &target,
            &fix,
            &key,
            Rule::default(),
            Some(&buried),
            false,
            &Watch::default(),
            || None,
        )
        .unwrap_err();
        assert!(e.contains("packed file"), "{e}");
        assert!(!buried.exists(), "a refused round leaves no ledger behind");
        assert_eq!(
            std::fs::read(&target).unwrap(),
            b"{\"id\":1,\"q\":\"a\"}\n",
            "the records the run could not log stay as they were"
        );
        let one = d.path().join("a.jsonl");
        let two = d.path().join("b.jsonl");
        let ledgers = [d.path().join("l1.jsonl"), d.path().join("l2.jsonl")];
        put(&one, "{\"id\":1,\"q\":\"a\"}\n");
        put(&two, "{\"id\":1,\"q\":\"c\"}\n");
        for (path, ledger) in [(&one, &ledgers[0]), (&two, &ledgers[1])] {
            in_place(
                path,
                &fix,
                &key,
                Rule::default(),
                Some(ledger),
                false,
                &Watch::default(),
                || None,
            )
            .unwrap();
        }
        let archive = d.path().join("campaign.jsonl.gz");
        let m = merge_ledgers(&ledgers, &archive, false).unwrap();
        assert_eq!((m.records, m.changes), (2, 2), "{m:?}");
        assert!(
            std::fs::read(&archive).unwrap().starts_with(b"\x1f\x8b"),
            "the name promised a container and got one"
        );
        let rounds = read_plain(&archive);
        assert_eq!(rounds.lines().count(), 2, "{rounds:?}");
        let undo = from_ledger(&archive).unwrap();
        assert_eq!(
            (
                undo.fixes.len(),
                undo.target.as_deref(),
                undo.others.as_slice(),
            ),
            (1, Some(one.as_path()), &[two.clone()][..]),
            "a packed ledger is read for its rounds, and one revert writes one file: {undo:?}"
        );
        // The other file of the campaign is reached through the same packed merge by naming it.
        let back = undo_written(&[archive], &two).unwrap();
        assert_eq!(back.fixes.len(), 1, "{back:?}");
        assert_eq!(back.others, vec![one]);
    }

    /// A write that never landed is named by record and field, not counted as confirmed.
    #[test]
    fn a_lost_write_is_unconfirmed_and_names_its_record_and_field() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n");
        put(&patches, "{\"id\":1,\"q\":\"b\"}\n");
        let key = vec![String::from(DEFAULT_KEY)];
        let fix = fixes(&patches);
        let mut out = Vec::new();
        let mut o = merge(&target, &fix, &key, Rule::default(), &mut out).unwrap();
        let check = o.proof_on_disk(&target);
        assert!(!check.agrees(), "the old file does not hold the new bytes");
        o.record_proof(&check);
        assert_eq!((o.confirmed, o.unconfirmed, o.drifted), (0, 1, 0));
        assert_eq!(o.not_confirmed.len(), 1, "{:?}", o.not_confirmed);
        let failed = &o.not_confirmed[0];
        assert!(failed.target.contains("\"id\":1"), "{}", failed.target);
        assert!(failed.target.contains("q"), "{}", failed.target);
        assert_eq!(failed.expected.len(), 64);
        assert_eq!(failed.observed.len(), 64);
        assert_ne!(failed.expected, failed.observed);
        put(&target, std::str::from_utf8(&out).unwrap());
        assert!(
            o.proof_on_disk(&target).agrees(),
            "the published bytes agree"
        );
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
            Rule::default(),
            Some(&ledger),
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!(o.applied.len(), 1);
        assert_eq!((o.confirmed, o.unconfirmed, o.drifted), (1, 0, 0));
        assert!(o.not_confirmed.is_empty(), "{:?}", o.not_confirmed);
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
            Rule::default(),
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
            Rule::default(),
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

    /// Read-back is on by default, and the benchmark's off switch skips only that proof: the
    /// correction still lands from the pre-publication merge.
    #[test]
    fn proof_defaults_on_and_the_benchmark_switch_skips_confirmation() {
        assert_eq!(Watch::default().proof, Proof::On);
        let d = dir();
        for (name, proof, confirmed) in [("on", Proof::On, 1u64), ("off", Proof::Off, 0u64)] {
            let target = d.path().join(format!("{name}.jsonl"));
            let patches = d.path().join(format!("{name}-p.jsonl"));
            put(&target, "{\"id\":1,\"q\":\"a\"}\n");
            put(&patches, "{\"id\":1,\"q\":\"b\"}\n");
            let watch = Watch {
                proof,
                ..Default::default()
            };
            let out = in_place(
                &target,
                &fixes(&patches),
                &[DEFAULT_KEY.into()],
                Rule::default(),
                None,
                false,
                &watch,
                || None,
            )
            .unwrap();
            assert_eq!(out.confirmed, confirmed, "{name}");
            assert_eq!(out.unconfirmed, 0, "{name}");
            assert_eq!(
                std::fs::read_to_string(&target).unwrap(),
                "{\"id\":1,\"q\":\"b\"}\n",
                "{name}"
            );
        }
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
            ..Default::default()
        };
        let e = in_place(
            &target,
            &fixes(&patches),
            &[DEFAULT_KEY.into()],
            Rule::default(),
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
        assert_eq!(o.missing, Vec::<Unfound>::new());
        // The merge wrote to a sink, not to the file, so the record is still there unrepaired.
        let check = verify(
            &target,
            &fixes(&patches),
            &[DEFAULT_KEY.into()],
            Rule::default(),
        )
        .unwrap();
        assert_eq!(check.wrong, vec![String::from("{\"id\":1}")]);
        assert!(check.absent.is_empty());
        // A key the file never had is reported as absent; a patch record cannot claim it was there.
        let gone = d.path().join("g.jsonl");
        put(&gone, "{\"id\":\"other\"}\n");
        let check = verify(
            &gone,
            &fixes(&patches),
            &[DEFAULT_KEY.into()],
            Rule::default(),
        )
        .unwrap();
        assert_eq!(check.absent.len(), 1);
        assert_eq!(check.absent[0].key_json, "{\"id\":1}");
        assert!(!check.absent[0].present);
    }

    /// A run that will not add a field is how a campaign finds a misspelling in its own patch: the
    /// correction is refused, named with the patch line that made it and the record's nearest field
    /// name, the fields the record does have are still repaired, and the proof of the file is asked
    /// under the same rule.
    #[test]
    fn a_run_that_will_not_add_a_field_names_what_it_refused() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let ledger = d.path().join("l.jsonl");
        put(
            &target,
            "{\"id\":1,\"q\":\"old\",\"explanation\":\"e\"}\n{\"id\":2,\"q\":\"keep\"}\n",
        );
        put(
            &patches,
            "{\"id\":1,\"q\":\"new\",\"explaintion\":\"oops\"}\n{\"id\":2,\"answer\":\"none\"}\n",
        );
        let want = Rule {
            no_add: true,
            keep: &[],
            only: &[],
        };
        let key = &[DEFAULT_KEY.to_string()];
        let fix = fixes(&patches);
        let mut out = Vec::new();
        let o = merge(&target, &fix, key, want, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text, "{\"id\":1,\"q\":\"new\",\"explanation\":\"e\"}\n{\"id\":2,\"q\":\"keep\"}\n",
            "the record keeps the fields it has and gains none"
        );
        assert_eq!(
            (o.applied.len(), o.already, o.untouched),
            (1, 0, 0),
            "{o:?}"
        );
        assert_eq!(
            o.novel,
            vec![
                Novel {
                    key_json: String::from("{\"id\":1}"),
                    field: String::from("explaintion"),
                    line: 1,
                    patch: Some(patches.clone()),
                    near: Some(String::from("explanation")),
                },
                Novel {
                    key_json: String::from("{\"id\":2}"),
                    field: String::from("answer"),
                    line: 2,
                    patch: Some(patches.clone()),
                    near: None,
                },
            ],
            "{:?}",
            o.novel
        );
        // Without the rule the patch decides the schema on its own, which is the damage being kept.
        let plain = merge(&target, &fix, key, Rule::default(), &mut Vec::new()).unwrap();
        assert!(
            plain.novel.is_empty() && plain.applied[0].edits.len() == 2,
            "{plain:?}"
        );
        // Where it lands, the refusal leaves no undo behind: nothing was written about it.
        let o2 = in_place(
            &target,
            &fix,
            key,
            want,
            Some(&ledger),
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!((o2.applied.len(), o2.novel.len()), (1, 2), "{o2:?}");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), text);
        let wrote = std::fs::read_to_string(&ledger).unwrap();
        assert!(!wrote.contains("explaintion"), "{wrote}");
        assert_eq!(wrote.matches("\"field\"").count(), 1, "{wrote}");
        // The two halves answer with the same rule, or the run would refuse its own file.
        assert!(verify(&target, &fix, key, want).unwrap().is_ok());
        let strict = verify(&target, &fix, key, Rule::default()).unwrap();
        assert_eq!(
            strict.wrong,
            vec![String::from("{\"id\":1}"), String::from("{\"id\":2}")],
            "{strict:?}"
        );
    }

    /// A record that disagrees is said with the value on each side, because the key alone tells that a
    /// record moved while the two values tell whether a person edited the file or an older copy of it
    /// came back, and a field a run took out is noticed by nothing else than its standing there.
    #[test]
    fn a_drifted_record_is_said_with_the_value_on_each_side() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let key = &[DEFAULT_KEY.to_string()];
        put(
            &patches,
            "{\"id\":1,\"q\":\"new\"}\n{\"id\":2,\"a\":\"gone\"}\n",
        );
        let mut fix = fixes(&patches);
        // The other half of what a file can fail to say: the correction took this field out again.
        fix[1].fields = vec![(String::from("a"), Value::Remove)];
        // One record was edited after the round and the next still holds the field it lost.
        put(
            &target,
            "{\"id\":1,\"q\":\"HACKED\"}\n{\"id\":2,\"a\":\"keep\"}\n",
        );
        let got = verify(&target, &fix, key, Rule::default()).unwrap();
        assert_eq!(
            got.drifted,
            vec![
                Drift {
                    key: String::from("{\"id\":1}"),
                    field: String::from("q"),
                    says: String::from("\"HACKED\""),
                    meant: String::from("\"new\""),
                },
                Drift {
                    key: String::from("{\"id\":2}"),
                    field: String::from("a"),
                    says: String::from("\"keep\""),
                    meant: String::from("nothing"),
                },
            ],
            "{got:?}"
        );
        // What the corrections say is what the file says, so nothing is found and no record outside the
        // rounds is blamed for standing in a file the run never touched.
        put(
            &target,
            "{\"id\":1,\"q\":\"new\"}\n{\"id\":2}\n{\"id\":3,\"q\":\"other\"}\n",
        );
        let got = verify(&target, &fix, key, Rule::default()).unwrap();
        assert!(got.is_ok(), "{got:?}");
        // Past the sample the records are counted rather than kept, which is what a folder that drifted
        // whole is worth: its count, and a page of examples to say what kind of drift it is.
        put(
            &target,
            &(0..25)
                .map(|i| format!("{{\"id\":{i},\"q\":\"old\"}}\n"))
                .collect::<String>(),
        );
        put(
            &patches,
            &(0..25)
                .map(|i| format!("{{\"id\":{i},\"q\":\"new\"}}\n"))
                .collect::<String>(),
        );
        let got = verify(&target, &fixes(&patches), key, Rule::default()).unwrap();
        assert_eq!(
            (got.wrong.len(), got.drifted.len()),
            (25, SAMPLED),
            "{got:?}"
        );
        // The same corpus read by the run that was told to name everything: no record is left to its
        // count, and the last of them says what it says on both sides, which is what a folder
        // reconciled by hand needs rather than a patch file standing in for a list.
        let all = verify_every(&target, &fixes(&patches), key, Rule::default()).unwrap();
        assert_eq!((all.wrong.len(), all.drifted.len()), (25, 25), "{all:?}");
        assert_eq!(
            all.drifted.last(),
            Some(&Drift {
                key: String::from("{\"id\":24}"),
                field: String::from("q"),
                says: String::from("\"old\""),
                meant: String::from("\"new\""),
            }),
            "{all:?}"
        );
    }

    /// A protected field is off limits whatever the record holds and whatever the patch says, which
    /// is how a campaign repairs the wording of a paper without a generated round touching the
    /// answer key. The rest of the record is still repaired, and the lines that tried are counted.
    #[test]
    fn a_protected_field_is_written_by_nothing() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let undo = d.path().join("l.jsonl");
        put(
            &target,
            concat!(
                "{\"id\":1,\"q\":\"old\",\"answer\":\"A\"}\n",
                "{\"id\":2,\"q\":\"keep\",\"answer\":\"B\"}\n",
            ),
        );
        put(
            &patches,
            concat!(
                "{\"id\":1,\"q\":\"new\",\"answer\":\"C\",\"src\":\"x\"}\n",
                "{\"id\":2,\"answer\":\"D\"}\n",
            ),
        );
        let key = &[DEFAULT_KEY.to_string()];
        let answer = String::from("answer");
        let keep = Rule {
            no_add: false,
            keep: &[answer],
            only: &[],
        };
        let fix = fixes(&patches);
        let mut out = Vec::new();
        let o = merge(&target, &fix, key, keep, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text,
            concat!(
                "{\"id\":1,\"q\":\"new\",\"answer\":\"A\",\"src\":\"x\"}\n",
                "{\"id\":2,\"q\":\"keep\",\"answer\":\"B\"}\n",
            ),
            "the key holds its own value and every other field is repaired as told"
        );
        assert_eq!(
            o.kept,
            vec![
                Kept {
                    key_json: String::from("{\"id\":1}"),
                    field: String::from("answer"),
                    line: 1,
                    patch: Some(patches.clone()),
                },
                Kept {
                    key_json: String::from("{\"id\":2}"),
                    field: String::from("answer"),
                    line: 2,
                    patch: Some(patches.clone()),
                },
            ],
            "{:?}",
            o.kept
        );
        // A protected column costs the field and not the round, so the record that was only argued
        // with is not counted as repaired, and nothing about it was added to the schema either.
        assert_eq!(
            (o.applied.len(), o.already, o.novel.len()),
            (1, 0, 0),
            "{o:?}"
        );
        // An undo obeys the rule without needing to be told twice: the ledger never recorded a
        // protected field, so it holds no old value of one that a revert could write back.
        let o2 = in_place(
            &target,
            &fix,
            key,
            keep,
            Some(&undo),
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!((o2.applied.len(), o2.kept.len()), (1, 2), "{o2:?}");
        assert_eq!(std::fs::read_to_string(&target).unwrap(), text);
        // The proof of the file is asked under the same rule, or the run would refuse its own
        // output: the key keeps its value because it was told to, and is not blamed for it.
        assert!(verify(&target, &fix, key, keep).unwrap().is_ok());
        let strict = verify(&target, &fix, key, Rule::default()).unwrap();
        assert_eq!(
            strict.wrong,
            vec![String::from("{\"id\":1}"), String::from("{\"id\":2}")],
            "{strict:?}"
        );
        let wrote = std::fs::read_to_string(&undo).unwrap();
        assert!(!wrote.contains("answer"), "{wrote}");
        let back = in_place(
            &target,
            &from_ledgers(&[undo]).unwrap().fixes,
            key,
            keep,
            None,
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!(
            (back.applied.len(), back.repeated, back.kept.len()),
            (1, 0, 0),
            "{back:?}"
        );
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            concat!(
                "{\"id\":1,\"q\":\"old\",\"answer\":\"A\"}\n",
                "{\"id\":2,\"q\":\"keep\",\"answer\":\"B\"}\n",
            ),
            "the question goes back, the field the round gained is taken out, the key is untouched"
        );
        // A round that ignored the rule did write the column, so its ledger holds the answer the
        // rule protected had before it. An undo given the rule repairs everything else and refuses
        // that value: a revert cannot smuggle a decided column back in, even to restore its own.
        let deep = d.path().join("l2.jsonl");
        let o3 = in_place(
            &target,
            &fix,
            key,
            Rule::default(),
            Some(&deep),
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!((o3.applied.len(), o3.kept.len()), (2, 0), "{o3:?}");
        let back2 = in_place(
            &target,
            &from_ledgers(&[deep]).unwrap().fixes,
            key,
            keep,
            None,
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!((back2.applied.len(), back2.kept.len()), (1, 2), "{back2:?}");
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            concat!(
                "{\"id\":1,\"q\":\"old\",\"answer\":\"C\"}\n",
                "{\"id\":2,\"q\":\"keep\",\"answer\":\"D\"}\n",
            ),
            "every other value goes back and each answer stays as the round left it"
        );
    }

    /// The list of what a run writes is the other shape of the same protection, and the one a patch
    /// of whole records needs: such a patch carries the columns nobody meant to change, and a list of
    /// the leftovers is one that goes stale the day a corpus grows a field.
    #[test]
    fn a_run_writes_only_the_fields_it_was_given() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let undo = d.path().join("l.jsonl");
        let was = concat!(
            "{\"id\":1,\"q\":\"old\",\"answer\":\"A\",\"src\":\"p1\"}\n",
            "{\"id\":2,\"q\":\"keep\",\"answer\":\"B\"}\n",
        );
        put(&target, was);
        put(
            &patches,
            concat!(
                "{\"id\":1,\"q\":\"new\",\"answer\":\"C\",\"src\":\"p9\",\"note\":\"x\"}\n",
                "{\"id\":2,\"q\":\"keep\",\"answer\":\"B\"}\n",
            ),
        );
        let key = &[DEFAULT_KEY.to_string()];
        let q = String::from("q");
        let list = Rule {
            no_add: false,
            keep: &[],
            only: &[q],
        };
        let fix = fixes(&patches);
        let mut out = Vec::new();
        let o = merge(&target, &fix, key, list, &mut out).unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            concat!(
                "{\"id\":1,\"q\":\"new\",\"answer\":\"A\",\"src\":\"p1\"}\n",
                "{\"id\":2,\"q\":\"keep\",\"answer\":\"B\"}\n",
            ),
            "the question is the only column the round was given, and the rest is the file's own"
        );
        let kept: Vec<String> = o
            .kept
            .iter()
            .map(|k| format!("{}.{}:{}", k.key_json, k.field, k.line))
            .collect();
        assert_eq!(
            kept,
            vec![
                String::from(r#"{"id":1}.answer:1"#),
                String::from(r#"{"id":1}.src:1"#),
                String::from(r#"{"id":1}.note:1"#),
                String::from(r#"{"id":2}.answer:2"#),
            ],
            "{kept:?}"
        );
        // `note` is a field no record has: the list holds it back before the question of adding one
        // is asked, so an unlisted column cannot grow the schema without the other rule's help. And a
        // record whose patch said an unlisted thing is not counted as already right, because the run
        // never compared the field it was told to leave alone.
        assert_eq!(
            (o.applied.len(), o.already, o.novel.len()),
            (1, 0, 0),
            "{o:?}"
        );
        // A field both written and protected is written by neither: a campaign that names it in both
        // lists means it, and the report says so instead of the run picking a rule of its own.
        let answer = String::from("answer");
        let cross = Rule {
            no_add: false,
            keep: std::slice::from_ref(&answer),
            only: std::slice::from_ref(&answer),
        };
        let mut none = Vec::new();
        let o2 = merge(&target, &fix, key, cross, &mut none).unwrap();
        assert!(o2.applied.is_empty() && o2.kept.len() == 6, "{o2:?}");
        // An undo of such a round has the one column to put back, because nothing else reached the
        // record or the ledger.
        let o3 = in_place(
            &target,
            &fix,
            key,
            list,
            Some(&undo),
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!((o3.applied.len(), o3.kept.len()), (1, 4), "{o3:?}");
        let wrote = std::fs::read_to_string(&undo).unwrap();
        assert_eq!(wrote.matches("\"before\"").count(), 1, "{wrote}");
        assert!(
            !wrote.contains("answer") && !wrote.contains("note"),
            "{wrote}"
        );
        // The proof of the file is asked under the same list, or the run would blame the file for its
        // own rule; asked without it, the record the list held back is the one that disagrees.
        assert!(verify(&target, &fix, key, list).unwrap().is_ok());
        let strict = verify(&target, &fix, key, Rule::default()).unwrap();
        assert_eq!(
            strict.wrong,
            vec![String::from(r#"{"id":1}"#)],
            "{strict:?}"
        );
        let back = in_place(
            &target,
            &from_ledgers(&[undo]).unwrap().fixes,
            key,
            list,
            None,
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!((back.applied.len(), back.kept.len()), (1, 0), "{back:?}");
        assert_eq!(
            std::fs::read_to_string(&target).unwrap(),
            was,
            "the round undoes to the byte it started from"
        );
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
        assert!(verify(
            &target,
            &fixes(&patches),
            &[DEFAULT_KEY.into()],
            Rule::default()
        )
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

    /// A record written with a space after every comma and colon — the shape a hand-kept corpus and
    /// most JSON writers produce — is the shape a new field has to be written in, or the repair leaves
    /// one record whose last column is spelled differently from every column before it. The undo of
    /// that field is the harder half: the gap its comma sat in goes with it, so the file comes back the
    /// bytes it was, not those bytes with a run of whitespace grown in the middle.
    #[test]
    fn a_field_added_to_a_spaced_record_takes_its_spacing_and_leaves_it_on_undo() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let ledger = d.path().join("l.jsonl");
        let before = "{ \"id\" : 1 ,  \"q\" :  \"old\"  }\n";
        put(&target, before);
        put(&patches, "{\"id\":1,\"n\":7,\"m\":\"两\"}\n");
        let (text, o) = merged(&target, &patches);
        assert_eq!(
            text, "{ \"id\" : 1 ,  \"q\" :  \"old\" ,  \"n\" :  7 ,  \"m\" :  \"两\"  }\n",
            "{text}"
        );
        assert_eq!(o.applied[0].edits.len(), 2, "{o:?}");
        std::fs::write(&target, &text).unwrap();
        let body: String = o
            .applied
            .iter()
            .map(|a| format!("{}\n", ledger_line(&target, a, 1700000000)))
            .collect();
        put(&ledger, &body);
        let undo = from_ledger(&ledger).unwrap();
        let mut out = Vec::new();
        let back = merge(&target, &undo.fixes, &undo.key, Rule::default(), &mut out).unwrap();
        assert_eq!(back.applied.len(), 1, "{back:?}");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            before,
            "the round that added the fields left no mark behind"
        );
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
        assert!(e.to_string().contains("two different ways"), "{e}");
        // The rounds disagreeing are lines of one file, and the report shows what each line wanted, which
        // is the difference between a reader who settles it here and one who opens the file to find out.
        assert_eq!(e.disagreements().len(), 1);
        let said = e.summary(NAMED);
        for want in ["p.jsonl” line 1: \"a\"", "p.jsonl” line 2: \"b\""] {
            assert!(said.contains(want), "{want} missing from {said}");
        }
    }

    /// The reason the walk does not stop at the first disagreement: a campaign that learns of one per
    /// run spends an evening rerounding to meet the next, and the count is what tells a reader whether
    /// one round went stale or the whole campaign did.
    #[test]
    fn every_disagreement_is_named_not_the_first_one() {
        let d = dir();
        let first = d.path().join("p1.jsonl");
        let second = d.path().join("p2.jsonl");
        put(
            &first,
            "{\"id\":1,\"q\":\"A\",\"r\":\"x\"}\n{\"id\":2,\"q\":\"A\"}\n",
        );
        put(
            &second,
            "{\"id\":1,\"q\":\"B\",\"r\":\"y\"}\n{\"id\":2,\"q\":\"B\"}\n",
        );
        let e = load_many(&[first, second], &[DEFAULT_KEY.into()]).unwrap_err();
        assert_eq!(e.disagreements().len(), 3);
        let said = e.summary(NAMED);
        assert!(
            said.starts_with("The patches disagree about 3 fields of 2 records"),
            "{said}"
        );
        // Each field named is followed by the two sides it was said with, values included.
        assert_eq!(said.lines().count(), 1 + 3 * 3, "{said}");
        for want in ["\"q\" of the record {\"id\":1}", "\"r\"", "{\"id\":2}"] {
            assert!(said.contains(want), "{want} missing from {said}");
        }
        // Naming fewer is what a report with a hundred of them needs: the count stands, and the rest are
        // counted rather than quoted.
        let short = e.summary(1);
        assert!(short.contains("3 fields of 2 records"), "{short}");
        assert!(short.ends_with("… and 2 more"), "{short}");
        assert_eq!(short.matches("p1.jsonl").count(), 1, "{short}");
    }

    /// A field three rounds want three ways is one thing for a campaign to settle, not three, and the two
    /// pairs that prove it would leave a reader counting fields that are not there. Every value the rounds
    /// asked for is shown, because choosing among them is the work the report exists to enable.
    #[test]
    fn three_rounds_over_one_field_are_one_disagreement_with_three_sides() {
        let d = dir();
        let one = d.path().join("p1.jsonl");
        let two = d.path().join("p2.jsonl");
        let three = d.path().join("p3.jsonl");
        put(&one, "{\"id\":1,\"q\":\"X\"}\n");
        put(&two, "{\"id\":1,\"q\":\"Y\"}\n");
        put(&three, "{\"id\":1,\"q\":\"Z\"}\n");
        let e = load_many(&[one, two, three], &[DEFAULT_KEY.into()]).unwrap_err();
        let apart = e.disagreements();
        assert_eq!(
            apart.len(),
            1,
            "one field, however many rounds want it differently"
        );
        assert_eq!(apart[0].sides.len(), 3, "{apart:?}");
        let said = e.summary(NAMED);
        assert!(
            said.starts_with("The patches disagree about 1 field of 1 record"),
            "{said}"
        );
        assert!(said.contains("three different ways"), "{said}");
        for want in ["\"X\"", "\"Y\"", "\"Z\""] {
            assert!(said.contains(want), "{want} missing from {said}");
        }
    }

    /// A round that takes a field out and a round that writes a value into it are a disagreement like any
    /// other, and the one that asks for the removal has no value to show — so it says what it asks for.
    #[test]
    fn a_round_that_removes_a_field_says_so_instead_of_showing_a_value() {
        let d = dir();
        let one = d.path().join("p1.jsonl");
        let two = d.path().join("p2.jsonl");
        put(&one, "{\"id\":1,\"note\":null}\n");
        put(&two, "{\"id\":1,\"note\":\"kept\"}\n");
        let e = load_many_removals(&[one, two], &[DEFAULT_KEY.into()]).unwrap_err();
        let apart = e.disagreements();
        assert_eq!(apart.len(), 1);
        assert!(apart[0].sides[0].removes, "{apart:?}");
        let said = e.summary(NAMED);
        assert!(said.contains("line 1: the field is to go"), "{said}");
        assert!(said.contains("line 1: \"kept\""), "{said}");
    }

    /// The gap a merge patch closes: a round that left a record holding less than it was asked to say
    /// has nothing for an ordinary patch to name, so the only run that could carry it read the ledger
    /// forward. A null is what the record is to stop holding, and the same bytes are a value to a run
    /// that was not told otherwise, because a corpus can hold a column of them.
    #[test]
    fn a_null_of_a_merge_patch_takes_the_field_out() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\",\"note\":\"x\"}\n");
        put(&patches, "{\"id\":1,\"note\":null}\n");
        let plain = fixes(&patches);
        assert_eq!(
            plain[0].fields[0].1,
            Value::Set(b"null".to_vec()),
            "the plain reading writes the bytes it was handed"
        );
        let merged = load_removals(&patches, &[DEFAULT_KEY.into()]).unwrap();
        assert_eq!(
            merged[0].fields,
            vec![(String::from("note"), Value::Remove)],
            "a field named last, with no comma after it, is still the same token"
        );
        let mut out = Vec::new();
        let o = merge(
            &target,
            &merged,
            &[DEFAULT_KEY.into()],
            Rule::default(),
            &mut out,
        )
        .unwrap();
        assert_eq!(o.applied.len(), 1);
        assert_eq!(String::from_utf8(out).unwrap(), "{\"id\":1,\"q\":\"a\"}\n");
    }

    /// Two fields gone from one record is the case the comma between them belongs to neither, which an
    /// undo could make of a round that added two fields and a merge patch makes of one line.
    #[test]
    fn a_merge_patch_taking_two_fields_out_leaves_no_dangling_comma() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(
            &target,
            "{\"id\":1,\"a\":1,\"b\":2,\"c\":3}\n{\"id\":2,\"q\":\"x\",\"b\":9}\n",
        );
        put(
            &patches,
            "{\"id\":1,\"a\":null,\"b\":null}\n{\"id\":2,\"q\": null}\n",
        );
        let (text, o) = {
            let f = load_removals(&patches, &[DEFAULT_KEY.into()]).unwrap();
            let mut out = Vec::new();
            let o = merge(
                &target,
                &f,
                &[DEFAULT_KEY.into()],
                Rule::default(),
                &mut out,
            )
            .unwrap();
            (String::from_utf8(out).unwrap(), o)
        };
        assert_eq!(
            text, "{\"id\":1,\"c\":3}\n{\"id\":2,\"b\":9}\n",
            "the last field of a record keeps the record readable"
        );
        assert_eq!(o.applied.len(), 2);
        assert_eq!(o.already, 0);
    }

    /// A merge patch is run twice as often as it is written — a campaign re-applies the folder it has —
    /// so a null naming a field the record lacks has to be nothing rather than the new column --no-add
    /// exists to refuse.
    #[test]
    fn a_null_of_a_field_the_record_lacks_is_nothing_to_do() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n");
        put(&patches, "{\"id\":1,\"explaintion\":null}\n");
        let f = load_removals(&patches, &[DEFAULT_KEY.into()]).unwrap();
        let mut out = Vec::new();
        let o = merge(
            &target,
            &f,
            &[DEFAULT_KEY.into()],
            Rule {
                no_add: true,
                ..Default::default()
            },
            &mut out,
        )
        .unwrap();
        assert!(
            o.novel.is_empty(),
            "taking nothing out is not growing a column"
        );
        assert!(o.applied.is_empty());
        assert_eq!(o.already, 1);
        assert_eq!(String::from_utf8(out).unwrap(), "{\"id\":1,\"q\":\"a\"}\n");
    }

    /// A round that wrote a value and a later round that says null are two claims about one field, and
    /// choosing between them by the order the files happened to be read is how a campaign loses one.
    #[test]
    fn a_null_and_a_value_about_one_field_name_both_rounds() {
        let d = dir();
        let first = d.path().join("p1.jsonl");
        let second = d.path().join("p2.jsonl");
        put(&first, "{\"id\":1,\"q\":\"a\"}\n");
        put(&second, "{\"id\":1,\"q\":null}\n");
        let e = load_many_removals(&[first.clone(), second], &[DEFAULT_KEY.into()])
            .unwrap_err()
            .to_string();
        assert!(e.contains("two different ways"), "{e}");
        assert!(e.contains("p1.jsonl"), "{e}");
        assert!(e.contains("p2.jsonl"), "{e}");
        // The round that wants the field gone is named for what it asks rather than for a value.
        assert!(e.contains("line 1: \"a\""), "{e}");
        assert!(e.contains("line 1: the field is to go"), "{e}");
        // Read as values, the same two lines are the same disagreement about a field.
        assert!(load_many(&[first, d.path().join("p2.jsonl")], &[DEFAULT_KEY.into()]).is_err());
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
        let o = merge(
            &target,
            &f,
            &[DEFAULT_KEY.into()],
            Rule::default(),
            &mut out,
        )
        .unwrap();
        assert_eq!(o.applied.len(), 2);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "{\"id\":1,\"q\":\"A\",\"note\":\"watch\"}\n{\"id\":2,\"q\":\"B\"}\n"
        );
    }

    /// A campaign merges the rounds that spoke of one record, and a field only the later round named has
    /// to be reported against *that* round: sent to the file that first took the record up, a reader
    /// finds no claim there to correct.
    #[test]
    fn a_refused_field_is_reported_against_the_round_that_named_it() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let first = d.path().join("p1.jsonl");
        let second = d.path().join("p2.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n");
        put(&first, "{\"id\":1,\"q\":\"A\"}\n{\"id\":2,\"q\":\"B\"}\n");
        put(&second, "{\"id\":1,\"explaintion\":\"x\"}\n");
        let f = load_many(&[first.clone(), second.clone()], &[DEFAULT_KEY.into()]).unwrap();
        let mut out = Vec::new();
        let o = merge(
            &target,
            &f,
            &[DEFAULT_KEY.into()],
            Rule {
                no_add: true,
                ..Default::default()
            },
            &mut out,
        )
        .unwrap();
        assert_eq!(o.novel.len(), 1, "{o:?}");
        let n = &o.novel[0];
        assert_eq!(n.field, "explaintion", "{n:?}");
        assert_eq!(n.patch.as_deref(), Some(second.as_path()), "{n:?}");
        assert_eq!(n.line, 1, "the second round's line: {n:?}");
        // A field the first round wrote keeps that round's mention, which is what the merged fix was
        // born with and what a report about it has always named.
        let (line, at) = f[0].spoke_of("q");
        assert_eq!(
            (line, at.as_deref()),
            (1, Some(first.as_path())),
            "{line} {at:?}"
        );
    }

    #[test]
    fn two_patch_files_that_disagree_name_themselves() {
        let d = dir();
        let first = d.path().join("p1.jsonl");
        let second = d.path().join("p2.jsonl");
        put(&first, "{\"id\":1,\"q\":\"A\"}\n");
        put(&second, "{\"id\":1,\"q\":\"B\"}\n");
        let e = load_many(&[first, second], &[DEFAULT_KEY.into()])
            .unwrap_err()
            .to_string();
        assert!(e.contains("p1.jsonl” line 1"), "{e}");
        assert!(e.contains("p2.jsonl” line 1"), "{e}");
        assert!(e.contains("two different ways"), "{e}");
        // The values are the point of the report: a reader who has them decides there and then.
        assert!(e.contains("line 1: \"A\""), "{e}");
        assert!(e.contains("line 1: \"B\""), "{e}");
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
            Rule::default(),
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

    /// Rounds about different files undo one at a time: a campaign keeps its rounds in the ledger it
    /// chose rather than in one each records file owns, and the record `{"id":1}` of two files is two
    /// records. What no two rounds may disagree about is the key, since one match finds the records of
    /// every round.
    #[test]
    fn ledgers_about_several_files_undo_one_at_a_time() {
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
        let ledgers = [one.clone(), two.clone()];
        for (name, before) in [("r.jsonl", "\"a\""), ("other.jsonl", "\"b\"")] {
            let undo = undo_written(&ledgers, &d.path().join(name)).unwrap();
            assert_eq!(
                undo.fixes[0].fields,
                vec![(String::from("q"), Value::Set(before.as_bytes().to_vec()))],
                "{name}"
            );
            let left: Vec<String> = undo
                .others
                .iter()
                .map(|p| p.display().to_string())
                .collect();
            let other = if name == "r.jsonl" {
                "other.jsonl"
            } else {
                "r.jsonl"
            };
            assert_eq!(left, vec![String::from(other)], "{name}");
        }
        // Asked about nothing, the undo writes the first file the campaign named and no other.
        let undo = from_ledgers(&ledgers).unwrap();
        assert_eq!(
            (undo.target.as_deref(), undo.others.as_slice()),
            (
                Some(Path::new("r.jsonl")),
                &[PathBuf::from("other.jsonl")][..]
            )
        );

        let other_key = "{\"at\":7,\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"exam\":\"2025\"},\"changes\":[{\"field\":\"q\",\"before\":\"c\",\"after\":\"z\",\"added\":false}]}\n";
        put(&two, other_key);
        let e = from_ledgers(&[one, two]).unwrap_err();
        assert!(e.contains("another key"), "{e}");
    }

    /// The damage a campaign's shared ledger used to do: one ledger holding the rounds of two records
    /// files, an undo of one file writing the other's old values into it, and the run then reporting
    /// the write as verified because the file did end up saying what the corrections said.
    #[test]
    fn a_shared_ledger_restores_the_file_it_names() {
        let d = dir();
        let e = d.path().join("e.jsonl");
        let f = d.path().join("f.jsonl");
        put(&e, "{\"id\":1,\"q\":\"x\"}\n");
        put(&f, "{\"id\":1,\"q\":\"x\"}\n");
        let camp = d.path().join("camp.jsonl");
        put(
            &camp,
            "{\"at\":5,\"file\":\"e.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"first\",\"after\":\"x\",\"added\":false}]}\n\
             {\"at\":6,\"file\":\"f.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"second\",\"after\":\"x\",\"added\":false}]}\n",
        );
        let ledgers = [camp];
        for (one, want) in [(&e, "first"), (&f, "second")] {
            let undo = undo_written(&ledgers, one).unwrap();
            let mut out = Vec::new();
            merge(one, &undo.fixes, &undo.key, Rule::default(), &mut out).unwrap();
            assert_eq!(
                String::from_utf8(out).unwrap(),
                format!("{{\"id\":1,\"q\":\"{want}\"}}\n"),
                "{}",
                one.display()
            );
        }
        // A file the campaign never repaired is refused, because an undo that writes nothing still
        // reads as a job done.
        let g = d.path().join("g.jsonl");
        put(&g, "{\"id\":1,\"q\":\"third\"}\n");
        let e = undo_written(&ledgers, &g).unwrap_err();
        for name in ["g.jsonl", "e.jsonl", "f.jsonl"] {
            assert!(e.contains(name), "{e}");
        }
    }

    /// A folder belongs to a file's name: the record `{"id":1}` of `in/e.jsonl` and of `e.jsonl` are
    /// two records, and a ledger that says which entry came from where must not have one file's old
    /// values written into the other, however alike the two names read.
    #[test]
    fn two_files_of_one_name_in_two_folders_are_two_records_files() {
        let d = dir();
        std::fs::create_dir_all(d.path().join("in")).unwrap();
        std::fs::create_dir_all(d.path().join("out")).unwrap();
        let deep = d.path().join("in/e.jsonl");
        let bare = d.path().join("e.jsonl");
        let third = d.path().join("out/e.jsonl");
        for one in [&deep, &bare, &third] {
            put(one, "{\"id\":1,\"q\":\"now\"}\n");
        }
        let entry = |at: u64, file: &Path, before: &str| {
            format!(
                "{{\"at\":{at},\"file\":{},\"line\":1,\"key\":{{\"id\":1}},\"changes\":[{{\"field\":\"q\",\"before\":\"{before}\",\"after\":\"now\",\"added\":false}}]}}\n",
                name(&file.display().to_string())
            )
        };
        let camp = d.path().join("camp.jsonl");
        put(
            &camp,
            &format!(
                "{}{}",
                entry(5, &deep, "deep-was"),
                entry(6, &bare, "bare-was")
            ),
        );
        let ledgers = [camp];
        for (one, was) in [(&deep, "deep-was"), (&bare, "bare-was")] {
            let undo = undo_written(&ledgers, one).unwrap();
            assert_eq!(
                undo.fixes[0].fields,
                vec![(
                    String::from("q"),
                    Value::Set(format!("\"{was}\"").into_bytes())
                )],
                "{}",
                one.display()
            );
            assert_eq!(undo.others.len(), 1, "{undo:?}");
        }
        // The third file of the same name is neither of the two the entries named, so nothing here
        // puts it back.
        let e = undo_written(&ledgers, &third).unwrap_err();
        for name in ["deep-was", "bare-was"] {
            assert!(!e.contains(name), "{e}");
        }
        assert!(e.contains("out/e.jsonl"), "{e}");
    }

    /// The list a campaign undo walks: every file the ledgers named, spelled once, oldest round first,
    /// and within a ledger in the order its entries were written — the order the campaign worked
    /// through its files, which is what a person reading the report of the undo expects.
    #[test]
    fn campaign_files_lists_each_file_once_in_the_order_the_rounds_named_them() {
        let d = dir();
        let entry = |at: u64, file: &str, key: u64| {
            format!(
                "{{\"at\":{at},\"file\":\"{file}\",\"line\":1,\"key\":{{\"id\":{key}}},\"changes\":[{{\"field\":\"q\",\"before\":\"was\",\"after\":\"now\",\"added\":false}}]}}\n"
            )
        };
        let late = d.path().join("late.jsonl");
        put(
            &late,
            &format!(
                "{}{}{}",
                entry(9, "f.jsonl", 1),
                entry(3, "e.jsonl", 1),
                entry(7, "e.jsonl", 2)
            ),
        );
        let early = d.path().join("early.jsonl");
        put(&early, &entry(1, "g.jsonl", 1));
        let got = campaign_files(&[early, late]).unwrap();
        let names: Vec<String> = got.iter().map(|p| p.display().to_string()).collect();
        // `early` holds the older round, so its file comes first; `late` wrote of f before it wrote of
        // e, and e is named once although two of its rounds are in there.
        assert_eq!(names, vec!["g.jsonl", "f.jsonl", "e.jsonl"]);
    }

    /// The plan a campaign walk is run over: one step per file the ledgers name, in the order the rounds
    /// named them, each with where the file stands now — under the name the ledger spelled, beside the
    /// ledger that recorded its rounds, or nowhere at all. The walk itself is the command line's and the
    /// window's, so this is where the two can no longer disagree about which files a campaign has.
    #[test]
    fn a_campaign_plan_names_each_file_once_with_where_it_stands_now() {
        let d = dir();
        let logs = d.path().join("logs");
        std::fs::create_dir_all(&logs).unwrap();
        let led = |name: &str, body: &str| {
            let at = logs.join(name);
            put(&at, body);
            at
        };
        // A file that is still where the round said it was, a file whose folder moved out from under the
        // name the ledger spells but which is sitting beside the ledger itself, and a file that is gone.
        let here = d.path().join("f.jsonl");
        put(&here, "{\"id\":1,\"q\":\"now\"}\n");
        put(&logs.join("e.jsonl"), "{\"id\":1,\"q\":\"now\"}\n");
        let stale = d.path().join("gone").join("e.jsonl");
        let lost = d.path().join("gone").join("z.jsonl");
        let entry = |at: u64, file: &Path, key: u64| {
            format!(
                "{{\"at\":{at},\"file\":{},\"line\":1,\"key\":{{\"id\":{key}}},\"changes\":[{{\"field\":\"q\",\"before\":\"was\",\"after\":\"now\",\"added\":false}}]}}\n",
                name(&file.display().to_string())
            )
        };
        // Read oldest round first, which is the order a person watching the campaign worked in — and the
        // later ledger names its files in the other order, so the sort cannot come from the arguments.
        let late = led(
            "late.jsonl",
            &format!("{}{}", entry(7, &lost, 1), entry(5, &here, 1)),
        );
        let early = led(
            "early.jsonl",
            &format!("{}{}", entry(1, &stale, 1), entry(3, &here, 2)),
        );
        let rounds = Rounds::read(&[late, early]).unwrap();
        let plan = campaign_plan(&rounds);
        let named: Vec<&Path> = plan.iter().map(|f| f.named.as_path()).collect();
        assert_eq!(named, vec![stale.as_path(), here.as_path(), lost.as_path()]);
        // The moved file is the one beside the ledger that recorded its rounds, the file still in place
        // keeps its own name, and the file nobody can open is named without being written.
        assert_eq!(
            plan[0].at.as_deref(),
            Some(logs.join("e.jsonl").as_path()),
            "a ledger's rounds are found beside the ledger"
        );
        assert_eq!(plan[1].at.as_deref(), Some(here.as_path()));
        assert_eq!(
            plan[2].at, None,
            "an archived output leaves its rounds in the ledger and nothing to write"
        );
    }

    /// The rule that says whether a campaign is settled, which both the exit code and the window's
    /// sentence read: a write and a check count a file that took nothing the other way round, a file
    /// nobody can reach leaves its rounds standing either way, and a refusal is its own answer rather
    /// than a 1 that reads as an unfinished run.
    #[test]
    fn the_campaign_verdict_says_what_leaves_a_campaign_standing() {
        let counts = |settled, nothing, missing, refused, unwritten| CampaignCounts {
            settled,
            nothing,
            missing,
            refused,
            unwritten,
        };
        // A write: every file put back, or already saying what its rounds left, settles the campaign, and
        // a file that had nothing to take is outvoted by the files that did.
        assert_eq!(counts(4, 0, 0, 0, 0).code(false, false), 0);
        assert_eq!(counts(3, 1, 0, 0, 0).code(false, false), 0);
        // Nothing put back anywhere is the whole campaign undone in none of its files.
        assert_eq!(counts(0, 2, 0, 0, 0).code(false, false), 1);
        // A file the ledgers name and nobody can find is left standing, however many others were written.
        assert_eq!(counts(3, 0, 1, 0, 0).code(false, false), 1);
        // Corrections the records would not take are a finding a plain run reports and a `--strict` one
        // refuses to call success.
        assert_eq!(counts(2, 0, 0, 0, 3).code(false, false), 0);
        assert_eq!(counts(2, 0, 0, 0, 3).code(false, true), 1);
        // A check: one file still disagreeing is enough for the campaign not to be clean, and a file that
        // agrees is what the run was asking about, so it counts for nothing either way.
        assert_eq!(counts(3, 1, 0, 0, 0).code(true, false), 1);
        assert_eq!(counts(3, 0, 0, 0, 0).code(true, false), 0);
        assert_eq!(counts(0, 0, 1, 0, 0).code(true, true), 1);
        // A refusal is not an unfinished run: it says the walk was handed something it would not do.
        assert_eq!(counts(2, 0, 0, 1, 0).code(false, false), 2);
        assert_eq!(counts(0, 0, 0, 1, 0).code(true, true), 2);
        // The denominator the counts line is read against, which is the plan's length rather than a fifth
        // counter the walk has to remember to grow.
        assert_eq!(counts(2, 1, 1, 1, 4).total(), 5);
    }

    /// The entries of a campaign are gathered by file once, and a file two rounds spelled two ways is
    /// still one file: the undo of it has to carry the entries of both spellings, because the records they
    /// describe are the same records, and the sibling's entries have to stay out of it.
    #[test]
    fn rounds_gather_the_entries_of_a_file_however_its_rounds_spelled_it() {
        let d = dir();
        let entry = |at: u64, file: &str, key: u64, was: &str| {
            format!(
                "{{\"at\":{at},\"file\":\"{file}\",\"line\":{key},\"key\":{{\"id\":{key}}},\"changes\":[{{\"field\":\"q\",\"before\":\"{was}\",\"after\":\"now\",\"added\":false}}]}}\n"
            )
        };
        let one = d.path().join("one.jsonl");
        put(
            &one,
            &format!(
                "{}{}",
                entry(1, "e.jsonl", 1, "first"),
                entry(2, "/here/e.jsonl", 2, "second"),
            ),
        );
        let two = d.path().join("two.jsonl");
        put(&two, &entry(3, "f.jsonl", 1, "third"));
        let got = Rounds::read(&[one, two]).unwrap();
        let names: Vec<String> = got
            .files()
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        assert_eq!(names, vec!["e.jsonl", "f.jsonl"]);
        let undo = got.undo(Path::new("here/e.jsonl"), false).unwrap();
        let keys: Vec<&str> = undo.fixes.iter().map(|f| f.key_json.as_str()).collect();
        assert_eq!(keys, [r#"{"id":1}"#, r#"{"id":2}"#]);
        assert_eq!(
            undo.fixes[0].fields[0].1,
            Value::Set(br#""first""#.to_vec())
        );
        assert_eq!(
            undo.fixes[1].fields[0].1,
            Value::Set(br#""second""#.to_vec()),
            "the round that spelled the file by its folder describes the same records file"
        );
        let others: Vec<String> = undo
            .others
            .iter()
            .map(|p| p.display().to_string())
            .collect();
        assert_eq!(others, vec!["f.jsonl"]);
    }

    /// The same entries read forward, which is what a replay writes: the newest round's value of a field
    /// wins, a field the newest round took out is expected gone rather than back to what an earlier one
    /// found, and the rounds of the sibling file stay out of the write exactly as they do for an undo.
    #[test]
    fn a_replay_folds_each_file_to_the_newest_value_its_rounds_left() {
        let d = dir();
        let led = |name: &str, body: &str| {
            put(&d.path().join(name), body);
            d.path().join(name)
        };
        // One round of one file, two fields: `q` rewritten and `tag` taken out, and a second round of
        // the same record saying something the first does not, so the fold has an order to keep.
        let first = led(
            "first.jsonl",
            concat!(
                "{\"at\":1,\"file\":\"e.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[\
                 {\"field\":\"q\",\"before\":\"first\",\"after\":\"one\",\"added\":false}]}\n",
                "{\"at\":2,\"file\":\"/here/e.jsonl\",\"line\":2,\"key\":{\"id\":2},\"changes\":[\
                 {\"field\":\"q\",\"before\":\"second\",\"after\":\"two\",\"added\":false},\
                 {\"field\":\"tag\",\"before\":\"T\",\"after\":\"!\",\"gone\":true}]}\n",
            ),
        );
        let later = led(
            "later.jsonl",
            concat!(
                "{\"at\":4,\"file\":\"e.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[\
                 {\"field\":\"q\",\"before\":\"one\",\"after\":\"last\",\"added\":false}]}\n",
                "{\"at\":5,\"file\":\"f.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[\
                 {\"field\":\"q\",\"before\":\"third\",\"after\":\"now\",\"added\":false}]}\n",
            ),
        );
        let got = Rounds::read(&[later, first]).unwrap();
        let back = got.undo(Path::new("here/e.jsonl"), false).unwrap();
        let on = got.replay(Path::new("here/e.jsonl"), false).unwrap();
        assert_eq!(on.key, vec![String::from("id")]);
        // Read back, the record goes to what the oldest round found and the field the round took out
        // comes back; read forward, it stays with what the newest left and the field stays gone.
        assert_eq!(
            back.fixes[0].fields,
            vec![(String::from("q"), Value::Set(br#""first""#.to_vec()))],
            "{:?}",
            back.fixes[0]
        );
        assert_eq!(
            back.fixes[1].fields,
            vec![
                (String::from("q"), Value::Set(br#""second""#.to_vec())),
                (String::from("tag"), Value::Set(br#""T""#.to_vec())),
            ],
            "{:?}",
            back.fixes[1]
        );
        assert_eq!(
            on.fixes[0].fields,
            vec![(String::from("q"), Value::Set(br#""last""#.to_vec()))],
            "the later round's value wins a replay"
        );
        assert_eq!(
            on.fixes[1].fields,
            vec![
                (String::from("q"), Value::Set(br#""two""#.to_vec())),
                (String::from("tag"), Value::Remove),
            ],
            "a field the newest round took out is taken out again"
        );
        let others: Vec<String> = on.others.iter().map(|p| p.display().to_string()).collect();
        assert_eq!(others, vec!["f.jsonl"], "the sibling keeps its own rounds");
    }

    /// A round that recorded an entry without naming its file is the ordinary single repair, and a
    /// campaign that did it once among named rounds still has that entry belong to whichever file is put
    /// back — which is why the nameless entries join every row rather than none.
    #[test]
    fn rounds_join_the_entries_that_named_no_file_to_the_file_put_back() {
        let d = dir();
        let named = d.path().join("named.jsonl");
        let said = |at: u64, file: Option<&str>, key: u64, was: &str| {
            let where_ = match file {
                Some(have) => format!("\"file\":\"{have}\","),
                None => String::new(),
            };
            format!(
                "{{\"at\":{at},{where_}\"line\":{key},\"key\":{{\"id\":{key}}},\"changes\":[{{\"field\":\"q\",\"before\":\"{was}\",\"after\":\"now\",\"added\":false}}]}}\n"
            )
        };
        put(
            &named,
            &format!(
                "{}{}",
                said(1, Some("e.jsonl"), 1, "first"),
                said(2, None, 2, "second")
            ),
        );
        let got = Rounds::read(&[named]).unwrap();
        let undo = got.undo(Path::new("e.jsonl"), false).unwrap();
        let keys: Vec<&str> = undo.fixes.iter().map(|f| f.key_json.as_str()).collect();
        assert_eq!(keys, [r#"{"id":1}"#, r#"{"id":2}"#]);
        assert!(undo.others.is_empty(), "{:?}", undo.others);
    }

    /// What a campaign left each file saying, which is the same ledger read forward instead of back: the
    /// newest round's value of a field wins, and a field a later round took out is expected to be gone
    /// rather than to hold the value an earlier one wrote.
    #[test]
    fn campaign_state_folds_each_file_to_what_its_last_round_left() {
        let d = dir();
        let change = |at: u64, file: &str, key: u64, what: &str| {
            format!(
                "{{\"at\":{at},\"file\":\"{file}\",\"line\":{key},\"key\":{{\"id\":{key}}},\"changes\":[{{\"field\":{what},\"added\":false}}]}}\n"
            )
        };
        let early = d.path().join("early.jsonl");
        put(
            &early,
            &format!(
                "{}{}",
                change(
                    1,
                    "e.jsonl",
                    1,
                    "\"q\",\"before\":\"a\",\"after\":\"first\""
                ),
                change(
                    2,
                    "e.jsonl",
                    2,
                    "\"q\",\"before\":\"b\",\"after\":\"second\""
                )
            ),
        );
        let camp = d.path().join("camp.jsonl");
        put(
            &camp,
            &format!(
                "{}{}{}",
                // One entry, two fields: the round rewrote `q` and added `tag` to the same record.
                "{\"at\":5,\"file\":\"e.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[\
                 {\"field\":\"q\",\"before\":\"first\",\"after\":\"newest\",\"added\":false},\
                 {\"field\":\"tag\",\"before\":null,\"after\":\"T\",\"added\":true}]}\n",
                // A removal is a field the file is expected not to hold, which is the opposite of what
                // an undo of the same entry writes back.
                "{\"at\":6,\"file\":\"e.jsonl\",\"line\":2,\"key\":{\"id\":2},\"changes\":[\
                 {\"field\":\"q\",\"before\":\"second\",\"after\":\"!\",\"added\":false,\"gone\":true}]}\n",
                // A ledger written before the `gone` flag carried it marked the removal in `after`.
                change(7, "f.jsonl", 9, "\"q\",\"before\":\"z\",\"after\":\"!\"")
            ),
        );
        let got = campaign_state(&[camp.clone(), early.clone()]).unwrap();
        assert_eq!(got.key, vec![String::from("id")]);
        // `early` holds the older round although it was named second, so its files come first.
        let names: Vec<String> = got
            .files
            .iter()
            .map(|s| s.file.display().to_string())
            .collect();
        assert_eq!(names, vec!["e.jsonl", "f.jsonl"]);
        let e = &got.files[0];
        assert_eq!((e.rounds, e.entries, e.records, e.changes), (2, 4, 2, 5));
        // The same entries read backward: what the oldest round found, with a field it added expected
        // to be gone, which is the state an undo leaves rather than the one a campaign ended on.
        assert_eq!(
            e.before[0].fields,
            vec![
                (String::from("q"), Value::Set(b"\"a\"".to_vec())),
                (String::from("tag"), Value::Remove),
            ],
            "{:?}",
            e.before[0]
        );
        assert_eq!(e.left.len(), 2, "{:?}", e.left);
        assert_eq!(e.left[0].key, vec![String::from("n1")]);
        assert_eq!(
            e.left[0].fields,
            vec![
                (String::from("q"), Value::Set(b"\"newest\"".to_vec())),
                (String::from("tag"), Value::Set(b"\"T\"".to_vec())),
            ],
            "{:?}",
            e.left[0]
        );
        assert_eq!(e.left[1].fields, vec![(String::from("q"), Value::Remove)]);
        // The fold keeps the record the oldest round wrote and replaces its values, so a record two
        // rounds spoke of names the first of them: no one ledger holds the whole of what the file is
        // expected to say, which is why a reconciliation reports keys rather than sources.
        assert_eq!(e.left[0].from.as_ref(), Some(&early));
        let f = &got.files[1];
        assert_eq!((f.rounds, f.entries, f.records, f.changes), (1, 1, 1, 1));
        assert_eq!(f.left[0].fields, vec![(String::from("q"), Value::Remove)]);
    }

    /// Entries that name no file are the ledger of one repair, which belongs to whatever file the run is
    /// putting back, and a lone name a ledger spells is read the same way once that name leads nowhere —
    /// which makes the ledger the record of a file the run renamed rather than of one still sitting there.
    #[test]
    fn a_ledger_that_names_no_file_answers_for_the_one_asked_about() {
        let d = dir();
        let want = d.path().join("r.jsonl");
        put(&want, "{\"id\":1,\"q\":\"x\"}\n");
        let led = d.path().join("l.jsonl");
        put(&led, "{\"at\":5,\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"x\",\"added\":false}]}\n");
        let undo = undo_written(std::slice::from_ref(&led), &want).unwrap();
        assert_eq!(undo.fixes.len(), 1);
        assert!(undo.others.is_empty(), "{undo:?}");
        // A copy of a round can be asked whether it still says what the rounds left, because the question
        // writes nothing and the copy is the file being held: the one name in the ledger answers for it.
        let camp = d.path().join("l2.jsonl");
        put(&camp, "{\"at\":5,\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"x\",\"added\":false}]}\n");
        let copy = d.path().join("copy.jsonl");
        put(&copy, "{\"id\":1,\"q\":\"x\"}\n");
        let rounds = Rounds::read(std::slice::from_ref(&camp)).unwrap();
        let asked = rounds.undo(&copy, true).unwrap();
        assert_eq!((asked.fixes.len(), asked.others.len()), (1, 0), "{asked:?}");
        // The same pairing is refused where a write follows, which is the guess that costs a record: the
        // name still opens `r.jsonl` beside the ledger, so those rounds are that file's values, and
        // writing them into the copy gives back what the copy never lost.
        let e = undo_written(std::slice::from_ref(&camp), &copy).unwrap_err();
        assert!(e.contains("still there to be put back"), "{e}");
        for name in ["copy.jsonl", "r.jsonl"] {
            assert!(e.contains(name), "{e}");
        }
        // A file the ledger names is put back by its own name, and a ledger naming no file at all answers
        // for whichever file the run is putting back.
        assert_eq!(undo_written(&[led], &want).unwrap().fixes.len(), 1);
        let bare = d.path().join("l3.jsonl");
        put(&bare, "{\"at\":5,\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"x\",\"added\":false}]}\n");
        assert_eq!(
            undo_written(std::slice::from_ref(&bare), &copy)
                .unwrap()
                .fixes
                .len(),
            1
        );
    }

    /// The window's replay reads the ledger of the run before it the way its undo does, with the same
    /// caution about a name that is a leftover rather than a choice, and writes what the rounds left
    /// instead of the values they found.
    #[test]
    fn a_replay_written_from_the_ledger_box_reads_the_rounds_forward() {
        let d = dir();
        let want = d.path().join("r.jsonl");
        put(&want, "{\"id\":1,\"q\":\"x\",\"tag\":\"T\"}\n");
        let led = d.path().join("l.jsonl");
        put(&led, "{\"at\":5,\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"x\",\"added\":false},{\"field\":\"tag\",\"before\":\"T\",\"after\":\"gone\",\"gone\":true}]}\n");
        let on = replay_written(std::slice::from_ref(&led), &want).unwrap();
        assert!(on.others.is_empty(), "{on:?}");
        assert_eq!(
            on.fixes[0].fields,
            vec![
                (String::from("q"), Value::Set(br#""x""#.to_vec())),
                (String::from("tag"), Value::Remove),
            ],
            "the forward read takes the field out, which is what no patch file can say"
        );
        // A ledger whose one name still opens a file beside the one asked about holds that file's rounds,
        // and writing them here is the guess that costs a record — the same refusal an undo gives.
        let camp = d.path().join("l2.jsonl");
        put(&camp, "{\"at\":5,\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"x\",\"added\":false}]}\n");
        let copy = d.path().join("copy.jsonl");
        put(&copy, "{\"id\":1,\"q\":\"x\"}\n");
        let e = replay_written(std::slice::from_ref(&camp), &copy).unwrap_err();
        assert!(e.contains("still there to be put back"), "{e}");
        assert!(e.contains("was written from"), "{e}");
        // Once the name leads nowhere it is this file's older name, and the replay reads it.
        std::fs::remove_file(&want).unwrap();
        assert_eq!(
            replay_written(std::slice::from_ref(&camp), &copy)
                .unwrap()
                .fixes
                .len(),
            1
        );
    }

    /// The name a lone round carries is stale rather than foreign once nothing opens it, which is the
    /// state a records file is left in by a rename, and the run that renamed it is the one holding the
    /// only copy of what the file was.
    #[test]
    fn a_renamed_records_file_is_the_one_its_stale_ledger_name_answers_for() {
        let d = dir();
        let led = d.path().join("l.jsonl");
        put(&led, "{\"at\":5,\"file\":\"old.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"x\",\"added\":false}]}\n");
        let moved = d.path().join("new.jsonl");
        put(&moved, "{\"id\":1,\"q\":\"x\"}\n");
        let old = d.path().join("old.jsonl");
        let undo = undo_written(std::slice::from_ref(&led), &moved).unwrap();
        assert_eq!(
            undo.fixes[0].fields,
            vec![(String::from("q"), Value::Set(b"\"a\"".to_vec()))],
            "{undo:?}"
        );
        assert!(undo.others.is_empty(), "{undo:?}");
        // Beside the ledger counts as found, because that is where a campaign run from a repository root
        // leaves its records when the same command is read back from the folder of what it logged.
        let there = d.path().join("old.jsonl");
        put(&there, "{\"id\":1,\"q\":\"x\"}\n");
        let e = undo_written(std::slice::from_ref(&led), &moved).unwrap_err();
        assert!(e.contains("still there to be put back"), "{e}");
        assert!(e.contains("old.jsonl"), "{e}");
        // And the file the ledger names by the same spelling it used is put back without the question
        // arising at all.
        assert_eq!(
            undo_written(std::slice::from_ref(&led), &old)
                .unwrap()
                .fixes
                .len(),
            1
        );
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
        let back = merge(&target, &undo.fixes, &undo.key, Rule::default(), &mut out).unwrap();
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
        let check = verify(&other, &undo.fixes, &undo.key, Rule::default()).unwrap();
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
        let e = load(&utf16, &[DEFAULT_KEY.into()]).unwrap_err().to_string();
        assert!(e.contains("UTF-16"), "{e}");
        let utf8 = d.path().join("s.jsonl");
        put(&utf8, "this is not json at all\n");
        assert!(load(&utf8, &[DEFAULT_KEY.into()])
            .unwrap_err()
            .to_string()
            .contains("not a JSON object"));
    }

    /// Two fields added to one record are taken out by reaching for the same comma: the first removal
    /// swallows the comma after it, and the one behind it, finding no comma after itself, reaches back
    /// for that same byte. The two cuts are one gap, and an undo that read them as crossing would
    /// leave the round in the file forever, since no patch can name two removals of its own.
    #[test]
    fn a_round_that_added_two_fields_can_be_undone() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let patches = d.path().join("p.jsonl");
        let ledger = d.path().join("l.jsonl");
        put(
            &target,
            "{\"id\":1,\"q\":\"x\"}\n{\"id\":2,\"q\":\"y\",\"keep\":1}\n{\"id\":3}\n",
        );
        put(
            &patches,
            "{\"id\":1,\"a\":1,\"b\":2}\n{\"id\":2,\"a\":1,\"b\":2}\n{\"id\":3,\"a\":1,\"b\":2,\"c\":3}\n",
        );
        let (text, o) = merged(&target, &patches);
        assert_eq!(o.repeated, 0, "{o:?}");
        std::fs::write(&target, &text).unwrap();
        let body: String = o
            .applied
            .iter()
            .map(|a| format!("{}\n", ledger_line(&target, a, 1700000000)))
            .collect();
        put(&ledger, &body);
        let undo = from_ledger(&ledger).unwrap();
        let mut out = Vec::new();
        let back = merge(&target, &undo.fixes, &undo.key, Rule::default(), &mut out).unwrap();
        assert_eq!((back.applied.len(), back.repeated), (3, 0), "{back:?}");
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "{\"id\":1,\"q\":\"x\"}\n{\"id\":2,\"q\":\"y\",\"keep\":1}\n{\"id\":3}\n"
        );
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
            Rule::default(),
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

    /// Three rounds of a campaign folded into one ledger: it holds each record once, with what the
    /// oldest round found and what the newest left, and undoing from it moves the same bytes back as
    /// undoing from the three files does.
    #[test]
    fn the_rounds_of_a_campaign_fold_into_one_ledger() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        let key = vec![String::from("id")];
        let first = "{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n{\"id\":3,\"q\":\"c\"}\n";
        put(&target, first);
        let rounds = [
            ("p1.jsonl", "{\"id\":1,\"q\":\"A\",\"note\":\"x\"}\n"),
            (
                "p2.jsonl",
                "{\"id\":1,\"q\":\"AA\"}\n{\"id\":2,\"q\":\"BB\"}\n",
            ),
            ("p3.jsonl", "{\"id\":3,\"q\":\"CC\"}\n"),
        ];
        let ledgers: Vec<PathBuf> = rounds
            .iter()
            .map(|(name, patch)| {
                let patches = d.path().join(name);
                let ledger = d.path().join(name.replace(".jsonl", "-l.jsonl"));
                put(&patches, patch);
                let want = load(&patches, &key).unwrap();
                in_place(
                    &target,
                    &want,
                    &key,
                    Rule::default(),
                    Some(&ledger),
                    false,
                    &Watch::default(),
                    || None,
                )
                .unwrap();
                ledger
            })
            .collect();
        let file = d.path().join("all.jsonl");
        let got = merge_ledgers(&ledgers, &file, false).unwrap();
        // One entry per record, four field changes, and the record two rounds moved folded once.
        assert_eq!((got.records, got.changes, got.folded), (3, 4, 1), "{got:?}");
        assert_eq!(got.key, key);
        assert_eq!(got.target.as_deref(), Some(target.as_path()));
        assert_eq!(got.from, ledgers);
        let whole = from_ledgers(&ledgers).unwrap();
        let one = from_ledger(&file).unwrap();
        // The same corrections said the same way; which file they came from is its own claim.
        let bare = |v: &[Fix]| -> Vec<Fix> {
            v.iter()
                .map(|f| {
                    let mut f = f.clone();
                    f.from = None;
                    f
                })
                .collect()
        };
        assert_eq!(bare(&whole.fixes), bare(&one.fixes), "{whole:?} {one:?}");
        assert_eq!(
            one.fixes
                .iter()
                .map(|f| f.from.as_deref())
                .collect::<Vec<_>>(),
            vec![
                Some(file.as_path()),
                Some(file.as_path()),
                Some(file.as_path())
            ],
            "a merged ledger is the source an undo of it names"
        );
        assert_eq!(
            whole
                .fixes
                .iter()
                .map(|f| f
                    .from
                    .as_ref()
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())))
                .collect::<Vec<_>>(),
            vec![
                Some("p1-l.jsonl".to_string()),
                Some("p2-l.jsonl".to_string()),
                Some("p3-l.jsonl".to_string()),
            ],
            "{whole:?}"
        );
        assert_eq!(whole.key, one.key);
        assert_eq!(whole.target, one.target);
        // The merged file is a ledger like any other, so an audit reads it without knowing.
        let audit = audit(&file).unwrap();
        assert_eq!(
            (audit.entries, audit.records, audit.changes, audit.repeated),
            (3, 3, 4, 0),
            "{audit:?}"
        );
        assert!(audit.refused.is_empty(), "{:?}", audit.refused);
        in_place(
            &target,
            &one.fixes,
            &one.key,
            Rule::default(),
            None,
            false,
            &Watch::default(),
            || None,
        )
        .unwrap();
        assert_eq!(std::fs::read_to_string(&target).unwrap(), first);
    }

    #[test]
    fn folded_rounds_keep_both_origins_and_the_oldest_before() {
        let d = dir();
        let target = d.path().join("r.jsonl");
        put(&target, "{\"id\":1,\"q\":\"c\"}\n");
        let line = |at: u64, before: &str, after: &str, origin: &str, actor: &str| {
            serde_json::json!({
                "at": at,
                "file": target.display().to_string(),
                "line": 1,
                "key": {"id": 1},
                "changes": [{"field": "q", "before": before, "after": after,
                             "added": false, "gone": false}],
                "origin": origin,
                "actor": actor,
                "confirmed": true,
            })
            .to_string()
        };
        let one = d.path().join("l1.jsonl");
        let two = d.path().join("l2.jsonl");
        put(
            &one,
            &format!("{}\n", line(10, "a", "b", "protocol", "agent-7")),
        );
        put(
            &two,
            &format!("{}\n", line(20, "b", "c", "window", "window repair")),
        );
        let all = d.path().join("all.jsonl");
        let got = merge_ledgers(&[one, two], &all, false).unwrap();
        assert_eq!(
            (got.records, got.changes, got.folded, got.cross_origin),
            (1, 1, 1, 1),
            "{got:?}"
        );
        let text = std::fs::read_to_string(&all).unwrap();
        let entry: serde_json::Value = serde_json::from_str(text.lines().next().unwrap()).unwrap();
        assert_eq!(entry["origin"], "window", "{entry}");
        assert_eq!(entry["origins"], serde_json::json!(["protocol", "window"]));
        assert_eq!(
            entry["actors"],
            serde_json::json!(["agent-7", "window repair"])
        );
        assert_eq!(entry["proofs"], serde_json::json!([true, true]));
        assert_eq!(entry["changes"][0]["before"], "a");
        assert_eq!(entry["changes"][0]["after"], "c");
        let undo = from_ledger(&all).unwrap();
        assert_eq!(
            undo.fixes[0].fields,
            vec![(String::from("q"), Value::Set(b"\"a\"".to_vec()))]
        );
    }

    /// A merge does not eat a round: it refuses to write over a ledger it was given as an input, and
    /// over one that already holds records unless it is told to.
    #[test]
    fn a_merge_refuses_to_lose_a_ledger_it_was_given() {
        let d = dir();
        let entry = |at: u64, file: &str, before: &str| {
            format!(
                "{{\"at\":{at},\"file\":\"{file}\",\"line\":1,\"key\":{{\"id\":1}},\"changes\":[{{\"field\":\"q\",\"before\":\"{before}\",\"after\":\"z\",\"added\":false}}]}}\n"
            )
        };
        let one = d.path().join("l1.jsonl");
        let two = d.path().join("l2.jsonl");
        put(&one, &entry(5, "r.jsonl", "a"));
        put(&two, &entry(6, "r.jsonl", "z"));
        let e = merge_ledgers(&[one.clone(), two.clone()], &one, false).unwrap_err();
        assert!(e.contains("one of the ledgers"), "{e}");
        let three = d.path().join("l3.jsonl");
        put(&three, &entry(8, "r.jsonl", "y"));
        let e = merge_ledgers(&[one.clone(), two.clone()], &three, false).unwrap_err();
        assert!(e.contains("--force"), "{e}");
        let got = merge_ledgers(&[one.clone(), two], &three, true).unwrap();
        assert_eq!((got.records, got.changes, got.folded), (1, 1, 1), "{got:?}");
        // Two rounds moved one field, so the merged file states it once: the value the oldest of
        // them found there is what an undo returns to.
        let undo = from_ledger(&three).unwrap();
        assert_eq!(
            undo.fixes[0].fields,
            vec![(String::from("q"), Value::Set(b"\"a\"".to_vec()))]
        );
        // Rounds that repaired two different files fold into one ledger that still says which entry
        // belongs to where, so an undo of either writes its own file back and names the other as the
        // one it left standing.
        let four = d.path().join("l4.jsonl");
        put(&four, &entry(9, "s.jsonl", "b"));
        let merged = d.path().join("m.jsonl");
        let got = merge_ledgers(&[one, four], &merged, false).unwrap();
        assert_eq!(
            (got.records, got.folded, got.files.len()),
            (2, 0, 2),
            "{got:?}"
        );
        for (name, before) in [("r.jsonl", "\"a\""), ("s.jsonl", "\"b\"")] {
            let undo = undo_written(std::slice::from_ref(&merged), &d.path().join(name)).unwrap();
            assert_eq!(
                undo.fixes[0].fields,
                vec![(String::from("q"), Value::Set(before.as_bytes().to_vec()))],
                "{name}"
            );
            let left: Vec<String> = undo
                .others
                .iter()
                .map(|p| p.display().to_string())
                .collect();
            assert_eq!(
                left,
                vec![String::from(if name == "r.jsonl" {
                    "s.jsonl"
                } else {
                    "r.jsonl"
                })]
            );
        }
    }

    /// A merge that replaces a file builds its ledger beside the name first: what stands there
    /// afterwards is a whole round, and the campaign's folder keeps no file of the attempt, which is
    /// what an archive of the rounds would otherwise collect.
    #[cfg(unix)]
    #[test]
    fn a_merge_moves_a_whole_ledger_onto_the_name_it_replaces() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir();
        let entry = |at: u64, before: &str| {
            format!(
                "{{\"at\":{at},\"file\":\"r.jsonl\",\"line\":1,\"key\":{{\"id\":1}},\"changes\":[{{\"field\":\"q\",\"before\":\"{before}\",\"after\":\"z\",\"added\":false}}]}}\n"
            )
        };
        let (one, two, file) = (
            d.path().join("l1.jsonl"),
            d.path().join("l2.jsonl"),
            d.path().join("all.jsonl"),
        );
        put(&one, &entry(3, "a"));
        put(&two, &entry(4, "z"));
        std::fs::write(&file, "a ledger of an earlier campaign\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
        let got = merge_ledgers(&[one, two], &file, true).unwrap();
        assert_eq!((got.records, got.changes, got.folded), (1, 1, 1), "{got:?}");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("earlier campaign"), "{text}");
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600,
            "the merged ledger opened the file it replaced"
        );
        let residue: Vec<String> = std::fs::read_dir(d.path())
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.starts_with('.'))
            .collect();
        assert!(residue.is_empty(), "temp files left behind: {residue:?}");
        // What it wrote is the campaign: an undo of the one file returns the oldest value.
        let undo = from_ledger(&file).unwrap();
        assert_eq!(
            undo.fixes[0].fields,
            vec![(String::from("q"), Value::Set(b"\"a\"".to_vec()))]
        );
    }

    /// A campaign whose rounds carried no time still merges, and the ledger it writes is dated by
    /// itself rather than by a stamp no round recorded.
    #[test]
    fn a_merge_of_unstamped_rounds_leaves_the_date_to_the_file() {
        let d = dir();
        let one = d.path().join("l1.jsonl");
        let two = d.path().join("l2.jsonl");
        put(
            &one,
            "{\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"q\",\"before\":\"a\",\"after\":\"z\",\"added\":false}]}\n",
        );
        put(
            &two,
            "{\"file\":\"r.jsonl\",\"line\":1,\"key\":{\"id\":1},\"changes\":[{\"field\":\"n\",\"before\":null,\"after\":2,\"added\":true}]}\n",
        );
        let file = d.path().join("all.jsonl");
        let got = merge_ledgers(&[one, two], &file, false).unwrap();
        assert_eq!((got.records, got.changes, got.folded), (1, 2, 1), "{got:?}");
        assert!(got.first_at.is_none() && got.last_at.is_none(), "{got:?}");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(!text.contains("\"at\":"), "{text}");
        assert!(text.contains("\"gone\":false"), "{text}");
        let audit = audit(&file).unwrap();
        assert!(audit.dated_from_file, "{audit:?}");
        assert_eq!(
            audit
                .fields
                .iter()
                .map(|f| (f.name.as_str(), f.added))
                .collect::<Vec<_>>(),
            vec![("n", 1), ("q", 0)]
        );
        let undo = from_ledger(&file).unwrap();
        assert_eq!(
            undo.fixes[0].fields,
            vec![
                (String::from("q"), Value::Set(b"\"a\"".to_vec())),
                (String::from("n"), Value::Remove),
            ]
        );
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
        let o = merge(
            &target,
            &load(&patches, &key).unwrap(),
            &key,
            Rule::default(),
            &mut out,
        )
        .unwrap();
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
            spoke: Default::default(),
        };
        let Rewritten::Wrote(new, edits, _) = rewrite(body, &fields, &fix, Rule::default()) else {
            panic!("the field is there to take out");
        };
        assert_eq!(new, br#"{"id":1,"a":1,"c":3}"#.to_vec());
        assert_eq!(edits[0].after, Vec::<u8>::new());
        for only in ["id", "c"] {
            let f = Fix {
                fields: vec![(only.into(), Value::Remove)],
                ..fix.clone()
            };
            let Rewritten::Wrote(new, _, _) = rewrite(body, &fields, &f, Rule::default()) else {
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
            .to_string()
            .contains("no key field"));
        assert!(load(&no_field, &[DEFAULT_KEY.into()])
            .unwrap_err()
            .to_string()
            .contains("no field"));
    }

    /// A campaign's rounds arrive oldest first, however its ledgers were named, because a browser
    /// of entries has to say which round wrote a value, and the undo reads the rounds in that
    /// same order.
    #[test]
    fn entries_stream_in_written_order_with_rounds() {
        let d = dir();
        let target = d.path().join("rec.jsonl");
        let mid = d.path().join("mid.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n");
        let p1 = d.path().join("p1.jsonl");
        let p2 = d.path().join("p2.jsonl");
        put(&p1, "{\"id\":1,\"q\":\"b\"}\n");
        put(&p2, "{\"id\":1,\"q\":\"c\"}\n");
        let key = vec![DEFAULT_KEY.to_string()];

        // Both rounds are recorded by the writer itself, so the order the reader gives is tested
        // against the bytes the writer gives rather than against a shape this test invented.
        let mut once = Vec::new();
        let first = merge(&target, &fixes(&p1), &key, Rule::default(), &mut once).unwrap();
        let one = d.path().join("l1.jsonl");
        put(
            &one,
            &format!(
                "{}\n",
                ledger_line(&target, &first.applied[0], 1_700_000_000_000)
            ),
        );
        // The second round is asked of the file the first left behind, which is what a campaign
        // walking its rounds does, so the value it records as `before` is the one round wrote.
        put(&mid, std::str::from_utf8(&once).unwrap());
        let mut twice = Vec::new();
        let second = merge(&mid, &fixes(&p2), &key, Rule::default(), &mut twice).unwrap();
        let two = d.path().join("l2.jsonl");
        put(
            &two,
            &format!(
                "{}\n",
                ledger_line(&target, &second.applied[0], 1_700_000_005_000)
            ),
        );

        // Named newest first, which is how a folder of ledgers arrives from a file picker.
        let cancel = CancelToken::new();
        let watch = Watch {
            cancel: Some(&cancel),
            ..Default::default()
        };
        type Flowed = (usize, u64, String, String, Option<String>, Option<String>);
        let mut got: Vec<Flowed> = Vec::new();
        let walked = for_each_entry(&[two.clone(), one.clone()], &watch, |e| {
            let c = &e.changes[0];
            got.push((
                e.round,
                e.line,
                e.key.clone(),
                c.field.clone(),
                c.before.clone(),
                c.after.clone(),
            ));
            true
        })
        .unwrap();

        assert_eq!(
            got,
            vec![
                (
                    0,
                    1,
                    "{\"id\":1}".into(),
                    "q".into(),
                    Some("\"a\"".into()),
                    Some("\"b\"".into())
                ),
                (
                    1,
                    1,
                    "{\"id\":1}".into(),
                    "q".into(),
                    Some("\"b\"".into()),
                    Some("\"c\"".into())
                ),
            ],
            "{got:?}"
        );
        assert_eq!(
            (walked.entries, walked.shown, walked.stopped),
            (2, 2, false)
        );
        assert_eq!(
            walked.key, key,
            "the key the rounds agree on is what a later write matches with"
        );
        assert_eq!(
            walked.files,
            vec![target.clone()],
            "both rounds speak of one records file"
        );

        // A window that has filled its buffer stops the walk rather than reading the rest.
        let mut seen = 0u64;
        let short = for_each_entry(&[one, two], &watch, |_| {
            seen += 1;
            false
        })
        .unwrap();
        assert_eq!(
            (short.shown, seen, short.stopped),
            (1, 1, true),
            "saying no ends the walk, and the walk says it ended"
        );
    }

    /// A ledger whose tail was cut off by a full disk still answers what its whole rounds did. The
    /// browser reports the unreadable line instead of refusing the file, because a campaign needs
    /// the rounds that are there, and a half line is the end of the file rather than a crash.
    #[test]
    fn entries_survive_blank_lines_and_a_broken_tail() {
        let d = dir();
        let target = d.path().join("rec.jsonl");
        put(&target, "{\"id\":1,\"q\":\"a\"}\n{\"id\":2,\"q\":\"b\"}\n");
        let patches = d.path().join("p.jsonl");
        put(&patches, "{\"id\":1,\"q\":\"x\"}\n{\"id\":2,\"q\":\"y\"}\n");
        let mut out = Vec::new();
        let o = merge(
            &target,
            &fixes(&patches),
            &[DEFAULT_KEY.into()],
            Rule::default(),
            &mut out,
        )
        .unwrap();
        let whole: Vec<String> = o
            .applied
            .iter()
            .map(|a| ledger_line(&target, a, 1_700_000_000_000))
            .collect();
        assert_eq!(whole.len(), 2, "the run recorded both records it changed");

        let ledger = d.path().join("l.jsonl");
        put(
            &ledger,
            &format!(
                "{first}\n\n{second}\n{{\"at\":9,\"key\":{{\"id\":3}},\"changes\":[",
                first = whole[0],
                second = whole[1]
            ),
        );

        let cancel = CancelToken::new();
        let watch = Watch {
            cancel: Some(&cancel),
            ..Default::default()
        };
        let mut keys = Vec::new();
        let walked = for_each_entry(&[ledger], &watch, |e| {
            keys.push(e.key.clone());
            true
        })
        .unwrap();

        assert_eq!(
            keys,
            vec!["{\"id\":1}".to_string(), "{\"id\":2}".to_string()],
            "{keys:?}"
        );
        assert_eq!(
            walked.entries, 3,
            "the blank line is not an entry and the half line is"
        );
        assert_eq!(walked.refused.len(), 1, "{:?}", walked.refused);
        assert!(
            walked.refused[0].contains("line 4") && walked.refused[0].contains("not a JSON object"),
            "{}",
            walked.refused[0]
        );
    }
}
