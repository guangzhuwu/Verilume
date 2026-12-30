//! The fields of JSON records — JSON Lines, or the items of a JSON array — in one pass: every key
//! path to depth 3 (`user.address.city`, array items as `tags[]`), with its types, how often it
//! appears, nulls, numbers' minimum, maximum and mean, and some distinct values and examples.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{self, Write};
use std::ops::Range;

use crate::encoding::Codec;
use crate::json;
use crate::limits::Skips;
use crate::lines::LineReader;
use crate::text::TextBuf;
#[cfg(test)]
use verilume_repair::progress::CancelFlag;
use verilume_repair::progress::{Cancel, Progress};

/// Levels of nesting looked into.
const DEPTH: usize = 3;
/// Most paths kept.
pub const PATHS_MAX: usize = 10_000;
/// Distinct values kept per path.
const DISTINCT_MAX: usize = 64;
/// Characters of a value kept as a distinct value or an example.
const VALUE_MAX: usize = 60;

/// Kinds of JSON values, in the order of [`FieldStat::types`].
pub const TYPES: [&str; 6] = ["object", "array", "string", "number", "boolean", "null"];

#[derive(Clone, Debug, Default)]
pub struct FieldStat {
    pub path: String,
    /// Values seen (several per record for paths under arrays).
    pub count: u64,
    /// Records the path appeared in, which is what a shape check weighs against
    /// [`Fields::records`].
    pub seen: u64,
    /// The record `seen` last counted, so a path a record holds twice is counted once.
    last_record: u64,
    /// Values of each kind of [`TYPES`].
    pub types: [u64; 6],
    pub numbers: u64,
    pub sum: f64,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Up to 64 distinct values (strings, numbers, booleans) and how often each came.
    pub distinct: BTreeMap<String, u64>,
    /// More than 64 distinct values.
    pub many: bool,
    pub examples: Vec<String>,
}

impl FieldStat {
    pub fn mean(&self) -> Option<f64> {
        (self.numbers > 0).then(|| self.sum / self.numbers as f64)
    }

    /// The kinds seen: "string", "number | null"…
    pub fn type_names(&self) -> String {
        TYPES
            .iter()
            .zip(self.types)
            .filter(|(_, n)| *n > 0)
            .map(|(t, _)| *t)
            .collect::<Vec<_>>()
            .join(" | ")
    }
}

#[derive(Clone, Debug, Default)]
pub struct Fields {
    /// In the order first seen.
    pub stats: Vec<FieldStat>,
    pub records: u64,
    /// Records that were not JSON objects.
    pub skipped: u64,
    /// More than [`PATHS_MAX`] paths.
    pub capped: bool,
    /// Paths beyond [`PATHS_MAX`] that were not recorded.
    pub skipped_paths: u64,
}

impl Fields {
    /// Paths left out under the path limit, named with that limit.
    pub fn skips(&self) -> Skips {
        let mut s = Skips::new();
        s.record(
            "json_fields.paths",
            self.skipped_paths,
            "paths",
            "PATHS_MAX",
            PATHS_MAX as u64,
            "paths",
        );
        s
    }
}

/// The end of the JSON value starting at `i` in `b`.
fn value_end(b: &[u8], i: usize) -> Option<usize> {
    match *b.get(i)? {
        b'"' => {
            let mut k = i + 1;
            while k < b.len() {
                match b[k] {
                    b'\\' => k += 2,
                    b'"' => return Some(k + 1),
                    _ => k += 1,
                }
            }
            None
        }
        b'{' | b'[' => {
            let (mut depth, mut k, mut s) = (0i64, i, false);
            while k < b.len() {
                let c = b[k];
                if s {
                    match c {
                        b'\\' => k += 1,
                        b'"' => s = false,
                        _ => {}
                    }
                } else {
                    match c {
                        b'"' => s = true,
                        b'{' | b'[' => depth += 1,
                        b'}' | b']' => {
                            depth -= 1;
                            if depth == 0 {
                                return Some(k + 1);
                            }
                        }
                        _ => {}
                    }
                }
                k += 1;
            }
            None
        }
        _ => {
            let k = b[i..]
                .iter()
                .position(|c| matches!(c, b',' | b'}' | b']') || c.is_ascii_whitespace())
                .map_or(b.len(), |n| i + n);
            (k > i).then_some(k)
        }
    }
}

/// The items of a JSON array held in `b`.
fn array_items(b: &[u8]) -> Vec<Range<usize>> {
    let ws = |b: &[u8], mut i: usize| {
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        i
    };
    let mut out = Vec::new();
    let mut i = ws(b, 0);
    if b.get(i) != Some(&b'[') {
        return out;
    }
    i = ws(b, i + 1);
    while i < b.len() && b[i] != b']' {
        let Some(e) = value_end(b, i) else { break };
        out.push(i..e);
        i = ws(b, e);
        if b.get(i) == Some(&b',') {
            i = ws(b, i + 1);
        }
    }
    out
}

struct Collector {
    index: HashMap<String, usize>,
    out: Fields,
    /// Reads the record's bytes: a legacy code page shows the characters the text view shows.
    codec: Codec,
}

impl Collector {
    fn stat(&mut self, path: &str) -> Option<&mut FieldStat> {
        if let Some(&i) = self.index.get(path) {
            return self.out.stats.get_mut(i);
        }
        if self.out.stats.len() >= PATHS_MAX {
            self.out.capped = true;
            self.out.skipped_paths += 1;
            return None;
        }
        self.index.insert(path.to_string(), self.out.stats.len());
        self.out.stats.push(FieldStat {
            path: path.to_string(),
            ..Default::default()
        });
        self.out.stats.last_mut()
    }

    fn value(&mut self, path: &str, v: &[u8], depth: usize) {
        let kind = match v.first() {
            Some(b'{') => 0,
            Some(b'[') => 1,
            Some(b'"') => 2,
            Some(b't' | b'f') => 4,
            Some(b'n') => 5,
            _ => 3,
        };
        let at = self.out.records;
        let codec = self.codec;
        let Some(s) = self.stat(path) else { return };
        // The record is numbered before its fields are looked at, so one number marks one record.
        if s.last_record != at {
            s.last_record = at;
            s.seen += 1;
        }
        s.count += 1;
        s.types[kind] += 1;
        if kind >= 2 && kind != 5 {
            let text = if kind == 2 {
                json::unescape_with(v, &codec)
            } else {
                codec.decode_lossy(v)
            };
            let text: String = text.chars().take(VALUE_MAX).collect();
            if kind == 3 {
                if let Ok(x) = text.parse::<f64>() {
                    s.numbers += 1;
                    s.sum += x;
                    s.min = Some(s.min.map_or(x, |m| m.min(x)));
                    s.max = Some(s.max.map_or(x, |m| m.max(x)));
                }
            }
            if s.examples.len() < 3 && !s.examples.contains(&text) {
                s.examples.push(text.clone());
            }
            if let Some(n) = s.distinct.get_mut(&text) {
                *n += 1;
            } else if s.distinct.len() < DISTINCT_MAX {
                s.distinct.insert(text, 1);
            } else {
                s.many = true;
            }
        }
        if depth + 1 >= DEPTH {
            return;
        }
        match kind {
            0 => self.object(v, &format!("{path}."), depth + 1),
            1 => {
                for r in array_items(v) {
                    self.value(&format!("{path}[]"), &v[r], depth + 1);
                }
            }
            _ => {}
        }
    }

    fn object(&mut self, b: &[u8], prefix: &str, depth: usize) {
        let Some(fields) = json::object_fields_with(b, &self.codec) else {
            return;
        };
        for (k, r) in fields {
            self.value(&format!("{prefix}{k}"), &b[r], depth);
        }
    }

    fn record(&mut self, b: &[u8]) {
        let t = b.trim_ascii();
        if t.is_empty() {
            return;
        }
        if t.first() == Some(&b'{') && json::object_fields(t).is_some() {
            self.out.records += 1;
            self.object(t, "", 0);
        } else {
            self.out.skipped += 1;
        }
    }
}

/// The fields of the document's records: each line of JSON Lines, or each item of a JSON array
/// at the top. Returns `None` when cancelled.
pub fn field_stats(
    buf: &TextBuf,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> Result<Option<Fields>, String> {
    if buf.codec.unit() != 1 {
        return Err("JSON must be UTF-8".into());
    }
    if let Some(p) = progress {
        p.set_total(buf.len());
    }
    let mut c = Collector {
        index: HashMap::new(),
        out: Fields::default(),
        codec: buf.codec,
    };
    let at = json::root(buf, cancel)?;
    if buf.read(at..at + 1).is_some_and(|b| b[0] == b'[') {
        // The items of the array, each copied out and looked at like a line.
        let mut items: Vec<u8> = Vec::new();
        let mut sink = RecordSink {
            items: &mut items,
            c: &mut c,
            cancel,
        };
        match json::array_to_lines(buf, at, &mut sink, cancel, progress) {
            Ok(Some(_)) => {}
            Ok(None) => return Ok(None),
            Err(e) => return Err(e),
        }
        let rest = std::mem::take(&mut items);
        c.record(&rest);
        return Ok(Some(c.out));
    }
    let mut r = LineReader::new(buf);
    let mut n = 0u32;
    loop {
        n += 1;
        if n.is_multiple_of(4096) {
            if cancel.is_cancelled() {
                return Ok(None);
            }
            if let Some(p) = progress {
                p.set_done(r.taken());
            }
        }
        match r.next() {
            Ok(Some((_, line))) => c.record(line),
            Ok(None) => break,
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(Some(c.out))
}

/// Takes the lines [`json::array_to_lines`] writes and looks at each one.
struct RecordSink<'a> {
    items: &'a mut Vec<u8>,
    c: &'a mut Collector,
    cancel: &'a dyn Cancel,
}

impl Write for RecordSink<'_> {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        let mut rest = b;
        while let Some(i) = memchr::memchr(b'\n', rest) {
            self.items.extend_from_slice(&rest[..i]);
            let item = std::mem::take(self.items);
            self.c.record(&item);
            rest = &rest[i + 1..];
        }
        self.items.extend_from_slice(rest);
        if self.cancel.is_cancelled() {
            return Err(io::Error::other("cancelled"));
        }
        Ok(b.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn show(x: f64) -> String {
    if x.fract() == 0.0 && x.abs() < 1e15 {
        format!("{}", x as i64)
    } else {
        format!("{x:.4}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    }
}

/// The fields as CSV: path, types, values, the records that hold the path, nulls, min, max, mean,
/// distinct, examples.
pub fn fields_to_csv<W: Write>(f: &Fields, out: &mut W) -> io::Result<()> {
    let q = |s: &str| {
        if s.contains([',', '"', '\n', '\r']) {
            format!("\"{}\"", s.replace('"', "\"\""))
        } else {
            s.to_string()
        }
    };
    writeln!(
        out,
        "path,types,count,records,nulls,min,max,mean,distinct,examples"
    )?;
    for s in &f.stats {
        let distinct = if s.many {
            format!("{}+", s.distinct.len())
        } else {
            s.distinct.len().to_string()
        };
        writeln!(
            out,
            "{},{},{},{},{},{},{},{},{},{}",
            q(&s.path),
            q(&s.type_names()),
            s.count,
            s.seen,
            s.types[5],
            s.min.map(show).unwrap_or_default(),
            s.max.map(show).unwrap_or_default(),
            s.mean().map(show).unwrap_or_default(),
            distinct,
            q(&s.examples.join(" | "))
        )?;
    }
    Ok(())
}

/// A JSON Schema sketch of the records: properties by path, their types, and `required` for the
/// top-level keys every record has.
pub fn fields_to_schema(f: &Fields) -> String {
    fn esc(s: &str) -> String {
        s.replace('\\', "\\\\").replace('"', "\\\"")
    }
    fn types(s: &FieldStat) -> String {
        let names: Vec<String> = TYPES
            .iter()
            .zip(s.types)
            .filter(|(_, n)| *n > 0)
            .map(|(t, _)| format!("\"{t}\""))
            .collect();
        if names.len() == 1 {
            names[0].clone()
        } else {
            format!("[{}]", names.join(", "))
        }
    }
    // Children of each object path ("" for the record).
    fn node(f: &Fields, prefix: &str, indent: usize, top: bool) -> String {
        let pad = " ".repeat(indent);
        let kids: Vec<&FieldStat> = f
            .stats
            .iter()
            .filter(|s| {
                s.path.strip_prefix(prefix).is_some_and(|rest| {
                    !rest.is_empty() && !rest.contains('.') && !rest.contains("[]")
                })
            })
            .collect();
        let mut out = String::new();
        out.push_str(&format!(
            "{pad}\"type\": \"object\",\n{pad}\"properties\": {{\n"
        ));
        let body: Vec<String> = kids
            .iter()
            .map(|s| {
                let name = &s.path[prefix.len()..];
                let mut v = format!(
                    "{pad}  \"{}\": {{\n{pad}    \"type\": {}",
                    esc(name),
                    types(s)
                );
                if s.types[0] > 0 {
                    v.push_str(",\n");
                    let inner = node(f, &format!("{}.", s.path), indent + 4, false);
                    v.push_str(
                        inner.trim_start_matches(&format!("{pad}    \"type\": \"object\",\n")),
                    );
                } else if s.types[1] > 0
                    && f.stats.iter().any(|x| x.path == format!("{}[]", s.path))
                {
                    let item = f
                        .stats
                        .iter()
                        .find(|x| x.path == format!("{}[]", s.path))
                        .expect("item");
                    v.push_str(&format!(
                        ",\n{pad}    \"items\": {{ \"type\": {} }}",
                        types(item)
                    ));
                }
                v.push_str(&format!("\n{pad}  }}"));
                v
            })
            .collect();
        out.push_str(&body.join(",\n"));
        out.push_str(&format!("\n{pad}}}"));
        if top {
            let req: Vec<String> = kids
                .iter()
                .filter(|s| s.seen == f.records && f.records > 0)
                .map(|s| format!("\"{}\"", esc(&s.path)))
                .collect();
            if !req.is_empty() {
                out.push_str(&format!(",\n{pad}\"required\": [{}]", req.join(", ")));
            }
        }
        out
    }
    format!(
        "{{\n  \"$schema\": \"https://json-schema.org/draft/2020-12/schema\",\n{}\n}}\n",
        node(f, "", 2, true)
    )
}

/// What the records of a file disagree about their shape being.
#[derive(Clone, Debug, Default)]
pub struct Drift {
    /// Fields some records do not hold: the path and how many records held it, rarest first.
    pub missing: Vec<(String, u64)>,
    /// Fields seen as more than one kind of value: the path and its kinds.
    pub mixed: Vec<(String, String)>,
    /// Fields of one parent whose names read as each other misspelled: both paths and the edits.
    pub clashes: Vec<(String, String, usize)>,
}

impl Drift {
    /// The findings of every kind, which is what a check reports and a script counts.
    pub fn findings(&self) -> usize {
        self.missing.len() + self.mixed.len() + self.clashes.len()
    }

    /// Every path the check named, in order, which is what a view filters its rows against. A clash
    /// names both of its paths, since the reader is looking for one of them misspelled.
    pub fn named(&self) -> Vec<String> {
        let mut v: Vec<String> = self
            .missing
            .iter()
            .map(|(p, _)| p.clone())
            .chain(self.mixed.iter().map(|(p, _)| p.clone()))
            .chain(
                self.clashes
                    .iter()
                    .flat_map(|(a, b, _)| [a.clone(), b.clone()]),
            )
            .collect();
        v.sort();
        v.dedup();
        v
    }
}

/// The records of a corpus that held a path, out of how many the corpus has.
pub type Share = (u64, u64);

/// What two corpora of records disagree about their shape being, read as `before` against `after`.
#[derive(Clone, Debug, Default)]
pub struct ShapeDiff {
    /// Paths only the first corpus holds: the path and the records that held it there.
    pub dropped: Vec<(String, Share)>,
    /// Paths only the second corpus holds, in the same shape.
    pub added: Vec<(String, Share)>,
    /// Paths both hold whose kinds differ: the path, its kinds before and its kinds after.
    pub kinds: Vec<(String, String, String)>,
    /// Paths both hold where every record held it on one side only: the path and each side's share.
    pub optional: Vec<(String, Share, Share)>,
}

impl ShapeDiff {
    /// The findings of every kind, which is what a check reports and a script counts.
    pub fn findings(&self) -> usize {
        self.dropped.len() + self.added.len() + self.kinds.len() + self.optional.len()
    }
}

/// The parent a path sits under: `user.name` belongs to `user`, and a field of the record itself to
/// the empty parent. A path is missing with its parent rather than twice for one reason, which is
/// what makes the parent worth naming.
fn parent(path: &str) -> &str {
    match path.rfind('.') {
        Some(i) => &path[..i],
        None => "",
    }
}

/// The name a path ends with, without the `[]` that marks the items of an array: an array and its
/// items are one field written twice, not two names a person spelled differently.
fn name(path: &str) -> &str {
    let n = &path[path.rfind('.').map_or(0, |i| i + 1)..];
    n.strip_suffix("[]").unwrap_or(n)
}

/// Drops the paths a listed path already accounts for, given the list in path order so a parent
/// comes before its children: a record that lost the object lost every field inside it, and naming
/// the parent names the one reason.
fn keep_whose_parent_is_unnamed<T>(list: &mut Vec<T>, path: impl Fn(&T) -> &str) {
    let mut named: BTreeSet<String> = BTreeSet::new();
    list.retain(|item| {
        let p = path(item);
        let keep = !named.contains(parent(p));
        named.insert(p.to_string());
        keep
    });
}

impl Fields {
    /// Where the records stop agreeing: the fields not every record has, the ones that hold more
    /// than one kind of value, and the names that read as each other misspelled — which is what a
    /// campaign looks at before it writes patches, and after it wrote them to see that its own
    /// names did not grow. A field under a field some records lack is missing with it, so it is not
    /// named twice for the same reason.
    pub fn drift(&self) -> Drift {
        let mut d = Drift::default();
        let held = |path: &str| {
            self.stats
                .iter()
                .find(|s| s.path == path)
                .is_some_and(|s| s.seen == self.records)
        };
        for s in &self.stats {
            if !s.path.ends_with("[]")
                && s.seen < self.records
                && (parent(&s.path).is_empty() || held(parent(&s.path)))
            {
                d.missing.push((s.path.clone(), s.seen));
            }
            if s.types[..5].iter().filter(|n| **n > 0).count() > 1 {
                d.mixed.push((s.path.clone(), s.type_names()));
            }
        }
        let mut under: BTreeMap<&str, Vec<&FieldStat>> = BTreeMap::new();
        for s in &self.stats {
            under.entry(parent(&s.path)).or_default().push(s);
        }
        for kids in under.values() {
            for (i, a) in kids.iter().enumerate() {
                for b in &kids[i + 1..] {
                    if let Some(edits) = crate::similarity::looks_like(name(&a.path), name(&b.path))
                    {
                        d.clashes.push((a.path.clone(), b.path.clone(), edits));
                    }
                }
            }
        }
        d.missing.sort_by_key(|(_, seen)| *seen);
        d.clashes.sort_by_key(|(_, _, edits)| *edits);
        d
    }

    /// How the shape of this corpus differs from the shape of `after`, which is the question a
    /// repaired file answers for: a field it no longer has was lost, one it grew was invented, a
    /// kind that moved broke whatever reads the file, and a field every record used to hold but now
    /// only some does turned the record optional without anyone saying so. Array items are paths of
    /// their own, so a field that stopped being a list shows as the item path disappearing.
    pub fn shape_diff(&self, after: &Fields) -> ShapeDiff {
        let (before, later) = (self.by_path(), after.by_path());
        let mut d = ShapeDiff::default();
        let paths: BTreeSet<&str> = before.keys().chain(later.keys()).copied().collect();
        for path in paths {
            match (before.get(path), later.get(path)) {
                (Some(a), None) => d.dropped.push((path.to_string(), (a.seen, self.records))),
                (None, Some(b)) => d.added.push((path.to_string(), (b.seen, after.records))),
                (Some(a), Some(b)) => {
                    let (was, now) = (a.type_names(), b.type_names());
                    if was != now {
                        d.kinds.push((path.to_string(), was, now));
                    }
                    // Every record held it, or did not: the share itself moving is not a finding,
                    // because two corpora of different sizes are not expected to fill alike.
                    let (all_a, all_b) = (a.seen == self.records, b.seen == after.records);
                    if all_a != all_b {
                        d.optional.push((
                            path.to_string(),
                            (a.seen, self.records),
                            (b.seen, after.records),
                        ));
                    }
                }
                (None, None) => {}
            }
        }
        for list in [&mut d.dropped, &mut d.added] {
            list.sort();
        }
        d.kinds.sort();
        d.optional.sort_by_key(|(p, _, _)| p.clone());
        keep_whose_parent_is_unnamed(&mut d.dropped, |(p, _)| p);
        keep_whose_parent_is_unnamed(&mut d.added, |(p, _)| p);
        keep_whose_parent_is_unnamed(&mut d.optional, |(p, _, _)| p);
        d
    }

    /// The paths of this census by name, which is how two of them are matched.
    fn by_path(&self) -> BTreeMap<&str, &FieldStat> {
        self.stats.iter().map(|s| (s.path.as_str(), s)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::Codec;
    use crate::file::{OpenMode, Source};
    use std::sync::Arc;

    fn stats(data: &str) -> Fields {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data.as_bytes()).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let idx = crate::index::build_blocking(&src, Codec::utf8());
        let mut t = TextBuf::new(src, idx, Codec::utf8());
        t.blocking = true;
        field_stats(&t, &CancelFlag::new(), None).unwrap().unwrap()
    }

    const LINES: &str = "{\"id\": 1, \"user\": {\"name\": \"Ann\", \"age\": 30}, \"tags\": [\"a\", \"b\"]}\n{\"id\": 2, \"user\": {\"name\": \"Bob\", \"age\": null}, \"tags\": []}\nnot json\n{\"id\": 3.5, \"extra\": true}\n";

    #[test]
    fn paths_types_and_numbers() {
        let f = stats(LINES);
        assert_eq!((f.records, f.skipped), (3, 1));
        let paths: Vec<&str> = f.stats.iter().map(|s| s.path.as_str()).collect();
        assert_eq!(
            paths,
            [
                "id",
                "user",
                "user.name",
                "user.age",
                "tags",
                "tags[]",
                "extra"
            ]
        );
        let id = &f.stats[0];
        assert_eq!(
            (id.count, id.min, id.max, id.mean()),
            (3, Some(1.0), Some(3.5), Some(6.5 / 3.0))
        );
        assert_eq!(f.stats[3].type_names(), "number | null");
        assert_eq!(f.stats[5].count, 2);
        let mut csv = Vec::new();
        fields_to_csv(&f, &mut csv).unwrap();
        assert!(String::from_utf8(csv)
            .unwrap()
            .contains("\nuser.age,number | null,2,2,1,30,30,30,1,30\n"));
        let seen: Vec<(&str, u64)> = f.stats.iter().map(|s| (s.path.as_str(), s.seen)).collect();
        assert_eq!(
            seen,
            [
                ("id", 3),
                ("user", 2),
                ("user.name", 2),
                ("user.age", 2),
                ("tags", 2),
                ("tags[]", 1),
                ("extra", 1)
            ],
            "{seen:?}"
        );
        let schema = fields_to_schema(&f);
        assert!(
            schema.contains("\"required\": [\"id\"]")
                && schema.contains("\"age\": {")
                && schema.contains("\"items\": { \"type\": \"string\" }"),
            "{schema}"
        );
    }

    #[test]
    fn items_of_an_array() {
        let f = stats("[ {\"a\": 1}, {\"a\": 2, \"b\": \"x\"} ]");
        assert_eq!(f.records, 2);
        assert_eq!(
            f.stats
                .iter()
                .map(|s| (s.path.as_str(), s.count))
                .collect::<Vec<_>>(),
            [("a", 2), ("b", 1)]
        );
    }

    /// The shape check names what the records do not agree on: the field one record is missing, the
    /// field that changed kind, and the name that reads as another one misspelled — while leaving
    /// alone the array items (which no empty array can hold) and the field under a field that is
    /// itself the reason (which is one finding, not two).
    #[test]
    fn the_records_that_disagree_about_their_shape() {
        let f = stats(
            "{\"id\":1,\"answer\":\"a\",\"explanation\":\"e\",\"score\":1,\"tags\":[\"x\"],\"user\":{\"name\":\"n\",\"age\":3}}\n\
             {\"id\":2,\"answer\":\"b\",\"explanation\":\"f\",\"score\":2,\"tags\":[],\"user\":{\"name\":\"m\",\"age\":null}}\n\
             {\"id\":3,\"answer\":\"c\",\"explanation\":\"g\",\"score\":\"high\",\"user\":{\"name\":\"k\"}}\n\
             {\"id\":4,\"explaintion\":\"h\",\"score\":4}\n\
             {\"id\":5,\"answer\":\"i\",\"explanation\":\"j\",\"score\":5,\"user\":{\"name\":\"p\",\"age\":9}}\n",
        );
        assert_eq!(f.records, 5);
        let d = f.drift();
        assert_eq!(
            d.missing,
            [
                (String::from("explaintion"), 1),
                (String::from("tags"), 2),
                (String::from("answer"), 4),
                (String::from("explanation"), 4),
                (String::from("user"), 4),
            ],
            "{:?}",
            d.missing
        );
        assert_eq!(
            d.mixed,
            [(String::from("score"), String::from("string | number"))]
        );
        assert_eq!(
            d.clashes,
            [(String::from("explanation"), String::from("explaintion"), 2)],
            "{:?}",
            d.clashes
        );
        assert_eq!(d.findings(), 7);
    }

    /// A file whose records all agree has nothing to say, and one that holds no records at all is
    /// not a shape a check complains about.
    #[test]
    fn records_that_agree_drift_nowhere() {
        let f = stats("{\"id\":1,\"a\":[1,2]}\n{\"id\":2,\"a\":[3]}\n");
        assert_eq!(f.drift().findings(), 0);
        let empty = stats("not json at all\n");
        assert_eq!((empty.records, empty.drift().findings()), (0, 0));
    }

    /// The four things a round can do to a corpus: lose a field, invent one, change a kind, and
    /// leave a field some records no longer hold while it held them all before.
    #[test]
    fn two_corpora_differ_in_four_ways() {
        let before = stats(
            "{\"id\":1,\"answer\":\"a\",\"score\":1,\"tags\":[\"x\"],\"user\":{\"name\":\"n\"}}\n\
             {\"id\":2,\"answer\":\"b\",\"score\":2,\"tags\":[],\"user\":{\"name\":\"m\"}}\n\
             {\"id\":3,\"answer\":\"c\",\"score\":3,\"tags\":[\"y\"],\"user\":{\"name\":\"k\"}}\n",
        );
        let after = stats(
            "{\"id\":1,\"score\":\"1\",\"tags\":[\"x\"],\"user\":{\"name\":\"n\"}}\n\
             {\"id\":2,\"score\":2,\"user\":{\"name\":\"m\"}}\n\
             {\"id\":3,\"score\":3,\"tags\":[\"y\"],\"user\":{\"name\":\"k\"},\"explaintion\":\"z\"}\n",
        );
        let d = before.shape_diff(&after);
        assert_eq!(
            d.dropped,
            [(String::from("answer"), (3, 3))],
            "{:?}",
            d.dropped
        );
        assert_eq!(d.added, [(String::from("explaintion"), (1, 3))]);
        assert_eq!(
            d.kinds,
            [(
                String::from("score"),
                String::from("number"),
                String::from("string | number")
            )],
            "{:?}",
            d.kinds
        );
        assert_eq!(
            d.optional,
            [(String::from("tags"), (3, 3), (2, 3))],
            "{:?}",
            d.optional
        );
        assert_eq!(d.findings(), 4);
    }

    /// A corpus matched with its own shape says nothing, the same findings come back read the other
    /// way, and a file with no records at all is measured against the other one rather than skipped.
    #[test]
    fn a_shape_matched_with_itself_changes_nothing() {
        let f = stats("{\"id\":1,\"a\":1}\n{\"id\":2,\"a\":2}\n");
        assert_eq!(f.shape_diff(&f).findings(), 0);
        let g = stats("{\"id\":1,\"a\":\"x\"}\n{\"id\":2}\n");
        let d = f.shape_diff(&g);
        assert_eq!(
            (d.kinds.as_slice(), d.optional.as_slice()),
            (
                &[(
                    String::from("a"),
                    String::from("number"),
                    String::from("string")
                )][..],
                &[(String::from("a"), (2, 2), (1, 2))][..],
            ),
            "{:?} {:?}",
            d.kinds,
            d.optional
        );
        assert_eq!(g.shape_diff(&f).findings(), d.findings());
        let empty = stats("nothing here\n");
        assert_eq!(empty.shape_diff(&f).added.len(), 2);
        assert_eq!(empty.shape_diff(&f).findings(), 2);
        assert_eq!(empty.shape_diff(&empty).findings(), 0);
    }

    /// A field inside an object every record holds is missing in its own right; inside one some
    /// records lack, the object is the finding, and naming the field too would say it twice.
    #[test]
    fn a_nested_field_is_missing_only_when_its_parent_is_not() {
        let f = stats(
            "{\"id\":1,\"user\":{\"name\":\"a\",\"age\":3},\"o\":{\"x\":1}}\n\
             {\"id\":2,\"user\":{\"name\":\"b\"}}\n\
             {\"id\":3,\"user\":{\"name\":\"c\",\"age\":9},\"o\":{\"x\":2}}\n",
        );
        let d = f.drift();
        assert_eq!(
            d.missing,
            [(String::from("user.age"), 2), (String::from("o"), 2)],
            "{:?}",
            d.missing
        );
    }

    /// One record that lost its object lost the fields inside it as one finding, and the same field
    /// stopping being universal is named once rather than once per path under it.
    #[test]
    fn a_parent_names_the_fields_under_it() {
        let before = stats(
            "{\"id\":1,\"user\":{\"name\":\"a\",\"age\":3},\"meta\":{\"k\":1,\"v\":2}}\n\
             {\"id\":2,\"user\":{\"name\":\"b\",\"age\":4},\"meta\":{\"k\":3,\"v\":4}}\n",
        );
        let after = stats(
            "{\"id\":1,\"user\":{\"name\":\"a\",\"age\":3}}\n\
             {\"id\":2,\"user\":{\"name\":\"b\",\"age\":4}}\n",
        );
        let d = before.shape_diff(&after);
        assert_eq!(
            d.dropped,
            [(String::from("meta"), (2, 2))],
            "{:?}",
            d.dropped
        );
        assert_eq!(d.optional, [], "{:?}", d.optional);
        assert_eq!(d.findings(), 1);
        let sparse = stats("{\"id\":1}\n{\"id\":2,\"user\":{\"name\":\"b\",\"age\":4}}\n");
        let d = before.shape_diff(&sparse);
        assert_eq!(
            d.optional,
            [(String::from("user"), (2, 2), (1, 2))],
            "{:?}",
            d.optional
        );
        assert_eq!(
            d.dropped,
            [(String::from("meta"), (2, 2))],
            "{:?}",
            d.dropped
        );
        assert_eq!(d.findings(), 2);
    }
}
