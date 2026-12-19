//! Renaming a batch of files: what each of them would be called, and which proposals the folder
//! cannot hold.
//!
//! A person with two thousand photos to name does not want a dialog that renames one file. The
//! rules here are the ones every batch tool has settled on — take some text out and put other text
//! in, before a name or after it, count the files, change the case — applied to the name as
//! written, with its extension left alone unless the person says otherwise.
//!
//! Like the rest of the library this module answers in types. [`plan`] says what each file would
//! become and, where it cannot, [`Why`]: two files on one name, a name the folder holds for
//! something the batch leaves in place, a pair of files wanting each other's place. [`order`]
//! answers with the sequence a caller must work in for a plan to be possible at all, so that
//! renaming `a.txt` to `b.txt` while `b.txt` moves to `c.txt` runs in the right order, and a swap
//! says so instead of half-finishing. [`follow`] finishes that sentence for a caller that writes:
//! a folder this batch renamed carries its contents along, so the next row is read against the place
//! the earlier rename left rather than the one `plan` was asked about.
//!
//! Nothing here asks the user or touches the folder: the side bar's Rename files… window and
//! `bigtext-cli rename` both draw what [`plan`] found and hand the same [`order`] to their renames, so
//! a name cannot mean one thing in the preview and another in the script.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// What to do with the letters of a name.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Case {
    #[default]
    Keep,
    Lower,
    Upper,
    /// Each word's first letter, the rest lower: `photo one` becomes `Photo One`.
    Title,
}

impl Case {
    pub const ALL: [Case; 4] = [Case::Keep, Case::Lower, Case::Upper, Case::Title];

    pub fn apply(self, s: &str) -> String {
        match self {
            Case::Keep => s.to_string(),
            Case::Lower => s.to_lowercase(),
            Case::Upper => s.to_uppercase(),
            Case::Title => {
                let mut out = String::with_capacity(s.len());
                let mut word = false;
                for c in s.chars() {
                    if !c.is_alphanumeric() {
                        out.push(c);
                        word = false;
                    } else if word {
                        out.extend(c.to_lowercase());
                    } else {
                        out.extend(c.to_uppercase());
                        word = true;
                    }
                }
                out
            }
        }
    }
}

/// Where the counter starts and how it steps: `{n}` in a rule becomes this number.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Count {
    pub start: i64,
    pub step: i64,
    /// Shorter numbers are filled with zeros to this many digits.
    pub width: u8,
}

impl Default for Count {
    fn default() -> Self {
        Count {
            start: 1,
            step: 1,
            width: 0,
        }
    }
}

impl Count {
    /// The number file `n` of the batch counts as, written out.
    fn at(self, n: u32) -> String {
        let v = self.start + self.step * n as i64;
        let s = v.abs().to_string();
        let s = if v < 0 { format!("-{s}") } else { s };
        if self.width as usize <= s.len() {
            s
        } else {
            format!("{}{}", "0".repeat(self.width as usize - s.len()), s)
        }
    }
}

/// The rules, as the window holds them. Every field left empty or at its default does nothing, so
/// an all-default [`Spec`] hands each name back unchanged.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spec {
    /// The text to take out of the name; empty means nothing is taken out.
    pub find: String,
    /// What to put in its place. `{n}` is the counter; with [`Spec::regex`] on, `$1` is the first
    /// group of the match and `$$` is a dollar sign.
    pub with: String,
    /// Read [`Spec::find`] as a regular expression rather than as text to look for.
    pub regex: bool,
    /// Text put before the name.
    pub prefix: String,
    /// Text put after the name and before its extension.
    pub suffix: String,
    pub case: Case,
    /// Count the files. `{n}` in a rule writes the number; with nothing else to write it into, the
    /// number goes after the name, so "number these" needs one checkbox.
    pub count: Option<Count>,
    /// Rename the whole name. By default what follows the last dot stays as it is, so a batch of
    /// photos does not arrive with `.JPG`, `.jpg` and `.Jpg` side by side.
    pub whole: bool,
}

/// Why a name cannot be proposed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    /// The rules left nothing to call the file by.
    Empty,
    /// The rules wrote something a folder cannot hold as one name: a path, or a character this
    /// system keeps for itself.
    Illegal,
    /// The pattern could not be read.
    Pattern(String),
    /// Another file of the batch wants this name too.
    Clashes,
    /// The folder holds this name for something the batch does not move away.
    Exists,
    /// Two files want each other's place, and no order of plain renames gets there.
    Cycle,
}

/// One file's line of the preview.
#[derive(Clone, Debug)]
pub struct Row {
    pub from: PathBuf,
    /// The name it would take, in the folder it is in. Empty when [`Row::why`] is [`Why::Empty`].
    pub to: String,
    pub why: Option<Why>,
}

impl Row {
    /// Whether this row would move anything: the name a file already has is not a change.
    pub fn same(&self) -> bool {
        self.why.is_none() && self.to == name_of(&self.from)
    }

    /// Where the file would be afterwards.
    pub fn place(&self) -> PathBuf {
        self.from
            .parent()
            .map(|d| d.join(&self.to))
            .unwrap_or_else(|| PathBuf::from(&self.to))
    }
}

fn name_of(p: &Path) -> String {
    p.file_name()
        .map(|f| f.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// A name as the folder it is in compares it: the letters Windows does not tell apart.
fn fold(s: &str) -> String {
    s.to_ascii_lowercase()
}

/// The name `file` takes at position `n` of a batch run under `spec`.
pub fn name(spec: &Spec, file: &str, n: u32) -> Result<String, Why> {
    let re = pattern(spec)?;
    named(spec, re.as_ref(), file, n)
}

/// The pattern a rule asks for, read once. A batch of names is written with the same reading, and
/// compiling a regular expression per name is the slowest part of such a run.
fn pattern(spec: &Spec) -> Result<Option<regex_automata::meta::Regex>, Why> {
    if !spec.regex || spec.find.is_empty() {
        return Ok(None);
    }
    regex_automata::meta::Regex::new(&spec.find)
        .map(Some)
        .map_err(|e| Why::Pattern(e.to_string()))
}

/// `re` is the compiled [`Spec::find`], present exactly when the rule asked for a pattern; without
/// it the text in `find` is looked for as it is written.
fn named(
    spec: &Spec,
    re: Option<&regex_automata::meta::Regex>,
    file: &str,
    n: u32,
) -> Result<String, Why> {
    let (mut stem, ext) = split(file, spec.whole);
    let count = spec.count.unwrap_or_default();
    let at = count.at(n);
    // Only the rules are written into: a file actually called `{n}` keeps its braces.
    let fill = |s: &str| s.replace("{n}", &at);
    let bare = spec.find.is_empty()
        && spec.with.is_empty()
        && spec.prefix.is_empty()
        && spec.suffix.is_empty();
    if !spec.find.is_empty() {
        let with = fill(&spec.with);
        stem = match re {
            Some(r) => apply(r, &stem, &with),
            None => stem.replace(&spec.find, &with),
        };
    } else if !spec.with.is_empty() {
        // Nothing to look for means nowhere to put it: the text goes in once, at the front, which
        // is what a person who filled both boxes and left the first empty asks for.
        stem = format!("{}{stem}", fill(&spec.with));
    }
    if spec.count.is_some() && bare {
        stem.push_str(&at);
    }
    stem = format!("{}{}{}", fill(&spec.prefix), stem, fill(&spec.suffix));
    stem = spec.case.apply(&stem);
    if stem.is_empty() {
        return Err(Why::Empty);
    }
    let out = format!("{stem}{ext}");
    // A rule can write a slash or a reserved character into a name, which is a path rather than a
    // name. Saying so here keeps the row out of the order, so no later row is told a name is free
    // because this one was going to vacate it.
    if !crate::fsops::name_ok(&out) {
        return Err(Why::Illegal);
    }
    Ok(out)
}

/// The name and what follows its last dot. A leading dot belongs to the name, as in `.gitignore`,
/// and with [`Spec::whole`] there is no extension to keep apart.
fn split(file: &str, whole: bool) -> (String, String) {
    if whole {
        return (file.to_string(), String::new());
    }
    match file.rfind('.') {
        Some(0) | None => (file.to_string(), String::new()),
        Some(i) => (file[..i].to_string(), file[i..].to_string()),
    }
}

/// Every match of `re` in `stem`, written as `with`.
fn apply(re: &regex_automata::meta::Regex, stem: &str, with: &str) -> String {
    let mut out = String::with_capacity(stem.len());
    let mut last = 0;
    for caps in re.captures_iter(stem) {
        let Some(m) = caps.get_group(0) else {
            continue;
        };
        out.push_str(&stem[last..m.start]);
        out.push_str(&expand(&caps, stem, with));
        last = m.end;
    }
    out.push_str(&stem[last..]);
    out
}

/// `with` with its group references written from one match. A reference to a group the pattern left
/// unset writes nothing, and one beyond its groups writes the digits as asked for.
fn expand(caps: &regex_automata::util::captures::Captures, stem: &str, with: &str) -> String {
    let mut out = String::with_capacity(with.len());
    let b = with.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'$' {
            let j = b[i..]
                .iter()
                .position(|&x| x == b'$')
                .map_or(b.len(), |p| i + p);
            out.push_str(&with[i..j]);
            i = j;
            continue;
        }
        if b.get(i + 1) == Some(&b'$') {
            out.push('$');
            i += 2;
            continue;
        }
        let mut j = i + 1;
        let mut digits = String::new();
        while j < b.len() && b[j].is_ascii_digit() && digits.len() < 2 {
            digits.push(b[j] as char);
            j += 1;
        }
        match digits.parse::<usize>() {
            Ok(g) => {
                if let Some(m) = caps.get_group(g) {
                    out.push_str(&stem[m.range()]);
                }
            }
            // `$x` is a dollar and a letter, not a broken reference.
            Err(_) => out.push('$'),
        }
        i = j;
    }
    out
}

/// What each of `paths` would be called, in the order given, with the reason it cannot.
///
/// `held` answers whether a place in a folder is taken. A batch renames files where they are, so
/// the folders come from the paths themselves: a selection spread over an expanded tree renames in
/// each of them, and a name is only in the way of another name in the same folder.
pub fn plan(spec: &Spec, paths: &[PathBuf], held: &dyn Fn(&Path) -> bool) -> Vec<Row> {
    let re = match pattern(spec) {
        Ok(re) => re,
        Err(w) => {
            // Nothing can be said about any name until the pattern can be read, so the one answer
            // every row gives is that one.
            return paths
                .iter()
                .map(|p| Row {
                    from: p.clone(),
                    to: String::new(),
                    why: Some(w.clone()),
                })
                .collect();
        }
    };
    let rows: Vec<Row> = paths
        .iter()
        .enumerate()
        .map(
            |(n, p)| match named(spec, re.as_ref(), &name_of(p), n as u32) {
                Ok(to) => Row {
                    from: p.clone(),
                    to,
                    why: None,
                },
                Err(why) => Row {
                    from: p.clone(),
                    to: String::new(),
                    why: Some(why),
                },
            },
        )
        .collect();
    settle(rows, held)
}

/// Why each row of a set of proposals cannot stand, which is what a caller showing a preview needs
/// and what a caller about to rename needs in order to know the sequence to work in.
fn settle(mut rows: Vec<Row>, held: &dyn Fn(&Path) -> bool) -> Vec<Row> {
    // Who stands where now, and who has already claimed a name: a name another row of the batch is
    // leaving is not in the way, but a name two rows both want is.
    let mut moving: HashMap<(String, String), usize> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if r.why.is_none() && !r.same() {
            moving.insert((folder_of(&r.from), fold(&name_of(&r.from))), i);
        }
    }
    let mut claim: HashMap<(String, String), usize> = HashMap::new();
    let mut why: Vec<Option<Why>> = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        if r.why.is_some() || r.same() {
            why.push(None);
            continue;
        }
        let want = (folder_of(&r.from), fold(&r.to));
        let hands_over = moving.get(&want).is_some_and(|j| *j != i);
        let outside = held(&r.place()) && !r.to.eq_ignore_ascii_case(&name_of(&r.from));
        let taken = claim.insert(want, i).is_some();
        why.push(if taken {
            Some(Why::Clashes)
        } else if outside && !hands_over {
            Some(Why::Exists)
        } else {
            None
        });
    }
    for (r, w) in rows.iter_mut().zip(why) {
        if r.why.is_none() {
            r.why = w;
        }
    }
    let placed = order(&rows);
    let mut reached = vec![false; rows.len()];
    for i in &placed {
        reached[*i] = true;
    }
    for (i, r) in rows.iter_mut().enumerate() {
        if r.why.is_none() && !r.same() && !reached[i] {
            r.why = Some(Why::Cycle);
        }
    }
    rows
}

/// The rows a run should carry out, in the order that makes them possible: a name is only taken
/// once whatever held it has been renamed away. A row waits on at most one other row, so a chain
/// ends where a free name begins and a ring ends nowhere — which is what makes a ring the rows that
/// cannot be done.
pub fn order(rows: &[Row]) -> Vec<usize> {
    let mut holders: HashMap<(String, String), usize> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if r.why.is_none() && !r.same() {
            holders.insert((folder_of(&r.from), fold(&name_of(&r.from))), i);
        }
    }
    let waits: Vec<Option<usize>> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| {
            if r.why.is_some() || r.same() {
                return None;
            }
            holders
                .get(&(folder_of(&r.from), fold(&r.to)))
                .filter(|j| **j != i)
                .copied()
        })
        .collect();
    let mut done = vec![false; rows.len()];
    let mut out = Vec::with_capacity(rows.len());
    loop {
        let mut moved = false;
        for (i, w) in waits.iter().enumerate() {
            if done[i] || rows[i].why.is_some() || rows[i].same() {
                continue;
            }
            if w.is_none_or(|j| done[j]) {
                out.push(i);
                done[i] = true;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    out
}

/// The folder a path is in, as a key that only matters within one batch.
fn folder_of(p: &Path) -> String {
    let d = p
        .parent()
        .map(|d| d.to_string_lossy().into_owned())
        .unwrap_or_default();
    if cfg!(windows) {
        d.to_lowercase()
    } else {
        d
    }
}

/// Where `p` stands after a run of renames, given the pairs that were carried out: a folder this batch
/// renamed carries its contents along, so a row inside it has to be read against the place the earlier
/// rename left rather than the one [`plan`] was asked about.
pub fn follow(p: &Path, applied: &[(PathBuf, PathBuf)]) -> PathBuf {
    let mut out = p.to_path_buf();
    for (from, to) in applied {
        if let Ok(rest) = out.strip_prefix(from) {
            // Joined onto nothing, the name the file took is the answer. Asking for the empty
            // remainder as a component of its own would hang a separator off the end, which
            // `rename(2)` reads as "a folder", so a batch run twice dies on its second pass.
            out = if rest.as_os_str().is_empty() {
                to.clone()
            } else {
                to.join(rest)
            };
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(find: &str, with: &str) -> Spec {
        Spec {
            find: find.into(),
            with: with.into(),
            ..Default::default()
        }
    }

    fn paths(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(|n| PathBuf::from("/d").join(n)).collect()
    }

    /// A folder holding exactly `names`, which is all [`plan`] needs to know about the disk.
    fn folder(names: &[&str]) -> impl Fn(&Path) -> bool {
        let have: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        move |p: &Path| {
            have.iter()
                .any(|n| p.file_name().is_some_and(|f| f == std::ffi::OsStr::new(n)))
        }
    }

    fn one(s: Spec, file: &str) -> String {
        name(&s, file, 0).unwrap()
    }

    #[test]
    fn asking_for_nothing_gives_the_name_back() {
        assert_eq!(one(Spec::default(), "notes.txt"), "notes.txt");
        assert_eq!(one(spec("x", "y"), "notes.txt"), "notes.txt");
    }

    #[test]
    fn text_out_and_text_in_leaves_the_kind_of_the_file_alone() {
        assert_eq!(one(spec("photo", "shot"), "photo 1.jpg"), "shot 1.jpg");
        assert_eq!(
            one(spec("photo", "shot"), "photo.photo.jpg"),
            "shot.shot.jpg",
            "every place the text appears in the name, but never past the last dot"
        );
        assert_eq!(
            one(spec("jpg", "png"), "a.jpg"),
            "a.jpg",
            "the kind is not part of the name a rule is applied to"
        );
    }

    #[test]
    fn a_leading_dot_is_part_of_the_name() {
        assert_eq!(
            one(
                Spec {
                    prefix: "old-".into(),
                    ..Default::default()
                },
                ".gitignore"
            ),
            "old-.gitignore"
        );
    }

    #[test]
    fn the_counter_writes_where_it_is_asked_and_where_nowhere_else_is() {
        let c = Spec {
            count: Some(Count::default()),
            ..Default::default()
        };
        assert_eq!(name(&c, "a.png", 0).unwrap(), "a1.png");
        assert_eq!(name(&c, "a.png", 4).unwrap(), "a5.png");
        assert_eq!(
            name(
                &Spec {
                    count: Some(Count {
                        start: 10,
                        step: 10,
                        width: 4
                    }),
                    suffix: " {n}".into(),
                    ..Default::default()
                },
                "a.png",
                1
            )
            .unwrap(),
            "a 0020.png"
        );
        assert_eq!(
            name(
                &Spec {
                    count: Some(Count {
                        start: 2,
                        step: -1,
                        width: 0
                    }),
                    find: "a".into(),
                    with: "{n}a".into(),
                    ..Default::default()
                },
                "a.png",
                1
            )
            .unwrap(),
            "1a.png"
        );
        // The shape the manual shows: the number at the end of the name, filled to two digits.
        assert_eq!(
            name(
                &Spec {
                    count: Some(Count {
                        start: 1,
                        step: 1,
                        width: 2
                    }),
                    suffix: "-{n}".into(),
                    ..Default::default()
                },
                "clip.mp4",
                0
            )
            .unwrap(),
            "clip-01.mp4"
        );
        // And the same number written beside a group of the pattern, which keeps the name it had.
        assert_eq!(
            name(
                &Spec {
                    find: r"^(.*)$".into(),
                    with: "$1 {n}".into(),
                    regex: true,
                    count: Some(Count {
                        start: 1,
                        step: 1,
                        width: 2
                    }),
                    ..Default::default()
                },
                "clip.mp4",
                0
            )
            .unwrap(),
            "clip 01.mp4"
        );
    }

    #[test]
    fn case_moves_the_letters_the_person_asked_for() {
        let lower = Spec {
            case: Case::Lower,
            ..Default::default()
        };
        assert_eq!(one(lower.clone(), "IMG_01.JPG"), "img_01.JPG");
        assert_eq!(
            one(
                Spec {
                    whole: true,
                    ..lower
                },
                "IMG_01.JPG"
            ),
            "img_01.jpg"
        );
        assert_eq!(
            one(
                Spec {
                    case: Case::Title,
                    ..Default::default()
                },
                "the LAST photo-2.png"
            ),
            "The Last Photo-2.png"
        );
    }

    #[test]
    fn a_pattern_writes_its_groups_and_a_double_dollar_is_a_dollar() {
        let s = Spec {
            find: r"^(\d+)-(\w+)".into(),
            with: "$2-$1".into(),
            regex: true,
            ..Default::default()
        };
        assert_eq!(one(s, "007-james.bond.txt"), "james-007.bond.txt");
        let s = Spec {
            find: r"photo".into(),
            with: "$$photo".into(),
            regex: true,
            ..Default::default()
        };
        assert_eq!(one(s, "photo.png"), "$photo.png");
        // A group the pattern left unset writes nothing rather than the digits.
        let s = Spec {
            find: r"(a)?b".into(),
            with: "[$1]".into(),
            regex: true,
            ..Default::default()
        };
        assert_eq!(one(s, "cb.png"), "c[].png");
    }

    #[test]
    fn a_pattern_that_cannot_be_read_says_so() {
        let s = Spec {
            find: "([".into(),
            regex: true,
            ..Default::default()
        };
        assert!(matches!(name(&s, "a.txt", 0), Err(Why::Pattern(_))));
    }

    #[test]
    fn a_rule_that_leaves_nothing_is_not_a_name() {
        assert_eq!(name(&spec("a", ""), "a.txt", 0), Err(Why::Empty));
    }

    #[test]
    fn a_name_a_folder_cannot_hold_is_refused_before_anything_moves() {
        // Writing a slash turns the name into a place, which is not the thing a rename was asked for.
        let s = spec("a", "a/b");
        assert_eq!(name(&s, "a.txt", 0), Err(Why::Illegal));
        let rows = plan(&s, &paths(&["a.txt", "c.txt"]), &folder(&[]));
        assert_eq!(rows[0].why, Some(Why::Illegal));
        // The other name keeps what it has rather than being told a place is free.
        assert_eq!(rows[1].to, "c.txt");
        assert!(rows[1].same());
        assert!(order(&rows).is_empty());
    }

    #[test]
    fn two_files_on_one_name_leave_the_second_told() {
        // Both lose the letter that told them apart, so only the first can have the name.
        let s = Spec {
            find: "^[ab]".into(),
            with: "".into(),
            regex: true,
            ..Default::default()
        };
        let rows = plan(&s, &paths(&["a1.txt", "b1.txt"]), &folder(&[]));
        assert_eq!(rows[0].to, "1.txt");
        assert_eq!(rows[1].why, Some(Why::Clashes));
    }

    #[test]
    fn a_name_the_folder_holds_for_anything_else_is_taken() {
        let s = spec("a", "b");
        let rows = plan(&s, &paths(&["a.txt"]), &folder(&["b.txt"]));
        assert_eq!(rows[0].why, Some(Why::Exists));
    }

    #[test]
    fn a_name_another_row_is_leaving_is_free_in_the_right_order() {
        // a -> b while b moves to c: doing b first leaves b for a.
        let rows = settle(
            vec![
                Row {
                    from: PathBuf::from("/d/a.txt"),
                    to: "b.txt".into(),
                    why: None,
                },
                Row {
                    from: PathBuf::from("/d/b.txt"),
                    to: "c.txt".into(),
                    why: None,
                },
            ],
            &folder(&["a.txt", "b.txt"]),
        );
        let at = order(&rows);
        assert_eq!(at, vec![1, 0], "the vacating name goes first");
        assert!(rows.iter().all(|r| r.why.is_none()));
    }

    #[test]
    fn a_swap_has_no_order_and_says_so() {
        let rows = settle(
            vec![
                Row {
                    from: PathBuf::from("/d/a.txt"),
                    to: "b.txt".into(),
                    why: None,
                },
                Row {
                    from: PathBuf::from("/d/b.txt"),
                    to: "a.txt".into(),
                    why: None,
                },
            ],
            &folder(&["a.txt", "b.txt"]),
        );
        assert_eq!(rows[0].why, Some(Why::Cycle));
        assert_eq!(rows[1].why, Some(Why::Cycle));
        assert!(order(&rows).is_empty());
    }

    #[test]
    fn changing_only_the_case_of_letters_is_not_taking_a_name() {
        let rows = plan(
            &spec("readme", "README"),
            &paths(&["readme.md"]),
            &folder(&["README.md"]),
        );
        assert_eq!(rows[0].to, "README.md");
        assert_eq!(rows[0].why, None);
    }

    #[test]
    fn a_row_asking_for_the_name_it_has_is_not_work() {
        let rows = plan(&spec("q", "z"), &paths(&["a.txt"]), &folder(&["a.txt"]));
        assert!(rows[0].same());
        assert!(order(&rows).is_empty());
    }

    /// A name read at the place an earlier rename left it, which is what a second run of the same
    /// batch is built from.
    #[test]
    fn following_a_name_that_was_renamed_itself_leaves_no_separator_behind() {
        let applied = vec![
            (PathBuf::from("/d/a.txt"), PathBuf::from("/d/b.txt")),
            (PathBuf::from("/d/old"), PathBuf::from("/d/new")),
        ];
        let direct = follow(Path::new("/d/a.txt"), &applied);
        assert_eq!(direct, PathBuf::from("/d/b.txt"));
        assert_eq!(
            direct.to_string_lossy().chars().last(),
            Some('t'),
            "{direct:?} ends in a separator, which the system reads as a folder"
        );
        assert_eq!(
            follow(Path::new("/d/old/inner.md"), &applied),
            PathBuf::from("/d/new/inner.md")
        );
        assert_eq!(
            follow(Path::new("/d/other.md"), &applied),
            PathBuf::from("/d/other.md")
        );
    }
}
