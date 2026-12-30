//! Find in files: the matches of a search in every file of a folder whose name fits a pattern
//! such as `*.log`, file by file with the streaming search, with line numbers and the text
//! around each match.

use std::io;
use std::ops::ControlFlow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::encoding;
use crate::file::{OpenMode, Source};
use crate::filter::{line_end_at, line_start_at};
use crate::index::LineIndex;
use crate::limits::Skips;
use crate::search::{self, Matcher, SearchEnd};
use crate::text::TextBuf;
use verilume_repair::progress::Cancel;
#[cfg(test)]
use verilume_repair::progress::CancelFlag;

/// Files listed at most.
pub const MAX_FILES: usize = 100_000;
/// Characters of the line shown before and after a match.
const CONTEXT: u64 = 160;

/// A match: its line (1-based), byte range, and the line's text around it with the match's
/// byte range in that text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub line: u64,
    pub start: u64,
    pub end: u64,
    pub text: String,
    pub mark: (usize, usize),
}

/// `*` and `?` wildcards, ignoring ASCII case.
pub fn wildcard(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().map(|c| c.to_ascii_lowercase()).collect();
    let n: Vec<char> = name.chars().map(|c| c.to_ascii_lowercase()).collect();
    let (mut pi, mut ni) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ni));
            pi += 1;
        } else if let Some((sp, sn)) = star {
            pi = sp + 1;
            ni = sn + 1;
            star = Some((sp, sn + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// Patterns from text like `*.log; *.txt` (an empty text matches every file).
pub fn patterns(text: &str) -> Vec<String> {
    text.split([';', ',', ' '])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// What a walk of a folder answers: the names to work on, and what each leaving-out rule took away.
/// A search that says it found three files says nothing about the ones it was told to ignore, and a
/// rule that took nothing at all is the mistake worth showing: a folder name typed one letter wrong
/// leaves a hundred thousand files in the answer, and the count of them looks like a folder searched.
#[derive(Debug)]
pub struct Listing {
    pub files: Vec<PathBuf>,
    /// How many names each pattern of `except` took away, in the order the patterns were given. A name
    /// that two rules both fit is counted for the first of them, and a name the walk was not going to
    /// carry anyway is counted for neither, so these numbers are a saving and not a tally of matches.
    pub excluded: Vec<usize>,
    /// The walk stopped with names still in front of it because the list was full. Without it a
    /// folder of a hundred thousand files and a folder of three both answer with a count that
    /// reads like the whole of the folder.
    pub capped: bool,
    /// Files found after [`MAX_FILES`] was reached.
    pub skipped: usize,
}

impl Listing {
    /// Every name the leaving-out rules took away, which is what a line about the walk has room for.
    pub fn left_out(&self) -> usize {
        self.excluded.iter().sum()
    }

    /// Files left out under the file limit, named with that limit.
    pub fn skips(&self) -> Skips {
        let mut s = Skips::new();
        s.record(
            "find_files.files",
            self.skipped as u64,
            "files",
            "MAX_FILES",
            MAX_FILES as u64,
            "files",
        );
        s
    }
}

/// The files under `dir` (in sub-folders too with `recursive`, skipping hidden ones like `.git`)
/// whose names fit one of `patterns` and none of `except`, sorted by path.
pub fn list_files(
    dir: &Path,
    patterns: &[String],
    except: &[String],
    recursive: bool,
    cancel: &dyn Cancel,
) -> io::Result<Listing> {
    list_files_upto(dir, patterns, except, recursive, cancel, MAX_FILES)
}

/// The same walk with the number of names it stops at, which is what lets a folder of four
/// files show a listing that came back full.
pub fn list_files_upto(
    dir: &Path,
    patterns: &[String],
    except: &[String],
    recursive: bool,
    cancel: &dyn Cancel,
    max: usize,
) -> io::Result<Listing> {
    let mut out = Vec::new();
    let mut excluded = vec![0usize; except.len()];
    let mut dirs = vec![dir.to_path_buf()];
    let mut first = true;
    let mut capped = false;
    let mut skipped = 0usize;
    while let Some(d) = dirs.pop() {
        if cancel.is_cancelled() {
            break;
        }
        if out.len() >= max {
            capped = true;
            skipped += 1;
            break;
        }
        let entries = match std::fs::read_dir(&d) {
            Ok(e) => e,
            // An unreadable sub-folder is skipped; the folder asked for must be readable.
            Err(e) if first => return Err(e),
            Err(_) => continue,
        };
        first = false;
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(t) = e.file_type() else { continue };
            let asked = || patterns.is_empty() || patterns.iter().any(|p| wildcard(p, &name));
            // The leaving-out rule is asked before the name's kind, because `node_modules` and
            // `*.min.js` are both names of something a person does not want in the answer. A rule is
            // only credited with a name the walk would otherwise have carried: a folder it was never
            // going to enter — a hidden one, or any of them with sub-folders off — and a file the name
            // patterns did not ask for are all names that were not in the answer either way. A folder
            // that was going to be entered counts once for itself, because what is inside it was
            // never looked at and cannot be reported one by one.
            let walked = recursive && !name.starts_with('.');
            let fits = except.iter().position(|p| wildcard(p, &name));
            if let Some(k) = fits.filter(|_| if t.is_dir() { walked } else { asked() }) {
                excluded[k] += 1;
            } else if t.is_dir() {
                if walked {
                    dirs.push(e.path());
                }
            } else if t.is_file() && asked() {
                if out.len() >= max {
                    capped = true;
                    skipped += 1;
                    break;
                }
                out.push(e.path());
            }
        }
    }
    out.sort();
    Ok(Listing {
        files: out,
        excluded,
        capped,
        skipped,
    })
}

/// Opens a file for searching: its text with the detected encoding, or `None` for a binary file.
pub fn open_text(path: &Path) -> io::Result<Option<TextBuf>> {
    let src = Source::open(path, OpenMode::Auto)?;
    let n = src.len().min(1 << 20);
    let det = encoding::detect(&src.read(0..n)?, n == src.len());
    if det.looks_binary {
        return Ok(None);
    }
    let len = src.len();
    Ok(Some(
        TextBuf::new(Arc::new(src), LineIndex::new(len), det.codec).snapshot(),
    ))
}

/// Calls `on_hit` for every match of `m` in `buf`, in order, until it breaks.
pub fn search_text(
    buf: &TextBuf,
    m: &Matcher,
    cancel: &dyn Cancel,
    mut on_hit: impl FnMut(Hit) -> ControlFlow<()>,
) -> SearchEnd {
    let codec = buf.codec;
    let mut line = 1u64;
    let mut counted = 0u64;
    search::search_forward(buf, m, 0..buf.len(), cancel, None, |s, e| {
        // Lines before the match.
        let _ = buf.for_each_chunk(counted..s, |base, chunk| {
            line += codec.count_nl(chunk, base);
            true
        });
        counted = s;
        let ls = line_start_at(buf, s).unwrap_or(s).max(codec.bom_len as u64);
        let le = line_end_at(buf, e.max(s)).unwrap_or(e);
        let from = buf.snap_char(s.saturating_sub(CONTEXT * codec.unit() as u64).max(ls));
        let to = buf.snap_char((e + CONTEXT * codec.unit() as u64).min(le));
        let decode = |a: u64, b: u64| -> String {
            let raw = buf
                .read(a..b.max(a))
                .map(|b| codec.decode_lossy(&b))
                .unwrap_or_default();
            raw.chars()
                .map(|c| {
                    if c == '\t' {
                        ' '
                    } else if c.is_control() {
                        '·'
                    } else {
                        c
                    }
                })
                .collect()
        };
        let mut text = String::new();
        if from > ls {
            text.push('…');
        }
        text.push_str(&decode(from, s));
        let ms = text.len();
        text.push_str(&decode(s, e.min(to)));
        let me = text.len();
        let tail = decode(e.min(to), to);
        text.push_str(tail.trim_end_matches(['·', ' ']));
        if to < le && !tail.is_empty() {
            text.push('…');
        }
        on_hit(Hit {
            line,
            start: s,
            end: e,
            text,
            mark: (ms, me),
        })
        .is_continue()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::Query;

    #[test]
    fn wildcards() {
        assert!(wildcard("*.log", "App.LOG"));
        assert!(wildcard("*.log", ".log"));
        assert!(!wildcard("*.log", "app.log.gz"));
        assert!(wildcard("app-??.txt", "app-01.txt"));
        assert!(!wildcard("app-??.txt", "app-1.txt"));
        assert!(wildcard("*", "anything"));
        assert!(wildcard("a*b*c", "aXXbYYc"));
        assert!(!wildcard("a*b*c", "aXXbYY"));
        assert_eq!(patterns(" *.log; *.txt,x  "), vec!["*.log", "*.txt", "x"]);
        assert!(patterns("").is_empty());
    }

    /// A walk that stops because its list is full says so, and one that ran out of names does not:
    /// "the folder has three files" and "here are the first three" are different answers, and the
    /// second is what a hundred-thousand-file folder gives.
    #[test]
    fn a_full_listing_says_the_walk_stopped_early() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for n in ["a.log", "b.log", "c.log", "d.log"] {
            std::fs::write(root.join(n), "x\n").unwrap();
        }
        let c = CancelFlag::new();
        let cut = list_files_upto(root, &patterns("*.log"), &[], false, &c, 3).unwrap();
        assert_eq!(cut.files.len(), 3);
        assert!(cut.capped, "a name was left in the folder");
        let whole = list_files_upto(root, &patterns("*.log"), &[], false, &c, 4).unwrap();
        assert_eq!(whole.files.len(), 4);
        assert!(!whole.capped, "the walk carried every name it came to");
        // The same four names with sub-folders left to enter: stopping at three of them gave up the
        // rest of the walk, which is the case the flat one cannot show.
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("sub").join("e.log"), "x\n").unwrap();
        let deep = list_files_upto(root, &patterns("*.log"), &[], true, &c, 3).unwrap();
        assert_eq!(deep.files.len(), 3);
        assert!(deep.capped, "a folder was still waiting");
    }

    #[test]
    fn lists_and_searches_a_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(
            root.join("a.log"),
            "one\ntwo ERROR here\nthree\n\tERROR again\n",
        )
        .unwrap();
        std::fs::write(root.join("b.txt"), "ERROR in txt\n").unwrap();
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(root.join("sub").join("c.log"), "x\ny\nz ERROR\n").unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::write(root.join(".git").join("d.log"), "ERROR\n").unwrap();
        std::fs::write(root.join("bin.log"), b"ERROR\0\0\0\x01\x02binary").unwrap();
        let c = CancelFlag::new();
        let flat = list_files(root, &patterns("*.log"), &[], false, &c).unwrap();
        assert_eq!(
            flat.files
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect::<Vec<_>>(),
            vec!["a.log", "bin.log"]
        );
        let deep = list_files(root, &patterns("*.log"), &[], true, &c).unwrap();
        assert_eq!(deep.files.len(), 3);
        assert!(open_text(&root.join("bin.log")).unwrap().is_none());

        let buf = open_text(&root.join("a.log")).unwrap().unwrap();
        let m = Matcher::new(
            &Query {
                pattern: "ERROR".into(),
                case_sensitive: true,
                ..Default::default()
            },
            buf.codec,
        )
        .unwrap();
        let mut hits = Vec::new();
        search_text(&buf, &m, &c, |h| {
            hits.push(h);
            ControlFlow::Continue(())
        });
        assert_eq!(hits.len(), 2);
        assert_eq!(
            (
                hits[0].line,
                hits[0].start,
                hits[0].end,
                hits[0].text.as_str()
            ),
            (2, 8, 13, "two ERROR here")
        );
        assert_eq!(&hits[0].text[hits[0].mark.0..hits[0].mark.1], "ERROR");
        assert_eq!((hits[1].line, hits[1].text.as_str()), (4, " ERROR again"));
        assert!(list_files(&root.join("missing"), &[], &[], false, &c).is_err());
    }

    #[test]
    fn leaving_out_names_what_it_took_away() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("app.log"), "ERROR\n").unwrap();
        for (d, f) in [
            ("node_modules", "x.log"),
            ("node_modules", "y.log"),
            ("build", "z.log"),
            (".cache", "w.log"),
        ] {
            std::fs::create_dir_all(root.join(d)).unwrap();
            std::fs::write(root.join(d).join(f), "ERROR\n").unwrap();
        }
        std::fs::create_dir_all(root.join("build/node_modules")).unwrap();
        std::fs::write(root.join("build/node_modules").join("deep.log"), "ERROR\n").unwrap();
        std::fs::write(root.join("old.min.js"), "ERROR\n").unwrap();
        let c = CancelFlag::new();
        let names = |l: &Listing| -> Vec<String> {
            l.files
                .iter()
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect()
        };
        let rules = patterns("node_modules; *.min.js; build");
        let deep = list_files(root, &patterns("*.log"), &rules, true, &c).unwrap();
        // One folder stands for everything inside it, because those names were never looked at, and a
        // folder that was left out is not asked what holds. `*.min.js` fits a file the name patterns
        // did not ask for, so it is credited with nothing — a number here would promise a saving the
        // walk never had to make.
        assert_eq!(names(&deep), ["app.log"]);
        assert_eq!(deep.excluded, [1, 0, 1]);
        assert_eq!(deep.left_out(), 2);

        // With sub-folders off, a folder the walk was never going to enter is not something the rule
        // took away — the answer would not have held it either way.
        let flat = list_files(root, &patterns("*.log"), &rules, false, &c).unwrap();
        assert_eq!(names(&flat), ["app.log"]);
        assert_eq!(flat.excluded, [0, 0, 0]);

        // A hidden folder was passed over before any rule was asked, so a rule naming it is credited
        // with nothing — which is the case a person should hear about rather than one to hide in a sum.
        let hidden = list_files(root, &[], &patterns(".cache"), true, &c).unwrap();
        assert_eq!(hidden.excluded, [0]);
        // Two rules over one name leave it counted once, which is what makes the numbers add up.
        let twice = list_files(root, &patterns("*.log"), &patterns("*.log; a*"), true, &c).unwrap();
        assert!(names(&twice).iter().all(|n| n != "app.log"));
        assert_eq!(twice.excluded, [5, 0]);
        // Nothing asked for leaves every name in, and the report holds no numbers at all. The hidden
        // folder is the one thing passed over without a rule being named.
        let all = list_files(root, &[], &[], true, &c).unwrap();
        assert!(all.excluded.is_empty());
        assert_eq!(all.left_out(), 0);
        assert_eq!(all.files.len(), 6);
    }

    #[test]
    fn long_lines_are_cut_around_the_match() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("long.txt");
        std::fs::write(
            &path,
            format!("{}NEEDLE{}\nnext", "a".repeat(1000), "b".repeat(1000)),
        )
        .unwrap();
        let buf = open_text(&path).unwrap().unwrap();
        let m = Matcher::new(
            &Query {
                pattern: "NEEDLE".into(),
                case_sensitive: true,
                ..Default::default()
            },
            buf.codec,
        )
        .unwrap();
        let mut hits = Vec::new();
        search_text(&buf, &m, &CancelFlag::new(), |h| {
            hits.push(h);
            ControlFlow::Break(())
        });
        let h = &hits[0];
        assert_eq!(h.line, 1);
        assert!(h.text.starts_with('…') && h.text.ends_with('…'));
        assert_eq!(&h.text[h.mark.0..h.mark.1], "NEEDLE");
        assert_eq!(h.text.chars().count(), 1 + 160 + 6 + 160 + 1);
    }
}
