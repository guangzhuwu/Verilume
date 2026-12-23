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
//! Nothing here asks the user, and only [`plan_on_disk`] and [`settled_on_disk`] look in a folder.
//! The side bar's Rename files… window and `verilume-cli rename` both draw what one such asking
//! found: the rows with the [`order`] settled beside them, so a name cannot mean one thing in the
//! preview and another in the script.

use std::collections::{HashMap, HashSet};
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
/// each of them, and a name is only in the way of another name in the same folder. For names that
/// are really in a folder, [`plan_on_disk`] answers the same question without a look per name; this
/// form is the question with the answer handed over, which is how a plan can be reasoned about
/// without a folder to make one in.
///
/// A caller about to write the batch wants the sequence too, and [`settled`] hands over the one it
/// derived on the way to knowing which rows a ring leaves undone.
pub fn plan(spec: &Spec, paths: &[PathBuf], held: &dyn Fn(&Path) -> bool) -> Vec<Row> {
    settled(spec, paths, held).rows
}

/// A batch of names with the sequence its rows would be carried out in, both from one asking. The
/// two are one value because one asking made them: rows kept apart from the order settled with them
/// say nothing about which list that order was read from.
#[derive(Default)]
pub struct Plan {
    /// What each file would be called, in the order given, with the reason it cannot.
    pub rows: Vec<Row>,
    /// Which rows a run takes and in what sequence. A row of `rows` that is not here is one a run
    /// leaves: refused for a reason of its own, or reached by a ring that has no free end.
    pub at: Vec<usize>,
}

/// [`plan`] with the sequence its rows go in, which is what a caller that goes on to rename needs;
/// asked apart, the two halves walk the batch once each instead of once.
pub fn settled(spec: &Spec, paths: &[PathBuf], held: &dyn Fn(&Path) -> bool) -> Plan {
    let re = match pattern(spec) {
        Ok(re) => re,
        Err(w) => {
            // Nothing can be said about any name until the pattern can be read, so the one answer
            // every row gives is that one, and there is no sequence to write it in.
            return Plan {
                rows: paths
                    .iter()
                    .map(|p| Row {
                        from: p.clone(),
                        to: String::new(),
                        why: Some(w.clone()),
                    })
                    .collect(),
                at: Vec::new(),
            };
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
    let (rows, at) = settle(rows, held);
    Plan { rows, at }
}

/// What a folder was found to hold, split by whether the folder's own answer is enough.
struct Listing {
    /// Names the folder carries for something that stands: a file, a folder, anything the folder
    /// itself says is not a link. A name here is taken, and the file needs no look to say so.
    stands: HashSet<String>,
    /// Names the folder carries for a link, or for an entry the folder would not describe. Whether
    /// such a place is taken is what [`plan`]'s `held` asks, and only the file answers it: a link
    /// to nowhere is in the list and not in the way.
    asks: HashSet<String>,
}

impl Listing {
    fn holds(&self, name: &str, place: &Path) -> bool {
        self.stands.contains(name) || (self.asks.contains(name) && place.exists())
    }
}

/// [`settled_on_disk`] with the order it derived left out, for a caller that only draws the rows.
pub fn plan_on_disk(spec: &Spec, paths: &[PathBuf]) -> Vec<Row> {
    settled_on_disk(spec, paths).rows
}

/// The plan for a batch of files that are where the paths say they are, asked of each folder
/// once rather than once per name, with the sequence its rows go in. [`plan`] answers whether a
/// place is taken by asking the file standing there, which for a batch of twenty thousand names is
/// twenty thousand looks at the folder — as much of a rule's rebuild as the name writing itself,
/// and the part a person feels with every letter they type. A folder will say all of its names at
/// once for less, and will say what kind of thing each one is while it does, so this reads each
/// folder in the batch once and asks a file only about the names whose kind makes a look matter.
/// The rows are those [`plan`] gives with `|p| p.exists()` as its `held`, with one allowance: a
/// folder whose names can be read is taken to be a folder whose files can be looked at, which is
/// what any caller that got these paths out of it has already found. A folder that would not
/// answer at all is asked name by name, as [`plan`] would.
pub fn settled_on_disk(spec: &Spec, paths: &[PathBuf]) -> Plan {
    // Each folder once, its names folded as the folder itself compares them. A folder that would
    // not answer is left as nothing, so its rows fall back to the look name by name.
    let mut lists: HashMap<String, Option<Listing>> = HashMap::new();
    for p in paths {
        let key = folder_of(p);
        if lists.contains_key(&key) {
            continue;
        }
        let read = p.parent().and_then(|d| std::fs::read_dir(d).ok());
        let found = read.map(|rd| {
            let mut found = Listing {
                stands: HashSet::new(),
                asks: HashSet::new(),
            };
            for e in rd.filter_map(|e| e.ok()) {
                let mut name = e.file_name().to_string_lossy().into_owned();
                let kind = e.file_type();
                // Folded as it is stored, so a row looks its place up by the lowercase name it is
                // about to write without the listing folding again per ask.
                name.make_ascii_lowercase();
                match kind {
                    Ok(t) if !t.is_symlink() => {
                        found.stands.insert(name);
                    }
                    Ok(_) | Err(_) => {
                        found.asks.insert(name);
                    }
                }
            }
            found
        });
        lists.insert(key, found);
    }
    let held = |place: &Path| match lists.get(&folder_of(place)) {
        // `folder_of` gives the folder a path stands in, which is the key its list was kept
        // under, and the name a folder answers for is the last part of the place rather than
        // of the file the row began with.
        Some(Some(found)) => {
            let mut want = name_of(place);
            want.make_ascii_lowercase();
            found.holds(&want, place)
        }
        _ => place.exists(),
    };
    settled(spec, paths, &held)
}

/// Why each row of a batch cannot stand, with the sequence the rows that can stand go in. The two
/// are answered together because each needs the other: a row whose name no chain reaches is
/// refused for the ring it waits on, and a caller about to write the batch wants that same sequence
/// rather than a third derivation of it.
fn settle(mut rows: Vec<Row>, held: &dyn Fn(&Path) -> bool) -> (Vec<Row>, Vec<usize>) {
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
    (rows, placed)
}

/// The rows a run should carry out, in the order that makes them possible: a name is only taken
/// once whatever held it has been renamed away. A row waits on at most one other row, so a chain
/// ends where a free name begins and a ring ends nowhere — which is what makes a ring the rows that
/// cannot be done.
///
/// The order is the one a sweep over the list answers with: rows are taken left to right, a row
/// goes as soon as the name it waits for has been let go, and a name let go earlier in the same
/// sweep is already gone by the time its turn comes. Reading each row's chain instead of sweeping
/// the list gives the same sequence — the row is reached in the sweep after the one its waiter
/// stands in, or in that very sweep when the waiter stands before it — which matters because a
/// batch where every file takes the next file's name is one chain of ten thousand rows, not ten
/// thousand passes over ten thousand rows.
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
    // Which sweep a row is taken in: `At` counts the sweeps before it, and `Ring` stands for a row
    // that waits on a ring, directly or through a chain, so is never free.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Rank {
        Unknown,
        At(usize),
        Ring,
    }
    let mut rank = vec![Rank::Unknown; rows.len()];
    for i in 0..rows.len() {
        if waits[i].is_none() {
            rank[i] = Rank::At(0);
        }
    }
    // Which walk first met a row, which is how a ring is seen without searching the chain for it:
    // a batch where every name takes the next one's place is walked once, not once per row.
    let mut met = vec![usize::MAX; rows.len()];
    for i in 0..rows.len() {
        if rank[i] != Rank::Unknown {
            continue;
        }
        // The chain from this row outward, ending where a sweep is already known or where the chain
        // turns back on itself.
        let mut chain: Vec<usize> = Vec::new();
        let mut at = i;
        // Where the chain stops: a row with its sweep, or `None` when it stops in a ring.
        let mut below: Option<(usize, usize)> = None;
        let ring = loop {
            match rank[at] {
                // Measured by an earlier row of the batch: the chain below it counts up from there.
                Rank::At(d) => {
                    below = Some((d, at));
                    break false;
                }
                Rank::Ring => break true,
                Rank::Unknown => {
                    if met[at] == i {
                        break true;
                    }
                    met[at] = i;
                    chain.push(at);
                    match waits[at] {
                        Some(j) => at = j,
                        // The chain ends on a name nobody holds, so this row is taken in the first
                        // sweep there is.
                        None => break false,
                    }
                }
            }
        };
        if ring {
            for &x in &chain {
                rank[x] = Rank::Ring;
            }
        } else {
            for &x in chain.iter().rev() {
                let d = match waits[x] {
                    None => 0,
                    // The waiter is either the row below in the chain or the one the chain stopped
                    // on; a name the waiter stands behind in the list is only free when the sweep
                    // comes round again, and one it gave up before this row's turn is free now.
                    Some(j) => {
                        let (d, _) = below.expect("the chain was walked to its end");
                        d + usize::from(j > x)
                    }
                };
                rank[x] = Rank::At(d);
                below = Some((d, x));
            }
        }
    }
    let mut taken: Vec<(usize, usize)> = Vec::with_capacity(rows.len());
    for (i, r) in rows.iter().enumerate() {
        if r.why.is_none() && !r.same() {
            if let Rank::At(d) = rank[i] {
                taken.push((d, i));
            }
        }
    }
    // Rows of one sweep come out in the order the batch lists them, which is the order a sweep of
    // the list takes them in.
    taken.sort_unstable();
    taken.into_iter().map(|(_, i)| i).collect()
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

/// A batch of moves that a name can be read against without walking the batch: only the names
/// standing *above* a file — the folders the batch moved — carry it along, and a file has a handful
/// of those, so the walk is over its own ancestors rather than over every name the run wrote.
/// [`follow`] answers the same question for one name at a time, which is what a caller with a short
/// list wants; this is for the caller with twenty thousand names to write and twenty thousand tabs,
/// folders and rows to read back through them.
///
/// The order the moves were made in is kept because a chain of them matters: renaming `a` to `b`
/// and then `b` to `c` leaves what stood in `a` at `c`, and reading the second move before the
/// first would leave it at `b`.
#[derive(Default)]
pub struct Carried {
    /// The moves, in the order they were made.
    moves: Vec<(PathBuf, PathBuf)>,
    /// Which moves start at a given name. A name can be given up more than once by a batch that
    /// chains, so each keeps its place rather than being overwritten.
    at: HashMap<PathBuf, Vec<usize>>,
}

impl Carried {
    /// An index over a batch already written, in the order it was written.
    pub fn new(moves: &[(PathBuf, PathBuf)]) -> Self {
        let mut out = Carried::default();
        for (from, to) in moves {
            out.add(from, to);
        }
        out
    }

    /// The batch, as it stands.
    pub fn moves(&self) -> &[(PathBuf, PathBuf)] {
        &self.moves
    }

    /// Takes one more move, at the end of the order.
    pub fn add(&mut self, from: &Path, to: &Path) {
        let i = self.moves.len();
        self.moves.push((from.to_path_buf(), to.to_path_buf()));
        self.at.entry(from.to_path_buf()).or_default().push(i);
    }

    /// Whether the batch starts at `p` or at a folder above it, which is what a caller closing the
    /// tabs of moved files asks: a file open in a tab would be read again from a place it left.
    pub fn reaches(&self, p: &Path) -> bool {
        self.reaches_at(p).is_some()
    }

    /// The earliest move that starts at `p` or at a folder above it, for a caller that has to visit
    /// the names in the order a walk over the batch would have found them in.
    pub fn reaches_at(&self, p: &Path) -> Option<usize> {
        let mut out: Option<usize> = None;
        for anc in p.ancestors() {
            // Each bucket holds the moves that start at one name, in the order they were made.
            if let Some(&i) = self.at.get(anc).and_then(|v| v.first()) {
                out = Some(out.map_or(i, |b| b.min(i)));
            }
        }
        out
    }

    /// Where `p` stands after the batch, applying the moves that reach it in the order they were
    /// made. The answer is the one [`follow`] gives name by name; a name no move reaches comes
    /// back as it was given.
    pub fn follow(&self, p: &Path) -> PathBuf {
        let mut out = p.to_path_buf();
        // Moves before this were tried already: one either reaches the name where it stands now or
        // it does not, and being passed over cannot come true again by itself.
        let mut next = 0usize;
        loop {
            // Of the moves that reach the name as it stands, the earliest made is the one to apply,
            // which is what reading the batch in order does.
            let mut best: Option<usize> = None;
            for anc in out.ancestors() {
                if let Some(v) = self.at.get(anc) {
                    for &i in v {
                        if i >= next && best.is_none_or(|b| i < b) {
                            best = Some(i);
                        }
                    }
                }
            }
            let Some(i) = best else {
                return out;
            };
            next = i + 1;
            let (from, to) = &self.moves[i];
            let rest = out.strip_prefix(from).unwrap_or(Path::new(""));
            // Joined onto nothing, the name the file took is the answer, as in [`follow`]: a
            // separator left hanging off the end reads as a folder to `rename(2)`.
            out = if rest.as_os_str().is_empty() {
                to.clone()
            } else {
                to.join(rest)
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::{CancelToken, Progress};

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

    /// The order the wave loop wrote, kept as the measure the new one answers to: it sweeps the
    /// whole batch again for every wave, which is the work `order` no longer does.
    fn order_by_sweeps(rows: &[Row]) -> Vec<usize> {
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
                return out;
            }
        }
    }

    fn row(from: &str, to: &str, why: Option<Why>) -> Row {
        Row {
            from: PathBuf::from("/d").join(from),
            to: to.into(),
            why,
        }
    }

    /// Names shuffled into the places of other names, which is where chains, rings and rows that
    /// stand aside all turn up: a chain of three, a pair swapping, a name that takes its own place
    /// and one the batch refused.
    fn shuffled(trial: usize, n: usize) -> Vec<Row> {
        let names: Vec<String> = (0..n).map(|i| format!("n{i:03}")).collect();
        let mut rng = 0x2545f491u64.wrapping_mul(trial as u64 + 1);
        let mut roll = move || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            (rng >> 33) as usize
        };
        names
            .iter()
            .map(|from| {
                let pick = roll() % n;
                let why = if pick % 11 == 3 {
                    Some(Why::Exists)
                } else {
                    None
                };
                row(from, &names[pick], why)
            })
            .collect()
    }

    #[test]
    fn the_sweeps_answer_the_same_as_a_pass_per_sweep_did() {
        for trial in 0..60 {
            for n in [1usize, 2, 3, 6, 17, 40] {
                let rows = shuffled(trial * 7 + n, n);
                assert_eq!(
                    order(&rows),
                    order_by_sweeps(&rows),
                    "trial {trial} over {n} names: {}",
                    rows.iter()
                        .map(|r| format!("{}>{}{:?})", r.from.display(), r.to, r.why))
                        .collect::<Vec<_>>()
                        .join(" ")
                );
            }
        }
    }

    #[test]
    fn a_chain_as_long_as_the_batch_is_answered_name_by_name() {
        // A counter over these files leaves each one taking the next one's name, so the batch is
        // one chain of a thousand waves. The order still has to say every name, starting where a
        // free name stands, which is the shape a per-wave order spends a thousand passes on.
        let n = 1000usize;
        let rows: Vec<Row> = (0..n)
            .map(|i| row(&format!("{i:04}.jpg"), &format!("{:04}.jpg", i + 1), None))
            .collect();
        let at = order(&rows);
        assert_eq!(at.len(), n);
        assert_eq!(at.first(), Some(&(n - 1)), "the free name goes first");
        assert_eq!(at.last(), Some(&0), "the name nobody takes goes last");
        assert_eq!(at, order_by_sweeps(&rows));
        // A ring closes the chain, and the rows below a ring never get their turn either.
        let mut ringed = rows.clone();
        ringed[n - 1].to = "0000.jpg".into();
        let at = order(&ringed);
        assert!(at.is_empty(), "nothing can start: {at:?}");
        assert_eq!(at, order_by_sweeps(&ringed));
    }

    /// [`follow`] read name by name, kept as the measure the indexed answer is held to.
    fn walked(p: &Path, moves: &[(PathBuf, PathBuf)]) -> PathBuf {
        follow(p, moves)
    }

    #[test]
    fn a_batch_indexed_by_name_follows_the_names_the_same_way() {
        // Names a batch moves, some of them folders, so that a probe can stand under a move as well
        // as be one, and the paths that are not in the batch at all.
        let extra = [
            "/d/a/b/c/d.txt",
            "/elsewhere/x",
            "/d/old/x/y/deep.txt",
            "/d",
            "/",
        ];
        let cases: &[&[&str]] = &[
            &["/d/a.txt", "/d/b.txt", "/d/deep/c.txt"],
            &["/d/old", "/d/old/x", "/d/old/x/y"],
            &["/d/one", "/d/two", "/d/three", "/d"],
            &["/d/a", "/d/a/b", "/d/a/b/c", "/d/z"],
        ];
        for shape in cases {
            // Each name takes the place of the next, so every one of them is under some other move.
            let moves: Vec<(PathBuf, PathBuf)> = shape
                .iter()
                .enumerate()
                .map(|(i, from)| {
                    let to = shape[(i + 1) % shape.len()];
                    (
                        PathBuf::from(*from),
                        PathBuf::from(to).with_extension("moved"),
                    )
                })
                .collect();
            let carried = Carried::new(&moves);
            let mut probes: Vec<String> = extra.iter().map(|p| (*p).to_string()).collect();
            for (from, to) in &moves {
                probes.push(from.to_string_lossy().into_owned());
                probes.push(to.to_string_lossy().into_owned());
            }
            for probe in probes {
                let p = Path::new(&probe);
                assert_eq!(carried.follow(p), walked(p, &moves), "{probe}");
                assert_eq!(
                    carried.reaches_at(p),
                    moves
                        .iter()
                        .position(|(f, _)| p == f.as_path() || p.starts_with(f)),
                    "reaches_at {probe}"
                );
                assert_eq!(
                    carried.reaches(p),
                    moves
                        .iter()
                        .any(|(f, _)| p == f.as_path() || p.starts_with(f)),
                    "reaches {probe}"
                );
            }
        }
    }

    #[test]
    fn a_name_given_up_twice_counts_from_the_first_giving() {
        // A batch that moves the same name twice is a plan two rows made against one another; the
        // walk over it applies the moves in the order they stand in.
        let moves = vec![
            (PathBuf::from("/d/a"), PathBuf::from("/d/b")),
            (PathBuf::from("/d/a"), PathBuf::from("/d/c")),
        ];
        let carried = Carried::new(&moves);
        assert_eq!(carried.reaches_at(Path::new("/d/a/x.txt")), Some(0));
        assert_eq!(
            carried.follow(Path::new("/d/a/x.txt")),
            PathBuf::from("/d/b/x.txt")
        );
        assert_eq!(carried.follow(Path::new("/d/a")), PathBuf::from("/d/b"));
        for probe in ["/d/a", "/d/a/x.txt", "/d/b/x.txt", "/d/other"] {
            let p = Path::new(probe);
            assert_eq!(carried.follow(p), walked(p, &moves), "{probe}");
        }
    }

    #[test]
    fn a_batch_grown_one_name_at_a_time_follows_the_same_way() {
        let shape = ["/d/old", "/d/old/in", "/d/old/in/deep", "/d/other"];
        let mut carried = Carried::default();
        let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
        for (i, from) in shape.iter().enumerate() {
            let to = PathBuf::from(format!("/d/take-{i}"));
            // What the caller sees of the batch so far is what an unindexed walk sees.
            for probe in shape.iter().chain(["/d/old/in/deep/x.txt"].iter()) {
                let p = Path::new(probe);
                assert_eq!(carried.follow(p), walked(p, &moves), "{probe} at {i}");
            }
            carried.add(Path::new(from), &to);
            moves.push((PathBuf::from(*from), to));
        }
        assert_eq!(carried.moves(), moves.as_slice());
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
        let (rows, at) = settle(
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
        assert_eq!(at, vec![1, 0], "the vacating name goes first");
        assert_eq!(
            at,
            order(&rows),
            "the order of the settling is the derived one"
        );
        assert!(rows.iter().all(|r| r.why.is_none()));
    }

    #[test]
    fn a_swap_has_no_order_and_says_so() {
        let (rows, at) = settle(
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
        assert!(at.is_empty());
        assert_eq!(at, order(&rows), "a ring is refused the same twice");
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

    /// The answer of [`plan_on_disk`], the fast form, against the answer of [`plan`] asked name
    /// by name. A folder read once has to refuse and allow the very same rows, or the preview
    /// and the run would part ways depending on how the asking was done — so this is the row a
    /// folder of one case holds, the link that goes nowhere, the link that reaches, the file
    /// outside every folder of the batch, and the name two rows want at once.
    #[test]
    fn asking_the_folder_once_answers_the_names_as_looking_at_each_one_did() {
        let dir = tempfile::tempdir().unwrap();
        let at = |s: &str| dir.path().join(s);
        for name in ["a.txt", "b.txt", "C.JPG", "keep.txt"] {
            std::fs::write(at(name), b"x").unwrap();
        }
        std::fs::create_dir(at("sub")).unwrap();
        std::fs::write(at("sub/d.txt"), b"x").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("gone.png", at("gone.png")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("a.txt", at("link.png")).unwrap();

        let mut files = vec![at("a.txt"), at("b.txt"), at("C.JPG"), at("sub/d.txt")];
        #[cfg(unix)]
        files.push(at("gone.png"));
        // A name the folder cannot give is a row too, and neither form may make it into a promise.
        files.push(at("elsewhere/e.txt"));

        let said = |rows: &[Row]| -> Vec<(PathBuf, String, Option<Why>)> {
            rows.iter()
                .map(|r| (r.from.clone(), r.to.clone(), r.why.clone()))
                .collect()
        };
        let specs = [
            // Everything takes a new name, so nothing stands in the way.
            Spec {
                suffix: "-w".into(),
                ..Default::default()
            },
            // Everything is called the same thing, which is the batch's own doing.
            Spec {
                prefix: "one-".into(),
                find: ".*".into(),
                with: "x".into(),
                regex: true,
                whole: true,
                ..Default::default()
            },
            // A name the folder holds for something the batch leaves in place.
            Spec {
                find: "a".into(),
                with: "keep".into(),
                ..Default::default()
            },
            // The same question asked only about letters: the folder is read folded, and the name
            // it carries is the one with other case.
            Spec {
                find: "a.txt".into(),
                with: "C.JPG".into(),
                whole: true,
                ..Default::default()
            },
            // A link that goes nowhere stands in the folder's list and not where a look reaches, so
            // the row that wants its name is the one the two forms must not fall out over.
            Spec {
                find: "b.txt".into(),
                with: "gone.png".into(),
                whole: true,
                ..Default::default()
            },
            // A slash written into a name is a path rather than a name.
            Spec {
                suffix: "/no".into(),
                whole: true,
                ..Default::default()
            },
            // A rule that cannot be read says the same thing on every row, folder or no folder.
            Spec {
                find: "(".into(),
                regex: true,
                ..Default::default()
            },
        ];
        for spec in specs.iter() {
            let looked = plan(spec, &files, &|p: &Path| p.exists());
            let listed = plan_on_disk(spec, &files);
            assert_eq!(
                said(&listed),
                said(&looked),
                "the rule {spec:?} was answered differently by the two askings"
            );
        }

        // And not over a list of nothing: the askings have to agree on a refusal as well, which is
        // what the rules below are read out of the folder for.
        let why_of = |rows: &[Row], name: &str| -> Option<Why> {
            rows.iter()
                .find(|r| name_of(&r.from) == name)
                .and_then(|r| r.why.clone())
        };
        assert_eq!(
            why_of(&plan_on_disk(&specs[2], &files), "a.txt"),
            Some(Why::Exists),
            "the folder keeps that name for a file the batch leaves where it is"
        );
        assert_eq!(
            why_of(&plan_on_disk(&specs[3], &files), "a.txt"),
            Some(Why::Exists),
            "the folder is read as it compares names, so the other case of a name \
             it carries is still that name"
        );
        if cfg!(unix) {
            assert_eq!(
                why_of(&plan_on_disk(&specs[4], &files), "b.txt"),
                None,
                "a link the folder lists but which goes nowhere is not standing in the way"
            );
            // A link that reaches something is the other half of the same answer: the folder lists
            // it and the look says it stands, so the row below that wants its name is refused by
            // both askings for the one reason.
            let wanted = Spec {
                find: "b.txt".into(),
                with: "link.png".into(),
                whole: true,
                ..Default::default()
            };
            let looked = plan(&wanted, &files, &|p: &Path| p.exists());
            assert_eq!(
                said(&plan_on_disk(&wanted, &files)),
                said(&looked),
                "a link that reaches a file was answered differently by the two askings"
            );
            assert_eq!(
                why_of(&plan_on_disk(&wanted, &files), "b.txt"),
                Some(Why::Exists),
                "the name a standing link holds is a name the folder holds"
            );
        }
    }

    /// What a batch of names costs the pieces that ask for it. `plan` asks the folder what it
    /// holds, so it walks the disk once per name, and the sequence the rows go in is the other half
    /// a frame keeps. `plan_on_disk` is the same plan read from the folder's own list of names, so
    /// its timings are what is left of the asking. `settled_on_disk` is that asking with the order
    /// it derived on the way kept rather than thrown away, which is the pair the window draws, so
    /// the two are timed against each other. The renames are the part a worker takes, and the last
    /// timing is the same batch through [`crate::fsops::rename_all`], the loop that left the frame.
    /// The chained case is the one a counter makes, where each file takes the name of the next,
    /// because that is also the shape where a wave-by-wave order has as many waves as names.
    ///
    /// `cargo test --release --lib bench_a_batch_of_names_costs -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench_a_batch_of_names_costs() {
        use std::time::Instant;
        let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
        for n in [500usize, 2_000, 20_000] {
            let dir = tempfile::tempdir().unwrap();
            let held = |p: &Path| p.exists();
            let write = |names: &[String]| -> Vec<PathBuf> {
                let v: Vec<PathBuf> = names.iter().map(|s| dir.path().join(s)).collect();
                for p in &v {
                    std::fs::write(p, b"x").unwrap();
                }
                v
            };

            // Names that each land somewhere free: the common case of putting a word in front.
            let flat: Vec<String> = (0..n).map(|i| format!("photo-{i:05}.jpg")).collect();
            let paths = write(&flat);
            let spec = Spec {
                prefix: "new-".into(),
                ..Default::default()
            };
            // A first pass over a batch of names warms the caches the folder keeps for it, which
            // can be worth more than the asking compared here. Each form therefore runs once
            // untimed before it is timed, so both are timed the same way.
            let said = |rows: &[Row]| -> Vec<(PathBuf, String, Option<Why>)> {
                rows.iter()
                    .map(|r| (r.from.clone(), r.to.clone(), r.why.clone()))
                    .collect()
            };
            let _ = plan(&spec, &paths, &held);
            let t = Instant::now();
            let rows = plan(&spec, &paths, &held);
            let plan_flat = t.elapsed().as_secs_f64() * 1000.0;
            // The same rule asked of each folder once rather than of every name, which is the
            // form the window rebuilds on a keystroke and the command reads before it writes.
            // The rows have to agree, and the asking that reads a folder has to be the cheaper
            // one — a key that failed to match would answer correctly and cost the earth, so the
            // cost is what is checked here.
            let _ = plan_on_disk(&spec, &paths);
            let t = Instant::now();
            let listed = plan_on_disk(&spec, &paths);
            let plan_listed = ms(t);
            // The floor of the whole asking: the same rows with nothing said about the folder,
            // which leaves the name writing and the bookkeeping of who claims what, and asks
            // no disk at all.
            let _ = plan(&spec, &paths, &|_: &Path| false);
            let t = Instant::now();
            let none = plan(&spec, &paths, &|_: &Path| false);
            let plan_names = ms(t);
            assert_eq!(
                said(&none),
                said(&rows),
                "nothing being taken answered a different plan, which the folder was \
                 never the question of"
            );
            assert_eq!(
                said(&listed),
                said(&rows),
                "the folder read once answered a different plan from a name looked at once"
            );
            // Reading the folder is allowed to be no more than a little worse than a look per
            // name, which is what a key that failed to match would be: the answer stays right
            // and the cost arrives twice. The margin is the noise these sizes make on this
            // machine.
            assert!(
                plan_listed <= plan_flat * 1.1 + 0.3,
                "reading each folder once cost {plan_listed:.1} ms against {plan_flat:.1} ms of \
                 looking at {n} names, which is the asking the folder was read to avoid"
            );
            let t = Instant::now();
            let at = order(&rows);
            let order_flat = ms(t);
            // The same order the wave loop reads: the reference, kept in the test module.
            let t = Instant::now();
            let was = order_by_sweeps(&rows);
            let waves_flat = ms(t);
            assert_eq!(at, was);

            // What the window asks of a batch: the rows and the sequence they go in. Deriving the
            // two apart is what it did while the order was settled and then thrown away, and the
            // second derivation is one every draw of the list paid for.
            let _ = settled_on_disk(&spec, &paths);
            let t = Instant::now();
            let one = settled_on_disk(&spec, &paths);
            let plan_whole = ms(t);
            let _ = {
                let rows = plan_on_disk(&spec, &paths);
                order(&rows)
            };
            let t = Instant::now();
            let apart = {
                let rows = plan_on_disk(&spec, &paths);
                order(&rows)
            };
            let plan_apart = ms(t);
            assert_eq!(
                said(&one.rows),
                said(&listed),
                "the asking that keeps its order answered different rows"
            );
            assert_eq!(
                one.at, apart,
                "the order kept from the settling is not the order derived from the rows"
            );
            // The keeping is meant to be the cheaper half, which is what the bound is for: an
            // answering that left the sequence behind would still be right and would cost the frame
            // the derivation all over again.
            assert!(
                plan_whole <= plan_apart * 1.1 + 0.3,
                "keeping the settled order cost {plan_whole:.1} ms against {plan_apart:.1} ms of \
                 deriving it from the rows again"
            );

            // The writes as the folder answers them, which is the part no index of names removes,
            // with the read an undo makes before it writes the batch back along them.
            let t = Instant::now();
            let mut made: Vec<(PathBuf, PathBuf)> = Vec::with_capacity(n);
            for &i in &at {
                let r = &rows[i];
                if std::fs::rename(&r.from, r.place()).is_ok() {
                    made.push((r.from.clone(), r.place()));
                }
            }
            let write = ms(t);
            let t = Instant::now();
            let back = made
                .iter()
                .filter(|(from, to)| {
                    let gone = std::fs::symlink_metadata(from).is_err();
                    std::fs::symlink_metadata(to).is_ok() && gone
                })
                .count();
            let undo_read = ms(t);
            assert_eq!(back, made.len(), "the batch stands where it wrote it");
            // The same count of renames through the loop the window sends to a worker, so that the
            // progress counter and the cancel check it carries are priced with them.
            let dir3 = tempfile::tempdir().unwrap();
            let staged: Vec<(PathBuf, PathBuf)> = flat
                .iter()
                .map(|s| (dir3.path().join(s), dir3.path().join(format!("new-{s}"))))
                .collect();
            for (from, _) in &staged {
                std::fs::write(from, b"x").unwrap();
            }
            let t = Instant::now();
            let moved =
                crate::fsops::rename_all(&staged, &Progress::default(), &CancelToken::new())
                    .unwrap();
            let worker = ms(t);
            assert_eq!(moved.pairs.len(), n, "the worker wrote every name");
            assert_eq!(
                (moved.files, moved.bytes, moved.cancelled),
                (0, 0, false),
                "a rename moves no bytes and was not stopped"
            );
            // The same count of names under a counter, which chains them one into the next.
            let dir2 = tempfile::tempdir().unwrap();
            let lined: Vec<String> = (0..n).map(|i| format!("{:05}.jpg", i + 1)).collect();
            let chain: Vec<PathBuf> = lined.iter().map(|s| dir2.path().join(s)).collect();
            for p in &chain {
                std::fs::write(p, b"x").unwrap();
            }
            let num = Spec {
                regex: true,
                find: r"^\d+".into(),
                with: "{n}".into(),
                count: Some(Count {
                    start: 2,
                    step: 1,
                    width: 5,
                }),
                ..Default::default()
            };
            let _ = plan(&num, &chain, &held);
            let t = Instant::now();
            let moved = plan(&num, &chain, &held);
            let plan_chain = ms(t);
            let _ = plan_on_disk(&num, &chain);
            let t = Instant::now();
            let listed_chain = plan_on_disk(&num, &chain);
            let plan_chain_listed = ms(t);
            assert_eq!(
                said(&listed_chain),
                said(&moved),
                "the counter's chain was answered differently by the two askings"
            );
            // The counter's chain is the shape where every name the rule writes is one the
            // folder already carries, so it is the case a folder is read for as well: answered
            // here from the list, without the look per name the answer used to need.
            assert!(
                plan_chain_listed <= plan_chain * 1.1 + 0.3,
                "the chain read from the folder cost {plan_chain_listed:.1} ms against \
                 {plan_chain:.1} ms of looking at {n} names"
            );
            let t = Instant::now();
            let done = order(&moved);
            let order_chain = ms(t);
            let t = Instant::now();
            let was = order_by_sweeps(&moved);
            let waves_chain = ms(t);
            assert_eq!(done, was);

            // What a write does per name over the names it already wrote, which is both the plan
            // the run carries out and the ledger an undo reads back through: [`follow`] one name
            // at a time against the batch, and [`Carried`], which reads the folders above it.
            let pairs: Vec<(PathBuf, PathBuf)> = rows
                .iter()
                .filter(|r| !r.same() && r.why.is_none())
                .map(|r| (r.from.clone(), r.place()))
                .collect();
            let t = Instant::now();
            let mut walked = 0usize;
            for r in &rows {
                let where_now = follow(&r.from, &pairs);
                walked += usize::from(!where_now.as_os_str().is_empty());
            }
            let walk = ms(t);
            let t = Instant::now();
            let carried = Carried::new(&pairs);
            let mut indexed = 0usize;
            for r in &rows {
                let where_now = carried.follow(&r.from);
                indexed +=
                    usize::from(carried.reaches(&r.from) && !where_now.as_os_str().is_empty());
            }
            let index = ms(t);
            assert_eq!(indexed, walked);

            println!(
                "N={n}: plan flat {plan_flat:.1} ms against the folder read once \
                 {plan_listed:.1} ms and {plan_names:.1} ms of it asking no disk at all \
                 (order {order_flat:.1} against {waves_flat:.1} the waves used to take), the rows \
                 with their order {plan_whole:.1} ms against {plan_apart:.1} ms of deriving that \
                 order again; plan \
                 chained {plan_chain:.1} ms against {plan_chain_listed:.1} ms, order chained \
                 {order_chain:.1} against {waves_chain:.1} ms for {} of {} rows; follow {n} \
                 names over {} moves {walk:.1} ms against the index's {index:.1} ms ({} rows \
                 carried); {write:.1} ms for the renames and {undo_read:.1} ms for the read an \
                 undo makes, {worker:.1} ms for the same batch on the worker's own loop",
                done.len(),
                at.len(),
                pairs.len(),
                walked,
            );
        }
    }
}
