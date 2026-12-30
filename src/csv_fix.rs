//! Repairing the quote syntax of a CSV / TSV file in one streaming pass: a quote inside an
//! unquoted field, text after a field's closing quote, and a quoted field left open at the end of
//! the file are rewritten so the same value is written the way the format reads it. Records that
//! differ in field count are counted and listed, not rewritten.

use crate::csv::{self, Dialect, ScanEnd};
use crate::encoding::Codec;
use crate::fix_journal::Edit;
use crate::limits::Skips;
use crate::readback::{
    check_touched, ExpectedRange, NotConfirmed, ProofCheck, TargetLabel, TouchedRange,
};
use crate::text::TextBuf;
use std::io::{self, Write};
use std::path::Path;
#[cfg(test)]
use verilume_repair::progress::CancelFlag;
use verilume_repair::progress::{Cancel, Progress};

/// Most wrong-field-count records listed.
pub const PROBLEMS_MAX: usize = 10_000;

/// Most non-confirmed write targets listed.
pub const NOT_CONFIRMED_MAX: usize = 10_000;

/// A record whose field count differs from the table's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// 1-based physical line where the record starts.
    pub line: u64,
    /// Byte offset where the record starts.
    pub at: u64,
    pub got: usize,
    pub want: usize,
}

#[derive(Clone, Debug, Default)]
pub struct FixReport {
    pub records: u64,
    /// Fields written again so their quotes read back cleanly, less any not confirmed on disk.
    pub repaired: u64,
    pub stray: u64,
    pub unclosed: u64,
    /// Records whose field count still differs from the table's.
    pub unrepaired: u64,
    /// Repaired fields whose write read back from disk as intended.
    pub confirmed: u64,
    /// Repaired fields whose write did not land as intended.
    pub unconfirmed: u64,
    /// Targets whose file changed before the write landed.
    pub drifted: u64,
    /// Non-confirmed write targets, up to [`NOT_CONFIRMED_MAX`].
    pub not_confirmed: Vec<NotConfirmed>,
    pub not_confirmed_capped: bool,
    /// Non-confirmed targets beyond [`NOT_CONFIRMED_MAX`] that were not listed.
    pub skipped_not_confirmed: u64,
    pub problems: Vec<Problem>,
    pub capped: bool,
    /// Unrepaired records beyond [`PROBLEMS_MAX`] that were not listed.
    pub skipped_problems: u64,
    #[doc(hidden)]
    pub touched: Vec<TouchedRange>,
    #[doc(hidden)]
    pub expected_bytes: u64,
}

impl PartialEq for FixReport {
    fn eq(&self, other: &Self) -> bool {
        self.records == other.records
            && self.repaired == other.repaired
            && self.stray == other.stray
            && self.unclosed == other.unclosed
            && self.unrepaired == other.unrepaired
            && self.confirmed == other.confirmed
            && self.unconfirmed == other.unconfirmed
            && self.drifted == other.drifted
            && self.not_confirmed == other.not_confirmed
            && self.not_confirmed_capped == other.not_confirmed_capped
            && self.skipped_not_confirmed == other.skipped_not_confirmed
            && self.problems == other.problems
            && self.capped == other.capped
            && self.skipped_problems == other.skipped_problems
    }
}

impl Eq for FixReport {}

impl FixReport {
    /// Unrepaired records left unlisted under the problem limit, named with that limit.
    pub fn skips(&self) -> Skips {
        let mut s = Skips::new();
        s.record(
            "csv_fix.problems",
            self.skipped_problems,
            "records",
            "PROBLEMS_MAX",
            PROBLEMS_MAX as u64,
            "problems",
        );
        s.record(
            "csv_fix.not_confirmed",
            self.skipped_not_confirmed,
            "targets",
            "NOT_CONFIRMED_MAX",
            NOT_CONFIRMED_MAX as u64,
            "targets",
        );
        s
    }

    /// Reads the touched ranges back from `path` opened afresh and compares them with what was
    /// written. Does not change the report; use [`FixReport::apply_proof`] to record the verdict.
    pub fn proof_on_disk(&self, path: &Path) -> ProofCheck {
        check_touched(path, &self.touched, Some(self.expected_bytes))
    }

    /// Confirms the report against `path`, moving repaired fields whose bytes did not read back
    /// into `unconfirmed` and naming their records up to [`NOT_CONFIRMED_MAX`]. A lost write is
    /// never counted as repaired.
    pub fn apply_proof(&mut self, path: &Path) -> ProofCheck {
        let check = self.proof_on_disk(path);
        self.record_proof(&check);
        check
    }

    /// Records a proof result already read from disk.
    pub fn record_proof(&mut self, check: &ProofCheck) {
        self.confirmed += check.agreed_weight;
        self.unconfirmed += check.failed_weight;
        self.repaired = self.repaired.saturating_sub(check.failed_weight);
        for failure in &check.failures {
            if self.not_confirmed.len() < NOT_CONFIRMED_MAX {
                self.not_confirmed.push(failure.clone());
            } else {
                self.not_confirmed_capped = true;
                self.skipped_not_confirmed += 1;
            }
        }
    }
}

impl FixReport {
    pub fn add(&mut self, other: &FixReport) {
        self.records += other.records;
        self.repaired += other.repaired;
        self.stray += other.stray;
        self.unclosed += other.unclosed;
        self.unrepaired += other.unrepaired;
        self.confirmed += other.confirmed;
        self.unconfirmed += other.unconfirmed;
        self.drifted += other.drifted;
        if self.problems.len() < PROBLEMS_MAX {
            let room = PROBLEMS_MAX - self.problems.len();
            self.problems
                .extend(other.problems.iter().take(room).cloned());
        }
        self.capped |= other.capped;
        self.skipped_problems += other.skipped_problems;
        if self.not_confirmed.len() < NOT_CONFIRMED_MAX {
            let room = NOT_CONFIRMED_MAX - self.not_confirmed.len();
            self.not_confirmed
                .extend(other.not_confirmed.iter().take(room).cloned());
            if other.not_confirmed.len() > room {
                self.skipped_not_confirmed += (other.not_confirmed.len() - room) as u64;
                self.not_confirmed_capped = true;
            }
        } else if !other.not_confirmed.is_empty() {
            self.skipped_not_confirmed += other.not_confirmed.len() as u64;
            self.not_confirmed_capped = true;
        }
        self.not_confirmed_capped |= other.not_confirmed_capped;
        self.skipped_not_confirmed += other.skipped_not_confirmed;
    }

    pub fn summary(&self) -> String {
        let base = format!(
            "records: {} (repaired {}, unrepaired {})",
            self.records, self.repaired, self.unrepaired
        );
        let proof =
            crate::readback::summary_suffix(self.unconfirmed, self.drifted, &self.not_confirmed);
        let base = format!("{base}{proof}");
        match self.skips().notice() {
            Some(notice) => format!("{base}; {notice}"),
            None => base,
        }
    }
}

fn wrong_quotes(codec: &Codec, d: Dialect, raw: &[u8], unclosed: bool) -> Option<bool> {
    let text = codec.decode_lossy(raw);
    let t = text.as_bytes();
    let q = d.quote;
    if t.first() == Some(&q) {
        let inner = &t[1..];
        let closes = !inner.is_empty()
            && inner.last() == Some(&q)
            && inner[..inner.len() - 1].split(|&c| c == q).count() % 2 == 1;
        if !closes {
            return Some(unclosed);
        }
    } else if t.contains(&q) {
        return Some(false);
    }
    None
}

/// Streams `buf` to `out` with stray and unclosed quotes rewritten. `header` says the first record
/// names the columns, so the expected field count is its count; otherwise the most common count of
/// the first records is the table's. Returns `None` when cancelled.
pub fn fix_to<W: Write>(
    buf: &TextBuf,
    d: Dialect,
    header: bool,
    out: &mut W,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> io::Result<Option<FixReport>> {
    let mut ignore = |_: Edit| {};
    fix_to_into(buf, d, header, out, None, cancel, progress, &mut ignore)
}

/// [`fix_to`] reporting each changed or removed record as one journal edit spanning the whole
/// record, including its terminator. Returns `None` when cancelled.
pub fn fix_to_observed<W: Write>(
    buf: &TextBuf,
    d: Dialect,
    header: bool,
    out: &mut W,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
    observer: &mut dyn FnMut(Edit),
) -> io::Result<Option<FixReport>> {
    fix_to_into(buf, d, header, out, None, cancel, progress, observer)
}

/// Streams `buf` to `out` with stray and unclosed quotes rewritten, writing every record whose
/// field count differs from the table's to `quarantine` as a JSON Lines record instead of copying
/// it to `out`. Each record names its 1-based starting `line`, starting byte `at`, its `got` and
/// `want` field counts, the `message` and the record's `text` (line breaks inside it kept, the
/// trailing one dropped), decoded as UTF-8 with invalid bytes replaced. Returns `None` when
/// cancelled.
pub fn fix_to_with_quarantine<W: Write>(
    buf: &TextBuf,
    d: Dialect,
    header: bool,
    out: &mut W,
    quarantine: &mut dyn Write,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> io::Result<Option<FixReport>> {
    let mut ignore = |_: Edit| {};
    fix_to_into(
        buf,
        d,
        header,
        out,
        Some(quarantine),
        cancel,
        progress,
        &mut ignore,
    )
}

/// [`fix_to_with_quarantine`] reporting each changed or removed record as one journal edit.
#[allow(clippy::too_many_arguments)]
pub fn fix_to_with_quarantine_observed<W: Write>(
    buf: &TextBuf,
    d: Dialect,
    header: bool,
    out: &mut W,
    quarantine: &mut dyn Write,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
    observer: &mut dyn FnMut(Edit),
) -> io::Result<Option<FixReport>> {
    fix_to_into(
        buf,
        d,
        header,
        out,
        Some(quarantine),
        cancel,
        progress,
        observer,
    )
}

#[allow(clippy::too_many_arguments)]
fn fix_to_into<W: Write>(
    buf: &TextBuf,
    d: Dialect,
    header: bool,
    out: &mut W,
    mut quarantine: Option<&mut dyn Write>,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
    observer: &mut dyn FnMut(Edit),
) -> io::Result<Option<FixReport>> {
    let codec = buf.codec;
    let want = crate::csv_check::expected_fields(buf, d, header, cancel).unwrap_or(0);
    let read_err = || io::Error::other("could not read the document");
    let mut report = FixReport::default();
    let pre = d.first(buf).max((codec.bom_len as u64).min(buf.len()));
    let pre_bytes = buf.read(0..pre).ok_or_else(read_err)?;
    out.write_all(&pre_bytes)?;
    let mut out_pos = pre_bytes.len() as u64;
    let mut err: Option<io::Error> = None;
    let end = csv::for_each_record(buf, d, cancel, progress, |r| {
        let res = (|| -> io::Result<()> {
            report.records += 1;
            let bad = want > 0 && r.fields.len() != want;
            let start = r.content.start;
            let next = r.next;
            if bad {
                report.unrepaired += 1;
                let line = buf.line_of(start).0 + 1;
                if report.problems.len() < PROBLEMS_MAX {
                    report.problems.push(Problem {
                        line,
                        at: start,
                        got: r.fields.len(),
                        want,
                    });
                } else {
                    report.capped = true;
                    report.skipped_problems += 1;
                }
                if let Some(q) = quarantine.as_deref_mut() {
                    let raw = buf.read(r.content.clone()).ok_or_else(read_err)?;
                    let text = codec.decode_lossy(&raw);
                    let message = format!("{} fields instead of {}", r.fields.len(), want);
                    let rec = serde_json::json!({
                        "line": line,
                        "at": start,
                        "got": r.fields.len(),
                        "want": want,
                        "message": message,
                        "text": text.as_str(),
                    });
                    q.write_all(
                        serde_json::to_string(&rec)
                            .map_err(io::Error::other)?
                            .as_bytes(),
                    )?;
                    q.write_all(b"\n")?;
                }
            }
            if quarantine.is_some() && bad {
                if start < next {
                    let before = buf.read(start..next).ok_or_else(read_err)?.to_vec();
                    observer(Edit {
                        at: start,
                        line: buf.line_of(start).0 + 1,
                        before,
                        after: Vec::new(),
                    });
                }
                return Ok(());
            }
            let mut repairs: Vec<(usize, bool)> = Vec::new();
            for (i, f) in r.fields.iter().enumerate() {
                let last = i + 1 == r.fields.len();
                let raw = buf.read(f.clone()).ok_or_else(read_err)?;
                if let Some(closed) =
                    wrong_quotes(&codec, d, &raw, r.unclosed && last && f.end >= buf.len())
                {
                    repairs.push((i, closed));
                }
            }
            if repairs.is_empty() {
                let raw = buf.read(start..next).ok_or_else(read_err)?;
                out.write_all(&raw)?;
                out_pos += raw.len() as u64;
                return Ok(());
            }
            let mut record_out = Vec::new();
            let mut pos = start;
            for &(i, closed) in &repairs {
                let f = &r.fields[i];
                record_out.extend_from_slice(&buf.read(pos..f.start).ok_or_else(read_err)?);
                let raw = buf.read(f.clone()).ok_or_else(read_err)?;
                let value = csv::field_value(&codec, d, &raw);
                let fixed = codec.encode(&csv::quote_field(&value, d));
                record_out.extend_from_slice(&fixed);
                report.repaired += 1;
                if closed {
                    report.unclosed += 1;
                } else {
                    report.stray += 1;
                }
                pos = f.end;
            }
            record_out.extend_from_slice(&buf.read(pos..next).ok_or_else(read_err)?);
            let before = buf.read(start..next).ok_or_else(read_err)?;
            let changed = record_out.as_slice() != &before[..];
            let out_start = out_pos;
            out.write_all(&record_out)?;
            out_pos += record_out.len() as u64;
            report.touched.push(TouchedRange {
                target: TargetLabel::Line(buf.line_of(start).0 + 1),
                range: ExpectedRange::of(out_start, &record_out),
                weight: repairs.len() as u64,
            });
            if changed {
                observer(Edit {
                    at: start,
                    line: buf.line_of(start).0 + 1,
                    before: before.to_vec(),
                    after: record_out,
                });
            }
            Ok(())
        })();
        match res {
            Ok(()) => true,
            Err(e) => {
                err = Some(e);
                false
            }
        }
    });
    if let Some(e) = err {
        return Err(e);
    }
    report.expected_bytes = out_pos;
    match end {
        ScanEnd::Cancelled => Ok(None),
        ScanEnd::Done => Ok(Some(report)),
        _ => Err(read_err()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::{Codec, Encoding, NlByte};
    use crate::file::{OpenMode, Source};
    use crate::index::LineIndex;
    use std::io::Write;
    use std::sync::Arc;

    fn buf_with(data: &[u8], codec: Codec) -> TextBuf {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = LineIndex::new(data.len() as u64);
        let mut t = TextBuf::new(src, idx, codec);
        t.blocking = true;
        t
    }

    fn fixed(data: &[u8], codec: Codec, d: Dialect, header: bool) -> (Vec<u8>, FixReport) {
        let t = buf_with(data, codec);
        let mut out = Vec::new();
        let r = fix_to(&t, d, header, &mut out, &CancelFlag::new(), None)
            .unwrap()
            .unwrap();
        (out, r)
    }

    #[test]
    fn repairs_stray_and_unclosed_quotes() {
        let data = b"id,name,note\n1,ann,ok\n2,b\"ob,hi\n3,\"cy\"x,yo\n4,dan,\"open\n";
        let (out, r) = fixed(data, Codec::utf8(), Dialect::new(b','), true);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "id,name,note\n1,ann,ok\n2,\"b\"\"ob\",hi\n3,cyx,yo\n4,dan,\"open\n\""
        );
        assert_eq!(
            r,
            FixReport {
                records: 5,
                repaired: 3,
                stray: 2,
                unclosed: 1,
                ..Default::default()
            }
        );
    }

    #[test]
    fn clean_records_are_copied_byte_for_byte() {
        let data = b"a,b\r\n1,\"x\r\n\"\"y\"\"\"\r\n2,z\r\n";
        let (out, r) = fixed(data, Codec::utf8(), Dialect::new(b','), true);
        assert_eq!(out, data);
        assert_eq!(r.records, 3);
        assert_eq!(r.repaired, 0);
        let preamble: &[u8] = b"sep=,\nk,v\n1,d\"x\n";
        let d = Dialect {
            start: 6,
            ..Dialect::new(b',')
        };
        let (out, r) = fixed(preamble, Codec::utf8(), d, true);
        assert_eq!(out, b"sep=,\nk,v\n1,\"d\"\"x\"\n");
        assert_eq!((r.records, r.repaired, r.stray), (2, 1, 1));
    }

    #[test]
    fn wrong_field_count_is_listed_and_not_rewritten() {
        let data = b"a,b\n1\n2,c\"d\n3,e\n";
        let (out, r) = fixed(data, Codec::utf8(), Dialect::new(b','), true);
        assert_eq!(out, b"a,b\n1\n2,\"c\"\"d\"\n3,e\n");
        assert_eq!((r.records, r.repaired, r.unrepaired), (4, 1, 1));
        assert_eq!(
            r.problems,
            [Problem {
                line: 2,
                at: 4,
                got: 1,
                want: 2
            }]
        );
    }

    #[test]
    fn quarantines_wrong_count_records_and_keeps_the_repaired_copy_clean() {
        let data = b"id,name\n1\n2,c\"d\n3,e\n4\"f\n";
        let t = buf_with(data, Codec::utf8());
        let (mut out, mut bad) = (Vec::new(), Vec::new());
        let r = fix_to_with_quarantine(
            &t,
            Dialect::new(b','),
            true,
            &mut out,
            &mut bad,
            &CancelFlag::new(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"id,name\n2,\"c\"\"d\"\n3,e\n");
        let records: Vec<serde_json::Value> = std::str::from_utf8(&bad)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(records.len(), 2, "{}", String::from_utf8_lossy(&bad));
        assert_eq!(
            (
                records[0]["line"].clone(),
                records[0]["at"].clone(),
                records[0]["got"].clone(),
                records[0]["want"].clone()
            ),
            (
                serde_json::json!(2),
                serde_json::json!(8),
                serde_json::json!(1),
                serde_json::json!(2)
            )
        );
        assert_eq!(records[0]["text"], "1");
        assert_eq!(records[0]["message"], "1 fields instead of 2");
        assert_eq!(
            (records[1]["line"].clone(), records[1]["at"].clone()),
            (serde_json::json!(5), serde_json::json!(20))
        );
        assert_eq!(records[1]["text"], "4\"f");
        assert_eq!(records[1]["message"], "1 fields instead of 2");
        assert_eq!((r.records, r.repaired, r.unrepaired, r.stray), (5, 1, 2, 1));
        assert_eq!(r.problems.len(), 2);
        // A file whose records all hold the wrong count leaves only its header.
        let t = buf_with(b"a,b\n1\n2\n", Codec::utf8());
        let (mut out, mut bad) = (Vec::new(), Vec::new());
        let r = fix_to_with_quarantine(
            &t,
            Dialect::new(b','),
            true,
            &mut out,
            &mut bad,
            &CancelFlag::new(),
            None,
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"a,b\n");
        assert_eq!((r.records, r.repaired, r.unrepaired), (3, 0, 2));
        assert_eq!(bad.iter().filter(|b| **b == b'\n').count(), 2);
    }

    #[test]
    fn repairs_utf16_quotes_in_the_files_encoding() {
        let codec = Codec::new(Encoding::Utf16Le, NlByte::Lf, 0);
        let data = codec.encode("id,name\n1,b\"ob\n");
        let (out, r) = fixed(&data, codec, Dialect::new(b','), true);
        assert_eq!(out, codec.encode("id,name\n1,\"b\"\"ob\"\n"));
        assert_eq!((r.records, r.repaired, r.stray), (2, 1, 1));
    }

    #[test]
    fn observer_reports_changed_record_as_one_edit() {
        let data = b"id,name\r\n1,b\"ob\r\n2,ann\r\n";
        let t = buf_with(data, Codec::utf8());
        let mut out = Vec::new();
        let mut edits: Vec<crate::fix_journal::Edit> = Vec::new();
        let r = fix_to_observed(
            &t,
            Dialect::new(b','),
            true,
            &mut out,
            &CancelFlag::new(),
            None,
            &mut |edit| edits.push(edit),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"id,name\r\n1,\"b\"\"ob\"\r\n2,ann\r\n");
        assert_eq!((r.records, r.repaired, r.stray, r.unrepaired), (3, 1, 1, 0));
        assert_eq!(
            edits,
            vec![crate::fix_journal::Edit {
                at: 9,
                line: 2,
                before: b"1,b\"ob\r\n".to_vec(),
                after: b"1,\"b\"\"ob\"\r\n".to_vec(),
            }]
        );
    }

    #[test]
    fn observer_keeps_a_multiline_record_start_line_and_span() {
        let data = b"id,note\nb\"1,\"line1\nline2\"\n2,ok\n";
        let t = buf_with(data, Codec::utf8());
        let mut out = Vec::new();
        let mut edits: Vec<crate::fix_journal::Edit> = Vec::new();
        let r = fix_to_observed(
            &t,
            Dialect::new(b','),
            true,
            &mut out,
            &CancelFlag::new(),
            None,
            &mut |edit| edits.push(edit),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"id,note\n\"b\"\"1\",\"line1\nline2\"\n2,ok\n");
        assert_eq!((r.records, r.repaired, r.stray, r.unrepaired), (3, 1, 1, 0));
        assert_eq!(
            edits,
            vec![crate::fix_journal::Edit {
                at: 8,
                line: 2,
                before: b"b\"1,\"line1\nline2\"\n".to_vec(),
                after: b"\"b\"\"1\",\"line1\nline2\"\n".to_vec(),
            }]
        );
    }

    #[test]
    fn observer_records_quarantine_removal_span() {
        let data = b"id,name\n1,ok\nbad\n2,ok\n";
        let t = buf_with(data, Codec::utf8());
        let (mut out, mut bad) = (Vec::new(), Vec::new());
        let mut edits: Vec<crate::fix_journal::Edit> = Vec::new();
        let r = fix_to_with_quarantine_observed(
            &t,
            Dialect::new(b','),
            true,
            &mut out,
            &mut bad,
            &CancelFlag::new(),
            None,
            &mut |edit| edits.push(edit),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, b"id,name\n1,ok\n2,ok\n");
        assert_eq!((r.records, r.repaired, r.unrepaired), (4, 0, 1));
        assert_eq!(
            edits,
            vec![crate::fix_journal::Edit {
                at: 13,
                line: 3,
                before: b"bad\n".to_vec(),
                after: Vec::new(),
            }]
        );
        assert_eq!(bad.iter().filter(|b| **b == b'\n').count(), 1);
    }

    #[test]
    fn observer_reports_no_edit_for_clean_records() {
        let data = b"id,note\r\n1,\"a\r\nb\"\r\n2,ok\r\n";
        let t = buf_with(data, Codec::utf8());
        let mut out = Vec::new();
        let mut edits: Vec<crate::fix_journal::Edit> = Vec::new();
        let r = fix_to_observed(
            &t,
            Dialect::new(b','),
            true,
            &mut out,
            &CancelFlag::new(),
            None,
            &mut |edit| edits.push(edit),
        )
        .unwrap()
        .unwrap();
        assert_eq!(out, data);
        assert_eq!((r.records, r.repaired, r.unrepaired), (3, 0, 0));
        assert!(edits.is_empty());
    }

    #[test]
    fn lost_csv_write_is_unconfirmed_and_never_counted_as_repaired() {
        let data = b"id,name\n1,b\"ob\n";
        let (out, mut r) = fixed(data, Codec::utf8(), Dialect::new(b','), true);
        assert_eq!(r.repaired, 1);
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target.csv");
        std::fs::write(&target, data).unwrap();
        let check = r.apply_proof(&target);
        assert!(!check.agrees());
        assert_eq!((r.repaired, r.confirmed, r.unconfirmed), (0, 0, 1));
        assert_eq!(r.not_confirmed.len(), 1);
        assert_eq!(r.not_confirmed[0].target, "line 2");
        assert_eq!(
            r.not_confirmed[0].status,
            crate::readback::ProofStatus::Unconfirmed
        );
        assert_ne!(r.not_confirmed[0].expected, r.not_confirmed[0].observed);
        assert_eq!(out, b"id,name\n1,\"b\"\"ob\"\n");
        let s = r.summary();
        assert!(s.contains("1 unconfirmed"), "{s}");
        assert!(s.contains("line 2"), "{s}");
        assert!(s.contains(&r.not_confirmed[0].expected), "{s}");
    }

    #[test]
    fn landed_csv_write_is_confirmed_on_disk() {
        let data = b"id,name\n1,b\"ob\n";
        let (out, mut r) = fixed(data, Codec::utf8(), Dialect::new(b','), true);
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target.csv");
        std::fs::write(&target, &out).unwrap();
        let check = r.apply_proof(&target);
        assert!(check.agrees(), "{}", check.words());
        assert_eq!((r.repaired, r.confirmed, r.unconfirmed), (1, 1, 0));
        assert!(r.not_confirmed.is_empty());
        assert_eq!(r.summary(), "records: 2 (repaired 1, unrepaired 0)");
    }
}
