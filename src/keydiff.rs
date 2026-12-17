//! Comparing two records files by their key field: which records were corrected, which came and
//! which went, and — field by field — what each one did.
//!
//! The order of the files does not matter, and neither does the order of a record's fields: a record
//! is the values its key names, so the same record written another way is the same record. Only the
//! records that differ are read a second time, and a file of any size works, because both sides are
//! split by key hash into bucket files on disk by the same engine `diff-table` uses.
//!
//! The finding of a changed record is also a merge patch (RFC 7386) of it: [`Finding::merge_patch`]
//! writes what the record is to hold, with `null` for a field it is to stop holding, so the diff of
//! two snapshots becomes the correction that turns the older one into the newer, and
//! `repair BEFORE --patch THAT --merge-patch` closes the round.

use std::io::{self, BufWriter, Write};
use std::ops::Range;
use std::path::Path;

use crate::codec::json_escape;
use crate::csv_diff::{self, Pair, Row, BUCKETS};
use crate::diff::line_hash;
use crate::file::Bytes;
use crate::jobs::CancelToken;
use crate::json::object_fields;
use crate::lines::LineReader;
use crate::repair::{key_json, key_of, token};
use crate::spill::Spill;
use crate::text::TextBuf;

/// What became of one record between the two files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// In both, holding the same fields — only listed when the run was asked for those too.
    Same,
    /// In both, with a field that differs.
    Changed,
    /// Only in the first file.
    Removed,
    /// Only in the second.
    Added,
}

impl Status {
    pub fn as_str(&self) -> &'static str {
        match self {
            Status::Same => "same",
            Status::Changed => "changed",
            Status::Removed => "removed",
            Status::Added => "added",
        }
    }
}

/// One record: its key, and the fields that differ, with the JSON text each had and each has. An
/// empty value means the record did not hold the field at all, which a record holding `null`, whose
/// text is `null`, does not.
pub struct Finding {
    pub status: Status,
    /// The key as JSON text, as the record itself wrote it: `{"id":42}`.
    pub key: String,
    /// Field name, the value it had in the first file, the value it has in the second.
    pub fields: Vec<(String, String, String)>,
}

impl Finding {
    /// The record as an RFC 7386 merge patch, which is what `repair --merge-patch` reads: its key
    /// fields and what each changed field is to hold, `null` where the field is to go. Empty for a
    /// record that came or went, since a patch corrects records rather than moving them in and out.
    pub fn merge_patch(&self) -> String {
        if self.status != Status::Changed {
            return String::new();
        }
        let mut out = String::with_capacity(self.key.len() + self.fields.len() * 24);
        out.push('{');
        // The key's own members, with the braces the key came in — and only those, since a key
        // whose value is an object or array has more of each.
        let body = self
            .key
            .strip_prefix('{')
            .and_then(|k| k.strip_suffix('}'))
            .unwrap_or("");
        out.push_str(body);
        for (name, _, now) in &self.fields {
            out.push(',');
            out.push('"');
            out.push_str(&json_escape(name));
            out.push_str("\":");
            out.push_str(if now.is_empty() { "null" } else { now });
        }
        out.push('}');
        out
    }
}

/// What a comparison counted, of each file as a whole and of the records it matched.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    /// Lines that were JSON objects.
    pub records_before: u64,
    pub records_after: u64,
    /// Records that held no value for one of the key fields, so nothing could match them.
    pub keyless_before: u64,
    pub keyless_after: u64,
    /// Lines that were neither blank nor a JSON object.
    pub unparsed_before: u64,
    pub unparsed_after: u64,
    pub same: u64,
    pub changed: u64,
    pub removed: u64,
    pub added: u64,
    /// The fields of the changed records that differed.
    pub field_changes: u64,
    /// Fields a record grew whose value is `null`, which a merge patch cannot add: it would read
    /// as the field to take away.
    pub gained_nulls: u64,
    /// Keys that more than one record of a file held.
    pub dup_before: u64,
    pub dup_after: u64,
}

impl Stats {
    /// What the two files disagree about, which is what the exit code answers. A repeated key or a
    /// line that was no record is a warning about the files rather than a difference between them.
    pub fn findings(&self) -> u64 {
        self.changed + self.removed + self.added
    }
}

fn read_err(path: &Path) -> String {
    format!("could not read “{}”", path.display())
}

fn wrote(e: io::Error) -> String {
    format!("could not write the working files: {e}")
}

/// A record read back out of the file for the walk: its bytes and its fields.
type Rec<'a> = (Bytes<'a>, Vec<(String, Range<usize>)>);

fn record<'a>(buf: &'a TextBuf, path: &Path, at: (u64, u64)) -> Result<Rec<'a>, String> {
    let raw = buf.read(at.0..at.0 + at.1).ok_or_else(|| read_err(path))?;
    let fields = object_fields(&raw).ok_or_else(|| read_err(path))?;
    Ok((raw, fields))
}

/// A record the files agree on, or one that only the first or only the second has: its key, with
/// nothing to say about its fields.
fn note(status: Status, r: &Rec, key: &[String]) -> Finding {
    Finding {
        status,
        key: key_json(&r.1, &r.0, key),
        fields: Vec::new(),
    }
}

/// What a record holds besides its key: each field with the JSON text of its value and the token
/// that says what the text means, so that the string `"7"` and the number `7` are two values.
fn held(
    fields: &[(String, Range<usize>)],
    line: &[u8],
    key: &[String],
) -> Vec<(String, String, String)> {
    let mut out = Vec::with_capacity(fields.len());
    for (name, at) in fields {
        if key.iter().any(|k| k == name) {
            continue;
        }
        let raw = String::from_utf8_lossy(line.get(at.clone()).unwrap_or_default().trim_ascii())
            .into_owned();
        let tok = token(raw.as_bytes());
        out.push((name.clone(), raw, tok));
    }
    out
}

/// The fields the two records disagree about: first the ones the first record has, in its order,
/// then the ones only the second has.
fn differing(
    a: &[(String, String, String)],
    b: &[(String, String, String)],
) -> Vec<(String, String, String)> {
    let mut out = Vec::new();
    for (name, was, tok) in a {
        match b.iter().find(|(n, _, _)| n == name) {
            Some((_, now, nt)) if nt != tok => out.push((name.clone(), was.clone(), now.clone())),
            Some(_) => {}
            None => out.push((name.clone(), was.clone(), String::new())),
        }
    }
    out.extend(
        b.iter()
            .filter(|(n, _, _)| !a.iter().any(|(m, _, _)| m == n))
            .map(|(n, now, _)| (n.clone(), String::new(), now.clone())),
    );
    out
}

/// One record line at a time into the bucket file of its key: the hash of its key, the hash of what
/// the rest of it holds, and where the line is, so the walk can hand the record back to be read
/// again. Counts the records, the ones without a key and the ones that were no object; `None` when
/// the work was cancelled.
fn bucket(
    spill: &Spill,
    side: &str,
    buf: &TextBuf,
    path: &Path,
    key: &[String],
    cancel: &CancelToken,
) -> Result<Option<(u64, u64, u64)>, String> {
    let mut w: Vec<BufWriter<std::fs::File>> = (0..BUCKETS)
        .map(|i| spill.create(&format!("{side}-{i:02}")))
        .collect::<io::Result<_>>()
        .map_err(wrote)?;
    let mut r = LineReader::new(buf);
    let (mut records, mut keyless, mut unparsed) = (0u64, 0u64, 0u64);
    let (mut hash, mut values) = (String::new(), Vec::new());
    let mut n = 0u32;
    while let Some((off, line)) = r.next().map_err(|_| read_err(path))? {
        n += 1;
        if n.is_multiple_of(4096) && cancel.is_cancelled() {
            return Ok(None);
        }
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Some(parsed) = object_fields(line) else {
            unparsed += 1;
            continue;
        };
        records += 1;
        let Some(tokens) = key_of(&parsed, line, key) else {
            keyless += 1;
            continue;
        };
        for t in &tokens {
            hash.push_str(t);
            hash.push('\u{1f}');
        }
        for (name, _, tok) in held(&parsed, line, key) {
            // Each piece carries its length, because the hash stands in for comparing the record
            // itself and a value's text may hold the byte that would otherwise divide two of them.
            for part in [name.as_bytes(), tok.as_bytes()] {
                values.extend_from_slice(&(part.len() as u32).to_le_bytes());
                values.extend_from_slice(part);
            }
        }
        let row = Row {
            key: line_hash(hash.as_bytes()),
            values: line_hash(&values),
            off,
            len: line.len() as u64,
        };
        w[(row.key >> 58) as usize % BUCKETS]
            .write_all(&row.bytes())
            .map_err(wrote)?;
        hash.clear();
        values.clear();
    }
    for x in &mut w {
        x.flush().map_err(wrote)?;
    }
    Ok(Some((records, keyless, unparsed)))
}

/// What one paired record did. A pair whose two keys only looked alike because their hashes
/// collided is the two records it has to be; one whose fields all agree is the same record, however
/// the file wrote it out.
fn pair_finding(
    before: &TextBuf,
    after: &TextBuf,
    paths: (&Path, &Path),
    key: &[String],
    p: Pair,
    st: &mut Stats,
) -> Result<Vec<Finding>, String> {
    let (mine, theirs) = match p.kind {
        csv_diff::SAME => (record(before, paths.0, p.a)?, None),
        csv_diff::REMOVED => (record(before, paths.0, p.a)?, None),
        csv_diff::ADDED => (record(after, paths.1, p.b)?, None),
        _ => (
            record(before, paths.0, p.a)?,
            Some(record(after, paths.1, p.b)?),
        ),
    };
    let Some(yours) = theirs else {
        let status = match p.kind {
            csv_diff::ADDED => Status::Added,
            csv_diff::REMOVED => Status::Removed,
            _ => Status::Same,
        };
        match status {
            Status::Added => st.added += 1,
            Status::Removed => st.removed += 1,
            Status::Same | Status::Changed => {}
        }
        return Ok(vec![note(status, &mine, key)]);
    };
    if key_of(&mine.1, &mine.0, key) != key_of(&yours.1, &yours.0, key) {
        st.removed += 1;
        st.added += 1;
        return Ok(vec![
            note(Status::Removed, &mine, key),
            note(Status::Added, &yours, key),
        ]);
    }
    let fields = differing(&held(&mine.1, &mine.0, key), &held(&yours.1, &yours.0, key));
    if fields.is_empty() {
        st.same += 1;
        return Ok(vec![note(Status::Same, &mine, key)]);
    }
    st.changed += 1;
    st.field_changes += fields.len() as u64;
    st.gained_nulls += fields
        .iter()
        .filter(|(_, was, now)| was.is_empty() && now == "null")
        .count() as u64;
    Ok(vec![Finding {
        status: Status::Changed,
        key: key_json(&mine.1, &mine.0, key),
        fields,
    }])
}

/// Compares `before` and `after` by their `key` fields and hands each record the files disagree
/// about — and each one they agree on when `all` — to `found`, in the first file's order with the
/// records only the second has after. `None` when the work was cancelled.
pub fn compare(
    before: &TextBuf,
    after: &TextBuf,
    paths: (&Path, &Path),
    key: &[String],
    all: bool,
    cancel: &CancelToken,
    mut found: impl FnMut(Finding),
) -> Result<Option<Stats>, String> {
    for (name, side) in [("the first file", before), ("the second", after)] {
        if side.codec.unit() != 1 {
            return Err(format!("{name} is not UTF-8: JSON records must be"));
        }
    }
    let spill = Spill::new("key-diff").map_err(wrote)?;
    let mut st = Stats::default();
    let Some((records, keyless, unparsed)) = bucket(&spill, "a", before, paths.0, key, cancel)?
    else {
        return Ok(None);
    };
    st.records_before = records;
    st.keyless_before = keyless;
    st.unparsed_before = unparsed;
    let Some((records, keyless, unparsed)) = bucket(&spill, "b", after, paths.1, key, cancel)?
    else {
        return Ok(None);
    };
    st.records_after = records;
    st.keyless_after = keyless;
    st.unparsed_after = unparsed;
    let Some(pairs) = csv_diff::pair(&spill, all, true, cancel).map_err(wrote)? else {
        return Ok(None);
    };
    st.same = pairs.same;
    st.dup_before = pairs.dup_a;
    st.dup_after = pairs.dup_b;
    let mut err = None;
    // A record read back is worth stopping for; the pairs themselves keep coming until it does.
    let done = csv_diff::walk_pairs(&spill, cancel, |p| {
        match pair_finding(before, after, paths, key, p, &mut st) {
            Ok(fs) => {
                for f in fs {
                    if f.status != Status::Same || all {
                        found(f);
                    }
                }
                Ok(true)
            }
            Err(e) => {
                err = Some(e);
                Ok(false)
            }
        }
    })
    .map_err(wrote)?;
    if let Some(e) = err {
        return Err(e);
    }
    Ok(done.then_some(st))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding;
    use crate::file::{OpenMode, Source};
    use crate::index::LineIndex;
    use std::sync::Arc;

    fn buf(data: &str) -> (tempfile::NamedTempFile, TextBuf) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data.as_bytes()).unwrap();
        f.flush().unwrap();
        let s = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let det = encoding::detect(data.as_bytes(), true);
        (
            f,
            TextBuf::new(s.clone(), LineIndex::new(s.len()), det.codec),
        )
    }

    fn run(a: &str, b: &str, all: bool) -> (Vec<Finding>, Stats) {
        let (_fa, ta) = buf(a);
        let (_fb, tb) = buf(b);
        let key = vec!["id".to_string()];
        let mut out = Vec::new();
        let st = compare(
            &ta,
            &tb,
            (Path::new("a"), Path::new("b")),
            &key,
            all,
            &CancelToken::new(),
            |f| out.push(f),
        )
        .unwrap()
        .unwrap();
        (out, st)
    }

    /// `id, what it did, and the fields it differs by` for each finding.
    fn said(findings: &[Finding]) -> Vec<String> {
        findings
            .iter()
            .map(|f| {
                let fields = f
                    .fields
                    .iter()
                    .map(|(n, was, now)| format!("{n}:{was}→{now}"))
                    .collect::<Vec<_>>()
                    .join(" ");
                format!("{} {} {fields}", f.status.as_str(), f.key)
            })
            .collect()
    }

    #[test]
    fn a_changed_field_is_named_with_the_value_it_had_and_has() {
        let (out, st) = run(
            "{\"id\":1,\"answer\":5}\n{\"id\":2,\"answer\":7}\n",
            "{\"id\":2,\"answer\":7}\n{\"id\":1,\"answer\":6}\n",
            false,
        );
        assert_eq!(said(&out), ["changed {\"id\":1} answer:5→6"]);
        assert_eq!(
            st,
            Stats {
                records_before: 2,
                records_after: 2,
                same: 1,
                changed: 1,
                field_changes: 1,
                ..Default::default()
            }
        );
        assert_eq!(out[0].merge_patch(), "{\"id\":1,\"answer\":6}");
    }

    #[test]
    fn fields_that_came_and_went_are_not_the_same_as_their_values() {
        // A field dropped, a field gained, and a record that gained null, which no patch can add.
        let (out, st) = run(
            "{\"id\":1,\"note\":\"x\"}\n{\"id\":2}\n",
            "{\"id\":1}\n{\"id\":2,\"src\":null}\n",
            false,
        );
        assert_eq!(
            said(&out),
            [
                "changed {\"id\":1} note:\"x\"→",
                "changed {\"id\":2} src:→null"
            ]
        );
        assert_eq!((st.changed, st.field_changes, st.gained_nulls), (2, 2, 1));
        assert_eq!(out[0].merge_patch(), "{\"id\":1,\"note\":null}");
        assert_eq!(out[1].merge_patch(), "{\"id\":2,\"src\":null}");
    }

    #[test]
    fn a_value_is_what_it_means_not_how_it_was_written() {
        // The string "7" against the number, and spacing or key order that say the same thing.
        let (out, st) = run("{\"id\":1,\"a\":\"7\"}", "{\"id\":1,\"a\":7}", false);
        assert_eq!(st.changed, 1);
        assert_eq!(out[0].fields[0].1, "\"7\"");
        let (_, st) = run(
            "{\"id\":1,\"a\":5,\"b\":\"x y\"}\n",
            "{ \"b\" : \"x y\", \"a\" : 5, \"id\": 1 }\n",
            false,
        );
        assert_eq!(
            (st.same, st.changed),
            (1, 0),
            "the same record, written out again"
        );
    }

    #[test]
    fn a_field_holds_its_own_value_and_not_a_neighbour_s() {
        // The two records list the same values in the same order while the names hold them
        // differently, which is a change; and a value may hold any byte at all.
        let (out, st) = run(
            "{\"id\":1,\"a\":1,\"b\":2}\n{\"id\":2,\"n\":\"a\\u001fb\"}\n",
            "{\"id\":1,\"b\":1,\"a\":2}\n{\"id\":2,\"n\":\"a\\u001fb\"}\n",
            false,
        );
        assert_eq!(said(&out), ["changed {\"id\":1} a:1→2 b:2→1"]);
        assert_eq!((st.same, st.changed), (1, 1));
    }

    #[test]
    fn records_the_files_only_agree_on_are_listed_when_asked() {
        let a = "{\"id\":1}\n{\"id\":2,\"a\":1}\n";
        let b = "{\"id\":2,\"a\":2}\n{\"id\":1}\n";
        let (out, _) = run(a, b, false);
        assert_eq!(out.len(), 1);
        let (out, st) = run(a, b, true);
        assert_eq!(st.same, 1);
        assert_eq!(said(&out), ["same {\"id\":1} ", "changed {\"id\":2} a:1→2"]);
    }

    #[test]
    fn a_record_comes_or_goes_whole() {
        let (out, st) = run(
            "{\"id\":1}\n{\"id\":2}\n",
            "{\"id\":2}\n{\"id\":3}\n",
            false,
        );
        assert_eq!(
            said(&out),
            ["removed {\"id\":1} ", "added {\"id\":3} "].map(str::to_string)
        );
        assert_eq!((st.removed, st.added, st.same, st.findings()), (1, 1, 1, 2));
        // A patch says nothing about a record it cannot move in or out.
        assert!(out.iter().all(|f| f.merge_patch().is_empty()));
    }

    #[test]
    fn repeated_keys_pair_the_n_th_with_the_n_th_and_say_so() {
        let (out, st) = run(
            "{\"id\":1,\"a\":1}\n{\"id\":1,\"a\":2}\n",
            "{\"id\":1,\"a\":1}\n{\"id\":1,\"a\":3}\n",
            false,
        );
        assert_eq!(said(&out), ["changed {\"id\":1} a:2→3"]);
        assert_eq!((st.dup_before, st.dup_after, st.changed), (1, 1, 1));
    }

    #[test]
    fn a_line_that_is_no_record_is_counted_and_left_out() {
        let (out, st) = run(
            "{\"id\":1,\"a\":1}\nnot json\n\n[1,2]\n",
            "{\"id\":1,\"a\":2}\n{\"a\":9}\n",
            false,
        );
        assert_eq!(said(&out), ["changed {\"id\":1} a:1→2"]);
        assert_eq!(
            (
                st.records_before,
                st.unparsed_before,
                st.records_after,
                st.keyless_after
            ),
            // The second file has two records, one of which nothing could match.
            (1, 2, 2, 1)
        );
    }

    #[test]
    fn both_files_keep_their_order_across_the_buckets() {
        // Enough records to fill every bucket, changed every third one, so the walk has to merge.
        let (a, b): (String, String) =
            (0..4000).fold((String::new(), String::new()), |mut x, i| {
                x.0.push_str(&format!("{{\"id\":{i},\"v\":{}}}\n", i * 2));
                let v = if i % 3 == 0 { i * 2 + 1 } else { i * 2 };
                x.1.push_str(&format!("{{\"id\":{i},\"v\":{v}}}\n"));
                x
            });
        let (out, st) = run(&a, &b, false);
        assert_eq!((st.changed, st.same), (1334, 2666));
        let ids: Vec<u64> = out
            .iter()
            .map(|f| {
                f.key
                    .trim_matches(|c: char| !c.is_ascii_digit())
                    .parse()
                    .unwrap()
            })
            .collect();
        assert!(
            ids.windows(2).all(|w| w[0] < w[1]),
            "{} not in order",
            ids.len()
        );
        assert_eq!(ids.first(), Some(&0));
    }

    #[test]
    fn a_key_of_several_fields_keys_the_whole_record() {
        let (_fa, ta) = buf("{\"id\":1,\"src\":\"a\",\"v\":1}\n{\"id\":1,\"src\":\"b\",\"v\":2}\n");
        let (_fb, tb) = buf("{\"id\":1,\"src\":\"b\",\"v\":3}\n{\"id\":1,\"src\":\"a\",\"v\":1}\n");
        let key = ["id".to_string(), "src".to_string()];
        let mut out = Vec::new();
        let st = compare(
            &ta,
            &tb,
            (Path::new("a"), Path::new("b")),
            &key,
            false,
            &CancelToken::new(),
            |f| out.push(f),
        )
        .unwrap()
        .unwrap();
        assert_eq!(said(&out), ["changed {\"id\":1,\"src\":\"b\"} v:2→3"]);
        assert_eq!(out[0].merge_patch(), "{\"id\":1,\"src\":\"b\",\"v\":3}");
        assert_eq!((st.same, st.changed), (1, 1));
    }

    #[test]
    fn a_key_whose_value_is_an_object_still_writes_a_patch() {
        let (_fa, ta) = buf("{\"id\":{\"x\":1},\"v\":1}\n");
        let (_fb, tb) = buf("{\"id\":{\"x\":1},\"v\":2}\n");
        let key = vec!["id".to_string()];
        let mut out = Vec::new();
        let st = compare(
            &ta,
            &tb,
            (Path::new("a"), Path::new("b")),
            &key,
            false,
            &CancelToken::new(),
            |f| out.push(f),
        )
        .unwrap()
        .unwrap();
        assert_eq!(st.changed, 1);
        assert_eq!(out[0].key, "{\"id\":{\"x\":1}}");
        let patch = out[0].merge_patch();
        assert_eq!(patch, "{\"id\":{\"x\":1},\"v\":2}");
        assert!(
            serde_json::from_str::<serde_json::Value>(&patch).is_ok(),
            "{patch}"
        );
    }

    #[test]
    fn an_empty_or_identical_pair_has_nothing_to_say() {
        let (out, st) = run("", "", false);
        assert_eq!((out.len(), st.findings()), (0, 0));
        let one = "{\"id\":1,\"a\":[1,{\"b\":2}]}\n";
        let (out, st) = run(one, one, true);
        assert_eq!(said(&out), ["same {\"id\":1} "]);
        assert_eq!((st.same, st.findings()), (1, 0));
    }
}
