//! Reading touched byte ranges back from a file to prove a write landed.
//!
//! Verification always opens the path afresh: documents are served from a memory mapping, and a
//! replace-by-rename swaps the inode under that mapping, so the old mapping keeps showing the old
//! bytes forever. Only the ranges a round touched are read, never the whole file.

use std::fs::File;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::file::read_exact_at;

/// Bytes read per digest chunk, so verifying a huge touched range uses a fixed buffer.
const CHUNK: usize = 64 * 1024;

/// One byte range and the digest the file is expected to hold there.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExpectedRange {
    pub offset: u64,
    pub len: u64,
    pub sha256: [u8; 32],
}

impl ExpectedRange {
    /// The range of `bytes` written at `offset`, digesting them as a whole.
    pub fn of(offset: u64, bytes: &[u8]) -> ExpectedRange {
        ExpectedRange {
            offset,
            len: bytes.len() as u64,
            sha256: Sha256::digest(bytes).into(),
        }
    }

    /// The digest of an empty range, used for a removed record or line.
    pub fn empty(offset: u64) -> ExpectedRange {
        ExpectedRange::of(offset, &[])
    }
}

/// What reading one range back found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RangeVerdict {
    /// The file holds the expected bytes at the range.
    Agrees,
    /// The bytes are there and are not the expected ones.
    Mismatch {
        expected: [u8; 32],
        observed: [u8; 32],
    },
    /// The range starts at or past the end of the file.
    BeyondEnd { file_len: u64 },
    /// The range starts inside the file but runs past its end, or the file shrank mid-read.
    ShortRead { wanted: u64, got: u64 },
}

/// The verdict for every range asked about, in the order asked, and how many bytes were read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeCheck {
    pub verdicts: Vec<RangeVerdict>,
    pub bytes_read: u64,
}

impl RangeCheck {
    /// Whether every range agreed with the file.
    pub fn agrees(&self) -> bool {
        self.verdicts
            .iter()
            .all(|v| matches!(v, RangeVerdict::Agrees))
    }

    /// How many ranges did not agree.
    pub fn failed(&self) -> usize {
        self.verdicts
            .iter()
            .filter(|v| !matches!(v, RangeVerdict::Agrees))
            .count()
    }
}

/// How a write's effect stands against what was intended for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProofStatus {
    /// No write was attempted, or there was nothing to check.
    NotChecked,
    /// The bytes read back from disk matched what was written.
    Confirmed,
    /// The write did not leave the intended bytes on disk.
    Unconfirmed,
    /// The target changed between being read and being written.
    Drifted,
}

impl ProofStatus {
    /// The word a report uses for this status.
    pub fn as_str(self) -> &'static str {
        match self {
            ProofStatus::NotChecked => "not checked",
            ProofStatus::Confirmed => "confirmed",
            ProofStatus::Unconfirmed => "unconfirmed",
            ProofStatus::Drifted => "drifted",
        }
    }
}

/// One target whose read-back did not confirm the write, named rather than only counted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotConfirmed {
    /// A person-readable name for the affected target, such as a line, record or file.
    pub target: String,
    pub status: ProofStatus,
    /// The digest or length the round intended to find.
    pub expected: String,
    /// The digest or length the file actually held, or empty when it could not be read.
    pub observed: String,
    pub reason: String,
}

impl NotConfirmed {
    /// The target, reason and both digests as one line.
    pub fn words(&self) -> String {
        let mut out = format!("{} — {}", self.target, self.reason);
        if !self.expected.is_empty() || !self.observed.is_empty() {
            out.push_str(&format!(
                " (expected {}, observed {})",
                empty_as_none(&self.expected),
                empty_as_none(&self.observed)
            ));
        }
        out
    }
}

/// How many failed targets a one-line text summary names before counting the rest.
pub const SUMMARY_TARGETS: usize = 3;

/// A text suffix for a write report: empty when nothing failed so a quiet success stays quiet;
/// otherwise the counts and up to [`SUMMARY_TARGETS`] named non-confirmed targets with digests.
pub fn summary_suffix(unconfirmed: u64, drifted: u64, items: &[NotConfirmed]) -> String {
    if unconfirmed == 0 && drifted == 0 && items.is_empty() {
        return String::new();
    }
    let mut parts = Vec::new();
    if unconfirmed > 0 {
        parts.push(format!("{unconfirmed} unconfirmed"));
    }
    if drifted > 0 {
        parts.push(format!("{drifted} drifted"));
    }
    if parts.is_empty() {
        parts.push(format!("{} not confirmed", items.len()));
    }
    let mut out = format!("; {}", parts.join(", "));
    if !items.is_empty() {
        let shown = items.len().min(SUMMARY_TARGETS);
        let named: Vec<String> = items[..shown].iter().map(NotConfirmed::words).collect();
        out.push_str(": ");
        out.push_str(&named.join("; "));
        if items.len() > shown {
            out.push_str(&format!("; and {} more", items.len() - shown));
        }
    }
    out
}

/// One failed range read back from a file, in the order the ranges were asked about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RangeFailure {
    pub index: usize,
    pub expected: String,
    pub observed: String,
    pub reason: String,
}

/// How a write's expected bytes are named for a report.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TargetLabel {
    /// A 1-based source line.
    Line(u64),
    /// A already-built description, such as a record key and its fields.
    Named(String),
}

impl TargetLabel {
    /// The label as a report states it.
    pub fn words(&self) -> String {
        match self {
            TargetLabel::Line(line) => format!("line {line}"),
            TargetLabel::Named(text) => text.clone(),
        }
    }
}

/// One range a write touched, with the target and repair weight it accounts for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TouchedRange {
    pub target: TargetLabel,
    pub range: ExpectedRange,
    pub weight: u64,
}

/// The verdict of checking a write against the file path it was published to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProofCheck {
    pub agreed_weight: u64,
    pub failed_weight: u64,
    pub failures: Vec<NotConfirmed>,
    pub failed_indices: Vec<usize>,
}

impl ProofCheck {
    /// Whether every checked target agreed with the file on disk.
    pub fn agrees(&self) -> bool {
        self.failures.is_empty()
    }

    /// A short sentence naming the first failed target, for an error or refusal message.
    pub fn words(&self) -> String {
        let Some(first) = self.failures.first() else {
            return String::new();
        };
        let mut out = format!("{}: {}", first.target, first.reason);
        if !first.expected.is_empty() || !first.observed.is_empty() {
            out.push_str(&format!(
                " (expected {}{}{})",
                empty_as_none(&first.expected),
                if first.observed.is_empty() {
                    ""
                } else {
                    ", observed "
                },
                first.observed
            ));
        }
        if self.failures.len() > 1 {
            out.push_str(&format!("; and {} more", self.failures.len() - 1));
        }
        out
    }
}

fn empty_as_none(text: &str) -> &str {
    if text.is_empty() {
        "none"
    } else {
        text
    }
}

/// Formats digest bytes as lower-case hex.
pub fn hex_sha256(bytes: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(64);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Checks `ranges` against `path` opened afresh, including that the file is `expected_len` bytes
/// long when a length is given. A range that fails or a length that differs is named in the result;
/// an I/O error opening or reading the file is returned as the failure reason for every range.
pub fn check_ranges(
    path: &Path,
    ranges: &[ExpectedRange],
    expected_len: Option<u64>,
) -> Result<Vec<RangeFailure>, String> {
    let check = verify_expected(path, ranges)?;
    let mut failures = Vec::new();
    let mut failed = vec![false; ranges.len()];
    for (index, (range, verdict)) in ranges.iter().zip(check.verdicts.iter()).enumerate() {
        if matches!(verdict, RangeVerdict::Agrees) {
            continue;
        }
        failed[index] = true;
        let (expected, observed, reason) = match verdict {
            RangeVerdict::Agrees => unreachable!(),
            RangeVerdict::Mismatch { expected, observed } => (
                hex_sha256(expected),
                hex_sha256(observed),
                "bytes read back differ from what was written".to_string(),
            ),
            RangeVerdict::BeyondEnd { file_len } => (
                hex_sha256(&range.sha256),
                String::new(),
                format!(
                    "range at byte {} starts beyond the end of the file ({file_len} bytes)",
                    range.offset
                ),
            ),
            RangeVerdict::ShortRead { wanted, got } => (
                hex_sha256(&range.sha256),
                String::new(),
                format!(
                    "range at byte {} wanted {wanted} bytes but the file held only {got} more",
                    range.offset
                ),
            ),
        };
        failures.push(RangeFailure {
            index,
            expected,
            observed,
            reason,
        });
    }
    if let Some(want) = expected_len {
        let actual = std::fs::metadata(path)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .len();
        if actual != want && !ranges.is_empty() {
            let last = ranges.len() - 1;
            if !failed[last] {
                failures.push(RangeFailure {
                    index: last,
                    expected: want.to_string(),
                    observed: actual.to_string(),
                    reason: format!(
                        "file is {actual} bytes after the write, not the {want} bytes written"
                    ),
                });
            }
        }
    }
    failures.sort_by_key(|f| f.index);
    Ok(failures)
}

/// Checks the ranges a write touched against `path`, mapping failures to their target labels and
/// weights. A path that cannot be opened or read makes every touched target unconfirmed.
pub fn check_touched(
    path: &Path,
    touched: &[TouchedRange],
    expected_len: Option<u64>,
) -> ProofCheck {
    if touched.is_empty() {
        return ProofCheck {
            agreed_weight: 0,
            failed_weight: 0,
            failures: Vec::new(),
            failed_indices: Vec::new(),
        };
    }
    let ranges: Vec<ExpectedRange> = touched.iter().map(|t| t.range.clone()).collect();
    let failures = match check_ranges(path, &ranges, expected_len) {
        Ok(failures) => failures,
        Err(reason) => ranges
            .iter()
            .enumerate()
            .map(|(index, range)| RangeFailure {
                index,
                expected: hex_sha256(&range.sha256),
                observed: String::new(),
                reason: reason.clone(),
            })
            .collect(),
    };
    let mut check = ProofCheck::default();
    let mut failed = vec![false; touched.len()];
    for failure in failures {
        if failure.index >= touched.len() {
            continue;
        }
        failed[failure.index] = true;
        let item = &touched[failure.index];
        check.failures.push(NotConfirmed {
            target: item.target.words(),
            status: ProofStatus::Unconfirmed,
            expected: failure.expected,
            observed: failure.observed,
            reason: failure.reason,
        });
        check.failed_indices.push(failure.index);
    }
    for (index, item) in touched.iter().enumerate() {
        if failed[index] {
            check.failed_weight += item.weight;
        } else {
            check.agreed_weight += item.weight;
        }
    }
    check
}

/// Reads `ranges` from `path` opened afresh and compares each with the digest it expects.
pub fn verify_expected(path: &Path, ranges: &[ExpectedRange]) -> Result<RangeCheck, String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file_len = file
        .metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    let mut verdicts = Vec::with_capacity(ranges.len());
    let mut bytes_read = 0u64;
    let mut buf = vec![0u8; CHUNK];
    for range in ranges {
        if range.offset > file_len || (range.offset == file_len && range.len > 0) {
            verdicts.push(RangeVerdict::BeyondEnd { file_len });
            continue;
        }
        let end = range.offset.saturating_add(range.len);
        if end > file_len {
            verdicts.push(RangeVerdict::ShortRead {
                wanted: range.len,
                got: file_len - range.offset,
            });
            continue;
        }
        let mut hasher = Sha256::new();
        let mut at = range.offset;
        let mut left = range.len;
        let mut short = None;
        while left > 0 {
            let take = left.min(CHUNK as u64) as usize;
            let chunk = &mut buf[..take];
            if let Err(e) = read_exact_at(&file, chunk, at) {
                short = Some(e);
                break;
            }
            hasher.update(&*chunk);
            at += take as u64;
            left -= take as u64;
            bytes_read += take as u64;
        }
        if let Some(e) = short {
            let got = at - range.offset;
            if got == 0 && range.offset >= file_len {
                verdicts.push(RangeVerdict::BeyondEnd { file_len });
            } else if e.kind() == std::io::ErrorKind::UnexpectedEof {
                verdicts.push(RangeVerdict::ShortRead {
                    wanted: range.len,
                    got,
                });
            } else {
                return Err(format!("{}: {e}", path.display()));
            }
            continue;
        }
        let observed: [u8; 32] = hasher.finalize().into();
        if observed == range.sha256 {
            verdicts.push(RangeVerdict::Agrees);
        } else {
            verdicts.push(RangeVerdict::Mismatch {
                expected: range.sha256,
                observed,
            });
        }
    }
    Ok(RangeCheck {
        verdicts,
        bytes_read,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Seek, SeekFrom, Write};

    fn write_file(dir: &Path, name: &str, body: &[u8]) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, body).unwrap();
        path
    }

    #[test]
    fn agreeing_ranges_report_agrees() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_file(dir.path(), "a.txt", b"hello world, this is a file");
        let ranges = vec![
            ExpectedRange::of(0, b"hello"),
            ExpectedRange::of(6, b"world"),
            ExpectedRange::of(23, b"file"),
        ];
        let check = verify_expected(&path, &ranges).unwrap();
        assert_eq!(check.verdicts, vec![RangeVerdict::Agrees; 3]);
        assert!(check.agrees());
        assert_eq!(check.failed(), 0);
        assert_eq!(check.bytes_read, 5 + 5 + 4);
    }

    #[test]
    fn mismatch_names_both_digests() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_file(dir.path(), "a.txt", b"hello world");
        let want = ExpectedRange::of(0, b"hello");
        let check = verify_expected(&path, std::slice::from_ref(&want)).unwrap();
        assert_eq!(check.verdicts, vec![RangeVerdict::Agrees], "control");
        let wrong = ExpectedRange {
            sha256: [0u8; 32],
            ..want
        };
        let check = verify_expected(&path, &[wrong]).unwrap();
        match check.verdicts.as_slice() {
            [RangeVerdict::Mismatch { observed, .. }] => {
                let got = Sha256::digest(b"hello");
                assert_eq!(*observed, <[u8; 32]>::from(got));
            }
            other => panic!("expected mismatch, got {other:?}"),
        }
        assert!(!check.agrees());
        assert_eq!(check.failed(), 1);
    }

    #[test]
    fn range_beyond_end_has_its_own_outcome() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_file(dir.path(), "a.txt", b"short");
        let check = verify_expected(&path, &[ExpectedRange::of(10, b"x")]).unwrap();
        assert_eq!(
            check.verdicts,
            vec![RangeVerdict::BeyondEnd { file_len: 5 }]
        );
        let check = verify_expected(&path, &[ExpectedRange::of(5, b"")]).unwrap();
        assert_eq!(check.verdicts, vec![RangeVerdict::Agrees]);
    }

    #[test]
    fn short_range_has_its_own_outcome() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_file(dir.path(), "a.txt", b"short");
        let check = verify_expected(&path, &[ExpectedRange::of(2, b"xxxx")]).unwrap();
        assert_eq!(
            check.verdicts,
            vec![RangeVerdict::ShortRead { wanted: 4, got: 3 }]
        );
    }

    #[test]
    fn mixed_ranges_are_reported_per_range_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_file(dir.path(), "a.txt", b"abcdefgh");
        let ranges = vec![
            ExpectedRange::of(0, b"abc"),
            ExpectedRange::of(1, b"zzz"),
            ExpectedRange::of(6, b"xyz"),
            ExpectedRange::of(9, b"q"),
        ];
        let check = verify_expected(&path, &ranges).unwrap();
        assert_eq!(check.verdicts.len(), 4);
        assert!(matches!(check.verdicts[0], RangeVerdict::Agrees));
        assert!(matches!(check.verdicts[1], RangeVerdict::Mismatch { .. }));
        assert!(matches!(check.verdicts[2], RangeVerdict::ShortRead { .. }));
        assert_eq!(check.verdicts[3], RangeVerdict::BeyondEnd { file_len: 8 });
    }

    #[test]
    fn reads_only_the_requested_ranges() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("huge.bin");
        let big = 1024 * 1024 * 1024u64;
        let mut f = File::create(&path).unwrap();
        f.set_len(big).unwrap();
        f.seek(SeekFrom::Start(big - 16)).unwrap();
        f.write_all(b"tail of the file").unwrap();
        f.sync_all().unwrap();
        drop(f);
        let check =
            verify_expected(&path, &[ExpectedRange::of(big - 16, b"tail of the file")]).unwrap();
        assert!(check.agrees());
        assert_eq!(
            check.bytes_read, 16,
            "verification must not read whole files"
        );
    }

    #[test]
    fn verdict_comes_from_the_path_not_a_surviving_mapping() {
        let dir = tempfile::tempdir().unwrap();
        let path = write_file(dir.path(), "target.txt", b"old content");
        let mut original = File::open(&path).unwrap();
        let map = unsafe { memmap2::Mmap::map(&original).unwrap() };
        let mut seen = [0u8; 11];
        original.seek(SeekFrom::Start(0)).unwrap();
        original.read_exact(&mut seen).unwrap();
        assert_eq!(&seen, b"old content");
        assert_eq!(&map[..], b"old content");

        let fresh = dir.path().join("fresh.txt");
        std::fs::write(&fresh, b"new content").unwrap();
        std::fs::rename(&fresh, &path).unwrap();
        assert_eq!(
            &map[..],
            b"old content",
            "the old mapping still shows the replaced file"
        );

        let old = verify_expected(&path, &[ExpectedRange::of(0, b"old content")]).unwrap();
        assert!(
            matches!(old.verdicts[0], RangeVerdict::Mismatch { .. }),
            "a naive implementation reusing the map would call this confirmed"
        );
        let new = verify_expected(&path, &[ExpectedRange::of(0, b"new content")]).unwrap();
        assert_eq!(new.verdicts, vec![RangeVerdict::Agrees]);
    }
}
