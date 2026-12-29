//! Where the app keeps its settings (`state.txt`), and the searches saved in it, for the command
//! line to run them (`verilume-cli filter --saved NAME`) as the app does.

use std::io::{self, BufRead, Read};
use std::path::{Path, PathBuf};

use crate::search::Query;

/// A portable copy keeps its settings in this folder next to the program.
pub const PORTABLE_DIR: &str = "Verilume-data";

/// The portable settings folder, when there is one next to the program.
pub fn portable_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let d = exe.parent()?.join(PORTABLE_DIR);
    d.is_dir().then_some(d)
}

/// The folder holding the settings, given the environment variables each platform reads. A function
/// of its arguments rather than of the process, so the three platform rules read as one table and
/// can be tested without changing the environment of every other test in this binary.
///
/// `XDG_CACHE_HOME` relocates nothing here and `LOCALAPPDATA` is only used to find Git's bash
/// (`pipe.rs`), so neither is an argument. The `lineindex` cache is a sibling of that folder
/// (`app::extras::cache_folder`), so it moves with it.
pub fn state_dir(
    home: Option<PathBuf>,
    xdg_config: Option<PathBuf>,
    appdata: Option<PathBuf>,
) -> Option<PathBuf> {
    let base = if cfg!(windows) {
        appdata
    } else if cfg!(target_os = "macos") {
        home.map(|h| h.join("Library").join("Application Support"))
    } else {
        xdg_config.or_else(|| home.map(|h| h.join(".config")))
    }?;
    Some(base.join("Verilume"))
}

/// The settings file (`None` with `VERILUME_NO_STATE`).
pub fn state_file() -> Option<PathBuf> {
    if crate::env_var("NO_STATE").is_some() {
        return None;
    }
    // Portable mode: a Verilume-data folder next to the program.
    if let Some(d) = portable_dir() {
        return Some(d.join("state.txt"));
    }
    state_dir(
        std::env::var_os("HOME").map(PathBuf::from),
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        std::env::var_os("APPDATA").map(PathBuf::from),
    )
    .map(|d| d.join("state.txt"))
}

/// A search saved in the app (the search bar's ★ menu).
#[derive(Clone, Debug, PartialEq)]
pub struct SavedSearch {
    pub name: String,
    pub query: Query,
    /// Filter the lines without a match.
    pub invert: bool,
    /// Filter by this table column only (0-based).
    pub column: Option<usize>,
}

/// A query's switches as letters: r(egex), c(ase), w(ord), d(ot all).
pub fn query_flags(q: &Query) -> String {
    [
        (q.regex, 'r'),
        (q.case_sensitive, 'c'),
        (q.whole_word, 'w'),
        (q.dot_all, 'd'),
    ]
    .iter()
    .filter(|x| x.0)
    .map(|x| x.1)
    .collect()
}

pub fn query_from(pattern: String, flags: &str) -> Query {
    Query {
        pattern,
        regex: flags.contains('r'),
        case_sensitive: flags.contains('c'),
        whole_word: flags.contains('w'),
        dot_all: flags.contains('d'),
    }
}

/// "name|flags|invert|column|pattern" (a `saved=` line).
pub fn parse_saved(v: &str) -> Option<SavedSearch> {
    let mut it = v.splitn(5, '|');
    let name = it.next()?.to_string();
    let flags = it.next()?;
    let invert = it.next()? == "1";
    let column = it.next()?.parse().ok();
    let query = query_from(it.next()?.to_string(), flags);
    Some(SavedSearch {
        name,
        query,
        invert,
        column,
    })
}

/// "name|id;id;id" (a `macro=` line): a keyboard macro of the user's (Edit → Macros), kept as
/// the name and the ids of its commands. An id the app does not know is dropped when the steps are
/// read back, so a file from a newer version still yields the macro it has in common with this one.
pub fn parse_macro(v: &str) -> Option<(String, Vec<String>)> {
    let (name, ids) = v.split_once('|')?;
    let name = name.trim();
    let ids: Vec<String> = ids
        .split(';')
        .filter(|i| !i.trim().is_empty())
        .map(|i| i.trim().to_string())
        .collect();
    (!name.is_empty() && !ids.is_empty()).then(|| (name.to_string(), ids))
}

/// "name|pattern" (a `log_format=` line): a log format of the user's (File → Log formats).
pub fn parse_log_format(v: &str) -> Option<(String, String)> {
    let (name, pattern) = v.split_once('|')?;
    (!name.trim().is_empty() && !pattern.is_empty())
        .then(|| (name.to_string(), pattern.to_string()))
}

/// The log formats a settings file saves, as saved — name and expression, nothing compiled (a
/// missing or unreadable file has none). Compiling them is the cost of the first reader that needs
/// them, which is a document being parsed rather than a program starting.
pub fn log_formats(path: &Path) -> Vec<(String, String)> {
    let Ok(f) = std::fs::File::open(path) else {
        return Vec::new();
    };
    let mut r = io::BufReader::with_capacity(64 << 10, f);
    let mut out = Vec::new();
    let mut line = Vec::new();
    while let Ok(Some(whole)) = read_line(&mut r, &mut line, LINE_MAX) {
        let text = String::from_utf8_lossy(&line);
        let text = text.trim_end_matches(['\n', '\r']);
        if let Some(pair) = text
            .strip_prefix("log_format=")
            .filter(|_| whole)
            .and_then(parse_log_format)
        {
            out.push(pair);
        }
    }
    out
}

/// Makes the log formats saved in the app known to the command line, as the app knows them.
pub fn load_log_formats() {
    if let Some(p) = state_file() {
        crate::logformat::set_custom_formats(log_formats(&p));
    }
}

/// The first line of the settings file the app writes.
pub const STATE_HEADER: &str = "# Verilume session state";
/// The first line of a settings file exported from the app.
pub const SETTINGS_HEADER: &str = "# Verilume settings";
/// The first lines older releases wrote; still read.
const LEGACY_HEADERS: [&str; 2] = ["# BigText session state", "# BigText settings"];

/// Lines longer than this are not the app's (its longest, a copied text, is about 2 MB
/// escaped): they are skipped, so a wrong file of any size is read in bounded memory.
const LINE_MAX: u64 = 4 << 20;

/// The saved searches of a settings file (the app's, or one exported from it). A file that is
/// not one (a log, a table, a binary file) is an `InvalidData` error, so a wrong path is told
/// apart from a settings file without saved searches: the app starts its file with one of
/// [`HEADERS`], and a hand-written one has `saved=` lines.
pub fn saved_searches(path: &Path) -> io::Result<Vec<SavedSearch>> {
    let mut r = io::BufReader::with_capacity(64 << 10, std::fs::File::open(path)?);
    let not_settings = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "not a Verilume settings file (the app's state.txt, or one from Help → Export \
             settings)",
        )
    };
    let (mut first, mut header, mut keys_seen, mut saved_lines) = (true, false, false, false);
    let mut out = Vec::new();
    let mut line = Vec::new();
    while let Some(whole) = read_line(&mut r, &mut line, LINE_MAX)? {
        // As the app reads it: bytes from a hand edit in another encoding are only replaced.
        let text = String::from_utf8_lossy(&line);
        let mut text = text.trim_end_matches(['\n', '\r']);
        if first {
            first = false;
            text = text.strip_prefix('\u{feff}').unwrap_or(text);
            let line = text.trim_end();
            header =
                line == STATE_HEADER || line == SETTINGS_HEADER || LEGACY_HEADERS.contains(&line);
        }
        if !header && !keys_seen && !text.trim().is_empty() && !text.starts_with('#') {
            // Without the app's first line, a file whose first setting is not `key=value` is
            // something else, known without reading on.
            if !is_setting(text) {
                return Err(not_settings());
            }
            keys_seen = true;
        }
        if let Some(v) = text.strip_prefix("saved=").filter(|_| whole) {
            saved_lines = true;
            out.extend(parse_saved(v));
        }
    }
    if header || saved_lines {
        Ok(out)
    } else {
        Err(not_settings())
    }
}

/// Whether `line` is `key=value` with a key as the app writes them (letters, digits, `_`).
fn is_setting(line: &str) -> bool {
    line.split_once('=').is_some_and(|(k, _)| {
        !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

/// Reads the next line into `line`, with its line break, keeping at most `max` bytes of it.
/// `None` at the end of the file, else whether the line was read whole.
fn read_line(r: &mut impl BufRead, line: &mut Vec<u8>, max: u64) -> io::Result<Option<bool>> {
    line.clear();
    let n = r.by_ref().take(max).read_until(b'\n', line)?;
    if n == 0 {
        return Ok(None);
    }
    if line.ends_with(b"\n") || (n as u64) < max {
        return Ok(Some(true));
    }
    // The rest of a long line is skipped.
    loop {
        let b = r.fill_buf()?;
        if b.is_empty() {
            break;
        }
        match memchr::memchr(b'\n', b) {
            Some(i) => {
                r.consume(i + 1);
                break;
            }
            None => {
                let k = b.len();
                r.consume(k);
            }
        }
    }
    Ok(Some(false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_dir_reads_one_variable_per_platform() {
        // All three set at once: exactly the one this platform owns decides the answer.
        let home = PathBuf::from("home");
        let xdg = PathBuf::from("xdg");
        let appdata = PathBuf::from("appdata");
        let got = state_dir(Some(home.clone()), Some(xdg.clone()), Some(appdata.clone()));
        let expected = if cfg!(windows) {
            appdata
        } else if cfg!(target_os = "macos") {
            home.join("Library").join("Application Support")
        } else {
            xdg
        };
        assert_eq!(got, Some(expected.join("Verilume")));
    }

    #[test]
    fn home_alone_names_a_folder_on_mac_and_linux_and_none_on_windows() {
        // The per-OS answer recorded in `bench/gate/README.md`, as an assertion so it cannot drift:
        // `$HOME` owns the folder on macOS (under Library), is a Linux fallback, and is no
        // part of the Windows rule.
        let home = PathBuf::from("home");
        let got = state_dir(Some(home.clone()), None, None);
        let expected = if cfg!(windows) {
            None
        } else if cfg!(target_os = "macos") {
            Some(
                home.join("Library")
                    .join("Application Support")
                    .join("Verilume"),
            )
        } else {
            Some(home.join(".config").join("Verilume"))
        };
        assert_eq!(got, expected);
    }

    #[test]
    fn only_the_owning_variable_moves_the_state_folder() {
        // The claim `bench/run.sh` relies on when it points one variable at a throwaway folder: an
        // isolated run cannot read or write the settings file the next run would have inherited.
        let one = PathBuf::from("one");
        let two = PathBuf::from("two");
        let three = PathBuf::from("three");
        // The owning value pinned while the other two change: the folder does not move.
        let pinned = if cfg!(windows) {
            (
                state_dir(None, None, Some(one.clone())),
                state_dir(Some(two.clone()), Some(three.clone()), Some(one.clone())),
            )
        } else if cfg!(target_os = "macos") {
            (
                state_dir(Some(one.clone()), None, None),
                state_dir(Some(one.clone()), Some(two.clone()), Some(three.clone())),
            )
        } else {
            (
                state_dir(Some(two.clone()), Some(one.clone()), None),
                state_dir(Some(three.clone()), Some(one.clone()), Some(two.clone())),
            )
        };
        assert_eq!(pinned.0, pinned.1);
        let settled = pinned
            .0
            .expect("the variable this platform reads gives a folder");
        assert!(settled.starts_with(&one));
        // Moving the owning variable moves the folder, and the `lineindex` cache that sits in it.
        let moved = if cfg!(windows) {
            state_dir(None, None, Some(two.clone()))
        } else if cfg!(target_os = "macos") {
            state_dir(Some(two.clone()), None, None)
        } else {
            state_dir(Some(three.clone()), Some(two.clone()), None)
        };
        assert_ne!(moved.as_ref(), Some(&settled));
        assert!(moved
            .expect("the new value gives a folder")
            .starts_with(&two));
    }

    #[test]
    fn saved_lines() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("state.txt");
        std::fs::write(
            &p,
            "font_size=14\nsaved=Timeouts|ri|0||time ?out\nsaved=No health|c|1|2|healthcheck\n",
        )
        .unwrap();
        let s = saved_searches(&p).unwrap();
        assert_eq!(s.len(), 2);
        assert_eq!(
            (
                s[0].name.as_str(),
                s[0].query.regex,
                s[0].query.case_sensitive,
                s[0].query.pattern.as_str()
            ),
            ("Timeouts", true, false, "time ?out")
        );
        assert_eq!((s[1].invert, s[1].column), (true, Some(2)));
        assert_eq!(query_flags(&s[0].query), "r");
    }

    #[test]
    fn macro_lines() {
        let m = parse_macro("Sort and dedupe|select_all;text.sortasc;text.unique").unwrap();
        assert_eq!(m.0, "Sort and dedupe");
        assert_eq!(m.1, ["select_all", "text.sortasc", "text.unique"]);
        // A name or a step is required; the ids hold no `|` or `;`, so the line cannot be split
        // into something the reader would misread.
        assert!(parse_macro("|select_all").is_none());
        assert!(parse_macro("Name|").is_none());
        assert!(parse_macro("Name| ; ").is_none());
        assert_eq!(parse_macro("a|b|c").unwrap().1, ["b|c"]);
    }

    #[test]
    fn log_format_lines() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("state.txt");
        std::fs::write(
            &p,
            "# Verilume session state\r\nlog_format=App|^(?P<time>\\S+) (?P<level>\\w+) (?P<msg>.*)\r\n\
             log_format=Broken|(?P<x>\r\nlog_format=No groups|\\d+\nlog_format=|x\n",
        )
        .unwrap();
        let f = log_formats(&p);
        // What the file saves, as saved: an expression that cannot compile is still a saved format,
        // and drops out when the first reader has the list compiled (`logformat` tests that).
        assert_eq!(
            f.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
            ["App", "Broken", "No groups"]
        );
        assert_eq!(
            f[0].1, r"^(?P<time>\S+) (?P<level>\w+) (?P<msg>.*)",
            "the pattern keeps its own pipes"
        );
        assert_eq!(
            parse_log_format("A|b|c"),
            Some(("A".to_string(), "b|c".to_string()))
        );
        assert_eq!(parse_log_format(" |x"), None);
        assert!(log_formats(&dir.path().join("missing.txt")).is_empty());
    }

    #[test]
    fn legacy_headers_are_still_settings() {
        for header in LEGACY_HEADERS {
            let dir = tempfile::tempdir().unwrap();
            let p = dir.path().join("state.txt");
            std::fs::write(&p, format!("{header}\nsaved=A|i|0||x\n")).unwrap();
            assert_eq!(saved_searches(&p).unwrap().len(), 1, "{header}");
        }
    }

    #[test]
    fn long_lines_are_cut() {
        let mut r = io::Cursor::new(&b"saved=a|||0|x\r\n0123456789abc\nend"[..]);
        let mut line = Vec::new();
        let mut lines = Vec::new();
        while let Some(whole) = read_line(&mut r, &mut line, 8).unwrap() {
            lines.push((String::from_utf8(line.clone()).unwrap(), whole));
        }
        assert_eq!(
            lines,
            [
                ("saved=a|".to_string(), false),
                ("01234567".to_string(), false),
                ("end".to_string(), true)
            ]
        );
        assert!(is_setting("font_size=14") && is_setting("saved=a=b"));
        assert!(!is_setting("2024-05-01 level=info") && !is_setting("=x") && !is_setting("a,b"));
    }
}
