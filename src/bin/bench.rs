//! Core benchmarks on a real file (no GUI).
//!
//! ```text
//! verilume-bench FILE [--literal TEXT]... [--regex RE]... [--replace FROM=TO]
//! [--chunked] [--no-replace] [--json OUT]
//! verilume-bench --gate BASELINE_JSON THRESHOLDS_JSON CURRENT_JSON...
//! verilume-bench --merge OUT_JSON RUN_JSON...
//! verilume-bench --diff OLD_JSON NEW_JSON
//! ```
//! Measures open + detection, first screen layout, go-to before/after indexing, index
//! throughput and memory, literal/regex search throughput with peak private memory.
//! `--json` writes the same numbers as an object the gate can read; `--gate` compares runs against
//! a committed baseline and a budget file and exits non-zero when they no longer hold it;
//! `--merge` writes the median of runs as the baseline the gate judges the next change against.
//!
//! Exit status: 0 inside budget, 1 a regression the budget names, 2 a call that could not be judged
//! (a file that could not be read, a missing argument, no run to merge, or runs and a baseline that
//! name different machines). `bench/run.sh` repeats, medians and judges in one command;
//! `bench/gate/README.md` records which budgets can fire.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use verilume::bench_report;
use verilume::encoding;
use verilume::file::{OpenMode, Source};
use verilume::index::{self, LineIndex};
use verilume::jobs::{human_bytes, CancelToken, Progress};
use verilume::replace::Template;
use verilume::save::{self, Transform};
use verilume::search::{self, Matcher, Query};
use verilume::sysinfo;
use verilume::text::{rows, TextBuf};

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1e3
}

fn mem() -> String {
    sysinfo::private_bytes()
        .map(human_bytes)
        .unwrap_or_else(|| "n/a".into())
}

/// Private memory as a number, for the report the gate reads.
fn mem_bytes() -> u64 {
    sysinfo::private_bytes().unwrap_or(0)
}

/// Reads the reports of several runs, or nothing when one of them cannot be read: a gate that
/// judged four of five runs would quietly pass on the missing fifth.
fn read_runs(runs: &[std::path::PathBuf]) -> Option<Vec<serde_json::Value>> {
    let mut out = Vec::with_capacity(runs.len());
    for p in runs {
        match std::fs::read_to_string(p)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
        {
            Some(v) => out.push(v),
            None => {
                eprintln!("could not read the run {p:?}");
                return None;
            }
        }
    }
    Some(out)
}

/// What the runs say they were measured on, once each, so a refusal names the machines rather than
/// repeating that they differ.
fn names(runs: &[serde_json::Value]) -> String {
    listed(runs, bench_report::platform_of, "no platform stated")
}

/// The same for the input file: a median of two fixtures has to say which two it mixed.
fn files(runs: &[serde_json::Value]) -> String {
    listed(runs, bench_report::fixture_of, "no file stated")
}

fn listed(
    runs: &[serde_json::Value],
    of: fn(&serde_json::Value) -> Option<String>,
    absent: &str,
) -> String {
    let mut seen: Vec<String> = Vec::new();
    for r in runs {
        let p = of(r).unwrap_or_else(|| absent.into());
        if !seen.contains(&p) {
            seen.push(p);
        }
    }
    seen.join(", ")
}

/// The document already sitting at `out`, when it exists and can be read, or the refusal: a baseline is
/// one machine's word about one file, and overwriting it with another pair's numbers turns the next
/// honest run into a regression report. A target that does not exist yet, or that does not say what it
/// was measured on, is not a disagreement — it is a first baseline or an older document.
fn target_before(
    out: &std::path::Path,
    stamp: &str,
    fixture: &str,
) -> Result<Option<serde_json::Value>, String> {
    let Ok(text) = std::fs::read_to_string(out) else {
        return Ok(None);
    };
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(&text) else {
        return Ok(None);
    };
    if let Some(p) = bench_report::platform_of(&doc) {
        if p != stamp {
            return Err(format!(
                "{out:?} is a {p} baseline and these runs are {stamp}; a budget belongs to the \
                 machine that produced it"
            ));
        }
    }
    if let Some(f) = bench_report::fixture_of(&doc) {
        if f != fixture {
            return Err(format!(
                "{out:?} promises {f} and these runs measured {fixture}; record a file for these \
                 numbers instead of overwriting a promise"
            ));
        }
    }
    Ok(Some(doc))
}

/// Writes the middle of several runs as a baseline file. The same median the gate judges with, so
/// re-baselining records the number that was actually judged rather than a best run someone hoped
/// for. Returns 0 when written — printing first what the median does to a baseline already there — and
/// 2 when there is nothing to merge, when the runs name more than one machine or one file, when the
/// target promises other numbers, or when the file cannot be written.
fn merge_out(out: &std::path::Path, runs: &[std::path::PathBuf]) -> i32 {
    let Some(jsons) = read_runs(runs) else {
        return 2;
    };
    if jsons.is_empty() {
        eprintln!("merge: no run to merge");
        return 2;
    }
    // The file name a person passes claims a machine; the runs have to agree with it, or the median
    // would be the middle of numbers measured on two boxes and belong to neither.
    let Some(stamp) = bench_report::agreed_platform(&jsons) else {
        eprintln!(
            "merge: these runs do not agree on one machine, so their median belongs to neither \
             ({})",
            names(&jsons)
        );
        return 2;
    };
    let Some(fixture) = bench_report::agreed_fixture(&jsons) else {
        eprintln!(
            "merge: these runs do not agree on one file, so their median measures nothing ({})",
            files(&jsons)
        );
        return 2;
    };
    let target = match target_before(out, &stamp, &fixture) {
        Ok(t) => t,
        Err(clash) => {
            eprintln!("merge: {clash}");
            return 2;
        }
    };
    let median = bench_report::median(&jsons);
    // The movement prints here — after the guards, before anything is written. A promise that got wider
    // has to be a line on the terminal at the moment it is made, and printing a delta the merge then
    // refuses would teach a reader to distrust the printout.
    if let Some(old) = &target {
        println!("{} changes:", out.display());
        for line in bench_report::delta(old, &median) {
            println!("  {line}");
        }
    }
    let text = match serde_json::to_string_pretty(&median) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("merge: {e}");
            return 2;
        }
    };
    match std::fs::write(out, format!("{text}\n")) {
        Ok(()) => {
            println!(
                "{}: the median of {} runs on {stamp}, over {fixture}",
                out.display(),
                jsons.len()
            );
            0
        }
        Err(e) => {
            eprintln!("merge: cannot write {out:?}: {e}");
            2
        }
    }
}

/// Compares a set of runs with the committed baseline and prints what no longer holds: the median
/// of the runs is what gets judged, because one run on a shared runner is a coin flip. 0 for a run
/// inside its budget, 1 for a regression, 2 for a file that could not be read or for numbers that
/// cannot be compared because they name different machines.
fn gate_check(base: &std::path::Path, rules: &std::path::Path, runs: &[std::path::PathBuf]) -> i32 {
    let read = |p: &std::path::Path| -> Option<serde_json::Value> {
        let text = std::fs::read_to_string(p).ok()?;
        serde_json::from_str(&text).ok()
    };
    let Some(b) = read(base) else {
        eprintln!("gate: could not read the baseline {base:?}");
        return 2;
    };
    let Some(r) = read(rules) else {
        eprintln!("gate: could not read the budget {rules:?}");
        return 2;
    };
    let Some(jsons) = read_runs(runs) else {
        eprintln!("gate: could not read a run");
        return 2;
    };
    if jsons.is_empty() {
        eprintln!("gate: no run to judge");
        return 2;
    }
    // A budget is a promise about one machine. Judging a mac's numbers against a Linux history
    // produces a verdict that reads as a regression and is a different computer, so it is refused
    // rather than printed: an honest 2 beats a confident 1.
    let Some(base_stamp) = bench_report::platform_of(&b) else {
        eprintln!(
            "gate: the baseline {base:?} does not say what machine it was measured on, so nothing \
             here can be judged against it"
        );
        return 2;
    };
    let Some(run_stamp) = bench_report::agreed_platform(&jsons) else {
        eprintln!(
            "gate: these runs do not agree on one machine ({}), so they have no median to judge",
            names(&jsons)
        );
        return 2;
    };
    if base_stamp != run_stamp {
        eprintln!(
            "gate: the baseline is from {base_stamp} and these runs are from {run_stamp}; a budget \
             belongs to the machine that produced it"
        );
        return 2;
    }
    // The other half of the same promise: a budget for a 1 GB file says nothing about a 10 GB one,
    // and the movement between them is the size of the file rather than of the code.
    if let (Some(base_file), Some(run_file)) = (
        bench_report::fixture_of(&b),
        bench_report::agreed_fixture(&jsons),
    ) {
        if base_file != run_file {
            eprintln!(
                "gate: the baseline measured {base_file} and these runs measured {run_file}; a \
                 budget is for one file, not for whichever one is convenient"
            );
            return 2;
        }
    }
    if bench_report::agreed_fixture(&jsons).is_none() {
        eprintln!(
            "gate: these runs do not agree on one file ({}), so they have no median to judge",
            files(&jsons)
        );
        return 2;
    }
    let cur = bench_report::median(&jsons);
    let problems = bench_report::check(&b, &cur, &r);
    for p in &problems {
        println!("{p}");
    }
    match problems.len() {
        0 => {
            println!("within budget ({} runs, median judged)", jsons.len());
            0
        }
        n => {
            eprintln!("{n} benchmark regressions against {base:?}");
            1
        }
    }
}

/// Prints how the numbers of one document moved against another. `bench/run.sh --record` calls this
/// before it overwrites a baseline: a promise that got wider should be visible as a line, not as a
/// number someone has to subtract while reading a diff. Returns 0 when both were read, 2 otherwise.
fn diff_print(old: &std::path::Path, new: &std::path::Path) -> i32 {
    let read = |p: &std::path::Path| -> Option<serde_json::Value> {
        let text = std::fs::read_to_string(p).ok()?;
        serde_json::from_str(&text).ok()
    };
    let (Some(a), Some(b)) = (read(old), read(new)) else {
        eprintln!("diff: could not read {old:?} and {new:?}");
        return 2;
    };
    let lines = bench_report::delta(&a, &b);
    if lines.is_empty() {
        println!("nothing to compare: neither document reports a number");
    }
    for l in lines {
        println!("{l}");
    }
    0
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn first_screen(buf: &TextBuf, top: u64, rows_n: usize) -> usize {
    let mut r = rows::row_at(buf, top, None).expect("row");
    let mut chars = 0;
    for _ in 0..rows_n {
        if let Some(b) = buf.read(r.start..r.end.min(r.start + 400)) {
            chars += buf.codec.decode_lossy(&b).chars().count();
        }
        match rows::next_row(buf, &r, None).expect("row") {
            Some(n) => r = n,
            None => break,
        }
    }
    chars
}

/// Writes a records file of about 231 MiB and repairs 64 records in fresh copies, timing the run
/// without read-back ("before") and with it ("after"). The run-to-run fsync spread is larger than
/// the read-back itself, so the overhead is the time of one fresh-open read-back pass — the same
/// work the pre- and post-publication proofs do — doubled and divided by the run without read-back.
/// Returns milliseconds: off, on, one proof pass, and fixture bytes.
fn repair_bench() -> Result<(f64, f64, f64, u64), String> {
    const RECORDS: u64 = 1_250_000;
    const PATCHES: u64 = 64;
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "verilume-repair-bench-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("creating the repair fixture folder: {e}"))?;
    let result = (|| -> Result<(f64, f64, f64, u64), String> {
        let template = dir.join("template.jsonl");
        let filler = "0123456789abcdef".repeat(10);
        let mut w = verilume::decompress::create_guarded(&template, 1 << 20)
            .map_err(|e| format!("creating the repair fixture: {e}"))?;
        for id in 0..RECORDS {
            writeln!(w, "{{\"id\":{id},\"q\":\"old\",\"note\":\"{filler}\"}}")
                .map_err(|e| format!("writing the repair fixture: {e}"))?;
        }
        w.flush()
            .map_err(|e| format!("writing the repair fixture: {e}"))?;
        drop(w);
        let bytes = std::fs::metadata(&template)
            .map_err(|e| format!("measuring the repair fixture: {e}"))?
            .len();
        let fixes: Vec<verilume::repair::Fix> = (0..PATCHES)
            .map(|i| {
                let id = i * (RECORDS / PATCHES) + 7;
                verilume::repair::Fix {
                    line: i + 1,
                    from: None,
                    key: vec![format!("n{id}")],
                    key_json: format!("{{\"id\":{id}}}"),
                    present: false,
                    fields: vec![(
                        "q".into(),
                        verilume::repair::Value::Set(b"\"new\"".to_vec()),
                    )],
                    spoke: BTreeMap::new(),
                }
            })
            .collect();
        let key = vec!["id".to_string()];
        let rule = verilume::repair::Rule::default();
        let repair =
            |mode: verilume::repair::Proof, name: &str| -> Result<(f64, Option<f64>), String> {
                let target = dir.join(format!("{name}.jsonl"));
                std::fs::copy(&template, &target)
                    .map_err(|e| format!("copying the repair fixture: {e}"))?;
                let watch = verilume::repair::Watch {
                    proof: mode,
                    ..Default::default()
                };
                let t = Instant::now();
                let out = verilume::repair::in_place(
                    &target,
                    &fixes,
                    &key,
                    rule,
                    None,
                    false,
                    &watch,
                    || None,
                )?;
                let repair_s = t.elapsed().as_secs_f64();
                let proof_s = if mode == verilume::repair::Proof::On {
                    let p = Instant::now();
                    let check = out.proof_on_disk(&target);
                    let s = p.elapsed().as_secs_f64();
                    if !check.agrees() {
                        return Err(format!("the benchmark read-back failed: {}", check.words()));
                    }
                    Some(s)
                } else {
                    None
                };
                let _ = std::fs::remove_file(&target);
                if out.applied.len() != fixes.len() {
                    return Err(format!(
                        "the repair applied {} of {} fixes",
                        out.applied.len(),
                        fixes.len()
                    ));
                }
                Ok((repair_s * 1000.0, proof_s.map(|s| s * 1000.0)))
            };
        let _ = repair(verilume::repair::Proof::Off, "warm")?;
        let (off_ms, _) = repair(verilume::repair::Proof::Off, "off")?;
        let (on_ms, proof_ms) = repair(verilume::repair::Proof::On, "on")?;
        Ok((off_ms, on_ms, proof_ms.unwrap_or(0.0), bytes))
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn goto_bench(buf: &TextBuf, n: usize, max_line: u64, seed: u64) -> (f64, f64, bool) {
    let mut rng = Rng(seed);
    let (mut total, mut worst) = (0.0f64, 0.0f64);
    let mut all_exact = true;
    for _ in 0..n {
        let line = rng.next() % max_line.max(1);
        let t = Instant::now();
        let (off, exact) = buf.line_start(line).unwrap_or((buf.len(), false));
        let off = if exact {
            off
        } else {
            rows::seg_start(buf, off).unwrap()
        };
        let _ = first_screen(buf, off, 50);
        let e = ms(t.elapsed());
        all_exact &= exact;
        total += e;
        worst = worst.max(e);
    }
    (total / n as f64, worst, all_exact)
}

const USAGE: &str = concat!(
    "usage: verilume-bench FILE [--literal T] [--regex R] ",
    "[--replace A=B] [--json OUT]"
);

/// The exit-2 contract this binary documents for itself (module header, and `bench/gate/README.md`
/// which the gate follows): a fixture it cannot read is a call that could not be judged, so it
/// names the file and prints the usage line instead of panicking. A panic would still fail the
/// gate closed, but a script reading the output gets a stack trace where it expects a reason.
fn opened<T>(path: &std::path::Path, got: std::io::Result<T>) -> T {
    match got {
        Ok(v) => v,
        Err(e) => {
            eprintln!("verilume-bench: cannot open {}: {e}", path.display());
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut literals = Vec::new();
    let mut regexes = Vec::new();
    let mut replace: Option<(String, String)> = None;
    let mut mode = OpenMode::Auto;
    let mut do_replace = true;
    let mut json_out: Option<PathBuf> = None;
    let mut gate = false;
    let mut merge = false;
    let mut diff = false;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--literal" => literals.push(args.next().expect("--literal TEXT")),
            "--regex" => regexes.push(args.next().expect("--regex RE")),
            "--replace" => {
                let v = args.next().expect("--replace FROM=TO");
                let (a, b) = v.split_once('=').expect("FROM=TO");
                replace = Some((a.into(), b.into()));
            }
            "--chunked" => mode = OpenMode::Chunked,
            "--no-replace" => do_replace = false,
            "--json" => json_out = Some(PathBuf::from(args.next().expect("--json OUT"))),
            "--gate" => gate = true,
            "--merge" => merge = true,
            "--diff" => diff = true,
            _ => paths.push(PathBuf::from(a)),
        }
    }
    if diff {
        let [old, new] = <[PathBuf; 2]>::try_from(paths).unwrap_or_else(|_| {
            eprintln!("usage: verilume-bench --diff OLD_JSON NEW_JSON");
            std::process::exit(2);
        });
        std::process::exit(diff_print(&old, &new));
    }
    if gate {
        if paths.len() < 3 {
            eprintln!("usage: verilume-bench --gate BASELINE THRESHOLDS CURRENT...");
            std::process::exit(2);
        }
        let (base, rest) = paths.split_first().expect("checked above");
        let (rules, runs) = rest.split_first().expect("checked above");
        std::process::exit(gate_check(base, rules, runs));
    }
    if merge {
        if paths.len() < 2 {
            eprintln!("usage: verilume-bench --merge OUT RUN...");
            std::process::exit(2);
        }
        let (out, runs) = paths.split_first().expect("checked above");
        std::process::exit(merge_out(out, runs));
    }
    let file = match paths.first() {
        Some(f) => f.clone(),
        None => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    };
    // The numbers the gate reads, collected beside the prose so a report and its JSON cannot
    // drift apart.
    let mut mm: Vec<(String, f64)> = Vec::new();
    macro_rules! metric {
        ($n:expr, $v:expr) => {
            mm.push((String::from($n), $v as f64))
        };
    }
    if verilume::env_var("IO_TEST").is_some() {
        io_test(&file);
        return;
    }
    if let Some(other) = verilume::env_var("DIFF_WITH") {
        let other = std::path::Path::new(&other);
        let a = opened(&file, Source::open(&file, OpenMode::Auto));
        let b = opened(other, Source::open(other, OpenMode::Auto));
        let t = Instant::now();
        let mut hunks = 0u64;
        let mut changed = (0u64, 0u64);
        let end = verilume::diff::diff(&a, &b, &CancelToken::new(), None, |h| {
            hunks += 1;
            changed.0 += h.a_count;
            changed.1 += h.b_count;
            hunks < 100_000
        });
        let s = t.elapsed().as_secs_f64();
        println!(
            "diff {} vs {}: {:?}, {hunks} hunks ({} lines of A, {} lines of B differ) in {:.2} s = {:.0} MB/s of input, private memory {}",
            file.display(),
            other.display(),
            end,
            changed.0,
            changed.1,
            s,
            (a.len() + b.len()) as f64 / 1048576.0 / s.max(1e-9),
            mem()
        );
        return;
    }
    if literals.is_empty() {
        literals.push("timeout connection".into());
    }
    if regexes.is_empty() {
        regexes.push(r"id=99\d{4} ".into());
        regexes.push(r"ERROR\] id=\d+ timeout".into());
    }
    let replace = replace.unwrap_or(("timeout".into(), "TIMEOUT!".into()));

    println!("file: {}", file.display());
    println!("private memory at start: {}", mem());

    // 1. Open + detect.
    let t = Instant::now();
    let src = Arc::new(opened(&file, Source::open(&file, mode)));
    let n = src.len().min(1 << 20);
    let det = encoding::detect(&src.read(0..n).unwrap(), n == src.len());
    let open_ms = ms(t.elapsed());
    metric!("open_ms", open_ms);
    metric!("memory_open_bytes", mem_bytes());
    println!(
        "private memory right after open (mapping created, nothing read): {}",
        mem()
    );
    println!(
        "size: {} ({} bytes), backing: {}, encoding: {}, line endings: {}",
        human_bytes(src.len()),
        src.len(),
        src.kind_name(),
        det.codec.enc.name(),
        det.line_ending.name()
    );
    println!("open + detect: {open_ms:.2} ms");

    // 2. First screen before any indexing.
    let empty_index = LineIndex::new(src.len());
    let mut buf = TextBuf::new(src.clone(), empty_index, det.codec);
    buf.blocking = true;
    let t = Instant::now();
    let chars = first_screen(&buf, 0, 60);
    let fs = ms(t.elapsed());
    println!(
        "first screen (60 rows, {chars} chars): {fs:.3} ms  => open-to-first-screen {:.2} ms",
        open_ms + fs
    );
    metric!("first_screen_ms", fs);
    metric!("open_to_first_screen_ms", open_ms + fs);

    // 3. Go-to before indexing (estimated positions).
    let est_lines = (src.len() as f64 / 120.0) as u64;
    let (avg, worst, _) = goto_bench(&buf, 200, est_lines, 1);
    println!("go-to line before indexing (estimate + layout of 50 rows): avg {avg:.3} ms, max {worst:.3} ms");
    metric!("goto_before_avg_ms", avg);
    metric!("goto_before_max_ms", worst);

    // 4. Index.
    let t = Instant::now();
    let idx = index::build_blocking(&src, det.codec);
    let it = t.elapsed();
    println!(
        "index: {:.2} s ({:.0} MB/s), {} lines, index memory {} ({:.4}% of file)",
        it.as_secs_f64(),
        src.len() as f64 / 1048576.0 / it.as_secs_f64().max(1e-9),
        idx.total_lines().unwrap_or(0),
        human_bytes(idx.memory_bytes() as u64),
        idx.memory_bytes() as f64 * 100.0 / src.len().max(1) as f64
    );
    let mut buf = TextBuf::new(src.clone(), idx.clone(), det.codec);
    buf.blocking = true;
    println!("private memory with file open + index: {}", mem());
    metric!("index_s", it.as_secs_f64());
    metric!(
        "index_mb_s",
        src.len() as f64 / 1048576.0 / it.as_secs_f64().max(1e-9)
    );
    metric!("index_lines", idx.total_lines().unwrap_or(0));
    metric!("index_memory_bytes", idx.memory_bytes());
    metric!(
        "index_pct_of_file",
        idx.memory_bytes() as f64 * 100.0 / src.len().max(1) as f64
    );
    metric!("memory_indexed_bytes", mem_bytes());

    // 5. Go-to after indexing.
    let lines = idx.total_lines().unwrap_or(1);
    let (avg, worst, exact) = goto_bench(&buf, 2000, lines, 2);
    println!("go-to line after indexing (exact={exact}, + layout of 50 rows): avg {avg:.3} ms, max {worst:.3} ms");
    metric!("goto_after_avg_ms", avg);
    metric!("goto_after_max_ms", worst);

    // 6/7. Search throughput.
    let threads = search::search_threads(&buf, &(0..buf.len()));
    let mut search_mb_s = |q: &Query, label: &str, key: &str| {
        let m = Matcher::new(q, det.codec).expect("pattern");
        let t = Instant::now();
        let mut count = 0u64;
        search::search_forward_par(&buf, &m, 0..buf.len(), &CancelToken::new(), None, |_, _| {
            count += 1;
            true
        });
        let s = t.elapsed().as_secs_f64();
        println!(
            "{label} {:?}: {count} matches in {:.2} s = {:.0} MB/s ({:.2} GB/s){} [{threads} thread{}]",
            q.pattern,
            s,
            buf.len() as f64 / 1048576.0 / s.max(1e-9),
            buf.len() as f64 / 1073741824.0 / s.max(1e-9),
            if m.is_literal() {
                " [memmem]"
            } else {
                " [regex]"
            },
            if threads == 1 { "" } else { "s" }
        );
        mm.push((
            format!("{key}_mb_s"),
            buf.len() as f64 / 1048576.0 / s.max(1e-9),
        ));
    };
    for (i, l) in literals.iter().enumerate() {
        let key = format!("literal{}", i + 1);
        search_mb_s(
            &Query {
                pattern: l.clone(),
                case_sensitive: true,
                ..Default::default()
            },
            "literal",
            &key,
        );
        search_mb_s(
            &Query {
                pattern: l.clone(),
                case_sensitive: false,
                ..Default::default()
            },
            "literal (ignore case)",
            &format!("{key}_icase"),
        );
    }
    for (i, r) in regexes.iter().enumerate() {
        search_mb_s(
            &Query {
                pattern: r.clone(),
                regex: true,
                case_sensitive: true,
                ..Default::default()
            },
            "regex",
            &format!("regex{}", i + 1),
        );
    }

    // 8. Streaming replace-all into a temp file next to the input (deleted afterwards).
    if do_replace {
        let q = Query {
            pattern: replace.0.clone(),
            case_sensitive: true,
            ..Default::default()
        };
        let m = Matcher::new(&q, det.codec).unwrap();
        let tpl = Template::new(&replace.1, false);
        let before = sysinfo::private_bytes().unwrap_or(0);
        let peak = Arc::new(std::sync::atomic::AtomicU64::new(before));
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let sampler = {
            let (peak, stop) = (peak.clone(), stop.clone());
            std::thread::spawn(move || {
                while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                    if let Some(p) = sysinfo::private_bytes() {
                        peak.fetch_max(p, std::sync::atomic::Ordering::Relaxed);
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
            })
        };
        let t = Instant::now();
        let target = file.with_extension("bench-replace-out");
        let r = save::write_temp(
            &buf,
            &target,
            Transform::Replace {
                matcher: &m,
                template: &tpl,
                range: 0..buf.len(),
            },
            &CancelToken::new(),
            &Progress::default(),
        );
        let s = t.elapsed().as_secs_f64();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = sampler.join();
        match r {
            Ok((temp, stats)) => {
                println!(
                    "replace all {:?} -> {:?}: {} replacements, wrote {} in {:.2} s = {:.0} MB/s (incl. fsync); private memory before {} peak {}",
                    replace.0,
                    replace.1,
                    stats.count,
                    human_bytes(stats.bytes_out),
                    s,
                    buf.len() as f64 / 1048576.0 / s.max(1e-9),
                    human_bytes(before),
                    human_bytes(peak.load(std::sync::atomic::Ordering::Relaxed))
                );
                let _ = std::fs::remove_file(temp);
                metric!("replace_s", s);
                metric!("replace_mb_s", buf.len() as f64 / 1048576.0 / s.max(1e-9));
                metric!("replace_bytes_out", stats.bytes_out);
                metric!("replace_memory_before_bytes", before);
                metric!(
                    "replace_peak_bytes",
                    peak.load(std::sync::atomic::Ordering::Relaxed)
                );
            }
            Err(e) => println!("replace failed: {e}"),
        }
    }
    // 9. In-place repair read-back overhead, measured on a temporary records file so the fixture is
    // never modified: the same repair runs with its written bytes proven and with that proof off.
    if do_replace {
        let (off_ms, on_ms, proof_ms, bytes) = match repair_bench() {
            Ok(times) => times,
            Err(e) => {
                eprintln!("repair verification benchmark failed: {e}");
                std::process::exit(2);
            }
        };
        let pct = if off_ms > 0.0 {
            2.0 * proof_ms / off_ms * 100.0
        } else {
            0.0
        };
        println!(
            "repair verification ({} MiB JSONL, 64 fixes): off {:.1} ms, on {:.1} ms, \
             one read-back {:.2} ms, overhead {:.2}% (two passes over the off run)",
            bytes / 1048576,
            off_ms,
            on_ms,
            proof_ms,
            pct
        );
        metric!("repair_verify_overhead_pct", pct);
    }
    println!("private memory at end (file open, idle): {}", mem());
    metric!("idle_bytes", mem_bytes());
    if let Some(out) = json_out {
        let text = bench_report::run_json(&mm, &file.display().to_string(), src.len());
        std::fs::write(&out, text).expect("write the json report");
        println!("json: {}", out.display());
    }
}

/// Compares ways of streaming a cached file: pread into a reused buffer vs fresh mmap views.
fn io_test(path: &std::path::Path) {
    use std::io::Read;
    let f = opened(path, std::fs::File::open(path));
    let len = f.metadata().unwrap().len().min(8 << 30);
    let step = 16u64 << 20;
    let mut buf = vec![0u8; step as usize];
    let t = Instant::now();
    let mut pos = 0;
    let mut n = 0u64;
    while pos < len {
        let k = step.min(len - pos) as usize;
        verilume::file::read_exact_at(&f, &mut buf[..k], pos).unwrap();
        n += verilume::encoding::count_byte(&buf[..k], b'\n');
        pos += k as u64;
    }
    println!(
        "pread 16MB reused buffer + count: {:.2} GB/s ({n})",
        len as f64 / 1073741824.0 / t.elapsed().as_secs_f64()
    );
    for view in [64u64 << 20, 1u64 << 30] {
        let t = Instant::now();
        let mut pos = 0;
        let mut n = 0u64;
        while pos < len {
            let k = view.min(len - pos);
            let m = unsafe {
                memmap2::MmapOptions::new()
                    .offset(pos)
                    .len(k as usize)
                    .map(&f)
                    .unwrap()
            };
            n += verilume::encoding::count_byte(&m, b'\n');
            pos += k;
        }
        println!(
            "fresh mmap views of {} MB + count: {:.2} GB/s ({n})",
            view >> 20,
            len as f64 / 1073741824.0 / t.elapsed().as_secs_f64()
        );
    }
    let m = unsafe { memmap2::Mmap::map(&f).unwrap() };
    for pass in 0..2 {
        let t = Instant::now();
        let n = verilume::encoding::count_byte(&m[..len as usize], b'\n');
        println!(
            "global mmap pass {pass} + count: {:.2} GB/s ({n})",
            len as f64 / 1073741824.0 / t.elapsed().as_secs_f64()
        );
    }
    let _ = (&f).read(&mut [0u8; 0]);
}
