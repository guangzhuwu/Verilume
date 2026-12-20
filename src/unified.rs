//! Unified diffs (`diff -u`): written from a comparison of files of any size, streamed (no line
//! is held in memory), and applied back to a text.

use std::io::{self, Write};
use std::ops::Range;

use crate::diff::{self, DiffEnd, DiffOptions, Hunk, LineSource};
use crate::jobs::{CancelToken, Progress};

const CHUNK: usize = 1 << 16;
const BOM: &[u8] = b"\xEF\xBB\xBF";

/// What to compare and how to name the two sides.
pub struct Unified<'a> {
    pub a: &'a dyn LineSource,
    pub b: &'a dyn LineSource,
    pub a_name: &'a str,
    pub b_name: &'a str,
    pub opts: &'a DiffOptions,
    /// Unchanged lines shown around each change.
    pub context: u64,
    /// Mark the words that moved inside a changed line, in place of the line as a whole. The
    /// hunk body of such a diff is for reading: it carries no `-` and `+` at the line starts, so
    /// nothing applies it back.
    pub words: bool,
}

fn read_failed() -> io::Error {
    io::Error::other("reading one of the files failed")
}

/// Writes the unified diff of `u.a` and `u.b`: whether they differ, or `None` when cancelled.
pub fn write_unified(
    u: &Unified,
    w: &mut dyn Write,
    cancel: &CancelToken,
    progress: Option<&Progress>,
) -> io::Result<Option<bool>> {
    let mut block: Vec<Hunk> = Vec::new();
    // The end of the last block's lines in A: (line, offset).
    let mut floor = (0u64, 0u64);
    let mut err = None;
    let mut any = false;
    let end = diff::diff_with(u.a, u.b, u.opts, cancel, progress, |h| {
        let r = (|| {
            if !any {
                any = true;
                writeln!(w, "--- {}\n+++ {}", u.a_name, u.b_name)?;
            }
            // Hunks whose context would meet share one block.
            if block
                .last()
                .is_some_and(|l| h.a_line - (l.a_line + l.a_count) > 2 * u.context)
            {
                floor = write_block(u, &block, floor, w)?;
                block.clear();
            }
            block.push(h);
            Ok(())
        })();
        match r {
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
    match end {
        DiffEnd::Completed => {
            if !block.is_empty() {
                write_block(u, &block, floor, w)?;
            }
            Ok(Some(any))
        }
        DiffEnd::Cancelled => Ok(None),
        DiffEnd::Stopped | DiffEnd::Failed => Err(read_failed()),
    }
}

/// One `@@` block: context before, the hunks with the unchanged lines between them, context after.
/// Returns where it ends in A.
fn write_block(
    u: &Unified,
    block: &[Hunk],
    floor: (u64, u64),
    w: &mut dyn Write,
) -> io::Result<(u64, u64)> {
    let (first, last) = (block[0], block[block.len() - 1]);
    let lead = u.context.min(first.a_line - floor.0);
    let lead_off = back_lines(u.a, first.a_off, lead, floor.1)?;
    let (trail, trail_end) = forward_lines(u.a, last.a_end, u.context)?;
    let between: u64 = block
        .windows(2)
        .map(|p| p[1].a_line - (p[0].a_line + p[0].a_count))
        .sum();
    let na = lead + block.iter().map(|h| h.a_count).sum::<u64>() + between + trail;
    let nb = lead + block.iter().map(|h| h.b_count).sum::<u64>() + between + trail;
    // 1-based; an empty side names the line before.
    let start = |s: u64, n: u64| if n == 0 { s } else { s + 1 };
    writeln!(
        w,
        "@@ -{},{na} +{},{nb} @@",
        start(first.a_line - lead, na),
        start(first.b_line - lead, nb)
    )?;
    copy_lines(u.a, lead_off..first.a_off, b' ', w)?;
    for (i, h) in block.iter().enumerate() {
        if i > 0 {
            copy_lines(u.a, block[i - 1].a_end..h.a_off, b' ', w)?;
        }
        if !u.words || !write_words(u, h, w)? {
            copy_lines(u.a, h.a_off..h.a_end, b'-', w)?;
            copy_lines(u.b, h.b_off..h.b_end, b'+', w)?;
        }
    }
    copy_lines(u.a, last.a_end..trail_end, b' ', w)?;
    Ok((last.a_line + last.a_count + trail, trail_end))
}

/// The most a hunk may hold for its words to be marked: past that the marks are worth less than
/// the whole of the change held in memory to find them, and the plain form is written instead.
const WORD_BYTES: u64 = 1 << 20;

/// One hunk written word by word, in the `[-old-]{+new+}` form: the lines of the two sides pair
/// from the start of the hunk, each pair coming out as one line with the words that moved marked,
/// and whichever side has more lines keeps the rest of them as a change of its own.
///
/// Answers `false` when the plain form is the honest one: a hunk too big to hold, or a side that
/// ends in mid-line where the reader needs to be told so.
fn write_words(u: &Unified, h: &Hunk, w: &mut dyn Write) -> io::Result<bool> {
    let (na, nb) = (h.a_end - h.a_off, h.b_end - h.b_off);
    if na.max(nb) > WORD_BYTES {
        return Ok(false);
    }
    let (a, b) = (body(u.a, h.a_off, h.a_end)?, body(u.b, h.b_off, h.b_end)?);
    // A line that runs out without a break belongs to the plain form, which says so.
    if na > 0 && a.last() != Some(&b'\n') {
        return Ok(false);
    }
    if nb > 0 && b.last() != Some(&b'\n') {
        return Ok(false);
    }
    let (la, lb) = (cut(&a), cut(&b));
    let n = la.len().min(lb.len());
    // Nothing reaches the writer until the hunk is decided, which is what lets a pair give the
    // whole hunk back to the plain form.
    let mut out = Vec::with_capacity(a.len() + b.len() + 16 * n);
    for i in 0..n {
        if !inline(la[i], lb[i], &mut out) {
            return Ok(false);
        }
    }
    for l in &la[n..] {
        let (l, cr) = uncr(l);
        out.extend_from_slice(b"[-");
        out.extend_from_slice(l);
        out.extend_from_slice(b"-]");
        end(cr, &mut out);
    }
    for l in &lb[n..] {
        let (l, cr) = uncr(l);
        out.extend_from_slice(b"{+");
        out.extend_from_slice(l);
        out.extend_from_slice(b"+}");
        end(cr, &mut out);
    }
    w.write_all(&out)?;
    Ok(true)
}

/// The end of a marked line: the carriage return it had, then the break.
fn end(cr: bool, out: &mut Vec<u8>) {
    if cr {
        out.push(b'\r');
    }
    out.push(b'\n');
}

/// The line without the carriage return that ends it, and whether it had one. The return belongs
/// to how the line ends rather than to what it says, so it goes outside the marks.
fn uncr(line: &[u8]) -> (&[u8], bool) {
    match line.last() {
        Some(&b'\r') => (&line[..line.len() - 1], true),
        _ => (line, false),
    }
}

/// One line of a pair, marked word by word and ended. `false` is a pair that disagrees about the
/// carriage return, which is the plain form's to show rather than one line's to hide.
fn inline(a: &[u8], b: &[u8], out: &mut Vec<u8>) -> bool {
    let (a, ar) = uncr(a);
    let (b, br) = uncr(b);
    if ar != br {
        return false;
    }
    for s in diff::word_spans(a, b) {
        match s.kind {
            diff::WordKind::Same => out.extend_from_slice(&a[s.a]),
            diff::WordKind::Del => wrap(b"[-", b"-]", &a[s.a], out),
            diff::WordKind::Ins => wrap(b"{+", b"+}", &b[s.b], out),
            diff::WordKind::Chg => {
                wrap(b"[-", b"-]", &a[s.a], out);
                wrap(b"{+", b"+}", &b[s.b], out);
            }
        }
    }
    end(ar, out);
    true
}

/// The bytes of a range, without the byte order mark that opens a file and is not part of its
/// first line.
fn body(src: &dyn LineSource, from: u64, to: u64) -> io::Result<Vec<u8>> {
    let mut v = vec![0u8; (to - from) as usize];
    if !v.is_empty() {
        src.read_into(from, &mut v).ok_or_else(read_failed)?;
        if from == 0 && v.starts_with(BOM) {
            v.drain(..BOM.len());
        }
    }
    Ok(v)
}

/// The lines of a body, each without the break that ends it.
fn cut(body: &[u8]) -> Vec<&[u8]> {
    body.split_inclusive(|c| *c == b'\n')
        .map(|l| match l.last() {
            Some(&b'\n') => &l[..l.len() - 1],
            _ => l,
        })
        .collect()
}

/// Wraps `text` in the marks of one kind of change.
fn wrap(open: &[u8], close: &[u8], text: &[u8], out: &mut Vec<u8>) {
    out.extend_from_slice(open);
    out.extend_from_slice(text);
    out.extend_from_slice(close);
}

/// Copies the lines of `range` with `mark` before each, in chunks; a last line without a line
/// break gets diff's "\ No newline at end of file".
fn copy_lines(
    src: &dyn LineSource,
    range: Range<u64>,
    mark: u8,
    w: &mut dyn Write,
) -> io::Result<()> {
    let mut pos = range.start;
    if pos == 0 && range.end >= BOM.len() as u64 {
        let mut head = [0u8; 3];
        src.read_into(0, &mut head).ok_or_else(read_failed)?;
        if head == BOM {
            pos = BOM.len() as u64;
        }
    }
    if pos >= range.end {
        return Ok(());
    }
    let mut buf = vec![0u8; CHUNK];
    let mut at_start = true;
    let mut last = b'\n';
    while pos < range.end {
        let n = ((range.end - pos) as usize).min(CHUNK);
        let chunk = &mut buf[..n];
        src.read_into(pos, chunk).ok_or_else(read_failed)?;
        let mut s = 0;
        for i in memchr::memchr_iter(b'\n', chunk) {
            if at_start {
                w.write_all(&[mark])?;
            }
            w.write_all(&chunk[s..=i])?;
            s = i + 1;
            at_start = true;
        }
        if s < n {
            if at_start {
                w.write_all(&[mark])?;
            }
            w.write_all(&chunk[s..])?;
            at_start = false;
        }
        last = chunk[n - 1];
        pos += n as u64;
    }
    if last != b'\n' {
        w.write_all(b"\n\\ No newline at end of file\n")?;
    }
    Ok(())
}

/// The start of the line `n` lines before the one starting at `off`, not before `floor` (a line
/// start).
fn back_lines(src: &dyn LineSource, off: u64, n: u64, floor: u64) -> io::Result<u64> {
    if n == 0 || off <= floor {
        return Ok(off);
    }
    let mut left = n;
    // The line break that ends the line before `off` is not counted.
    let mut end = off - 1;
    let mut buf = vec![0u8; CHUNK];
    while end > floor {
        let s = end.saturating_sub(CHUNK as u64).max(floor);
        let chunk = &mut buf[..(end - s) as usize];
        src.read_into(s, chunk).ok_or_else(read_failed)?;
        for i in memchr::memrchr_iter(b'\n', chunk) {
            left -= 1;
            if left == 0 {
                return Ok(s + i as u64 + 1);
            }
        }
        end = s;
    }
    Ok(floor)
}

/// Up to `n` lines from `from`: how many there are and where they end.
fn forward_lines(src: &dyn LineSource, from: u64, n: u64) -> io::Result<(u64, u64)> {
    let len = src.len();
    let (mut count, mut pos) = (0u64, from);
    let mut buf = vec![0u8; CHUNK];
    while count < n && pos < len {
        let k = ((len - pos) as usize).min(CHUNK);
        let chunk = &mut buf[..k];
        src.read_into(pos, chunk).ok_or_else(read_failed)?;
        let mut used = k;
        for i in memchr::memchr_iter(b'\n', chunk) {
            count += 1;
            if count == n {
                used = i + 1;
                break;
            }
        }
        pos += used as u64;
        if pos == len && count < n && chunk[used - 1] != b'\n' {
            // A last line without a line break.
            count += 1;
        }
    }
    Ok((count, pos))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::file::{OpenMode, Source};

    fn src(data: &[u8]) -> (tempfile::NamedTempFile, Source) {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let s = Source::open(f.path(), OpenMode::Auto).unwrap();
        (f, s)
    }

    fn unified(a: &str, b: &str, context: u64) -> (Option<bool>, String) {
        let (_fa, sa) = src(a.as_bytes());
        let (_fb, sb) = src(b.as_bytes());
        let opts = DiffOptions::default();
        let u = Unified {
            a: &sa,
            b: &sb,
            a_name: "a.txt",
            b_name: "b.txt",
            opts: &opts,
            context,
            words: false,
        };
        let mut out = Vec::new();
        let r = write_unified(&u, &mut out, &CancelToken::new(), None).unwrap();
        (r, String::from_utf8(out).unwrap())
    }

    /// The same with `--words`.
    fn words(a: &str, b: &str, context: u64) -> String {
        let (_fa, sa) = src(a.as_bytes());
        let (_fb, sb) = src(b.as_bytes());
        let opts = DiffOptions::default();
        let u = Unified {
            a: &sa,
            b: &sb,
            a_name: "a.txt",
            b_name: "b.txt",
            opts: &opts,
            context,
            words: true,
        };
        let mut out = Vec::new();
        write_unified(&u, &mut out, &CancelToken::new(), None)
            .unwrap()
            .unwrap();
        String::from_utf8(out).unwrap()
    }

    fn numbers(n: u32) -> String {
        (1..=n).map(|i| format!("{i}\n")).collect()
    }

    /// `text` with its 1-based lines `at` replaced.
    fn change(text: &str, at: &[(usize, &str)]) -> String {
        text.lines()
            .enumerate()
            .map(|(i, l)| {
                format!(
                    "{}\n",
                    at.iter().find(|c| c.0 == i + 1).map(|c| c.1).unwrap_or(l)
                )
            })
            .collect()
    }

    #[test]
    fn one_change_with_context() {
        let a = numbers(10);
        let b = change(&a, &[(5, "five")]);
        assert_eq!(
            unified(&a, &b, 3),
            (
                Some(true),
                "--- a.txt\n+++ b.txt\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n".into()
            )
        );
        assert_eq!(unified(&a, &a, 3), (Some(false), String::new()));
    }

    #[test]
    fn near_changes_share_a_block_far_ones_do_not() {
        let a = numbers(30);
        let near = change(&a, &[(5, "five"), (10, "ten")]);
        let (_, out) = unified(&a, &near, 3);
        assert_eq!(out.matches("@@ -").count(), 1, "{out}");
        assert!(out.contains("@@ -2,12 +2,12 @@\n"), "{out}");
        let far = change(&a, &[(5, "five"), (20, "twenty")]);
        let (_, out) = unified(&a, &far, 3);
        assert!(
            out.contains("@@ -2,7 +2,7 @@\n")
                && out.contains("@@ -17,7 +17,7 @@\n 17\n 18\n 19\n-20\n+twenty\n 21\n 22\n 23\n"),
            "{out}"
        );
    }

    #[test]
    fn edges_insertions_and_missing_newline() {
        // Lines added at the start, nothing to show before them.
        let (_, out) = unified("x\ny\n", "new\nx\ny\n", 3);
        assert_eq!(out, "--- a.txt\n+++ b.txt\n@@ -1,2 +1,3 @@\n+new\n x\n y\n");
        // An empty file against one with lines.
        let (_, out) = unified("", "a\nb\n", 3);
        assert_eq!(out, "--- a.txt\n+++ b.txt\n@@ -0,0 +1,2 @@\n+a\n+b\n");
        // The last line loses its line break.
        let (_, out) = unified("a\nb\n", "a\nb", 3);
        assert_eq!(
            out,
            "--- a.txt\n+++ b.txt\n@@ -1,2 +1,2 @@\n a\n-b\n+b\n\\ No newline at end of file\n"
        );
        // No context: an insertion names the line before it.
        let (_, out) = unified(&numbers(5), &numbers(5).replace("3\n", "3\nin\n"), 0);
        assert_eq!(out, "--- a.txt\n+++ b.txt\n@@ -3,0 +4,1 @@\n+in\n");
        // A byte order mark is not part of the first line.
        let (_, out) = unified("\u{feff}a\nb\n", "\u{feff}z\nb\n", 1);
        assert_eq!(out, "--- a.txt\n+++ b.txt\n@@ -1,2 +1,2 @@\n-a\n+z\n b\n");
    }

    #[test]
    fn long_lines_stream_through_small_chunks() {
        let long = "x".repeat(CHUNK * 3 + 17);
        let a = format!("1\n2\n{long}\n4\n");
        let b = format!("1\n2\n{long}y\n4\n");
        let (_, out) = unified(&a, &b, 1);
        assert_eq!(
            out,
            format!("--- a.txt\n+++ b.txt\n@@ -2,3 +2,3 @@\n 2\n-{long}\n+{long}y\n 4\n")
        );
    }

    #[test]
    fn words_mark_the_line_and_leave_the_rest_of_it_alone() {
        let a = numbers(10);
        let b = change(&a, &[(5, "5 of them")]);
        assert_eq!(
            words(&a, &b, 3),
            "--- a.txt\n+++ b.txt\n@@ -2,7 +2,7 @@\n 2\n 3\n 4\n5{+ of them+}\n 6\n 7\n 8\n"
        );
        // Nothing to say about a pair of files that match.
        assert_eq!(words(&a, &a, 3), "");
        // A pair of unrelated lines still comes out as one line: the blanks they share hold the
        // words in their places, and each word is marked where it stands.
        let (_, plain) = unified("one two three\n", "seven eight nine\n", 3);
        assert_eq!(
            words("one two three\n", "seven eight nine\n", 3),
            "--- a.txt\n+++ b.txt\n@@ -1,1 +1,1 @@\n\
             [-one-]{+seven+} [-two-]{+eight+} [-three-]{+nine+}\n"
        );
        // With nothing to line up on, the whole pair is one change.
        assert_eq!(
            words("oneshot\n", "another\n", 0),
            "--- a.txt\n+++ b.txt\n@@ -1,1 +1,1 @@\n[-oneshot-]{+another+}\n"
        );
        assert!(plain.contains("-one two three\n+seven eight nine\n"));
    }

    #[test]
    fn words_pair_the_lines_of_a_hunk_from_its_start() {
        // Three lines out of one: the first pair is marked, the rest of the long side is its own
        // change. The marks never cross a line break, which is what keeps one line per line.
        let out = words(
            "keep one\n alpha beta gamma\n keep two\n",
            "changed alpha gamma\n",
            0,
        );
        assert_eq!(
            out,
            "--- a.txt\n+++ b.txt\n@@ -1,3 +1,1 @@\n\
             [-keep-]{+changed+} [-one-]{+alpha gamma+}\n\
             [- alpha beta gamma-]\n\
             [- keep two-]\n"
        );
        // The other way round, and the extra lines come last.
        assert_eq!(
            words("only\n", "only and more\nalso here\n", 0),
            "--- a.txt\n+++ b.txt\n@@ -1,1 +1,2 @@\nonly{+ and more+}\n{+also here+}\n"
        );
    }

    #[test]
    fn words_split_a_line_that_has_no_spaces() {
        assert_eq!(
            words(
                "这个函数处理请求并且返回结果\n",
                "这个函数处理请求并返回结果\n",
                0
            ),
            "--- a.txt\n+++ b.txt\n@@ -1,1 +1,1 @@\n这个函数处理请求并[-且-]返回结果\n"
        );
    }

    #[test]
    fn words_hold_every_byte_of_both_sides() {
        let a = "The quick brown fox\nnext line here\nalpha beta gamma\n";
        let b = "The slow brown cat\nnext line\nalpha beta gamma delta epsilon\n";
        let out = words(a, b, 0);
        let marked: Vec<&str> = out
            .lines()
            .filter(|l| !l.starts_with("--- ") && !l.starts_with("+++ ") && !l.starts_with("@@"))
            .collect();
        assert_eq!(marked.len(), 3, "{out}");
        for (l, (x, y)) in marked.iter().zip(a.lines().zip(b.lines())) {
            // Read the line one side at a time: the other side's runs go, these markers come off.
            let old = unwrap(&drop(l, "{+", "+}"), "[-", "-]");
            let new = unwrap(&drop(l, "[-", "-]"), "{+", "+}");
            assert_eq!(old, x, "old side of {l}");
            assert_eq!(new, y, "new side of {l}");
        }
    }

    /// Takes out every `open..close` run of `line`, its markers and the text between them.
    fn drop(line: &str, open: &str, close: &str) -> String {
        let mut out = String::new();
        let mut rest = line;
        while let Some(i) = rest.find(open) {
            out.push_str(&rest[..i]);
            match rest[i + open.len()..].find(close) {
                Some(j) => rest = &rest[i + open.len() + j + close.len()..],
                None => break,
            }
        }
        out.push_str(rest);
        out
    }

    /// Takes the markers off the runs of `line`, keeping what they held.
    fn unwrap(line: &str, open: &str, close: &str) -> String {
        line.replace(open, "").replace(close, "")
    }

    #[test]
    fn words_leave_a_byte_order_mark_out_of_the_line() {
        // The mark opens the file rather than its first line, so it is not the word that moved.
        let out = words("\u{feff}a one\nb two\n", "\u{feff}a uno\nb two\n", 1);
        assert_eq!(
            out,
            "--- a.txt\n+++ b.txt\n@@ -1,2 +1,2 @@\na [-one-]{+uno+}\n b two\n"
        );
        assert!(!out.contains('\u{feff}'), "{out:?}");
    }

    #[test]
    fn words_keep_a_carriage_return_out_of_the_marks() {
        assert_eq!(
            words("a one\r\nb two\r\n", "a uno\r\nb two\r\n", 1),
            "--- a.txt\n+++ b.txt\n@@ -1,2 +1,2 @@\na [-one-]{+uno+}\r\n b two\r\n"
        );
        // A line that changed its own ending as well is the plain form's to say so.
        let (a, b) = ("x\r\nz\r\n", "x\r\nz\n");
        assert_eq!(words(a, b, 0), unified(a, b, 0).1);
        // An added line keeps its own ending outside the mark, which is where a break belongs.
        assert_eq!(
            words("x\r\n", "x\r\ny\r\n", 0),
            "--- a.txt\n+++ b.txt\n@@ -1,0 +2,1 @@\n{+y+}\r\n"
        );
    }

    #[test]
    fn words_stand_aside_for_a_line_without_a_break_or_a_hunk_too_big() {
        // The plain form is the one that can say "\ No newline at end of file".
        let (a, b) = ("x one\ny two", "x one\ny three");
        assert_eq!(words(a, b, 3), unified(a, b, 3).1);
        // Either side alone is enough to need it: the line that runs out is the one being read.
        let (a, b) = ("x one\ny two\n", "x one\ny two\nz three");
        assert_eq!(words(a, b, 3), unified(a, b, 3).1);
        // The old side running out is the same story the other way round.
        let (a, b) = ("x one\ny two", "x one\ny two three\n");
        assert_eq!(words(a, b, 3), unified(a, b, 3).1);
        // A hunk past a megabyte of either side is not worth holding to mark a word in it.
        let long = "x".repeat(WORD_BYTES as usize + 8);
        let (a, b) = (format!("{long}\n"), format!("{long}y\n"));
        let out = words(&a, &b, 0);
        assert!(
            out.contains(&format!("-{long}\n+{long}y\n")),
            "{}",
            &out[..80]
        );
        assert!(!out.contains("[-"), "marked a hunk it gave up on");
    }
}
