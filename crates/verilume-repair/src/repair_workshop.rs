//! The shared machinery behind the JSON Lines and CSV repair workshop: target selection,
//! format detection, CSV dialect inference, safe in-place replacement, previews, and the
//! quarantine guards the command line and the window both answer to.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use sha2::{Digest as _, Sha256};

use crate::csv::{self, TableGuess};
use crate::decompress::{self, Packer, SpaceGuard};
use crate::encoding::{self, Detected};
use crate::file::{display_path, OpenMode, Source};
use crate::fix_journal::{self, Counts, Digest, Edit, FixEntry, Format, Quarantine};
use crate::index::LineIndex;
use crate::json_fix::FixOptions;
use crate::limits::Skips;
#[cfg(test)]
use crate::progress::NoopProgress;
use crate::progress::{Cancel, CancelFlag, Counter, Progress};
use crate::readback::{ProofCheck, ProofStatus};
use crate::save;
use crate::text::TextBuf;
use crate::witness::{Stale, Witness};
use crate::worker::human_bytes;

/// The data format a file name asks to be repaired as, or `None` for anything else.
pub fn format_of(path: &Path) -> Option<Format> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    match ext.as_str() {
        "jsonl" | "ndjson" => Some(Format::Jsonl),
        "csv" | "tsv" => Some(Format::Csv),
        _ => None,
    }
}

/// Whether a name is one of the temporary or backup files a save leaves beside a target.
pub fn is_temp_file(path: &Path) -> bool {
    crate::replace_files::ours(path)
}

/// The files a command reads: `positionals` with `*` and `?` expanded and `-r DIR` searched for
/// `--names` and cleared of `--except`, as the search commands do, with a file that came twice —
/// by its own name and by a pattern — kept once.
pub fn select_files(
    positionals: &[String],
    dir: Option<&str>,
    names: Option<&str>,
    except: Option<&str>,
    err: &mut dyn Write,
) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    let mut held = std::collections::HashSet::new();
    for one in expand_inputs(
        positionals,
        dir,
        names,
        except,
        crate::find_files::MAX_FILES,
        err,
    )? {
        let path = Path::new(&one);
        let same = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if held.insert(same) {
            out.push(path.to_path_buf());
        }
    }
    Ok(out)
}

/// The files of `positionals` (with `*` and `?` expanded, as Windows shells do not, and reaching
/// into folders — see [`expand_pattern`]) and of `-r DIR` limited to `--names` and cleared of
/// `--except`.
///
/// The leaving-out rule belongs to the walk and not to the spelling: a name written out in a
/// pattern was asked for by hand, while `-r DIR` stands for everything in a folder whether anyone
/// meant it or not. So `logs/**/*.log --except secret.log` reaches the file it names, and
/// `-r logs --names '*.log' --except secret.log` does not.
///
/// A rule that took nothing is said on stderr, because a folder whose name was typed one letter
/// wrong leaves the whole tree in the answer, and the answer looks like a folder that was skipped
/// by choice. The note is a warning rather than a refusal: a standing rule over a folder that
/// holds nothing of the kind is a rule kept for the day it is needed.
pub fn expand_inputs(
    positionals: &[String],
    dir: Option<&str>,
    names: Option<&str>,
    except: Option<&str>,
    max: usize,
    err: &mut dyn Write,
) -> Result<Vec<String>, String> {
    let cancel = CancelFlag::new();
    let mut out = Vec::new();
    for p in positionals {
        let path = Path::new(p);
        let named = path
            .iter()
            .any(|c| c.to_string_lossy().chars().any(|ch| ch == '*' || ch == '?'));
        if named && !path.exists() {
            let mut found = expand_pattern(path, &cancel, max).map_err(|e| format!("{p}: {e}"))?;
            if found.is_empty() {
                return Err(format!("no files match {p}"));
            }
            // The pattern reached as many names as the walk may carry, so the run works on a part
            // of the folder while looking as though it named the whole of it.
            if found.len() >= max {
                let _ = writeln!(
                    err,
                    "{p}: only the first {max} file names are taken, more may be left out"
                );
            }
            found.sort();
            out.extend(found.into_iter().map(|f| f.to_string_lossy().into_owned()));
        } else {
            out.push(p.clone());
        }
    }
    if let Some(d) = dir {
        let pats = names.map(crate::find_files::patterns).unwrap_or_default();
        let skip = except.map(crate::find_files::patterns).unwrap_or_default();
        let found =
            crate::find_files::list_files_upto(Path::new(d), &pats, &skip, true, &cancel, max)
                .map_err(|e| format!("{d}: {e}"))?;
        for (p, taken) in skip.iter().zip(&found.excluded) {
            if *taken == 0 {
                let _ = writeln!(err, "--except '{p}' took nothing away in {d}");
            }
        }
        if found.capped {
            let _ = writeln!(
                err,
                "{d}: only the first {max} file names are taken, more may be left out"
            );
        }
        let mut found = found.files;
        found.sort();
        out.extend(found.into_iter().map(|f| f.to_string_lossy().into_owned()));
    }
    Ok(out)
}

/// The files a name pattern reaches, folder by folder: `*` and `?` match within one name the way
/// the side bar's filter does, and `**` stands for any number of folders, hidden ones excepted as
/// a folder listing excepts them.
pub fn expand_pattern(path: &Path, cancel: &dyn Cancel, max: usize) -> io::Result<Vec<PathBuf>> {
    let parts: Vec<String> = path
        .iter()
        .map(|c| c.to_string_lossy().into_owned())
        .collect();
    let mut base = PathBuf::new();
    let mut rest = parts.as_slice();
    while let Some((head, tail)) = rest.split_first() {
        if head.contains(['*', '?']) {
            break;
        }
        base.push(head);
        rest = tail;
    }
    // The folder the pattern stands in has to be there: a name whose folder is missing is a mistake
    // worth hearing in the words the operating system uses, while a folder the pattern *reaches*
    // but cannot read is only a folder with nothing to give.
    let here = if base.as_os_str().is_empty() {
        Path::new(".")
    } else {
        &base
    };
    std::fs::read_dir(here)?;
    let mut out = Vec::new();
    walk(&mut out, here, rest, cancel, max);
    // The listing of the folder a bare pattern stands in has to start somewhere, and that starting
    // point is not part of any name: `L*.jsonl` gives `L1.jsonl`, the way the command was typed,
    // so the same file reached by two spellings is one file rather than two.
    for f in &mut out {
        let cut = f.strip_prefix(".").ok().map(PathBuf::from);
        if let Some(one) = cut {
            *f = one;
        }
    }
    out.sort();
    out.dedup();
    Ok(out)
}

/// The files under `dir` the remaining parts of a pattern name, with `**` taken as this folder
/// and every folder below it that is not hidden. `max` is how many names the whole walk may carry,
/// which is what its caller has to know in order to say when the answer came back short.
fn walk(out: &mut Vec<PathBuf>, dir: &Path, parts: &[String], cancel: &dyn Cancel, max: usize) {
    if cancel.is_cancelled() || out.len() >= max {
        return;
    }
    let Some((head, rest)) = parts.split_first() else {
        // Nothing left but what `**` asked for: every file below here, as a folder listing shows.
        let left = max - out.len();
        if let Ok(mut under) = crate::find_files::list_files_upto(dir, &[], &[], true, cancel, left)
        {
            out.append(&mut under.files);
        }
        return;
    };
    if head == "**" {
        walk(out, dir, rest, cancel, max);
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && !e.file_name().to_string_lossy().starts_with('.') {
                walk(out, &e.path(), parts, cancel, max);
            }
        }
        return;
    }
    let last = rest.is_empty();
    if !head.contains(['*', '?']) {
        // A folder named outright is entered even when it is hidden, because the pattern asked for
        // it by name rather than reaching past it.
        let next = dir.join(head);
        if last {
            if next.is_file() && out.len() < max {
                out.push(next);
            }
        } else {
            walk(out, &next, rest, cancel, max);
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let Ok(t) = e.file_type() else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        if !crate::find_files::wildcard(head, &name) {
            continue;
        }
        let next = e.path();
        if last {
            if t.is_file() && out.len() < max {
                out.push(next);
            }
        } else if t.is_dir() && (head.starts_with('.') || !name.starts_with('.')) {
            // A folder whose name begins with a dot is not one `*` reaches, which is what a shell
            // and the side bar's listing both do; `.*` or the folder's own name is how a person
            // asks.
            walk(out, &next, rest, cancel, max);
        }
    }
}

/// Overrides to CSV table detection, already parsed from their option spelling.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CsvOverrides {
    pub skip: Option<usize>,
    pub quote: Option<u8>,
    pub delimiter: Option<u8>,
    /// `Some(true)` for `--header`, `Some(false)` for `--no-header`.
    pub header: Option<bool>,
}

impl CsvOverrides {
    /// Parses the raw option values with the command line's exact refusals.
    pub fn parse(
        skip: Option<&str>,
        quote: Option<&str>,
        delimiter: Option<&str>,
        header: Option<bool>,
    ) -> Result<Self, String> {
        Ok(Self {
            skip: skip.map(parse_line_count).transpose()?,
            quote: quote.map(parse_quote).transpose()?,
            delimiter: delimiter.map(parse_delimiter).transpose()?,
            header,
        })
    }
}

/// Parses `--skip N`.
pub fn parse_line_count(n: &str) -> Result<usize, String> {
    n.parse().map_err(|_| format!("not a line count: {n}"))
}

/// Parses `--quote Q`.
pub fn parse_quote(q: &str) -> Result<u8, String> {
    if q.len() == 1 {
        Ok(q.as_bytes()[0])
    } else {
        Err(format!("the quote is one character, not {q}"))
    }
}

/// Parses `--delimiter D`.
pub fn parse_delimiter(d: &str) -> Result<u8, String> {
    match d {
        "tab" | "\\t" | "\t" => Ok(b'\t'),
        d if d.len() == 1 => Ok(d.as_bytes()[0]),
        d => Err(format!("the delimiter is one character or tab, not {d}")),
    }
}

/// The table in `buf`: its delimiter, the lines before it and whether it has a header, overridden
/// by the parsed options.
pub fn infer_table(
    buf: &TextBuf,
    file: &str,
    overrides: &CsvOverrides,
) -> Result<TableGuess, String> {
    let bom = buf.codec.bom_len as u64;
    let sample = buf
        .read(bom..buf.len().min(bom + 64 * 1024))
        .ok_or_else(|| "could not read the file".to_string())?;
    let preferred = if file.to_ascii_lowercase().ends_with(".tsv") {
        b'\t'
    } else {
        b','
    };
    let mut g = csv::detect_table(
        &buf.codec,
        &sample,
        bom + sample.len() as u64 == buf.len(),
        preferred,
        bom,
    );
    if let Some(n) = overrides.skip {
        let mut at = bom;
        for _ in 0..n {
            at = crate::filter::line_end_at(buf, at).unwrap_or(buf.len());
        }
        g.skip = n;
        g.dialect.start = if n == 0 { 0 } else { at };
    }
    if let Some(q) = overrides.quote {
        g.dialect.quote = q;
    }
    if let Some(d) = overrides.delimiter {
        g.dialect.delim = d;
    }
    if let Some(h) = overrides.header {
        g.header = h;
    }
    Ok(g)
}

/// The table in `buf` with the raw option spellings, as the command line's `--skip`, `--quote`,
/// `--delimiter`, `--header` and `--no-header` give them.
pub fn table_of(
    buf: &TextBuf,
    file: &str,
    skip: Option<&str>,
    quote: Option<&str>,
    delimiter: Option<&str>,
    header: Option<bool>,
) -> Result<TableGuess, String> {
    let overrides = CsvOverrides::parse(skip, quote, delimiter, header)?;
    infer_table(buf, file, &overrides)
}

/// Named after each input with `.bad.jsonl` added, inside the folder a batch quarantine names:
/// every input in the batch gets one sidecar, so two inputs with the same file name would collide
/// and a sidecar that would land on an input is refused.
pub fn batch_quarantine_paths(files: &[PathBuf], dir: &Path) -> Result<Vec<PathBuf>, String> {
    if dir.exists() && !dir.is_dir() {
        return Err(format!(
            "--quarantine-dir {} is not a folder",
            display_path(dir)
        ));
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(files.len());
    for path in files {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !seen.insert(name.to_lowercase()) {
            return Err(format!(
                "--quarantine-dir {}: two files would write {}.bad.jsonl; give them different names",
                display_path(dir),
                name
            ));
        }
        let q = dir.join(format!("{name}.bad.jsonl"));
        if files.iter().any(|f| crate::fsops::same_file(&q, f)) {
            return Err(format!(
                "--quarantine {} names the file being repaired",
                display_path(&q)
            ));
        }
        out.push(q);
    }
    Ok(out)
}

/// The refusal a read-only quarantine sidecar brings, which `--force` with `--in-place` answers.
pub fn quarantine_guard(path: &Path, force: bool) -> Option<String> {
    (!force && save::read_only(path)).then(|| {
        format!(
            concat!(
                "{} is marked read-only: --quarantine would replace it; ",
                "clear the mark, or use --force with --in-place"
            ),
            display_path(path)
        )
    })
}

/// The refusal a file's own read-only mark brings, which `--force` answers.
pub fn read_only_guard(path: &Path, force: bool) -> Option<String> {
    (!force && save::read_only(path)).then(|| {
        format!(
            "{} is marked read-only: --in-place would replace what the mark protects; clear the mark, or use --force",
            display_path(path)
        )
    })
}

/// How the file is no longer the one `was` was taken of, unless `--force` answered the question in
/// advance.
pub fn in_place_stale(was: Option<&Witness>, path: &Path, force: bool) -> Option<Stale> {
    if force {
        return None;
    }
    was?.stale(path)
}

/// Why writing over `path` now would throw away work this command never saw, in the words of the
/// error.
pub fn in_place_words(stale: Stale, path: &Path) -> String {
    let file = display_path(path);
    match stale {
        Stale::Replaced => format!(
            "{file} is not the file this command read: something replaced it since. --in-place would put this output where that file is; write it with -o OUT, or use --force"
        ),
        Stale::Appended { by } => format!(
            "{file} grew by {} while this command worked, as a log being written does. --in-place would drop what was appended; read it again, or use --force",
            human_bytes(by)
        ),
        Stale::Truncated { by } => format!(
            "{file} lost {} while this command worked (something cut it). --in-place would write the whole old text back over that; use --force",
            human_bytes(by)
        ),
        Stale::Rewritten => format!(
            "{file} changed while this command worked (another program wrote to it). --in-place would replace it with output built from the older bytes; use --force"
        ),
    }
}

/// Why writing over `path` would throw away work, followed by both witnesses' digests so a person
/// can tell what changed and keep a copy of either side.
pub fn in_place_drift_words(stale: Stale, path: &Path, was: &Witness) -> String {
    let current = Witness::at(path)
        .map(|now| now.digest())
        .unwrap_or_else(|| "unreadable".to_string());
    format!(
        "{} (drifted: witness {}, current {current})",
        in_place_words(stale, path),
        was.digest()
    )
}

/// A new repaired copy of `target` at `temp`, buffered and guarded by the volume it will fill.
pub fn repair_temp(temp: &Path, target: &Path) -> Result<SpaceGuard<BufWriter<File>>, String> {
    let file = save::create_temp(temp, target).map_err(|e| save::describe(&e, target))?;
    Ok(decompress::guarded(
        temp,
        BufWriter::with_capacity(8 << 20, file),
    ))
}

/// A new quarantine sidecar for `target` at `temp`, packed as `target`'s name asks and guarded by
/// the volume it will fill.
pub fn quarantine_temp(
    temp: &Path,
    target: &Path,
) -> Result<Packer<SpaceGuard<BufWriter<File>>>, String> {
    let file = save::create_temp(temp, target).map_err(|e| save::describe(&e, target))?;
    let packed = Packer::new(
        decompress::guarded(temp, BufWriter::with_capacity(1 << 20, file)),
        decompress::target_kind(target),
    );
    match packed {
        Ok(p) => Ok(p),
        Err(e) => {
            let _ = std::fs::remove_file(temp);
            Err(format!("{}: {e}", display_path(target)))
        }
    }
}

fn open_local(path: &Path) -> Result<TextBuf, String> {
    let src =
        Source::open(path, OpenMode::Auto).map_err(|e| format!("{}: {e}", display_path(path)))?;
    let n = src.len().min(1 << 20);
    let det: Detected =
        encoding::detect(&src.read(0..n).map_err(|e| e.to_string())?, n == src.len());
    let len = src.len();
    let mut buf = TextBuf::new(Arc::new(src), LineIndex::new(len), det.codec);
    buf.blocking = true;
    Ok(buf)
}

/// Opens a file for preview, unpacking a compressed input as the command line reads it. The
/// unpacked copy is returned so the caller removes it on every exit path.
fn open_preview(path: &Path, batch: bool) -> Result<(TextBuf, Option<PathBuf>), String> {
    if batch && decompress::detect(path).is_some() {
        return Err(format!(
            "{}: a compressed file cannot be rewritten in place; give -o OUT",
            display_path(path)
        ));
    }
    let unpacked = match decompress::detect(path) {
        Some(kind) => Some(
            decompress::unpack(path, kind, &CancelFlag::new(), &Counter::default())
                .map_err(|e| format!("{}: {e}", display_path(path)))?
                .ok_or_else(|| "cancelled".to_string())?,
        ),
        None => None,
    };
    let path = unpacked.as_deref().unwrap_or(path);
    let src =
        Source::open(path, OpenMode::Auto).map_err(|e| format!("{}: {e}", display_path(path)))?;
    let n = src.len().min(1 << 20);
    let det: Detected =
        encoding::detect(&src.read(0..n).map_err(|e| e.to_string())?, n == src.len());
    let len = src.len();
    let mut buf = TextBuf::new(Arc::new(src), LineIndex::new(len), det.codec);
    buf.blocking = true;
    Ok((buf, unpacked))
}

/// What repairing one JSON Lines file in place did: its report and whether the file's bytes changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsonlOutcome {
    pub report: crate::json_fix::FixReport,
    pub changed: bool,
}

struct InPlaceJournal<'a> {
    journal: &'a Path,
    file: String,
    quarantine: Option<String>,
    before: Digest,
}

fn prepare_in_place_journal<'a>(
    path: &Path,
    quarantine: Option<&Path>,
    journal: Option<&'a Path>,
) -> Result<Option<InPlaceJournal<'a>>, String> {
    let Some(journal) = journal else {
        return Ok(None);
    };
    if same_path(path, journal) {
        return Err(format!(
            "{}: the journal is one of the files being repaired",
            display_path(journal)
        ));
    }
    if let Some(q) = quarantine {
        if same_path(q, journal) {
            return Err(format!(
                "{}: the quarantine sidecar would replace the journal",
                display_path(q)
            ));
        }
    }
    let file = fix_journal::relative_path(path, journal)?;
    let quarantine_rel = match quarantine {
        Some(q) => Some(fix_journal::relative_path(q, journal)?),
        None => None,
    };
    let before = fix_journal::digest_file(path)?;
    Ok(Some(InPlaceJournal {
        journal,
        file,
        quarantine: quarantine_rel,
        before,
    }))
}

fn append_in_place_fix(
    plan: &InPlaceJournal<'_>,
    format: Format,
    after: Digest,
    counts: Counts,
    edits: Vec<Edit>,
    q_digest: Option<Digest>,
) -> Result<(), String> {
    let quarantine = match q_digest {
        Some(digest) => Some(Quarantine {
            file: plan.quarantine.clone().ok_or_else(|| {
                format!(
                    "{}: the journal needs a relative sidecar path",
                    display_path(plan.journal)
                )
            })?,
            bytes: digest.bytes,
            sha256: digest.sha256,
        }),
        None => None,
    };
    let mark = crate::attribution::mark(Some(true));
    let entry = FixEntry {
        at: now_ms(),
        format,
        file: plan.file.clone(),
        before: plan.before.clone(),
        after,
        counts,
        edits,
        quarantine,
        origin: mark.origin,
        actor: mark.actor,
        confirmed: mark.confirmed,
    };
    fix_journal::append_fix(plan.journal, &entry)
        .map_err(|e| format!("{}: {e}", display_path(plan.journal)))
}

fn remove_in_place_temps(temp: &Path, q_temp: Option<&Path>) {
    let _ = std::fs::remove_file(temp);
    if let Some(qt) = q_temp {
        let _ = std::fs::remove_file(qt);
    }
}

/// Repairs one JSON Lines file in place through a temporary copy beside it, with the same guards
/// a save uses: a read-only file and a file another program wrote while the run worked are left
/// alone unless `force` says otherwise. A file with nothing to fix is not rewritten and keeps its
/// date. With `journal`, the applied round is appended to that journal before any replacement.
#[allow(clippy::too_many_arguments)]
pub fn jsonl_in_place(
    path: &Path,
    backup: bool,
    force: bool,
    quarantine: Option<&Path>,
    journal: Option<&Path>,
    options: FixOptions,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> Result<JsonlOutcome, String> {
    if decompress::detect(path).is_some() {
        return Err(format!(
            "{}: a compressed file cannot be rewritten in place; give -o OUT",
            display_path(path)
        ));
    }
    if let Some(m) = read_only_guard(path, force) {
        return Err(m);
    }
    let buf = open_local(path)?;
    if buf.codec.enc != encoding::Encoding::Utf8 {
        return Err(format!(
            "{}: fixing JSON Lines needs a UTF-8 file (it is {})",
            display_path(path),
            buf.codec.enc.name()
        ));
    }
    let q_target = quarantine;
    if let Some(q) = q_target {
        if let Some(m) = quarantine_guard(q, force) {
            return Err(m);
        }
    }
    let plan = prepare_in_place_journal(path, quarantine, journal)?;
    let was = Witness::at(path);
    let temp = save::temp_path_for(path);
    let q_temp = q_target.map(save::temp_path_for);
    let mut edits: Vec<Edit> = Vec::new();
    let journal_mode = plan.is_some();
    let written = (|| -> Result<crate::json_fix::FixReport, String> {
        let mut w = repair_temp(&temp, path)?;
        let mut qw = match (q_target, q_temp.as_deref()) {
            (Some(q), Some(qt)) => Some(quarantine_temp(qt, q)?),
            _ => None,
        };
        let r = if journal_mode {
            let mut observer = |edit: Edit| edits.push(edit);
            match qw.as_mut() {
                Some(qw) => crate::json_fix::fix_lines_with_quarantine_observed(
                    &buf,
                    &mut w,
                    qw,
                    options,
                    cancel,
                    progress,
                    &mut observer,
                )
                .map_err(|e| format!("{}: {e}", display_path(path)))?
                .ok_or_else(|| format!("{}: cancelled", display_path(path)))?,
                None => crate::json_fix::fix_lines_observed(
                    &buf,
                    &mut w,
                    options,
                    cancel,
                    progress,
                    &mut observer,
                )
                .map_err(|e| format!("{}: {e}", display_path(path)))?
                .ok_or_else(|| format!("{}: cancelled", display_path(path)))?,
            }
        } else {
            match qw.as_mut() {
                Some(qw) => crate::json_fix::fix_lines_with_quarantine(
                    &buf, &mut w, qw, options, cancel, progress,
                )
                .map_err(|e| format!("{}: {e}", display_path(path)))?
                .ok_or_else(|| format!("{}: cancelled", display_path(path)))?,
                None => crate::json_fix::fix_lines(&buf, &mut w, options, cancel, progress)
                    .map_err(|e| format!("{}: {e}", display_path(path)))?
                    .ok_or_else(|| format!("{}: cancelled", display_path(path)))?,
            }
        };
        w.flush()
            .map_err(|e| format!("{}: {e}", display_path(path)))?;
        w.inner()
            .get_ref()
            .sync_all()
            .map_err(|e| format!("{}: {e}", display_path(path)))?;
        if let (Some(q), Some(qw)) = (q_target, qw) {
            let mut done = qw.finish().map_err(|e| e.to_string())?;
            done.flush()
                .map_err(|e| format!("{}: {e}", display_path(q)))?;
            done.inner()
                .get_ref()
                .sync_all()
                .map_err(|e| format!("{}: {e}", display_path(q)))?;
        }
        Ok(r)
    })();
    let mut r = match written {
        Ok(r) => r,
        Err(e) => {
            remove_in_place_temps(&temp, q_temp.as_deref());
            return Err(e);
        }
    };
    let changed = r.fixes.total() > 0 || (q_target.is_some() && r.unrepaired > 0);
    if changed {
        let pre = r.proof_on_disk(&temp);
        if !pre.agrees() {
            remove_in_place_temps(&temp, q_temp.as_deref());
            return Err(format!(
                "{}: write did not read back as intended: {}",
                display_path(path),
                pre.words()
            ));
        }
    }
    // The handle the old text was read through goes before its place is taken: on Windows the swap
    // refuses to work while a process still holds the file open.
    drop(buf);
    if changed || q_target.is_some() {
        if let Some(stale) = in_place_stale(was.as_ref(), path, force) {
            remove_in_place_temps(&temp, q_temp.as_deref());
            return Err(match was.as_ref() {
                Some(w) => in_place_drift_words(stale, path, w),
                None => in_place_words(stale, path),
            });
        }
    }
    if let Some(plan) = plan.as_ref() {
        let after = match fix_journal::digest_file(&temp) {
            Ok(digest) => digest,
            Err(e) => {
                remove_in_place_temps(&temp, q_temp.as_deref());
                return Err(format!("{}: {e}", display_path(path)));
            }
        };
        if changed {
            let q_digest = match q_target {
                Some(q) if r.unrepaired > 0 => {
                    let qt = q_temp.as_deref().expect("quarantine has a temporary path");
                    match fix_journal::digest_file(qt) {
                        Ok(digest) => Some(digest),
                        Err(e) => {
                            remove_in_place_temps(&temp, q_temp.as_deref());
                            return Err(format!("{}: {e}", display_path(q)));
                        }
                    }
                }
                _ => None,
            };
            let counts = Counts {
                records: r.lines,
                repaired: r.repaired,
                unrepaired: r.unrepaired,
            };
            if let Err(e) = append_in_place_fix(plan, Format::Jsonl, after, counts, edits, q_digest)
            {
                remove_in_place_temps(&temp, q_temp.as_deref());
                return Err(e);
            }
        }
    }
    if changed {
        let write_sidecar = !journal_mode || (q_target.is_some() && r.unrepaired > 0);
        if write_sidecar {
            if let (Some(q), Some(qt)) = (q_target, &q_temp) {
                save::finalize(qt, q, false)?;
            }
        } else if let Some(qt) = &q_temp {
            let _ = std::fs::remove_file(qt);
        }
        save::finalize(&temp, path, backup)?;
        r.apply_proof(path);
    } else {
        let _ = std::fs::remove_file(&temp);
        if journal_mode {
            if let Some(qt) = &q_temp {
                let _ = std::fs::remove_file(qt);
            }
        } else if let (Some(q), Some(qt)) = (q_target, &q_temp) {
            save::finalize(qt, q, false)?;
        }
    }
    Ok(JsonlOutcome { report: r, changed })
}

/// What repairing one JSON Lines file would do, without writing anything. In a batch a compressed
/// file is refused as in-place repair refuses it, because that is what the run would meet.
pub fn jsonl_preview(
    path: &Path,
    batch: bool,
    options: FixOptions,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> Result<crate::json_fix::FixReport, String> {
    let (buf, temp) = open_preview(path, batch)?;
    let result = (|| -> Result<crate::json_fix::FixReport, String> {
        if buf.codec.enc != encoding::Encoding::Utf8 {
            return Err(if batch {
                format!(
                    "{}: fixing JSON Lines needs a UTF-8 file (it is {})",
                    display_path(path),
                    buf.codec.enc.name()
                )
            } else {
                format!(
                    "fixing JSON Lines needs a UTF-8 file ({} is {})",
                    display_path(path),
                    buf.codec.enc.name()
                )
            });
        }
        crate::json_fix::fix_lines(&buf, &mut io::sink(), options, cancel, progress)
            .map_err(|e| format!("{}: {e}", display_path(path)))?
            .ok_or_else(|| format!("{}: cancelled", display_path(path)))
    })();
    if let Some(t) = temp {
        decompress::remove_temp(&t);
    }
    result
}

/// What repairing one CSV file in place did: its report and whether the file's bytes changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CsvOutcome {
    pub report: crate::csv_fix::FixReport,
    pub changed: bool,
}

/// Repairs one CSV file in place through a temporary copy beside it, with the same guards a save
/// uses: a read-only file and a file another program wrote while the run worked are left alone
/// unless `force` says otherwise. With `journal`, the applied round is appended before any
/// replacement.
#[allow(clippy::too_many_arguments)]
pub fn csv_in_place(
    path: &Path,
    overrides: &CsvOverrides,
    backup: bool,
    force: bool,
    quarantine: Option<&Path>,
    journal: Option<&Path>,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> Result<CsvOutcome, String> {
    if decompress::detect(path).is_some() {
        return Err(format!(
            "{}: a compressed file cannot be rewritten in place; give -o OUT",
            display_path(path)
        ));
    }
    if let Some(m) = read_only_guard(path, force) {
        return Err(m);
    }
    let buf = open_local(path)?;
    let g = infer_table(&buf, &display_path(path), overrides)?;
    let q_target = quarantine;
    if let Some(q) = q_target {
        if let Some(m) = quarantine_guard(q, force) {
            return Err(m);
        }
    }
    let plan = prepare_in_place_journal(path, quarantine, journal)?;
    let was = Witness::at(path);
    let temp = save::temp_path_for(path);
    let q_temp = q_target.map(save::temp_path_for);
    let mut edits: Vec<Edit> = Vec::new();
    let journal_mode = plan.is_some();
    let written = (|| -> Result<crate::csv_fix::FixReport, String> {
        let mut w = repair_temp(&temp, path)?;
        let mut qw = match (q_target, q_temp.as_deref()) {
            (Some(q), Some(qt)) => Some(quarantine_temp(qt, q)?),
            _ => None,
        };
        let r = if journal_mode {
            let mut observer = |edit: Edit| edits.push(edit);
            match qw.as_mut() {
                Some(qw) => crate::csv_fix::fix_to_with_quarantine_observed(
                    &buf,
                    g.dialect,
                    g.header,
                    &mut w,
                    qw,
                    cancel,
                    progress,
                    &mut observer,
                )
                .map_err(|e| format!("{}: {e}", display_path(path)))?
                .ok_or_else(|| format!("{}: cancelled", display_path(path)))?,
                None => crate::csv_fix::fix_to_observed(
                    &buf,
                    g.dialect,
                    g.header,
                    &mut w,
                    cancel,
                    progress,
                    &mut observer,
                )
                .map_err(|e| format!("{}: {e}", display_path(path)))?
                .ok_or_else(|| format!("{}: cancelled", display_path(path)))?,
            }
        } else {
            match qw.as_mut() {
                Some(qw) => crate::csv_fix::fix_to_with_quarantine(
                    &buf, g.dialect, g.header, &mut w, qw, cancel, progress,
                )
                .map_err(|e| format!("{}: {e}", display_path(path)))?
                .ok_or_else(|| format!("{}: cancelled", display_path(path)))?,
                None => crate::csv_fix::fix_to(&buf, g.dialect, g.header, &mut w, cancel, progress)
                    .map_err(|e| format!("{}: {e}", display_path(path)))?
                    .ok_or_else(|| format!("{}: cancelled", display_path(path)))?,
            }
        };
        w.flush()
            .map_err(|e| format!("{}: {e}", display_path(path)))?;
        w.inner()
            .get_ref()
            .sync_all()
            .map_err(|e| format!("{}: {e}", display_path(path)))?;
        if let (Some(q), Some(qw)) = (q_target, qw) {
            let mut done = qw.finish().map_err(|e| e.to_string())?;
            done.flush()
                .map_err(|e| format!("{}: {e}", display_path(q)))?;
            done.inner()
                .get_ref()
                .sync_all()
                .map_err(|e| format!("{}: {e}", display_path(q)))?;
        }
        Ok(r)
    })();
    let mut r = match written {
        Ok(r) => r,
        Err(e) => {
            remove_in_place_temps(&temp, q_temp.as_deref());
            return Err(e);
        }
    };
    let changed = r.repaired > 0 || (q_target.is_some() && r.unrepaired > 0);
    if changed {
        let pre = r.proof_on_disk(&temp);
        if !pre.agrees() {
            remove_in_place_temps(&temp, q_temp.as_deref());
            return Err(format!(
                "{}: write did not read back as intended: {}",
                display_path(path),
                pre.words()
            ));
        }
    }
    drop(buf);
    if changed || q_target.is_some() {
        if let Some(stale) = in_place_stale(was.as_ref(), path, force) {
            remove_in_place_temps(&temp, q_temp.as_deref());
            return Err(match was.as_ref() {
                Some(w) => in_place_drift_words(stale, path, w),
                None => in_place_words(stale, path),
            });
        }
    }
    if let Some(plan) = plan.as_ref() {
        let after = match fix_journal::digest_file(&temp) {
            Ok(digest) => digest,
            Err(e) => {
                remove_in_place_temps(&temp, q_temp.as_deref());
                return Err(format!("{}: {e}", display_path(path)));
            }
        };
        if changed {
            let q_digest = match q_target {
                Some(q) if r.unrepaired > 0 => {
                    let qt = q_temp.as_deref().expect("quarantine has a temporary path");
                    match fix_journal::digest_file(qt) {
                        Ok(digest) => Some(digest),
                        Err(e) => {
                            remove_in_place_temps(&temp, q_temp.as_deref());
                            return Err(format!("{}: {e}", display_path(q)));
                        }
                    }
                }
                _ => None,
            };
            let counts = Counts {
                records: r.records,
                repaired: r.repaired,
                unrepaired: r.unrepaired,
            };
            if let Err(e) = append_in_place_fix(plan, Format::Csv, after, counts, edits, q_digest) {
                remove_in_place_temps(&temp, q_temp.as_deref());
                return Err(e);
            }
        }
    }
    if changed {
        let write_sidecar = !journal_mode || (q_target.is_some() && r.unrepaired > 0);
        if write_sidecar {
            if let (Some(q), Some(qt)) = (q_target, &q_temp) {
                save::finalize(qt, q, false)?;
            }
        } else if let Some(qt) = &q_temp {
            let _ = std::fs::remove_file(qt);
        }
        save::finalize(&temp, path, backup)?;
        r.apply_proof(path);
    } else {
        let _ = std::fs::remove_file(&temp);
        if journal_mode {
            if let Some(qt) = &q_temp {
                let _ = std::fs::remove_file(qt);
            }
        } else if let (Some(q), Some(qt)) = (q_target, &q_temp) {
            save::finalize(qt, q, false)?;
        }
    }
    Ok(CsvOutcome { report: r, changed })
}

/// What repairing one CSV file would do, without writing anything. In a batch a compressed file
/// is refused as in-place repair refuses it, because that is what the run would meet.
pub fn csv_preview(
    path: &Path,
    overrides: &CsvOverrides,
    batch: bool,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> Result<crate::csv_fix::FixReport, String> {
    let (buf, temp) = open_preview(path, batch)?;
    let result = (|| -> Result<crate::csv_fix::FixReport, String> {
        let g = infer_table(&buf, &display_path(path), overrides)?;
        crate::csv_fix::fix_to(&buf, g.dialect, g.header, &mut io::sink(), cancel, progress)
            .map_err(|e| format!("{}: {e}", display_path(path)))?
            .ok_or_else(|| format!("{}: cancelled", display_path(path)))
    })();
    if let Some(t) = temp {
        decompress::remove_temp(&t);
    }
    result
}

/// One file the workshop can repair, with its quarantine layout relative to the chosen folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    pub format: Format,
    pub layout: PathBuf,
}

/// The targets a scan chose, and how many files it left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Discovery {
    pub targets: Vec<Target>,
    pub skipped: u64,
}

/// How a scan walks its inputs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ScanOptions {
    pub recursive: bool,
    pub names: Option<String>,
    pub except: Option<String>,
    pub quarantine_dir: Option<PathBuf>,
    pub journal: Option<PathBuf>,
}

/// What the workshop did, or would do, to one target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowStatus {
    Changed,
    WouldChange,
    Clean,
    Refused,
    Cancelled,
}

/// One target's outcome in a workshop run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: PathBuf,
    pub status: RowStatus,
    pub counts: Counts,
    /// What reading the target back said about this row's write: not checked for a preview, a
    /// clean file or a refusal; confirmed, unconfirmed or drifted for a write.
    pub confirmation: ProofStatus,
    pub reason: String,
    pub journal: Option<PathBuf>,
    pub quarantine: Option<PathBuf>,
    /// Work left out by a stage's own limit while this target was checked.
    pub skips: Skips,
}

/// Counts over a whole workshop run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub scanned: u64,
    pub changed: u64,
    pub clean: u64,
    pub refused: u64,
    pub cancelled: u64,
    pub skipped: u64,
    pub records: u64,
    pub repaired: u64,
    pub unrepaired: u64,
    /// Rows whose written bytes read back as intended.
    pub confirmed: u64,
    /// Rows whose written bytes did not read back as intended.
    pub unconfirmed: u64,
    /// Rows refused because the target changed between being read and being written.
    pub drifted: u64,
}

/// The result of previewing or applying a workshop run.
///
/// ```
/// use std::fs;
/// use verilume_repair::{repair, CancelFlag, Mode, Repair};
///
/// let dir = tempfile::tempdir().unwrap();
/// let file = dir.path().join("data.jsonl");
/// fs::write(&file, "{\"a\":1,}\n").unwrap();
/// let report = repair(
///     &Repair {
///         inputs: vec![file],
///         mode: Mode::Apply,
///         ..Repair::default()
///     },
///     &CancelFlag::new(),
/// )
/// .unwrap();
/// assert_eq!(report.totals().repaired, 1);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkshopReport {
    pub preview: bool,
    pub rows: Vec<Row>,
    pub skipped: u64,
}

impl WorkshopReport {
    pub fn totals(&self) -> Totals {
        let mut totals = Totals {
            skipped: self.skipped,
            ..Totals::default()
        };
        for row in &self.rows {
            totals.scanned += 1;
            match row.status {
                RowStatus::Changed => match row.confirmation {
                    ProofStatus::Confirmed => {
                        totals.changed += 1;
                        totals.confirmed += 1;
                        totals.records += row.counts.records;
                        totals.repaired += row.counts.repaired;
                        totals.unrepaired += row.counts.unrepaired;
                    }
                    ProofStatus::Unconfirmed => totals.unconfirmed += 1,
                    ProofStatus::Drifted => totals.drifted += 1,
                    ProofStatus::NotChecked => totals.changed += 1,
                },
                RowStatus::WouldChange => {
                    totals.changed += 1;
                    totals.records += row.counts.records;
                    totals.repaired += row.counts.repaired;
                    totals.unrepaired += row.counts.unrepaired;
                }
                RowStatus::Clean => {
                    totals.clean += 1;
                    totals.records += row.counts.records;
                    totals.repaired += row.counts.repaired;
                    totals.unrepaired += row.counts.unrepaired;
                }
                RowStatus::Refused => {
                    totals.refused += 1;
                    if row.confirmation == ProofStatus::Drifted {
                        totals.drifted += 1;
                    }
                }
                RowStatus::Cancelled => totals.cancelled += 1,
            }
        }
        totals
    }

    pub fn cancelled(&self) -> bool {
        self.rows
            .iter()
            .any(|row| row.status == RowStatus::Cancelled)
    }
}

/// Choices shared by preview and apply.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkshopOptions {
    pub jsonl: FixOptions,
    pub csv: CsvOverrides,
    pub quarantine_dir: Option<PathBuf>,
    pub journal: Option<PathBuf>,
    pub force: bool,
    pub backup: bool,
}

fn zero_counts() -> Counts {
    Counts {
        records: 0,
        repaired: 0,
        unrepaired: 0,
    }
}

fn refused_row(path: &Path, reason: String) -> Row {
    Row {
        path: path.to_path_buf(),
        status: RowStatus::Refused,
        counts: zero_counts(),
        confirmation: ProofStatus::NotChecked,
        reason,
        journal: None,
        quarantine: None,
        skips: Skips::new(),
    }
}

fn cancelled_row(path: &Path) -> Row {
    Row {
        path: path.to_path_buf(),
        status: RowStatus::Cancelled,
        counts: zero_counts(),
        confirmation: ProofStatus::NotChecked,
        reason: String::new(),
        journal: None,
        quarantine: None,
        skips: Skips::new(),
    }
}

fn lexical_abs(path: &Path) -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_default();
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let mut out = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn file_key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| lexical_abs(path))
}

pub fn same_path(a: &Path, b: &Path) -> bool {
    lexical_abs(a) == lexical_abs(b) || crate::fsops::same_file(a, b)
}

fn is_under(path: &Path, dir: &Path) -> bool {
    lexical_abs(path).starts_with(lexical_abs(dir))
}

fn name_matches(patterns: &[String], name: &str) -> bool {
    patterns
        .iter()
        .any(|pattern| crate::find_files::wildcard(pattern, name))
}

#[allow(clippy::too_many_arguments)]
fn collect_folder(
    root: &Path,
    recursive: bool,
    names: &[String],
    except: &[String],
    quarantine_dir: Option<&Path>,
    journal: Option<&Path>,
    out: &mut Vec<PathBuf>,
    skipped: &mut u64,
) -> Result<(), String> {
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let listing =
            std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", display_path(&dir)))?;
        let mut entries: Vec<_> = listing.flatten().collect();
        entries.sort_by_key(|entry| entry.file_name());
        for entry in entries {
            let path = entry.path();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if kind.is_dir() {
                if !recursive || name.starts_with('.') {
                    continue;
                }
                if quarantine_dir.is_some_and(|dir| is_under(&path, dir)) {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            if quarantine_dir.is_some_and(|dir| is_under(&path, dir)) {
                continue;
            }
            if journal.is_some_and(|file| same_path(&path, file)) {
                *skipped += 1;
                continue;
            }
            if is_temp_file(&path) {
                *skipped += 1;
                continue;
            }
            if !names.is_empty() && !name_matches(names, &name) {
                *skipped += 1;
                continue;
            }
            if name_matches(except, &name) {
                *skipped += 1;
                continue;
            }
            if format_of(&path).is_none() {
                *skipped += 1;
                continue;
            }
            out.push(path);
        }
    }
    Ok(())
}

/// Finds the JSON Lines and CSV files among `inputs`, leaving out quarantine trees, the journal
/// itself, temporary saves, unsupported names, and anything the folder rules exclude.
pub fn discover(inputs: &[PathBuf], options: &ScanOptions) -> Result<Discovery, String> {
    let names = options
        .names
        .as_deref()
        .map(crate::find_files::patterns)
        .unwrap_or_default();
    let except = options
        .except
        .as_deref()
        .map(crate::find_files::patterns)
        .unwrap_or_default();
    let mut targets = Vec::new();
    let mut skipped = 0u64;
    let mut seen = HashSet::new();
    for input in inputs {
        let meta = std::fs::metadata(input);
        if meta.as_ref().is_ok_and(|meta| meta.is_dir()) {
            let mut found = Vec::new();
            let mut folder_skipped = 0u64;
            collect_folder(
                input,
                options.recursive,
                &names,
                &except,
                options.quarantine_dir.as_deref(),
                options.journal.as_deref(),
                &mut found,
                &mut folder_skipped,
            )?;
            if found.is_empty() {
                return Err(format!(
                    "{}: no JSON Lines or CSV files to repair",
                    display_path(input)
                ));
            }
            skipped += folder_skipped;
            for path in found {
                let Some(format) = format_of(&path) else {
                    continue;
                };
                let layout = path
                    .strip_prefix(input)
                    .map(PathBuf::from)
                    .unwrap_or_else(|_| PathBuf::from(path.file_name().unwrap_or_default()));
                let key = file_key(&path);
                if seen.insert(key) {
                    targets.push(Target {
                        path,
                        format,
                        layout,
                    });
                }
            }
            continue;
        }
        if options
            .journal
            .as_deref()
            .is_some_and(|journal| same_path(input, journal))
            || is_temp_file(input)
            || options
                .quarantine_dir
                .as_deref()
                .is_some_and(|dir| is_under(input, dir))
        {
            skipped += 1;
            continue;
        }
        let Some(format) = format_of(input) else {
            skipped += 1;
            continue;
        };
        let Some(layout) = input.file_name().map(PathBuf::from) else {
            skipped += 1;
            continue;
        };
        let key = file_key(input);
        if seen.insert(key) {
            targets.push(Target {
                path: input.clone(),
                format,
                layout,
            });
        }
    }
    if targets.is_empty() {
        return Err("no JSON Lines or CSV files were chosen to repair".into());
    }
    targets.sort_by_key(|a| lexical_abs(&a.path));
    if let Some(dir) = options.quarantine_dir.as_deref() {
        plan_quarantine(&targets, dir, options.journal.as_deref())?;
    }
    if let Some(journal) = options.journal.as_deref() {
        if targets
            .iter()
            .any(|target| same_path(&target.path, journal))
        {
            return Err(format!(
                "{}: the journal is one of the files being repaired",
                display_path(journal)
            ));
        }
    }
    Ok(Discovery { targets, skipped })
}

/// The quarantine sidecar each target would write under `dir`, preserving the target's relative
/// layout. Duplicate layouts, collisions with a target, and collisions with the journal are
/// refused before anything is written.
pub fn plan_quarantine(
    targets: &[Target],
    dir: &Path,
    journal: Option<&Path>,
) -> Result<Vec<PathBuf>, String> {
    match std::fs::metadata(dir) {
        Ok(meta) if !meta.is_dir() => {
            return Err(format!(
                "{}: quarantine path is not a folder",
                display_path(dir)
            ));
        }
        Err(e) if e.kind() != io::ErrorKind::NotFound => {
            return Err(format!("{}: {e}", display_path(dir)));
        }
        _ => {}
    }
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(targets.len());
    for target in targets {
        let rel = target.layout.to_str().ok_or_else(|| {
            format!(
                "{}: the quarantine layout is not valid UTF-8",
                display_path(&target.layout)
            )
        })?;
        fix_journal::validate_relative(rel)?;
        let key = rel.replace('\\', "/").to_ascii_lowercase();
        let sidecar = dir.join(&target.layout);
        if !seen.insert(key) {
            return Err(format!(
                "quarantine {}: two files would write {}; give them different names",
                display_path(dir),
                display_path(&sidecar)
            ));
        }
        if targets
            .iter()
            .any(|candidate| same_path(&sidecar, &candidate.path))
        {
            return Err(format!(
                "quarantine {} names the file being repaired",
                display_path(&sidecar)
            ));
        }
        if let Some(journal) = journal {
            if same_path(&sidecar, journal) {
                return Err(format!(
                    "{}: the quarantine sidecar would replace the journal",
                    display_path(&sidecar)
                ));
            }
        }
        out.push(sidecar);
    }
    Ok(out)
}

fn existing_sidecar_refusal(path: &Path, force: bool) -> Option<String> {
    match std::fs::metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => Some(format!("{}: {e}", display_path(path))),
        Ok(meta) if !meta.is_file() => Some(format!(
            "{}: quarantine sidecar is not a regular file",
            display_path(path)
        )),
        Ok(_) if !force => Some(format!(
            "{}: quarantine sidecar already exists; use --force to replace it",
            display_path(path)
        )),
        Ok(_) => quarantine_guard(path, force),
    }
}

fn check_journal_plan(
    targets: &[Target],
    options: &WorkshopOptions,
) -> Result<Option<Vec<PathBuf>>, String> {
    let sidecars = match options.quarantine_dir.as_deref() {
        Some(dir) => Some(plan_quarantine(targets, dir, options.journal.as_deref())?),
        None => None,
    };
    if let Some(journal) = options.journal.as_deref() {
        if targets
            .iter()
            .any(|target| same_path(&target.path, journal))
        {
            return Err(format!(
                "{}: the journal is one of the files being repaired",
                display_path(journal)
            ));
        }
    }
    Ok(sidecars)
}

fn preview_target(
    target: &Target,
    options: &WorkshopOptions,
    sidecar: Option<&Path>,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> Row {
    let path = &target.path;
    let (buf, temp) = match open_preview(path, true) {
        Ok(value) => value,
        Err(e) => return refused_row(path, e),
    };
    let mut edits: Vec<Edit> = Vec::new();
    let row = (|| -> Row {
        if target.format == Format::Jsonl && buf.codec.enc != encoding::Encoding::Utf8 {
            return refused_row(
                path,
                format!(
                    "{}: fixing JSON Lines needs a UTF-8 file (it is {})",
                    display_path(path),
                    buf.codec.enc.name()
                ),
            );
        }
        let dialect = if target.format == Format::Csv {
            match infer_table(&buf, &display_path(path), &options.csv) {
                Ok(table) => Some(table),
                Err(e) => return refused_row(path, e),
            }
        } else {
            None
        };
        enum PreviewReport {
            Jsonl(Box<crate::json_fix::FixReport>),
            Csv(crate::csv_fix::FixReport),
        }
        let mut out = io::sink();
        let mut quarantine = io::sink();
        let mut observer = |edit: Edit| edits.push(edit);
        let run: io::Result<Option<PreviewReport>> = match target.format {
            Format::Jsonl => {
                let result = if sidecar.is_some() {
                    crate::json_fix::fix_lines_with_quarantine_observed(
                        &buf,
                        &mut out,
                        &mut quarantine,
                        options.jsonl,
                        cancel,
                        progress,
                        &mut observer,
                    )
                } else {
                    crate::json_fix::fix_lines_observed(
                        &buf,
                        &mut out,
                        options.jsonl,
                        cancel,
                        progress,
                        &mut observer,
                    )
                };
                result.map(|value| value.map(|report| PreviewReport::Jsonl(Box::new(report))))
            }
            Format::Csv => {
                let table = dialect.as_ref().expect("csv table inferred");
                let result = if sidecar.is_some() {
                    crate::csv_fix::fix_to_with_quarantine_observed(
                        &buf,
                        table.dialect,
                        table.header,
                        &mut out,
                        &mut quarantine,
                        cancel,
                        progress,
                        &mut observer,
                    )
                } else {
                    crate::csv_fix::fix_to_observed(
                        &buf,
                        table.dialect,
                        table.header,
                        &mut out,
                        cancel,
                        progress,
                        &mut observer,
                    )
                };
                result.map(|value| value.map(PreviewReport::Csv))
            }
        };
        drop(observer);
        let report = match run {
            Err(e) => return refused_row(path, format!("{}: {e}", display_path(path))),
            Ok(None) => return cancelled_row(path),
            Ok(Some(report)) => report,
        };
        if cancel.is_cancelled() {
            return cancelled_row(path);
        }
        let (counts, summary, skips) = match report {
            PreviewReport::Jsonl(report) => (
                Counts {
                    records: report.lines,
                    repaired: report.repaired,
                    unrepaired: report.unrepaired,
                },
                report.summary(),
                report.skips(),
            ),
            PreviewReport::Csv(report) => (
                Counts {
                    records: report.records,
                    repaired: report.repaired,
                    unrepaired: report.unrepaired,
                },
                report.summary(),
                report.skips(),
            ),
        };
        let changed = !edits.is_empty();
        let quarantine = if changed && counts.unrepaired > 0 {
            sidecar.map(Path::to_path_buf)
        } else {
            None
        };
        Row {
            path: path.clone(),
            status: if changed {
                RowStatus::WouldChange
            } else {
                RowStatus::Clean
            },
            counts,
            confirmation: ProofStatus::NotChecked,
            reason: if changed { String::new() } else { summary },
            journal: None,
            quarantine,
            skips,
        }
    })();
    if let Some(unpacked) = temp {
        decompress::remove_temp(&unpacked);
    }
    row
}

/// Reports what repairing the discovered targets would do without creating, changing, or deleting
/// a target, sidecar, journal, or temporary file.
pub fn preview_workshop(
    discovery: &Discovery,
    options: &WorkshopOptions,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> Result<WorkshopReport, String> {
    let sidecars = check_journal_plan(&discovery.targets, options)?;
    let mut rows = Vec::with_capacity(discovery.targets.len());
    let mut stopped = false;
    for (index, target) in discovery.targets.iter().enumerate() {
        if stopped || cancel.is_cancelled() {
            stopped = true;
            rows.push(cancelled_row(&target.path));
            continue;
        }
        let sidecar = sidecars.as_ref().map(|paths| paths[index].as_path());
        if let Some(journal) = options.journal.as_deref() {
            if let Err(e) = fix_journal::relative_path(&target.path, journal) {
                rows.push(refused_row(&target.path, e));
                continue;
            }
            if let Some(sidecar) = sidecar {
                if let Err(e) = fix_journal::relative_path(sidecar, journal) {
                    rows.push(refused_row(&target.path, e));
                    continue;
                }
            }
        }
        if let Some(sidecar) = sidecar {
            if let Some(reason) = existing_sidecar_refusal(sidecar, options.force) {
                rows.push(refused_row(&target.path, reason));
                continue;
            }
        }
        let row = preview_target(target, options, sidecar, cancel, progress);
        if row.status == RowStatus::Cancelled {
            stopped = true;
        }
        rows.push(row);
    }
    Ok(WorkshopReport {
        preview: true,
        rows,
        skipped: discovery.skipped,
    })
}

struct JournalPaths<'a> {
    file: Option<&'a str>,
    quarantine: Option<&'a str>,
}

enum TargetOutcome {
    Changed {
        counts: Counts,
        quarantine: Option<PathBuf>,
        skips: Skips,
        confirmation: ProofStatus,
        reason: String,
    },
    Clean {
        counts: Counts,
        skips: Skips,
    },
    Refused {
        reason: String,
    },
    Unconfirmed {
        reason: String,
    },
    Drifted {
        reason: String,
    },
    Cancelled,
}

struct HashSink<'a> {
    inner: &'a mut dyn Write,
    hash: Sha256,
    bytes: u64,
}

impl<'a> HashSink<'a> {
    fn new(inner: &'a mut dyn Write) -> Self {
        Self {
            inner,
            hash: Sha256::new(),
            bytes: 0,
        }
    }

    fn finish(self) -> Digest {
        Digest {
            bytes: self.bytes,
            sha256: hex_digest(&self.hash.finalize()),
        }
    }
}

impl Write for HashSink<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let written = self.inner.write(buf)?;
        self.hash.update(&buf[..written]);
        self.bytes += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn hex_digest(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as u64)
        .unwrap_or(0)
}

fn create_parent_dirs(path: &Path) -> io::Result<Vec<PathBuf>> {
    let Some(parent) = path.parent() else {
        return Ok(Vec::new());
    };
    if parent.as_os_str().is_empty() {
        return Ok(Vec::new());
    }
    let mut missing = Vec::new();
    let mut current = parent.to_path_buf();
    loop {
        if current.as_os_str().is_empty() || current.exists() {
            break;
        }
        missing.push(current.clone());
        let Some(next) = current.parent() else {
            break;
        };
        if next == current {
            break;
        }
        current = next.to_path_buf();
    }
    for dir in missing.iter().rev() {
        std::fs::create_dir(dir)?;
    }
    Ok(missing)
}

fn apply_target(
    target: &Target,
    options: &WorkshopOptions,
    sidecar: Option<&Path>,
    paths: &JournalPaths<'_>,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
    hook: &mut dyn FnMut(&Path),
) -> TargetOutcome {
    let path = &target.path;
    if decompress::detect(path).is_some() {
        return TargetOutcome::Refused {
            reason: format!(
                "{}: a compressed file cannot be rewritten in place; give -o OUT",
                display_path(path)
            ),
        };
    }
    if let Some(reason) = read_only_guard(path, options.force) {
        return TargetOutcome::Refused { reason };
    }
    let buf = match open_local(path) {
        Ok(buf) => buf,
        Err(e) => return TargetOutcome::Refused { reason: e },
    };
    if target.format == Format::Jsonl && buf.codec.enc != encoding::Encoding::Utf8 {
        return TargetOutcome::Refused {
            reason: format!(
                "{}: fixing JSON Lines needs a UTF-8 file (it is {})",
                display_path(path),
                buf.codec.enc.name()
            ),
        };
    }
    let dialect = if target.format == Format::Csv {
        match infer_table(&buf, &display_path(path), &options.csv) {
            Ok(table) => Some(table),
            Err(e) => return TargetOutcome::Refused { reason: e },
        }
    } else {
        None
    };
    let was = Witness::at(path);
    let before = match fix_journal::digest_file(path) {
        Ok(digest) => digest,
        Err(e) => {
            return TargetOutcome::Refused {
                reason: format!("{}: {e}", display_path(path)),
            };
        }
    };
    let temp = save::temp_path_for(path);
    let q_temp = sidecar.map(save::temp_path_for);
    let mut q_dirs: Vec<PathBuf> = Vec::new();
    let outcome = (|| -> TargetOutcome {
        let mut writer = match repair_temp(&temp, path) {
            Ok(writer) => writer,
            Err(e) => return TargetOutcome::Refused { reason: e },
        };
        let mut q_writer = match sidecar {
            Some(sidecar) => {
                match create_parent_dirs(sidecar) {
                    Ok(dirs) => q_dirs = dirs,
                    Err(e) => {
                        return TargetOutcome::Refused {
                            reason: format!("{}: {e}", display_path(sidecar)),
                        };
                    }
                }
                let q_temp = q_temp.as_deref().expect("sidecar has a temporary path");
                match quarantine_temp(q_temp, sidecar) {
                    Ok(writer) => Some(writer),
                    Err(e) => return TargetOutcome::Refused { reason: e },
                }
            }
            None => None,
        };
        hook(path);
        let mut edits: Vec<Edit> = Vec::new();
        let mut out_sink = HashSink::new(&mut writer);
        let mut q_sink = q_writer
            .as_mut()
            .map(|writer| HashSink::new(writer as &mut dyn Write));
        let mut observer = |edit: Edit| edits.push(edit);
        let run: io::Result<Option<AppliedReport>> = match target.format {
            Format::Jsonl => {
                let result = match q_sink.as_mut() {
                    Some(quarantine) => crate::json_fix::fix_lines_with_quarantine_observed(
                        &buf,
                        &mut out_sink,
                        quarantine,
                        options.jsonl,
                        cancel,
                        progress,
                        &mut observer,
                    ),
                    None => crate::json_fix::fix_lines_observed(
                        &buf,
                        &mut out_sink,
                        options.jsonl,
                        cancel,
                        progress,
                        &mut observer,
                    ),
                };
                result.map(|value| value.map(|report| AppliedReport::Jsonl(Box::new(report))))
            }
            Format::Csv => {
                let table = dialect.as_ref().expect("csv table inferred");
                let result = match q_sink.as_mut() {
                    Some(quarantine) => crate::csv_fix::fix_to_with_quarantine_observed(
                        &buf,
                        table.dialect,
                        table.header,
                        &mut out_sink,
                        quarantine,
                        cancel,
                        progress,
                        &mut observer,
                    ),
                    None => crate::csv_fix::fix_to_observed(
                        &buf,
                        table.dialect,
                        table.header,
                        &mut out_sink,
                        cancel,
                        progress,
                        &mut observer,
                    ),
                };
                result.map(|value| value.map(AppliedReport::Csv))
            }
        };
        drop(observer);
        let after = out_sink.finish();
        drop(q_sink);
        let mut report = match run {
            Err(e) => {
                return TargetOutcome::Refused {
                    reason: format!("{}: {e}", display_path(path)),
                };
            }
            Ok(None) => return TargetOutcome::Cancelled,
            Ok(Some(report)) => report,
        };
        if cancel.is_cancelled() {
            return TargetOutcome::Cancelled;
        }
        if let Err(e) = writer.flush() {
            return TargetOutcome::Refused {
                reason: format!("{}: {e}", display_path(path)),
            };
        }
        if let Err(e) = writer.inner().get_ref().sync_all() {
            return TargetOutcome::Refused {
                reason: format!("{}: {e}", display_path(path)),
            };
        }
        drop(writer);
        if let Some(q_writer) = q_writer {
            let sidecar = sidecar.expect("sidecar has a path");
            match q_writer.finish() {
                Ok(mut done) => {
                    if let Err(e) = done.flush() {
                        return TargetOutcome::Refused {
                            reason: format!("{}: {e}", display_path(sidecar)),
                        };
                    }
                    if let Err(e) = done.inner().get_ref().sync_all() {
                        return TargetOutcome::Refused {
                            reason: format!("{}: {e}", display_path(sidecar)),
                        };
                    }
                }
                Err(e) => {
                    return TargetOutcome::Refused {
                        reason: format!("{}: {e}", display_path(sidecar)),
                    };
                }
            }
        }
        let changed = before != after;
        if changed {
            let pre = applied_proof_check(&report, &temp);
            if !pre.agrees() {
                return TargetOutcome::Unconfirmed {
                    reason: format!(
                        "{}: write did not read back as intended: {}",
                        display_path(path),
                        pre.words()
                    ),
                };
            }
        }
        let (counts, skips) = (applied_counts(&report), applied_skips(&report));
        drop(buf);
        if !changed {
            return TargetOutcome::Clean { counts, skips };
        }
        if let Some(stale) = in_place_stale(was.as_ref(), path, options.force) {
            let reason = match was.as_ref() {
                Some(w) => in_place_drift_words(stale, path, w),
                None => in_place_words(stale, path),
            };
            return TargetOutcome::Drifted { reason };
        }
        let keep_quarantine = sidecar.is_some() && counts.unrepaired > 0;
        let recorded_quarantine = if keep_quarantine {
            let sidecar = sidecar.expect("sidecar has a path");
            let q_temp = q_temp.as_deref().expect("sidecar has a temporary path");
            let digest = match fix_journal::digest_file(q_temp) {
                Ok(digest) => digest,
                Err(e) => {
                    return TargetOutcome::Refused {
                        reason: format!("{}: {e}", display_path(sidecar)),
                    };
                }
            };
            let rel = match paths.quarantine {
                Some(rel) => rel.to_string(),
                None => {
                    return TargetOutcome::Refused {
                        reason: format!(
                            "{}: the journal needs a relative sidecar path",
                            display_path(sidecar)
                        ),
                    };
                }
            };
            Some(Quarantine {
                file: rel,
                bytes: digest.bytes,
                sha256: digest.sha256,
            })
        } else {
            None
        };
        if let Some(journal) = options.journal.as_deref() {
            let rel = match paths.file {
                Some(rel) => rel.to_string(),
                None => {
                    return TargetOutcome::Refused {
                        reason: format!(
                            "{}: the journal needs a relative target path",
                            display_path(path)
                        ),
                    };
                }
            };
            let mark = crate::attribution::mark(Some(true));
            let entry = FixEntry {
                at: now_ms(),
                format: target.format,
                file: rel,
                before,
                after,
                counts: counts.clone(),
                edits,
                quarantine: recorded_quarantine.clone(),
                origin: mark.origin,
                actor: mark.actor,
                confirmed: mark.confirmed,
            };
            if let Err(e) = fix_journal::append_fix(journal, &entry) {
                return TargetOutcome::Refused {
                    reason: format!("{}: {e}", display_path(journal)),
                };
            }
        }
        if recorded_quarantine.is_some() {
            let sidecar = sidecar.expect("sidecar has a path");
            let q_temp = q_temp.as_deref().expect("sidecar has a temporary path");
            if let Err(e) = save::finalize(q_temp, sidecar, false) {
                return TargetOutcome::Refused {
                    reason: format!("{}: {e}", display_path(sidecar)),
                };
            }
        }
        if let Err(e) = save::finalize(&temp, path, options.backup) {
            return TargetOutcome::Refused {
                reason: format!("{}: {e}", display_path(path)),
            };
        }
        let check = applied_proof(&mut report, path);
        let counts = applied_counts(&report);
        let skips = applied_skips(&report);
        let confirmation = if check.agrees() {
            ProofStatus::Confirmed
        } else {
            ProofStatus::Unconfirmed
        };
        let reason = if check.agrees() {
            String::new()
        } else {
            format!("read-back did not confirm the write: {}", check.words())
        };
        TargetOutcome::Changed {
            counts,
            quarantine: if recorded_quarantine.is_some() {
                sidecar.map(Path::to_path_buf)
            } else {
                None
            },
            skips,
            confirmation,
            reason,
        }
    })();
    let _ = std::fs::remove_file(&temp);
    if let Some(q_temp) = &q_temp {
        let _ = std::fs::remove_file(q_temp);
    }
    for dir in &q_dirs {
        let _ = std::fs::remove_dir(dir);
    }
    outcome
}

enum AppliedReport {
    Jsonl(Box<crate::json_fix::FixReport>),
    Csv(crate::csv_fix::FixReport),
}

fn applied_proof_check(report: &AppliedReport, path: &Path) -> ProofCheck {
    match report {
        AppliedReport::Jsonl(report) => report.proof_on_disk(path),
        AppliedReport::Csv(report) => report.proof_on_disk(path),
    }
}

fn applied_proof(report: &mut AppliedReport, path: &Path) -> ProofCheck {
    match report {
        AppliedReport::Jsonl(report) => report.apply_proof(path),
        AppliedReport::Csv(report) => report.apply_proof(path),
    }
}

fn applied_counts(report: &AppliedReport) -> Counts {
    match report {
        AppliedReport::Jsonl(report) => Counts {
            records: report.lines,
            repaired: report.repaired,
            unrepaired: report.unrepaired,
        },
        AppliedReport::Csv(report) => Counts {
            records: report.records,
            repaired: report.repaired,
            unrepaired: report.unrepaired,
        },
    }
}

fn applied_skips(report: &AppliedReport) -> Skips {
    match report {
        AppliedReport::Jsonl(report) => report.skips(),
        AppliedReport::Csv(report) => report.skips(),
    }
}

/// Repairs the discovered targets through their temporary copies, appending one journal record
/// before any target or sidecar is put in place.
pub fn apply_workshop(
    discovery: &Discovery,
    options: &WorkshopOptions,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
) -> Result<WorkshopReport, String> {
    apply_workshop_with(discovery, options, cancel, progress, &mut |_| {})
}

fn apply_workshop_with(
    discovery: &Discovery,
    options: &WorkshopOptions,
    cancel: &dyn Cancel,
    progress: Option<&dyn Progress>,
    hook: &mut dyn FnMut(&Path),
) -> Result<WorkshopReport, String> {
    let sidecars = check_journal_plan(&discovery.targets, options)?;
    let mut rows = Vec::with_capacity(discovery.targets.len());
    let mut stopped = false;
    for (index, target) in discovery.targets.iter().enumerate() {
        if stopped || cancel.is_cancelled() {
            stopped = true;
            rows.push(cancelled_row(&target.path));
            continue;
        }
        let sidecar = sidecars.as_ref().map(|paths| paths[index].as_path());
        let mut rel_file: Option<String> = None;
        let mut rel_quarantine: Option<String> = None;
        if let Some(journal) = options.journal.as_deref() {
            match fix_journal::relative_path(&target.path, journal) {
                Ok(rel) => rel_file = Some(rel),
                Err(e) => {
                    rows.push(refused_row(&target.path, e));
                    continue;
                }
            }
            if let Some(sidecar) = sidecar {
                match fix_journal::relative_path(sidecar, journal) {
                    Ok(rel) => rel_quarantine = Some(rel),
                    Err(e) => {
                        rows.push(refused_row(&target.path, e));
                        continue;
                    }
                }
            }
        }
        if let Some(sidecar) = sidecar {
            if let Some(reason) = existing_sidecar_refusal(sidecar, options.force) {
                rows.push(refused_row(&target.path, reason));
                continue;
            }
        }
        let paths = JournalPaths {
            file: rel_file.as_deref(),
            quarantine: rel_quarantine.as_deref(),
        };
        match apply_target(target, options, sidecar, &paths, cancel, progress, hook) {
            TargetOutcome::Changed {
                counts,
                quarantine,
                skips,
                confirmation,
                reason,
            } => rows.push(Row {
                path: target.path.clone(),
                status: RowStatus::Changed,
                counts,
                confirmation,
                reason,
                journal: options.journal.clone(),
                quarantine,
                skips,
            }),
            TargetOutcome::Clean { counts, skips } => rows.push(Row {
                path: target.path.clone(),
                status: RowStatus::Clean,
                counts,
                confirmation: ProofStatus::NotChecked,
                reason: String::new(),
                journal: None,
                quarantine: None,
                skips,
            }),
            TargetOutcome::Refused { reason } => {
                rows.push(refused_row(&target.path, reason));
            }
            TargetOutcome::Unconfirmed { reason } => {
                let mut row = refused_row(&target.path, reason);
                row.confirmation = ProofStatus::Unconfirmed;
                rows.push(row);
            }
            TargetOutcome::Drifted { reason } => {
                let mut row = refused_row(&target.path, reason);
                row.confirmation = ProofStatus::Drifted;
                rows.push(row);
            }
            TargetOutcome::Cancelled => {
                stopped = true;
                rows.push(cancelled_row(&target.path));
            }
        }
    }
    Ok(WorkshopReport {
        preview: false,
        rows,
        skipped: discovery.skipped,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoding::Codec;
    use crate::file::{OpenMode, Source};
    use std::io::Write;
    use std::time::Duration;

    fn buf_with(data: &[u8]) -> TextBuf {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(data).unwrap();
        f.flush().unwrap();
        let src = Arc::new(Source::open(f.path(), OpenMode::Auto).unwrap());
        let mut t = TextBuf::new(src, LineIndex::new(data.len() as u64), Codec::utf8());
        t.blocking = true;
        t
    }

    #[test]
    fn formats_follow_the_recognised_extensions() {
        assert_eq!(format_of(Path::new("train.jsonl")), Some(Format::Jsonl));
        assert_eq!(format_of(Path::new("TRAIN.NDJSON")), Some(Format::Jsonl));
        assert_eq!(format_of(Path::new("labels.csv")), Some(Format::Csv));
        assert_eq!(format_of(Path::new("labels.TSV")), Some(Format::Csv));
        assert_eq!(format_of(Path::new("notes.md")), None);
        assert_eq!(format_of(Path::new("part.jsonl.verilume.tmp")), None);
    }

    #[test]
    fn own_temporary_and_backup_files_are_recognised() {
        assert!(is_temp_file(Path::new(".data.jsonl.1-abc.verilume.tmp")));
        assert!(is_temp_file(Path::new("data.csv.bak")));
        assert!(!is_temp_file(Path::new("data.jsonl")));
    }

    #[test]
    fn table_inference_honours_skip_quote_delimiter_and_header_overrides() {
        let t = buf_with(b"# title\nid;name\n1;'a;b'\n");
        let base = table_of(&t, "data.csv", Some("1"), Some("'"), Some(";"), Some(true)).unwrap();
        assert_eq!(base.skip, 1);
        assert_eq!(base.dialect.delim, b';');
        assert_eq!(base.dialect.quote, b'\'');
        assert!(base.header);
        let no_header = table_of(&t, "data.csv", None, None, None, Some(false)).unwrap();
        assert!(!no_header.header);
    }

    #[test]
    fn option_parsing_keeps_the_command_line_refusals() {
        assert_eq!(parse_line_count("2"), Ok(2));
        assert_eq!(parse_line_count("x").unwrap_err(), "not a line count: x");
        assert_eq!(parse_quote("'"), Ok(b'\''));
        assert_eq!(
            parse_quote("''").unwrap_err(),
            "the quote is one character, not ''"
        );
        assert_eq!(parse_delimiter("tab"), Ok(b'\t'));
        assert_eq!(
            parse_delimiter("::").unwrap_err(),
            "the delimiter is one character or tab, not ::"
        );
    }

    #[test]
    fn batch_quarantine_paths_refuse_duplicates_and_collisions() {
        let a = PathBuf::from("one/part.jsonl");
        let b = PathBuf::from("two/PART.jsonl");
        let err = batch_quarantine_paths(&[a, b], Path::new("q")).unwrap_err();
        assert!(
            err.contains("two files would write PART.jsonl.bad.jsonl"),
            "{err}"
        );
        let err =
            batch_quarantine_paths(&[PathBuf::from("q/part.jsonl.bad.jsonl")], Path::new("q"));
        // The sidecar lands on a different spelling of the input only when that is the input.
        assert!(err.is_ok());
    }

    fn put(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, bytes).unwrap();
    }

    fn walk_entries(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk_entries(&path, out);
            } else {
                out.push(path);
            }
        }
    }

    fn assert_no_temp(dir: &Path) {
        let mut files = Vec::new();
        walk_entries(dir, &mut files);
        for path in files {
            assert!(
                !is_temp_file(&path),
                "temporary file left: {}",
                path.display()
            );
        }
    }

    #[test]
    fn mixed_folder_discovery_selects_formats_and_reports_skipped_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("data");
        put(&root.join("train.jsonl"), b"{\"a\": 1}\n");
        put(&root.join("labels.csv"), b"id,name\n1,ann\n");
        put(&root.join("notes.md"), b"not data\n");
        let found = discover(&[root], &ScanOptions::default()).unwrap();
        let names: Vec<(String, Format)> = found
            .targets
            .iter()
            .map(|target| {
                (
                    target
                        .path
                        .file_name()
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                    target.format,
                )
            })
            .collect();
        assert_eq!(
            names,
            vec![
                ("labels.csv".to_string(), Format::Csv),
                ("train.jsonl".to_string(), Format::Jsonl),
            ]
        );
        assert_eq!(found.skipped, 1);
        let empty = dir.path().join("empty");
        std::fs::create_dir_all(&empty).unwrap();
        put(&empty.join("readme.txt"), b"nothing\n");
        let err = discover(&[empty], &ScanOptions::default()).unwrap_err();
        assert!(err.contains("empty"), "{err}");
    }

    #[test]
    fn recursive_name_and_except_selection_leaves_out_workshop_artifacts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("data");
        put(&root.join("keep.jsonl"), b"{}\n");
        put(&root.join("skip.jsonl"), b"{}\n");
        put(&root.join("keep.csv"), b"a,b\n1,2\n");
        put(&root.join("nested/deep.jsonl"), b"{}\n");
        put(&root.join("nested/skip.csv"), b"a,b\n1,2\n");
        put(&root.join("nested/notes.txt"), b"x\n");
        put(&root.join("part.jsonl.verilume.tmp"), b"{}\n");
        put(&root.join("old.jsonl.bak"), b"{}\n");
        let journal = root.join("ledger.jsonl");
        put(&journal, b"");
        let qdir = root.join("q");
        put(&qdir.join("old.jsonl"), b"{}\n");
        let opts = ScanOptions {
            recursive: true,
            names: Some("*.jsonl; *.csv".into()),
            except: Some("skip*".into()),
            quarantine_dir: Some(qdir),
            journal: Some(journal.clone()),
        };
        let found = discover(std::slice::from_ref(&root), &opts).unwrap();
        let layouts: Vec<String> = found
            .targets
            .iter()
            .map(|target| target.layout.to_string_lossy().replace('\\', "/"))
            .collect();
        assert_eq!(layouts, vec!["keep.csv", "keep.jsonl", "nested/deep.jsonl"]);
        assert_eq!(found.skipped, 6);
        let flat = ScanOptions {
            recursive: false,
            names: Some("*.jsonl".into()),
            except: Some("skip*".into()),
            journal: Some(journal),
            ..ScanOptions::default()
        };
        let found = discover(&[root], &flat).unwrap();
        let names: Vec<String> = found
            .targets
            .iter()
            .map(|target| target.layout.to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["keep.jsonl"]);
    }

    #[test]
    fn clean_target_apply_leaves_bytes_mtime_and_journal_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let file = data.join("clean.jsonl");
        let original = b"{\"a\":1}\n{\"b\":2}\n";
        put(&file, original);
        let before = std::fs::metadata(&file).unwrap().modified().unwrap();
        std::thread::sleep(Duration::from_millis(20));
        let journal = dir.path().join("ledger.jsonl");
        let options = WorkshopOptions {
            journal: Some(journal.clone()),
            ..WorkshopOptions::default()
        };
        let found = discover(std::slice::from_ref(&data), &ScanOptions::default()).unwrap();
        let report = apply_workshop(&found, &options, &CancelFlag::new(), None).unwrap();
        assert_eq!(report.rows.len(), 1);
        assert_eq!(report.rows[0].status, RowStatus::Clean);
        assert_eq!(std::fs::read(&file).unwrap(), original);
        assert_eq!(
            std::fs::metadata(&file).unwrap().modified().unwrap(),
            before
        );
        assert!(!journal.exists());
        assert_no_temp(&data);
    }

    #[test]
    fn apply_repairs_jsonl_and_csv_and_journals_both_formats() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        put(&data.join("bad.jsonl"), b"{\"a\":1,}\n");
        put(&data.join("bad.csv"), b"id,name\n1,b\"ob\n");
        let journal = dir.path().join("ledger.jsonl");
        let options = WorkshopOptions {
            journal: Some(journal.clone()),
            ..WorkshopOptions::default()
        };
        let found = discover(std::slice::from_ref(&data), &ScanOptions::default()).unwrap();
        let report = apply_workshop(&found, &options, &CancelFlag::new(), None).unwrap();
        assert_eq!(
            report.rows.iter().map(|row| row.status).collect::<Vec<_>>(),
            vec![RowStatus::Changed, RowStatus::Changed]
        );
        assert!(report
            .rows
            .iter()
            .all(|row| row.confirmation == ProofStatus::Confirmed));
        let totals = report.totals();
        assert_eq!(
            (totals.changed, totals.confirmed, totals.unconfirmed),
            (2, 2, 0)
        );
        assert_eq!(totals.repaired, 2);
        assert_eq!(
            std::fs::read(data.join("bad.jsonl")).unwrap(),
            b"{\"a\":1}\n"
        );
        assert_eq!(
            std::fs::read(data.join("bad.csv")).unwrap(),
            b"id,name\n1,\"b\"\"ob\"\n"
        );
        assert_no_temp(&data);
        let loaded = fix_journal::load(&journal).unwrap();
        assert_eq!(loaded.fix_count(), 2);
        let formats: Vec<Format> = loaded
            .records
            .iter()
            .filter_map(|record| match record {
                fix_journal::LoadedRecord::Fix(fix) => Some(fix.entry.format),
                _ => None,
            })
            .collect();
        assert_eq!(formats, vec![Format::Csv, Format::Jsonl]);
        for record in &loaded.records {
            if let fix_journal::LoadedRecord::Fix(fix) = record {
                assert!(!fix.entry.edits.is_empty());
                let target = fix_journal::resolve_target(&journal, &fix.entry.file).unwrap();
                assert_eq!(fix_journal::digest_file(&target).unwrap(), fix.entry.after);
            }
        }
    }

    #[test]
    fn quarantine_keeps_relative_layout_and_refuses_existing_sidecar_and_collisions() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let target = data.join("nested/part.jsonl");
        put(&target, b"{\"ok\":1}\n{broken\n");
        let qdir = dir.path().join("q");
        let journal = dir.path().join("ledger.jsonl");
        let options = WorkshopOptions {
            quarantine_dir: Some(qdir.clone()),
            journal: Some(journal.clone()),
            ..WorkshopOptions::default()
        };
        let scan = ScanOptions {
            recursive: true,
            quarantine_dir: Some(qdir.clone()),
            journal: Some(journal.clone()),
            ..ScanOptions::default()
        };
        let found = discover(std::slice::from_ref(&data), &scan).unwrap();
        let report = apply_workshop(&found, &options, &CancelFlag::new(), None).unwrap();
        assert_eq!(report.rows[0].status, RowStatus::Changed);
        assert_eq!(std::fs::read(&target).unwrap(), b"{\"ok\":1}\n");
        let sidecar = qdir.join("nested/part.jsonl");
        let side_bytes = std::fs::read(&sidecar).unwrap();
        let records: Vec<serde_json::Value> = std::str::from_utf8(&side_bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0]["line"], 2);
        assert_eq!(records[0]["text"], "{broken");
        let loaded = fix_journal::load(&journal).unwrap();
        let entry = loaded
            .records
            .iter()
            .find_map(|record| match record {
                fix_journal::LoadedRecord::Fix(fix) => Some(&fix.entry),
                _ => None,
            })
            .unwrap();
        let recorded = entry.quarantine.as_ref().unwrap();
        assert_eq!(recorded.file.replace('\\', "/"), "q/nested/part.jsonl");
        assert_eq!(recorded.bytes as usize, side_bytes.len());
        assert_eq!(
            recorded.sha256,
            fix_journal::digest_bytes(&side_bytes).sha256
        );
        assert_no_temp(&data);
        assert_no_temp(&qdir);

        let data2 = dir.path().join("data2");
        let target2 = data2.join("part.jsonl");
        let original2 = b"{\"ok\":1}\n{bad\n";
        put(&target2, original2);
        let sidecar2 = qdir.join("part.jsonl");
        put(&sidecar2, b"keep sidecar\n");
        let journal2 = dir.path().join("ledger2.jsonl");
        let opts2 = WorkshopOptions {
            quarantine_dir: Some(qdir.clone()),
            journal: Some(journal2.clone()),
            ..WorkshopOptions::default()
        };
        let found2 = discover(
            std::slice::from_ref(&data2),
            &ScanOptions {
                quarantine_dir: Some(qdir.clone()),
                journal: Some(journal2.clone()),
                ..ScanOptions::default()
            },
        )
        .unwrap();
        let report2 = apply_workshop(&found2, &opts2, &CancelFlag::new(), None).unwrap();
        assert_eq!(report2.rows[0].status, RowStatus::Refused);
        assert_eq!(std::fs::read(&target2).unwrap(), original2);
        assert_eq!(std::fs::read(&sidecar2).unwrap(), b"keep sidecar\n");
        assert!(!journal2.exists());
        assert_no_temp(&data2);
        assert_no_temp(&qdir);

        let one = dir.path().join("one/part.jsonl");
        let two = dir.path().join("two/part.jsonl");
        put(&one, b"{}\n");
        put(&two, b"{}\n");
        let err = discover(
            &[one.clone(), two],
            &ScanOptions {
                quarantine_dir: Some(qdir),
                ..ScanOptions::default()
            },
        )
        .unwrap_err();
        assert!(err.contains("two files would write"), "{err}");
        assert_eq!(std::fs::read(&one).unwrap(), b"{}\n");
    }

    #[test]
    fn journal_append_failure_leaves_target_and_sidecar_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let target = data.join("part.jsonl");
        let original = b"{\"ok\":1}\n{bad\n";
        put(&target, original);
        let qdir = dir.path().join("q");
        std::fs::create_dir_all(&qdir).unwrap();
        let journal = dir.path().join("journal-dir");
        std::fs::create_dir_all(&journal).unwrap();
        let options = WorkshopOptions {
            quarantine_dir: Some(qdir.clone()),
            journal: Some(journal),
            ..WorkshopOptions::default()
        };
        let found = discover(std::slice::from_ref(&data), &ScanOptions::default()).unwrap();
        let report = apply_workshop(&found, &options, &CancelFlag::new(), None).unwrap();
        assert_eq!(report.rows[0].status, RowStatus::Refused);
        assert_eq!(std::fs::read(&target).unwrap(), original);
        assert!(!qdir.join("part.jsonl").exists());
        assert_no_temp(&data);
        assert_no_temp(&qdir);
    }

    #[test]
    fn stale_target_is_refused_and_keeps_newer_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let target = data.join("part.jsonl");
        put(&target, b"{\"a\":1,}\n");
        let journal = dir.path().join("ledger.jsonl");
        let options = WorkshopOptions {
            journal: Some(journal),
            ..WorkshopOptions::default()
        };
        let found = discover(std::slice::from_ref(&data), &ScanOptions::default()).unwrap();
        let witness = Witness::at(&target).unwrap();
        let mut after = None;
        let mut changed = false;
        let mut hook = |path: &Path| {
            if path == target.as_path() && !changed {
                changed = true;
                let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
                file.write_all(b"{\"new\":true}\n").unwrap();
                after = Some(Witness::at(path).unwrap());
            }
        };
        let report =
            apply_workshop_with(&found, &options, &CancelFlag::new(), None, &mut hook).unwrap();
        assert_eq!(report.rows[0].status, RowStatus::Refused);
        assert_eq!(report.rows[0].confirmation, ProofStatus::Drifted);
        let reason = &report.rows[0].reason;
        assert!(
            reason.contains("grew") || reason.contains("changed"),
            "{reason}"
        );
        assert!(reason.contains("drifted"), "{reason}");
        assert!(reason.contains(&witness.digest()), "{reason}");
        assert!(reason.contains(&after.unwrap().digest()), "{reason}");
        let newer = b"{\"a\":1,}\n{\"new\":true}\n";
        assert_eq!(std::fs::read(&target).unwrap(), newer);
        assert_eq!(report.totals().changed, 0);
        assert_eq!(report.totals().refused, 1);
        assert_eq!(report.totals().drifted, 1);
        assert_no_temp(&data);
    }

    #[test]
    fn cancellation_discards_in_progress_temp_and_keeps_prior_rows() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        put(&data.join("a.jsonl"), b"{\"a\":1,}\n");
        put(&data.join("b.jsonl"), b"{\"b\":2,}\n");
        put(&data.join("c.jsonl"), b"{\"c\":3,}\n");
        let journal = dir.path().join("ledger.jsonl");
        let options = WorkshopOptions {
            journal: Some(journal.clone()),
            ..WorkshopOptions::default()
        };
        let found = discover(std::slice::from_ref(&data), &ScanOptions::default()).unwrap();
        let cancel = CancelFlag::new();
        let token = cancel.clone();
        let second = data.join("b.jsonl");
        let mut hook = move |path: &Path| {
            if path == second.as_path() {
                token.cancel();
            }
        };
        let report = apply_workshop_with(&found, &options, &cancel, None, &mut hook).unwrap();
        assert_eq!(
            report.rows.iter().map(|row| row.status).collect::<Vec<_>>(),
            vec![
                RowStatus::Changed,
                RowStatus::Cancelled,
                RowStatus::Cancelled
            ]
        );
        assert_eq!(std::fs::read(data.join("a.jsonl")).unwrap(), b"{\"a\":1}\n");
        assert_eq!(
            std::fs::read(data.join("b.jsonl")).unwrap(),
            b"{\"b\":2,}\n"
        );
        assert_eq!(
            std::fs::read(data.join("c.jsonl")).unwrap(),
            b"{\"c\":3,}\n"
        );
        assert_no_temp(&data);
        let loaded = fix_journal::load(&journal).unwrap();
        assert_eq!(loaded.fix_count(), 1);
        assert_eq!(report.totals().changed, 1);
        assert_eq!(report.totals().cancelled, 2);
    }

    #[test]
    fn preview_reports_outcomes_without_writing_targets_sidecars_or_journal() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        put(&data.join("clean.jsonl"), b"{\"ok\":1}\n");
        put(&data.join("dirty.jsonl"), b"{\"a\":1,}\n");
        put(&data.join("mixed.jsonl"), b"{\"ok\":1}\n{bad\n");
        put(&data.join("notes.md"), b"x\n");
        let qdir = dir.path().join("q");
        let journal = dir.path().join("ledger.jsonl");
        let scan = ScanOptions {
            quarantine_dir: Some(qdir.clone()),
            journal: Some(journal.clone()),
            ..ScanOptions::default()
        };
        let found = discover(std::slice::from_ref(&data), &scan).unwrap();
        assert_eq!(found.skipped, 1);
        let options = WorkshopOptions {
            quarantine_dir: Some(qdir.clone()),
            journal: Some(journal.clone()),
            ..WorkshopOptions::default()
        };
        let report = preview_workshop(&found, &options, &CancelFlag::new(), None).unwrap();
        assert_eq!(
            report.rows.iter().map(|row| row.status).collect::<Vec<_>>(),
            vec![
                RowStatus::Clean,
                RowStatus::WouldChange,
                RowStatus::WouldChange
            ]
        );
        let totals = report.totals();
        assert_eq!(totals.scanned, 3);
        assert_eq!(totals.changed, 2);
        assert_eq!(totals.clean, 1);
        assert_eq!(totals.unrepaired, 1);
        assert_eq!(totals.skipped, 1);
        assert_eq!(
            std::fs::read(data.join("clean.jsonl")).unwrap(),
            b"{\"ok\":1}\n"
        );
        assert_eq!(
            std::fs::read(data.join("dirty.jsonl")).unwrap(),
            b"{\"a\":1,}\n"
        );
        assert_eq!(
            std::fs::read(data.join("mixed.jsonl")).unwrap(),
            b"{\"ok\":1}\n{bad\n"
        );
        assert!(!qdir.exists());
        assert!(!journal.exists());
        assert_no_temp(&data);
        let cancelled = CancelFlag::new();
        cancelled.cancel();
        let report = preview_workshop(&found, &options, &cancelled, None).unwrap();
        assert!(report
            .rows
            .iter()
            .all(|row| row.status == RowStatus::Cancelled));
        assert_eq!(report.totals().cancelled, 3);
        assert!(!journal.exists());
        assert!(!qdir.exists());
    }

    struct RecordingMeter {
        inner: Counter,
        totals: std::sync::Mutex<Vec<u64>>,
        done: std::sync::Mutex<Vec<u64>>,
    }

    impl RecordingMeter {
        fn new() -> Self {
            Self {
                inner: Counter::default(),
                totals: std::sync::Mutex::new(Vec::new()),
                done: std::sync::Mutex::new(Vec::new()),
            }
        }
    }

    impl Progress for RecordingMeter {
        fn set_total(&self, total: u64) {
            self.totals.lock().unwrap().push(total);
            self.inner.set_total(total);
        }
        fn set_done(&self, done: u64) {
            self.done.lock().unwrap().push(done);
            self.inner.set_done(done);
        }
        fn add(&self, n: u64) {
            self.inner.add(n);
        }
        fn done(&self) -> u64 {
            self.inner.done()
        }
        fn total(&self) -> u64 {
            self.inner.total()
        }
    }

    struct CancelOnSecondFile {
        inner: Counter,
        cancel: CancelFlag,
        totals: std::sync::Mutex<usize>,
    }

    impl Progress for CancelOnSecondFile {
        fn set_total(&self, total: u64) {
            self.inner.set_total(total);
            let mut seen = self.totals.lock().unwrap();
            *seen += 1;
            if *seen == 2 {
                self.cancel.cancel();
            }
        }
        fn set_done(&self, done: u64) {
            self.inner.set_done(done);
        }
        fn add(&self, n: u64) {
            self.inner.add(n);
        }
        fn done(&self) -> u64 {
            self.inner.done()
        }
        fn total(&self) -> u64 {
            self.inner.total()
        }
    }

    #[test]
    fn preview_reports_per_file_progress_and_matches_silent_progress() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        put(&data.join("a.jsonl"), b"{\"a\":1,}\n");
        put(&data.join("b.jsonl"), b"{\"ok\":1}\n{\"b\":2,}\n");
        let found = discover(std::slice::from_ref(&data), &ScanOptions::default()).unwrap();
        assert_eq!(found.targets.len(), 2);
        let options = WorkshopOptions::default();
        let silent = preview_workshop(&found, &options, &CancelFlag::new(), None).unwrap();
        let noop =
            preview_workshop(&found, &options, &CancelFlag::new(), Some(&NoopProgress)).unwrap();
        let recording = RecordingMeter::new();
        let reported =
            preview_workshop(&found, &options, &CancelFlag::new(), Some(&recording)).unwrap();
        assert_eq!(silent, noop);
        assert_eq!(silent, reported);
        let sizes: Vec<u64> = found
            .targets
            .iter()
            .map(|target| std::fs::metadata(&target.path).unwrap().len())
            .collect();
        assert_eq!(*recording.totals.lock().unwrap(), sizes);
        let done = recording.done.lock().unwrap();
        for size in &sizes {
            assert!(
                done.contains(size),
                "the final progress for {size} bytes was not reported: {done:?}"
            );
        }
    }

    #[test]
    fn apply_honours_progress_cancellation_between_files() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        put(&data.join("a.jsonl"), b"{\"a\":1,}\n");
        put(&data.join("b.jsonl"), b"{\"b\":2,}\n");
        put(&data.join("c.jsonl"), b"{\"c\":3,}\n");
        let journal = dir.path().join("ledger.jsonl");
        let options = WorkshopOptions {
            journal: Some(journal.clone()),
            ..WorkshopOptions::default()
        };
        let found = discover(std::slice::from_ref(&data), &ScanOptions::default()).unwrap();
        let cancel = CancelFlag::new();
        let progress = CancelOnSecondFile {
            inner: Counter::default(),
            cancel: cancel.clone(),
            totals: std::sync::Mutex::new(0),
        };
        let report = apply_workshop(&found, &options, &cancel, Some(&progress)).unwrap();
        assert_eq!(
            report.rows.iter().map(|row| row.status).collect::<Vec<_>>(),
            vec![
                RowStatus::Changed,
                RowStatus::Cancelled,
                RowStatus::Cancelled
            ]
        );
        assert_eq!(std::fs::read(data.join("a.jsonl")).unwrap(), b"{\"a\":1}\n");
        assert_eq!(
            std::fs::read(data.join("b.jsonl")).unwrap(),
            b"{\"b\":2,}\n"
        );
        assert_eq!(
            std::fs::read(data.join("c.jsonl")).unwrap(),
            b"{\"c\":3,}\n"
        );
        assert_no_temp(&data);
        let loaded = fix_journal::load(&journal).unwrap();
        assert_eq!(loaded.fix_count(), 1);
        assert_eq!(report.totals().changed, 1);
        assert_eq!(report.totals().cancelled, 2);
    }

    #[test]
    fn unconfirmed_row_is_not_counted_as_repaired_or_applied() {
        let report = WorkshopReport {
            preview: false,
            rows: vec![Row {
                path: PathBuf::from("data/a.jsonl"),
                status: RowStatus::Changed,
                counts: Counts {
                    records: 1,
                    repaired: 0,
                    unrepaired: 0,
                },
                confirmation: ProofStatus::Unconfirmed,
                reason: "read-back did not confirm the write: line 1".to_string(),
                journal: None,
                quarantine: None,
                skips: Skips::new(),
            }],
            skipped: 0,
        };
        let totals = report.totals();
        assert_eq!(
            (totals.changed, totals.unconfirmed, totals.repaired),
            (0, 1, 0)
        );
        assert_eq!(totals.confirmed, 0);
    }
}
