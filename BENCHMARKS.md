# Benchmarks

How Verilume's speed and memory numbers are measured, so that anyone can repeat them and check
them. The numbers in the README's [Performance context](README.md#performance-context) section
come from here.

The current promise is the one the gate judges: **Verilume 0.27.0 on Apple M5,
macOS arm64**, the median of four runs of `testdata/random-lines-1g.txt` in
[`bench/gate/baseline-desktop-macos-arm64.json`](bench/gate/baseline-desktop-macos-arm64.json),
committed on 24 December 2026, and listed in [What the committed gate
holds](#what-the-committed-gate-holds-0270-macos-arm64) beside the key each number is judged
under. The document names its version, platform and file but not a date — the date lives in the run
directory it was copied from, in `machine.json` — so the date here is the commit's.

The two sections that follow it, [Summary of the 2026-11-24 Windows
run](#summary-of-the-2026-11-24-windows-run) and [Machine and build](#machine-and-build), are about
**BigText 0.14.0 on Windows 11, 24 November 2026 (evening, PC idle, files in the OS cache)**: the
largest corpus anyone has measured this code against, from the project Verilume forked from. They
are kept because a fork has to show what it started from and because no Verilume build has been
run against a 50 GB file yet; where a row is quoted as a Verilume figure elsewhere, that is the
qualifier it needs. Raw reports: [`bench/2026-11-24-windows/`](bench/2026-11-24-windows/). The run
before it (0.12.0, 23 November) is in [Earlier runs](#earlier-runs).

Verilume's own numbers are dated where they are written: [The benchmark gate](#the-benchmark-gate)
says which budgets the committed baselines hold, and
[The JSONL corpus](#the-jsonl-corpus-0270-macos-arm64) carries the 0.27.0 macOS arm64 run of
24 December 2026.

## What the committed gate holds (0.27.0, macOS arm64)

Every row is a key in one of the two committed baseline documents, so these tables can be checked
with one command each:
`verilume-bench --diff bench/gate/baseline-desktop-macos-arm64.json YOUR_RUN.json` for the core
table and `--gate bench/gate/baseline-gui-desktop-macos-arm64.json ...` for the window and footprint
table. The file was in the OS cache and the index cache was warm, which is the state the budgets
were written for; the same file read after a 10 GB write pushed it out of the cache indexes at
3,979 MB/s instead of 48,964.

Core (`verilume-bench`, median of 4, `bench/gate/baseline-desktop-macos-arm64.json`):

| What | Key | Median of 4 |
|---|---|---|
| Open + encoding detect | `open_ms` | 0.816 ms |
| First screen drawn | `first_screen_ms` | 0.126 ms |
| Open → first screen | `open_to_first_screen_ms` | 0.941 ms |
| Background line index | `index_s`, `index_lines` | 0.021 s, 9,069,553 lines |
| Index throughput | `index_mb_s` | 48,964 MB/s |
| Index memory | `index_memory_bytes` | 133 KB (0.0124% of the file) |
| Go to line before indexing | `goto_before_avg_ms` / `goto_before_max_ms` | 0.117 ms / 0.249 ms |
| Go to line after indexing | `goto_after_avg_ms` / `goto_after_max_ms` | 0.118 ms / 0.421 ms |
| Literal search | `literal1_mb_s` | 18,684 MB/s |
| Literal, ignore case | `literal1_icase_mb_s` | 13,376 MB/s |
| Regex, two patterns | `regex1_mb_s` / `regex2_mb_s` | 18,931 MB/s / 18,090 MB/s |
| Replace All | `replace_s`, `replace_mb_s`, `replace_bytes_out` | 0.481 s, 2,131 MB/s, 1,075,960,991 bytes |
| Private memory: opened / indexed / idle | `memory_open_bytes`, `memory_indexed_bytes`, `idle_bytes` | 2.92 MB / 70.2 MB / 269 MB |
| Replace peak private memory | `replace_peak_bytes` | 277 MB |

Window and footprint (`verilume --bench-ui`, median of 3,
`bench/gate/baseline-gui-desktop-macos-arm64.json`, recorded 31 December 2026, Verilume 0.27.0,
Apple M5 10 cores 16 GB, Darwin 27.2.0, `testdata/random-lines-1g.txt` 1,073,741,834 bytes,
1-minute load 3.34–3.64; run directory `bench/2026-12-31-desktop-macos-arm64-gui/`):

| What | Key | Median of 3 |
|---|---|---|
| Window created | `startup_window_created_ms` | 92.0 ms |
| Fonts applied / cost | `startup_fonts_applied_ms` / `startup_fonts_applied_cost_ms` | 92.4 ms / 0.451 ms |
| Launch targets dispatched / cost | `startup_targets_dispatched_ms` / `startup_targets_dispatched_cost_ms` | 92.5 ms / 0.018 ms |
| First frame / cost | `startup_first_frame_ms` / `startup_first_frame_cost_ms` | 100.0 ms / 7.56 ms |
| First paint / cost | `startup_first_paint_ms` / `startup_first_paint_cost_ms` | 131.6 ms / 31.6 ms |
| Open → first screen of text | `first_paint_ms` | 32.8 ms |
| Read + encoding detect (worker) | `open_worker_ms` | 0.968 ms |
| Background line index (window run) | `index_s`, `index_memory_bytes` | 0.024 s, 133 KB |
| Page-down frames after indexing | `scroll_idle_avg_ms` / `scroll_idle_p99_ms` / `scroll_idle_max_ms` | 1.38 ms / 2.16 ms / 2.21 ms |
| Go to line after indexing | `goto_after_avg_ms` / `goto_after_p99_ms` / `goto_after_max_ms` | 1.29 ms / 1.93 ms / 1.93 ms |
| Long-line frame | `long_line_max_ms` | 2.52 ms (500 ms ceiling) |
| Private memory, window open and indexed | `idle_bytes` | 199 MB (199,066,776 bytes) |
| Shipped binary | `binary_bytes` | 44,395,424 bytes |

The three window repeats reported the same 22 keys, and `verilume-bench --gate` judged their median
within budget (exit 0). This 31 December recording refreshes the 30 December one. The shipped binary
grew 41,238,544 → 44,395,424 bytes (+7.7%): the cumulative drift of the features committed since,
not this change alone — a same-machine HEAD build already measured 44,176,224 bytes, so the file
workspace adds only 219,200 (+0.5%), and the absolute 45 MB ceiling still holds. `long_line_max_ms`
joins the promise at 2.52 ms; every timing key landed within ±23% of the old median, most lower.

A recording refuses (exit 2) when the repeats disagree on their key set: on a busy machine the
index job can finish mid-scenario and add the six busy-only `goto_before_*` and `scroll_indexing_*`
keys to one repeat, so the baseline must be recorded on a quiet one.

A single window run after the over-long-line case was added reported `long_line_max_ms` 11.94 ms
against its 500 ms ceiling. Widening row segments from 64 KiB to 1 MiB moved the key to 16.93 ms
(and page-down frames after indexing from 3.58 ms average to 36.13 ms) on the same machine; leaving
the 32 MiB line in one uncapped segment stalled the frame past a 10-minute timeout.

The budgets around these numbers are ratios, not absolutes — a 1.35× allowance on a latency, a 0.75×
floor on a throughput — because the machine's own variance between two quiet runs is larger than
most code changes. `bench/gate/README.md` records which of the 51 rules can fire and which cannot
yet.

### Repair-engine crate split (30 December 2026)

The repair engine moved from the application package into the library crate `verilume-repair` with no logic
change (`crates/verilume-repair/BOUNDARY.md`, `tests/repair-parity/README.md`). Both sides were judged
through the `bench-evidence-loop` runner against the same core baseline and budgets:

```
sh bench/run.sh --suite cli --runs 3 --force --bin-dir target/release \
  --out data/tmp/repair-bench-after-pass4
```

Before (`717055b50b4e`, monolith; `verilume-bench` sha256 `3a5032e3…`, run directory
`data/tmp/repair-bench-before-run`): Apple M5, 10 cores, 16 GB, Darwin 27.2.0,
`testdata/random-lines-1g.txt`, 1-minute load 8.56 → 7.77, `forced: true`, 3 runs, median judged,
**within budget (exit 0)**.

After (`verilume-bench` sha256 `33c84a21…`): the shared machine was busy with other sessions' CPU and
swap work (load 19–27) for every attempt that day; the runner refuses that state without `--force`.
The recorded after run (directory `data/tmp/repair-bench-after-pass4`, load 22.97 → 22.21,
`forced: true`, 3 runs, median judged, exit 1) breached 15 keys. A rerun of the pre-split monolith
binary immediately afterward (directory `data/tmp/repair-bench-before-pass4`, load 25.36 → 26.32,
`forced: true`, 3 runs) breached the same 15 keys. The split build and the monolith control show
the same 15 breaches with mixed directions between them: the split build was slower on open, first
screen and replace, and faster on indexing, search, regex and go-to-line.

| Key | Budget baseline | Before (clean) | After (load 22.97→22.21) | Monolith control (load 25.36→26.32) |
|---|---:|---:|---:|---:|
| `open_ms` | 0.816 ms | 0.769 ms | 2.825 ms | 1.921 ms |
| `first_screen_ms` | 0.126 ms | 0.168 ms | 0.715 ms | 0.312 ms |
| `open_to_first_screen_ms` | 0.941 ms | 0.947 ms | 3.213 ms | 2.130 ms |
| `index_s` / `index_mb_s` | 0.021 s / 48,964 MB/s | 0.021 s / 49,112 MB/s | 0.263 s / 3,895 MB/s | 0.300 s / 3,409 MB/s |
| `goto_before_avg_ms` / `goto_before_max_ms` | 0.117 / 0.249 ms | 0.142 / 0.302 ms | 0.764 / 10.30 ms | 1.217 / 14.48 ms |
| `goto_after_avg_ms` / `goto_after_max_ms` | 0.118 / 0.421 ms | 0.122 / 0.376 ms | 0.457 / 13.08 ms | 0.680 / 113.4 ms |
| `literal1_mb_s` | 18,684 MB/s | 17,676 MB/s | 8,105 MB/s | 8,053 MB/s |
| `literal1_icase_mb_s` | 13,376 MB/s | 10,938 MB/s | 4,101 MB/s | 3,452 MB/s |
| `regex1_mb_s` / `regex2_mb_s` | 18,931 / 18,090 MB/s | 16,986 / 15,958 MB/s | 8,681 / 6,590 MB/s | 8,841 / 5,280 MB/s |
| `replace_s` / `replace_mb_s` | 0.481 s / 2,131 MB/s | 0.466 s / 2,199 MB/s | 2.837 s / 361 MB/s | 1.276 s / 802 MB/s |

The remaining nine judged keys stayed within budget in both loaded runs: `idle_bytes`,
`index_lines`, `index_memory_bytes`, `index_pct_of_file`, `memory_indexed_bytes`,
`memory_open_bytes`, `replace_bytes_out`, `replace_memory_before_bytes`, `replace_peak_bytes`.

The split introduces no code path change, and the extracted workspace member compiles at
`opt-level = 3` like the application — `[profile.release.package."*"]` does not apply to workspace
members. The after breach is therefore recorded as an accepted measurement under the loaded machine
with the figures above, not left implicit; no regression attributable to the split was found to
fix. A fresh within-budget run on a quiet machine remains the follow-up check when the shared host
is idle.

## Summary of the 2026-11-24 Windows run

Each figure is the range over 3 runs (lowest to highest), unless a row says otherwise.

| What | 1 GB | 10 GB | 50 GB |
|---|---|---|---|
| Open → first screen of text drawn (GUI) | 24.2–25.4 ms | 24.3–24.6 ms | 22.8–24.4 ms |
| UI frame while scrolling during indexing (GUI), avg / max | 1.15–1.19 / 1.68 ms (48–66 frames) | 1.05–1.07 / 2.15 ms | 1.07–1.08 / 2.31 ms |
| Go to line before the index is done (GUI frame), avg / max | 1.33–1.42 / 1.86 ms | 1.42–1.48 / 1.93 ms | 1.43–1.46 / 1.84 ms |
| Background line index | 0.22 s | 1.90–1.91 s | 9.7–9.9 s |
| Index memory | 130 KB | 2.03 MB | 8.12 MB |
| Literal search, whole file | 4.43–4.51 GB/s | 4.88–4.99 GB/s | 4.85–4.94 GB/s |
| Regex `id=99\d{4} ` | 4.05–4.22 GB/s | 4.41–4.50 GB/s | 4.51–4.58 GB/s |
| Case-insensitive literal | 4.14–4.18 GB/s | 4.39–4.46 GB/s | 4.55–4.62 GB/s |
| Idle private memory, file open and indexed (GUI) | 98–100 MB | 103 MB | 107–108 MB |
| Replace All, 22.2 M replacements, peak private memory | | 46.6 MB | |

- **What changed since 0.13.0**: the line index counts newlines 16 bytes at a time and on up to
  8 threads, and whole-file searches run on up to 4 threads (contributed by Jahongir Qurbonov,
  see the CHANGELOG). 0.13.0, built the same way from its release commit, ran the core benchmark
  three times right after this run
  ([`bench/2026-11-24-windows/v0.13.0/`](bench/2026-11-24-windows/v0.13.0/)):

  | | 0.13.0 | 0.14.0 |
  |---|---|---|
  | Background line index, 50 GB | 17.8–18.0 s (2.8 GB/s) | 9.7–9.9 s (5.1–5.2 GB/s) |
  | Literal search, 10 GB | 4.16–4.35 GB/s | 4.88–4.99 GB/s |
  | Case-insensitive literal, 10 GB | 2.81–2.89 GB/s | 4.39–4.46 GB/s |
  | Regex `id=99\d{4} `, 10 GB | 3.90–4.19 GB/s | 4.41–4.50 GB/s |
  | Regex `ERROR\] id=\d+ timeout`, 10 GB | 3.66–3.78 GB/s | 4.40–4.49 GB/s |
  | Regex `id=99\d{4} `, UTF-16 (64 MB) | 0.62–0.64 GB/s | 1.59–1.60 GB/s |
  | Case-insensitive literal, UTF-16 (64 MB) | 0.42–0.43 GB/s | 1.20–1.23 GB/s |

  Regular expressions with a literal part were already close to the speed of reading the file on
  one thread, so they gain less from the threads than case-insensitive text does.

- **"First screen drawn" is the time to paint, not to the monitor.** The measurement stops when
  the text has been laid out and painted, before the frame is presented. On this PC the first
  frame that shows a document takes a further ~80 ms to reach the screen (found on
  10 November 2026 with a `glFinish` after the buffer swap; the wait is inside that first swap and
  its cause is not known yet), so text appears on the monitor about 0.1 s after the open
  request. A second file opened as a new tab paints in about 10 ms.
- **The first screen time depends on what else the PC is doing.** An afternoon run the same day,
  with other programs busy, measured 26.5–30.6 ms; the published 0.12.0 and 0.13.0 binaries
  measured the same then (26.6–29.4 ms on the 10 GB file), so the difference was the PC's
  state, not the code. This evening run, with the PC idle, is back at the 23 November level.
- Startup (process start → end of the first frame): 139–157 ms.
- Replace All on 10 GB took 17.1–19.2 s (533–600 MB/s including fsync). As in the earlier run,
  that is the speed of the drive (now 91 % full), not of BigText; the memory figure is the one
  that depends on BigText.

## Machine and build

| | |
|---|---|
| CPU | Intel Core Ultra 9 285, 24 cores |
| RAM | 191 GB |
| OS | Windows 11 Pro 10.0.26300 |
| Drive | Samsung MZVL81T0HELB (NVMe SSD, 1 TB, NTFS), 91 % full |
| GPU / display | NVIDIA RTX 5090, 120 Hz (only matters for the GUI numbers) |
| BigText | 0.14.0, built from `4f675d9` with the version number changed (the release commit) |
| Rust | 1.100.0, `cargo build --release --bins` (opt-level 3, thin LTO, codegen-units 4) |

Only the Windows code path was measured: Windows reads files through memory-mapped views. Linux
and macOS read 64 KB blocks with `pread` instead, so their numbers can differ; they have not been
measured yet (see [Not measured](#not-measured-yet)).

## Release build profile

Chosen on 2026-12-29 by alternating runs of two clean release builds on this machine — Apple M5
(10 cores, 16 GB), Darwin 27.2.0, 1-minute load 4.5–7.3, `testdata/random-lines-1g.txt`
(1,073,741,834 bytes). The previous profile (`opt-level = 3` everywhere, `lto = "thin"`,
`codegen-units = 4`) was compared with the candidate (`opt-level = 3` in the application crate,
dependencies at `opt-level = 2`, `lto = "fat"`, `codegen-units = 1`); both kept
`panic = "unwind"`. Each was built from an empty target directory, and each window measurement is
the median of 6 runs alternating between the two binaries with a fresh state folder per run; core
medians are over 8 alternating runs.

| | Previous (thin LTO, 4 units) | Candidate (fat LTO, 1 unit) |
|---|---|---|
| `verilume` binary | 49.20 MB (51,590,752 bytes) | 39.33 MB (41,241,296 bytes) |
| `verilume-cli` binary | 22.35 MB (23,435,152 bytes) | 18.23 MB (19,112,544 bytes) |
| `cargo build --release` from an empty target dir | 220 s | 473 s |
| `startup_window_created_ms` | 268.2 ms | 134.4 ms |
| `startup_first_frame_ms` / cost | 294.3 ms / 20.8 ms | 154.3 ms / 13.3 ms |
| `startup_first_paint_ms` / cost | 343.3 ms / 42.6 ms | 200.1 ms / 44.3 ms |
| `startup_fonts_applied_cost_ms` | 3.96 ms | 1.30 ms |
| `first_paint_ms` (open → first screen) | 54.1 ms | 51.5 ms |
| `idle_bytes` (window run) | 198.5 MB | 194.8 MB |
| `literal1_mb_s` / `literal1_icase_mb_s` | 16,488 / 10,144 MB/s | 16,905 / 9,608 MB/s |
| `regex1_mb_s` / `regex2_mb_s` | 16,644 / 15,092 MB/s | 16,482 / 15,286 MB/s |
| `replace_mb_s` | 1,409 MB/s | 1,529 MB/s |
| `open_ms` / `first_screen_ms` | 1.41 / 0.18 ms | 1.03 / 0.21 ms |

The candidate wins on size and on launch without costing search throughput (every throughput
ratio is within ±6%, inside the noise of a machine carrying load 5–7). Its price is build time:
just over twice as long from an empty directory, which the release job's 90-minute budget
absorbs. The dependency-level split is the whole of the split Cargo can express in one package:
the byte-moving modules (search, replace, buffers) live in the application crate and stay at
`opt-level = 3`; a per-module level would need a crate split and was not done.

`panic = "unwind"` is kept for the handlers that depend on it: `jobs::catch` (`src/jobs.rs:115`)
turns a panicking worker into an error row instead of a job that never reports back, and
`columnar::guarded` (`src/columnar.rs:427`) turns a damaged columnar file into an error. An abort
would end the process before either ran, with unsaved repairs in flight. The profile comment in
`Cargo.toml` names the same sites.

## Test files

All files come from `gen-testfiles` with fixed seeds, so the same command writes the same bytes on
any machine:

```
scripts/gen-testfiles.sh                         # ~14 GB (Windows: scripts\gen-testfiles.ps1)
scripts/gen-testfiles.sh --only random-lines-50g # the 50 GB file (-Only random-lines-50g)
scripts/gen-testfiles.sh --only jsonl-50g         # the 50 GB JSONL file
```

| File | Size | Lines | Content |
|---|---|---|---|
| `random-lines-1g.txt` | 1 GiB | 9,069,553 | log-like lines: date, time, level, `id=`, random words |
| `random-lines-10g.txt` | 10 GiB | 90,713,192 | the same, 10× |
| `random-lines-50g.txt` | 50 GiB | 453,592,927 | the same, 50× |
| `jsonl-1g.jsonl` | 1 GiB | 5,859,456 | JSON Lines log records, see [The JSONL corpus](#the-jsonl-corpus-0270-macos-arm64) |
| `jsonl-10g.jsonl` | 10 GiB | 58,594,478 | the same, 10× |
| `jsonl-50g.jsonl` | 50 GiB | — | only with `--only jsonl-50g`; not measured yet |
| `single-line-2g.txt` | 2 GiB | 1 | one line of base64 with a marker in the middle |
| `short-lines-100m.txt` | 466 MiB | 100,000,001 | very short lines |
| `utf16le.txt` | 64 MiB | 690,320 | UTF-16 LE text |
| `cp1251.txt` | 64 MiB | 1,091,711 | Windows-1251 (Cyrillic) text |

Sizes and speeds use binary units, as the tools print them: 1 GB = 2³⁰ bytes, 1 GB/s = 2³⁰ bytes
per second.

## Cache state

All numbers are **warm**: the machine's 191 GB of RAM holds the test files in the OS page cache
(each file was read once right before the run), so the drive is not read. This measures
BigText's own work.

A cold start (file not in memory, read from the drive) was **not measured**: this PC cannot evict
64 GB of cache between runs without a reboot. On a cold disk, opening is still a few small reads,
but indexing and searching run at the drive's read speed when that is slower than ~2.5 GB/s. To
measure it elsewhere, empty the cache before each run:

- Windows: Sysinternals RAMMap → Empty → Empty Standby List (as administrator), or reboot.
- Linux: `sync; echo 3 | sudo tee /proc/sys/vm/drop_caches`
- macOS: `sudo purge`

## What each number means

- **Launch stages** (`--bench-ui`, keys `startup_*_ms`): each part of one start measured from the
  moment the process began — the window existing, the settings being read, the fonts being in the
  context, the launch targets being dispatched, the first frame, and the frame that first drew the
  document's own text. A stage a run never reaches is absent from the document rather than reported
  as zero, because a zero passes every budget written for it. One of them needs the run to be told
  to read a settings file at all: `bench/run.sh --suite gui --with-state` lets the warm-up write the
  run's own state folder so the measured repeats return to it, which is the launch a returning
  person gets and the only window run that reports `startup_settings_loaded_ms`.
- **Launch stage costs** (`--bench-ui`, keys `startup_*_cost_ms`): what each of those stages' own
  work took, measured from the previous stage the same run reached. The distance says how long a
  person waited to get there and the cost says where the time went, which are not the same question:
  most of a start belongs to the platform bringing the window up, so work added to the application's
  own setup barely moves a distance and multiplies a cost. The first stage gets no cost key, since
  its cost is its distance, and one number under two keys is two numbers waiting to disagree.
- **Open → first screen of text drawn** (`--bench-ui`): from the open request to the end of the
  egui frame that first paints text from the file, including the wait for that frame. See the
  note above on presenting.
- **UI frame time** (`--bench-ui`): CPU time of one egui frame including BigText's layout, while
  the benchmark presses Page Down every frame (600 frames on the 10 and 50 GB files, as many as fit
  in the indexing time on the 1 GB file). Average, 99th percentile and maximum are in the reports.
  A frame has 16 ms at 60 Hz.
- **Go to line** (`--bench-ui`): the frame that jumps to a pseudo-random line (fixed seed) and lays
  it out. Before the index is done the line's position is estimated, and corrected when the index
  arrives.
- **Over-long line** (`--bench-ui` on the default scroll scenario, key `long_line_max_ms`): after
  the scroll phases, opens a 32 MiB temporary file made of one line, waits for its first paint and
  line index, presses Page Down five times and keeps the worst of those frames. That line is larger
  than the filter line caps, so a layout or draw that scans a whole line on the UI thread moves the
  figure. Its ceiling is absolute (500 ms) and is judged even against a baseline recorded before the
  key existed; the committed window baseline's 21 keys predate it, so a current default window run
  reports 22 quiet keys.
- **Background line index** (`verilume-bench`): the sparse index of the whole file, one 8-byte
  checkpoint per 64 KB, built in the background while the window stays usable. Since 0.14.0 a
  large local file is counted on up to 8 threads, in file order (`BIGTEXT_INDEX_THREADS=1` for
  one); network and removable drives keep one reader.
- **Search** (`verilume-bench`): one pass over the whole file counting every match, in bytes of the
  file per second. The file is searched in 16 MB windows; case-sensitive literal text uses
  `memchr::memmem` on the raw bytes, everything else the `regex` crate, with a 1 MB overlap between
  windows so a match on a window edge is not missed. Since 0.14.0 the windows of a local file
  over 64 MB are searched on up to 4 threads (`BIGTEXT_SEARCH_THREADS=1` for one), and each
  report line says how many; the chunked reading path stays on one thread.
- **Replace All** (`verilume-bench`): `timeout` → `TIMEOUT!` streamed into a new temporary file in
  the same folder, then fsync; wall time and the peak private memory sampled every 20 ms. The
  output is deleted afterwards.
- **Repair read-back overhead** (`verilume-bench`, key `repair_verify_overhead_pct`): writes a
  temporary 231 MiB JSONL records file (1,250,000 records), repairs 64 records in fresh copies with
  the read-back proof off and then on, and times one fresh-open pass over the repaired ranges; the
  key is twice that pass over the proof-off run, as a percentage. Measured through
  `bench/run.sh --suite cli --runs 3 --force` on 2026-12-30 (Apple M5, load 10.01–9.36, forced):
  median 0.0078% (repeats 0.0086%, 0.0078%, 0.0062%), one pass 0.04–0.07 ms against 1.37–1.67 s
  with proof off. That is well inside the 5% ceiling in `thresholds.json`, so the proof stays on by
  default. The proof-on runs took 1.20–1.82 s against 1.37–1.67 s off; that difference is smaller
  than fsync noise, which is why the key times the read-back itself instead of subtracting two
  whole-run times.
- **Private memory**: the process's private bytes (Windows commit charge). About 95 MB of the GUI
  figure is the window, fonts and OpenGL; the core alone holds 12 MB with the 50 GB file open and
  indexed.
- **Long-session cycles** (`--bench-ui FILE --scenario cycles`, keys `cycle_rounds`,
  `cycle_first_idle_bytes`, `cycle_last_idle_bytes`, `cycle_growth_pct`): opens the file, waits for
  its first paint and index, settles 30 frames, samples private memory, closes every tab, settles
  60 frames, samples again, and repeats 6 times in one process. The run passes only when the last
  round's closed idle is within 10% of the first round's; otherwise it prints `cycle verdict: FAIL`
  and exits 1, so `bench/run.sh --suite gui --scenario cycles` records a breach with exit 1 even
  under `--report-only`. Measured 2026-12-29 (Apple M5, 10 cores, 16 GB, Darwin 27.2.0,
  `testdata/random-lines-1g.txt`, 1,073,741,834 bytes, post-close idle after 6 cycles): 159.41 MB →
  163.81 MB (+2.8%) and 169.61 MB → 176.80 MB (+4.2%), both PASS; growth observed across probes on
  this machine ranged from +0.8% to +5.2%.

## How to run it

```
scripts\bench.ps1            # Windows: core and GUI, 3 runs, reports in target\bench\<date>\
scripts/bench.sh             # Linux/macOS: core only
```

The GUI benchmark opens a real window so it can paint at the rate a person's does, but places it
off screen under the `Prohibited` activation policy with its windows veiled and not clickable, so
it takes no focus and leaves the desktop alone. Leave the machine otherwise idle while it runs. One GUI run by hand:

```
target/release/verilume --bench-ui testdata/random-lines-10g.txt --report report.txt
target/release/verilume --bench-ui FILE --scenario "search:timeout connection" --report r.txt
target/release/verilume --bench-ui FILE --scenario close-search --report r.txt
target/release/verilume --bench-ui FILE --scenario cycles --report r.txt
```

## The benchmark gate

A benchmark that only prints sentences cannot stop a merge. The bench binary therefore writes the
same numbers as JSON and judges them:

```
verilume-bench FILE --json RUN.json          # one run as an object the gate reads
verilume-bench --merge OUT RUN...            # the middle of several runs, as a baseline document,
                                             # printing what it does to a baseline already there
verilume-bench --gate BASELINE THRESHOLDS RUN...   # judge the runs, exit non-zero on a regression
verilume-bench --diff OLD NEW                # what one document changes in another, per metric
```

`bench/run.sh` is the command a person runs: it checks the machine, warms up, repeats, merges, and
judges — one run directory and one verdict. The **median of the runs** is what gets judged, because
one run on a shared runner is a coin flip: the worst of three blames the code for a noisy neighbour
and the best hides a real slowdown. `verilume --bench-ui FILE --report R --bench-json RUN.json`
writes the window half of the same shape. `bench/gate/README.md` is the runner's record: exit codes,
the messages every refusal prints, which budgets can actually fire, and how a window run stays off
the desktop.

Every judged set starts with a run nobody judges, to put the file in the OS cache. Without it the
first run measures the disk: the 1 GB fixture indexes at 3,979 MB/s when a 10 GB write has evicted
it and at 48,964 MB/s once cached, so a script that forgot the warmup reports a twelve-fold
"regression" in code
that did not change.

Three things break the gate, not only slowness: a metric that moves past its budget, a metric the
baseline reports and a run stops reporting, and a metric a run reports that has no budget at all. A
limit cannot be dodged by disappearing, nor by adding a cost nobody budgeted. A new ratio-only
metric with a rule passes once, because there is nothing to compare it with yet, and the next
committed baseline judges it; the same metric with an absolute max or min is judged the first time
a run reports it, baseline or not; a new metric without any rule fails on the run that introduced
it.

Nothing is judged across machines: a run document stamps the platform it was measured on, and
`--gate` and `--merge` refuse numbers that name different machines rather than averaging them. A
baseline with no stamp is refused as well, because a promise that does not say whose machine it
was made on is nobody's. The same holds for the input: a document names the file it measured, and
a median of runs over two files, or a record aimed at a baseline made for another one, is refused
— `index_mb_s` from a 1 GB file is not a promise about a 10 GB file, and the gap between them is
the file, not the code. The class in a baseline's file name has to be the machine the recorder is
standing on, and `bench/run.sh` refuses one that is not, with no override.

### Where the numbers live

`bench/gate/thresholds.json` holds the budget of every metric; `bench/gate/baseline-<class>.json`
holds the accepted numbers of one machine class and `bench/gate/baseline-gui-<class>.json` the
window half of it. Two files per class because a budget is read only for a metric the baseline
names: one document holding both suites would report the other half as vanished. The classes are the
four CI runners (`linux-x64`, `macos-arm64`, `macos-x64`, `windows-x64`) plus `desktop-macos-arm64`
for a developer machine, whose
files are named the same way and judged by the same budget file: the ratios are a class's own
history, and the `max` and `min` entries are the ceilings the product promises however fast the box
is. `baseline-desktop-macos-arm64.json` is the median of four runs of `random-lines-1g.txt` on an
Apple M5 with 16 GB of RAM, file in the OS cache, Verilume 0.27.0, 24 December 2026.
`baseline-gui-desktop-macos-arm64.json` is the median of three window runs of the same file on the
same machine on 30 December 2026 (1-minute load 5.98–6.49), recorded by
`bench/run.sh --suite gui --runs 3 --record` and filed in
`bench/2026-12-30-desktop-macos-arm64-gui/`.

| Kind | What fails it | Metrics |
|---|---|---|
| latency | above 1.35× the baseline | `open_ms`, `first_screen_ms`, `open_to_first_screen_ms`, `index_s`, `replace_s`, `open_worker_ms`, `first_paint_ms`, `startup_first_frame_ms`, the two `scroll_*_avg_ms`, and the launch distances `startup_window_created_ms`, `startup_fonts_applied_ms`, `startup_targets_dispatched_ms`, `startup_first_paint_ms` |
| latency, looser | above 1.5× | every `*_p99_ms`, plus `goto_before_avg_ms`, `goto_after_avg_ms` and the two launch frame costs `startup_first_frame_cost_ms`, `startup_first_paint_cost_ms` |
| latency, loosest | above 2.0× | every `*_max_ms`: one scheduling hiccup must not fail a job |
| throughput | below 0.75× the baseline | `index_mb_s`, `literal1_mb_s`, `literal1_icase_mb_s`, `regex1_mb_s`, `regex2_mb_s`, `replace_mb_s` |
| memory | above 1.25×, or 1.5× | `index_*_bytes`, `index_pct_of_file`, `memory_indexed_bytes`, `replace_peak_bytes`, `idle_bytes`; 1.5× for `memory_open_bytes` and `replace_memory_before_bytes`; 1.05× for `binary_bytes` |
| absolute | past the `max` (or `min`), however fast the box | `open_ms` ≤ 900, `first_screen_ms` and `first_paint_ms` ≤ 1500, `open_to_first_screen_ms` ≤ 2500, `startup_first_frame_ms` ≤ 6000, the earlier launch distances `startup_window_created_ms` ≤ 4000, `startup_fonts_applied_ms` ≤ 4500, `startup_targets_dispatched_ms` ≤ 5000 and `startup_first_paint_ms` ≤ 6500, the four setup costs `startup_fonts_applied_cost_ms` ≤ 250, `startup_targets_dispatched_cost_ms` ≤ 150, `startup_first_frame_cost_ms` ≤ 1500, `startup_first_paint_cost_ms` ≤ 2000, the binaries `binary_bytes` ≤ 45,000,000 and `light_binary_bytes` ≤ 34,000,000, the over-long line `long_line_max_ms` ≤ 500, the repair read-back `repair_verify_overhead_pct` ≤ 5, and the cycle footprint `cycle_growth_pct` ≤ 10 with `cycle_rounds` = 6 |
| exact | not the fixture's number | `index_lines` = 9,069,553 and `replace_bytes_out` = 1,075,960,991: the seed is fixed, so a run that disagrees mis-indexed or mis-wrote |

### Where it runs

- [`.github/workflows/build.yml`](.github/workflows/build.yml), job `bench-gate`: every pull request
  and every push to `main` runs `bench/run.sh --suite cli --platform linux-x64` against the binaries
  the `build` job just packaged, so the merge produces one dated run directory and a `machine.json`
  rather than three shell loops that a desktop script has to imitate. It judges those numbers only
  when `bench/gate/baseline-linux-x64.json` is committed; until it is, the job files them and says
  *linux-x64 is measured here and promised nowhere* instead of failing a pull request on a shared
  runner's own variance.
- [`.github/workflows/bench.yml`](.github/workflows/bench.yml), step `Gate`: the weekly run and a
  manual run bench the *published* binaries of all four platforms and judge them, which is the
  number a release is announced against. Dispatch it with `ref` set to a branch, tag or commit to
  build and bench that source instead of a release — that is how a slowdown is caught before it
  merges. Dispatch it with `gate: off` for the first run of a machine class and commit the job's
  `out/gate-median.json` as that class's baseline by hand.

A machine class with no committed baseline cannot pass quietly and cannot be judged: `bench.yml`
with `gate: on` fails the job naming the file to commit, `bench/run.sh` refuses to gate at all
without one, and `verilume-bench --gate` refuses a baseline that was never stamped with a platform
or a file. A budget nobody can read is not a budget.

No workflow writes a baseline: `bench/run.sh --record` on a machine the operator is sitting at is
the only path, because a runner's neighbours move a latency more than a commit does. The class
gated today is `desktop-macos-arm64`, and it has both halves committed: the core baseline
(`baseline-desktop-macos-arm64.json`) and the 21-key window and footprint baseline
(`baseline-gui-desktop-macos-arm64.json`). No CI class has a committed baseline, no other class has
a window baseline, and `bench.yml` and `build.yml` still run the core suite only, so the window
half is judged where someone runs the window suite by hand. And no push to `main` has yet started
the `build` workflow on this repository — its runs so far are manual dispatches — so until that
changes a regression is stopped by the local script and by the weekly and tag runs, not by a pull
request.

One failure deserves a re-run instead of a wider budget: a `*_max_ms` on a desktop. Four quiet runs
of the judged set put `goto_after_max_ms` at 0.287–0.423 ms, and the same set run while a build was
live reported 2.712 ms — one frame, no other number moved. The budget is 2× the baseline precisely
because the worst frame is the one a scheduler touches, and the gate is loud about it on purpose: the
answer is to run the set again on a quiet machine, not to edit `thresholds.json` until the noise fits.

### The launch a person gets (`--with-state`)

Every gated window run starts with persistence off so a measurement cannot read or overwrite
anyone's settings — and such a launch never opens `state.txt`, so the stage that measures it had no
number to commit. `VERILUME_BENCH_PERSIST=1`, set by `bench/run.sh --suite gui --with-state`, lets
the warm-up write the run's own state folder and the measured repeats return to a populated one. The
run document records which of the three launches it measured, and `--no-state` with `--with-state` is
refused as a contradiction.

The committed comparison is three repeats of each launch on 30 December 2026, Apple M5 (10 cores,
16 GB), Darwin 27.2.0, Verilume 0.27.0, `testdata/random-lines-1g.txt` (1,073,741,834 bytes):
the fresh launch is `bench/gate/baseline-gui-desktop-macos-arm64.json` (filed in
`bench/2026-12-30-desktop-macos-arm64-gui/`, 1-minute load 5.98–6.49), and the returning launch is
the median in `bench/2026-12-30-desktop-macos-arm64-gui-with-state/median-gui.json`, recorded with
`--with-state` (`state: isolated-home+settings`, 1-minute load 6.90–9.84) against a local baseline
path rather than a second committed baseline.

| stage | fresh launch (ms) | returning launch with saved settings (ms) |
|---|---|---|
| window created | 107.0 | 108.3 |
| settings read | not read | 108.7 (cost 0.44) |
| fonts applied | 107.4 (cost 0.455) | 109.3 (cost 0.633) |
| launch targets dispatched | 107.5 (cost 0.016) | 109.3 (cost 0.005) |
| first frame | 117.2 (cost 7.11) | 121.7 (cost 12.31) |
| first paint | 152.9 (cost 33.9) | 121.8 (cost 0.139) |
| open → first screen of text (`first_paint_ms`) | 35.1 | 5.8 |
| idle private memory | 196.3 MB | 201.7 MB |

The returning launch restores the saved session, including the fixture tab the warm-up left open,
so its first frame already paints the document: `first_paint_ms` falls from 35.1 ms to 5.8 ms and
the separate first-paint stage has almost nothing left to do (0.14 ms later), while the frame itself
costs more (12.31 ms against 7.11 ms). `startup_settings_loaded_ms` and
`startup_settings_loaded_cost_ms` are reported only by this launch and are deliberately ungated: no
rule names them in `bench/gate/thresholds.json`, and gating a `--with-state` run against the
committed fresh baseline fails with `no budget for startup_settings_loaded_ms: add a rule to the
thresholds file`. The committed gate baseline therefore stays on the fresh launch, which the gate
can repeat without settings.

Earlier single observations of the settings path (29 December 2026, before lazy log formats) showed
what the split was for: a planted 122 KB settings file with 600 `log_format=` lines cost 7.8 ms to
read and 358 ms to apply, while the same file without those lines cost 0.7 ms and 16.7 ms. The read
was never the problem; compiling the format registry before the first frame was, and it is lazy by
default now. The earlier first-launch figure — 1,337 ms to the window existing against 292 ms for a
repeat — was the platform bringing the binary and fixture in, not the settings read.

### Re-baselining

After a change that is faster, or after a deliberate budget change:

```
bench/run.sh --suite cli --runs 4 --record      # and --suite gui --record for the window half
```

Keep Replace All in the runs, or the new baseline stops reporting `replace_*` and the gate fails on
the missing numbers. The runner refuses to record fewer than three repeats, refuses a machine that
is busy, prints the per-metric movement against the baseline it is about to replace, and leaves the
median document in the run directory so the promise can be read beside the runs it came from.

Commit the baseline in the same change, so the next one is judged against it. Never edit a baseline
to silence a red gate: the line the gate prints names the number that moved and what it used to be,
which is the whole point of having it. `git log -p bench/gate` is the history of what the product
promised, and an unexplained change there is the thing to ask about in review.

## Other results of this run

- **2 GB single line**: first screen drawn 25.5–28.3 ms; Page Down frames while indexing avg
  1.84–1.87 ms, max 2.21 ms (the third run drew 486 frames instead of 113–131, at 0.25 ms on
  average); index 0.40–0.41 s; literal search 4.72–4.79 GB/s.
- **Encodings** (64 MB files, so the 4 search threads have few windows each): UTF-16 LE literal
  3.17–3.30 GB/s, regex 1.59–1.61 GB/s, case-insensitive 1.20–1.23 GB/s; Windows-1251 literal
  2.49–3.46 GB/s, regex 1.38–1.42 GB/s, case-insensitive 1.31–1.35 GB/s (decoded text). With
  0.12.0 these regexes ran at 0.50–0.72 GB/s.
- **Chunked reading** (forced on the 1 GB file; used on Windows for network, removable and optical
  drives): first screen 1.4 ms in the core, index 0.20–0.21 s, literal search 3.57–3.66 GB/s on
  one thread, 67 MB private memory (64 MB block cache).
- **Find All through the window** (one run each): 10 GB, 432,862 matches in 2.37 s (4.2 GB/s;
  3.31 s with 0.12.0). On 50 GB the list stops at its cap of 1,000,000 results, reached after
  4.9 s (7.2 s with 0.12.0).
- **Closing during work** (10 GB, at 5 % of a Find All and of a Replace All on disk): the program
  exits at once (each whole run, start included, took about 1 s), the file is unchanged and no
  temporary file is left.

### The JSONL corpus (0.27.0, macOS arm64)

`testdata/jsonl-1g.jsonl` and `jsonl-10g.jsonl` come from `gen-testfiles --only jsonl-1g` (fixed seed
`0x20261103`, so 1 GB is the head of 10 GB): one JSON object per line, 120–260 bytes, keys in the
order the tooling reads them (`ts`, `level`, `svc`, `pod`, `req_id`, `latency_ms`, `bytes`, `msg`),
a wall clock that advances 0.12–1.0 s per record from 2026-11-03, 77% `INFO`, and about one line in
4096 carrying a multi-byte message so the codec path is exercised. This is the shape real users open
Verilume for — a service's log dump — which the space-separated corpus above does not test.

One run each, not a median: Apple M5 with 16 GB of RAM, 24 December 2026, the file in
the OS cache. The raw report of that pass was not committed and no longer exists here,
so these rows carry no gate — they are a statement of what one afternoon measured.
`bench/run.sh --suite cli --fixture testdata/jsonl-1g.jsonl --runs 3` produces the median that
would.

| | `jsonl-1g.jsonl` | `jsonl-10g.jsonl` |
|---|---|---|
| Open + encoding detect | 0.96 ms | 1.39 ms |
| First screen | 0.123 ms (60 rows) | 0.138 ms (60 rows) |
| Go to line, before indexing | 0.119 ms avg, 0.321 ms max | 0.470 ms avg, 3.329 ms max |
| Index | 0.021 s, 5,859,456 lines | 1.81 s, 58,594,478 lines |
| Index throughput | 48,248 MB/s | 5,647 MB/s |
| Index memory | 130 KB (0.0124% of file) | 2.03 MB (0.0198%) |
| Private memory, open + indexed | 67.4 MB | 70.7 MB |
| Go to line, after indexing | 0.113 ms avg, 0.311 ms max | 0.425 ms avg, 2.908 ms max |
| Literal search | 19,426 MB/s | 6,859 MB/s |
| Literal, ignore case | 16,723 MB/s | 6,710 MB/s |
| Regex (`id=99\d{4} `) | 19,013 MB/s | 6,604 MB/s |
| Regex (`ERROR\] id=\d+ timeout`) | 19,138 MB/s | 6,449 MB/s |
| Replace All | 0.255 s, 4,015 MB/s, 836,593 replacements | not run (would write another 10 GB) |
| Private memory, idle | 264 MB | 256 MB |

Two honest caveats, both of which the gate exists to keep visible:

- **The search numbers are scan throughput, not match-finding.** The default patterns come from the
  log-line corpus and match nothing here: every literal and regex row above found 0 matches. Only
  Replace All (on `timeout`) actually found lines — 836,593 of them, one byte each, which is why the
  output is 1,074,578,457 bytes for a 1,073,741,864-byte input.
- **The 10 GB row is cache-assisted.** The file had just been written on a 16 GB machine, so the OS
  held a large part of it and the rest came from the SSD; it is not a cold-read number. The same 1 GB
  file indexes at 3,979 MB/s when a 10 GB write has pushed it out of the cache, which is the whole
  reason the judged runs use a cached file and never a raw first read.

## Linux, macOS and Windows on GitHub runners

The [bench workflow](.github/workflows/bench.yml) ran the core benchmark (`verilume-bench`, no
window) with the published 0.14.0 binaries on four GitHub-hosted runners, 3 runs each, on
25 November 2026. Raw reports: [`bench/2026-11-25-ci/`](bench/2026-11-25-ci/); the 0.12.0 run of
23 November is in [`bench/2026-11-23-ci/`](bench/2026-11-23-ci/). Runners are shared virtual
machines with 3–4 cores, so the numbers vary between runs (the ranges are wide) and are lower
than a desktop's. They show how the Linux and macOS reading path (`pread`) behaves, not what a
user's PC does.

| | Linux x64 | macOS arm64 | macOS x64 (Intel) | Windows x64 |
|---|---|---|---|---|
| Runner | AMD EPYC 7763, 4 vCPU, 16 GB | Apple M1 (virtual), 3 cores, 7 GB | Intel i7-8700B, 4 cores, 14 GB | AMD EPYC 7763, 4 vCPU, 16 GB |
| Open → first screen laid out (core), 1 / 10 GB | 2.6–2.7 / 2.7–3.8 ms | 3.6–5.3 / 8.7–17.7 ms | 5.5–13.5 / 46.5–48.5 ms | 3.0–5.0 / 3.2–3.4 ms |
| Background line index, 1 GB | 0.40–0.41 s | 0.88–1.10 s | 1.01–2.31 s | 2.35–3.80 s |
| Background line index, 10 GB | 6.6–7.2 s | 9.3–10.0 s | 11.1–14.6 s | 21.2–26.1 s |
| Literal search, 1 / 10 GB | 3.76–4.08 / 4.35–4.37 GB/s | 1.59–3.95 / 1.38–1.83 GB/s | 1.81–4.51 / 0.20–0.79 GB/s | 4.96–5.36 / 5.54–6.21 GB/s |
| Case-insensitive search, 1 / 10 GB | 2.96–3.12 / 3.20–3.23 GB/s | 3.20–4.59 / 0.72–1.75 GB/s | 1.73–3.33 / 0.85–1.51 GB/s | 3.92–4.25 / 4.63–4.95 GB/s |
| Regex `id=99\d{4} `, 1 / 10 GB | 3.56–7.39 / 7.39–8.74 GB/s | 6.91–8.66 / 1.16–1.64 GB/s | 3.49–5.09 / 0.66–1.52 GB/s | 4.62–5.66 / 5.34–5.74 GB/s |
| Replace All, 1 GB (2.2 M replacements, with fsync) | 3.48–3.93 s | 0.80–1.19 s | 2.27–3.54 s | 2.91–4.00 s, 43.4–43.8 MB peak |

- **"Open → first screen" here is the core figure** (the text of the first screen read and laid
  out, no window), not the GUI's "drawn" time in the summary above.
- **0.12.0 → 0.14.0 on the Linux runner**, which had the same processor model both days:
  - background index, 1 GB: 0.84–0.87 → 0.40–0.41 s;
  - background index, 10 GB: 10.1–10.9 → 6.6–7.2 s (about 1.0 → 1.4–1.6 GB/s);
  - on 10 GB, literal search 2.22 → 4.35–4.37 GB/s, case-insensitive 1.41–1.45 → 3.20–3.23 GB/s
    and the regex 2.05–2.09 → 7.39–8.74 GB/s;
  - regex in UTF-16: 0.28–0.29 → 0.61–0.64 GB/s; in Windows-1251: 0.24 → 0.56–0.63 GB/s.

  Replace All stayed at the drive's speed (3.62–4.02 → 3.48–3.93 s).
- **On the Linux runner the regular expressions ran faster than the literal search** on 10 GB in
  every run (7.4–8.7 against 4.4 GB/s). On the PC the literal search is the faster one. On
  8 December 2026 this showed only on runners with an AMD EPYC 7763, not on a 9V74 (see
  [A cached file on the runners](#a-cached-file-on-the-runners-0220)).
- **The Windows runner had a different processor than on 23 November** (AMD EPYC 7763 instead of
  Intel Xeon 6973P-C), so its numbers are not compared with 0.12.0's. Its background index stayed
  at 0.27–0.48 GB/s (50 GB would take about 2 minutes there): on Windows the reads of one file
  queue up, so counting on several threads adds little. Scrolling and Go to line do not wait for
  the index. The cause was found on 7 December 2026: Windows serializes the reads of a file
  handle opened for synchronous I/O, so the threads waited for one another (one request at a time
  to the disk as well). Since then each thread reads through a handle of its own; on the PC the
  line index of a cached 4 GB file went from 4.7 to 16.5 GB/s. With 0.22.0 the Windows runner
  still indexed at about 0.4 GB/s in this benchmark, because there the 10 GB file keeps evicting
  the others from its 16 GB of memory and every run reads its disk: the same runner indexes a
  cached 1 GB file at 14 GB/s, see [A cached file on the runners](#a-cached-file-on-the-runners-0220).
- **The 10 GB file does not fit in the macOS arm64 runner's 7 GB of memory**, so its 10 GB
  searches read the disk.
- **The macOS runners indexed faster than with 0.12.0.** 10 GB took 9.3–10.0 s instead of
  11.5–12.9 s on Apple M1, and 11.1–14.6 s instead of 28.7–180 s on Intel. Their disks vary from
  day to day, so the gain is not measured cleanly.
- **Memory** is not measured on macOS (`n/a` in the reports), and on Linux the figure at the end
  changed from 10 MB to 161 MB between identical runs, so it is left out.
- **Intel Macs**: the macOS x64 build ran the core benchmark on every test file; the window itself
  was not tested there.

### A cached file on the runners (0.22.0)

On 8 December 2026 the bench workflow's `cached` set read the 1 GB test file once and then ran
the core benchmark on it 3 times in a row, so the file came from memory and not from the
runner's disk: once with the published 0.22.0 binaries and once with 0.21.0's. Raw reports:
[`bench/2026-12-08-ci-cached/`](bench/2026-12-08-ci-cached/) (`cached-io.txt` is the I/O test:
how fast one thread of the runner reads the cached file).

| 1 GB, cached, 0.22.0 | Linux x64 | macOS arm64 | macOS x64 (Intel) | Windows x64 |
|---|---|---|---|---|
| Runner | AMD EPYC 9V74, 4 vCPU, 16 GB | Apple M1 (virtual), 3 cores, 7 GB | Intel i7-8700B, 4 cores, 14 GB | AMD EPYC 9V74, 4 vCPU, 16 GB |
| Background line index | 0.03 s (29.6–31.2 GB/s) | 0.05–0.07 s (14.8–18.2 GB/s) | 0.04–0.05 s (18.8–22.3 GB/s) | 0.07 s (13.9–14.2 GB/s) |
| Literal search | 10.96–11.57 GB/s | 6.08–8.80 GB/s | 5.52–5.77 GB/s | 8.72–9.65 GB/s |
| Case-insensitive search | 6.75–6.89 GB/s | 4.58–5.39 GB/s | 2.95–3.96 GB/s | 5.84–6.00 GB/s |
| Regex `id=99\d{4} ` | 8.51–10.11 GB/s | 8.60–9.12 GB/s | 4.55–5.80 GB/s | 8.15–8.94 GB/s |
| One thread reading the file (I/O test) | 10.15 GB/s | 4.99 GB/s | 4.14 GB/s | 8.26 GB/s |

- **The 0.4 GB/s of the Windows runner was its disk.** In the full benchmark the same runner type
  indexed 1 GB in 1.37–2.46 s; from memory it takes 0.07 s, 20–35 times less.
- **On Windows the threads now read at the same time.** The two runs did not get the same
  processor, so compare each with its own runner's single-thread reading speed: with 0.21.0
  (AMD EPYC 7763) the index ran at 4.0–4.9 GB/s, no faster than one thread reading the file
  (5.3 GB/s); with 0.22.0 (EPYC 9V74) at 13.9–14.2 GB/s, 1.7 times one thread (8.3 GB/s). On
  Linux, where nothing changed between the two versions, the index was 1.0 and 3.0 times one
  thread.
- **The runners' processors differ from run to run**, also on the same day: Linux and Windows got
  an AMD EPYC 7763 for 0.21.0 and a 9V74 for 0.22.0, and on the 7763 one thread read the cached
  file at only 2.4 GB/s on Linux (mapped views of it: 18–19 GB/s). Figures from different runs
  are compared only through such ratios.
- **On the EPYC 7763 the literal search is slower than the regex** (Linux, 0.21.0: 3.96–4.06
  against 7.41–7.77 GB/s, as on 25 November), on the 9V74 it is not (10.96–11.57 against
  8.51–10.11 GB/s), so it depends on the processor.
- **A disk is still a disk**: a file that is not cached is read at the drive's speed (0.9–1.1
  GB/s on the test PC's NVMe drive with 8 threads), and the index cannot be faster than that.

## Earlier runs

| | 0.1.0, 24 Oct 2026 | 0.12.0, 23 Nov 2026 | 0.14.0, 24 Nov 2026 |
|---|---|---|---|
| Open → first screen drawn, 1–50 GB | 41–46 ms | 21.9–25.5 ms | 22.8–25.4 ms |
| Literal search, 10 and 50 GB | 2.4–2.5 GB/s | 3.58–4.32 GB/s | 4.85–4.99 GB/s |
| Case-insensitive search, 1–50 GB | | 2.38–2.85 GB/s | 4.14–4.62 GB/s |
| Index throughput | 2.2–2.7 GB/s | 2.4–2.7 GB/s | 4.4–5.3 GB/s |
| Background index, 50 GB | | 18.6–19.3 s | 9.7–9.9 s |
| Idle memory, 50 GB open (GUI) | 107 MB | 108 MB | 107–108 MB |
| Startup → first frame | 159–185 ms | 138–150 ms | 139–157 ms |
| Replace All, 10 GB | 11.3 s, 46 MB peak | 16.8–28.9 s (drive-bound), 46.5–62.5 MB peak | 17.1–19.2 s (drive-bound), 46.6 MB peak |

All on the same PC, in the same way. The 0.1.0 reports were not kept; the others are in
[`bench/2026-11-23-windows/`](bench/2026-11-23-windows/) and
[`bench/2026-11-24-windows/`](bench/2026-11-24-windows/).

## Comparing with other editors

A first comparison ran on 24 November 2026 on the same PC (Intel Core Ultra 9 285, 191 GB,
Windows 11, files in the OS cache), 3 runs per editor and file, with
[`scripts/compare-editors.py`](scripts/compare-editors.py). Raw data:
[`bench/2026-11-24-compare/`](bench/2026-11-24-compare/). The files are `random-lines-1g.txt` and
`-10g.txt` with 120 lines of full blocks in front, so a look at the window shows whether the
file's text is on screen.

What is measured, the same way for every editor, from outside: **busy** is the time from
starting the editor with the file until its processes together used under 3 % of one core for
2 s (it finished loading or indexing the file, or stopped at a question), and **memory** is the
private memory of all its processes then.

| Editor | 1 GB file | 10 GB file |
|---|---|---|
| BigText (main, `ce05f24`) | text shown; busy 1.1–2.4 s; 93–95 MB | text shown; busy 4.4–4.7 s; 92–95 MB |
| klogg 22.06 | text shown; busy 1.6–1.8 s; 91–95 MB | text shown; busy 10.0 s; 283–284 MB |
| Notepad++ 8.9.9.1 (64-bit, portable) | loaded whole (9,069,793 lines); busy 2.4–3.9 s; 1,177–1,178 MB | stops at "Opening huge file warning" before loading |
| VS Code 1.147 (new profile, no extensions) | "not displayed … because it is very large", **Open Anyway** button; 1,424–1,682 MB | the same message; 1,449–1,474 MB |

- **This is not a first-screen time.** BigText shows its first screen long before it is idle:
  its busy time is mostly the background line index, which other editors also do (klogg) or
  replace by loading the whole file (Notepad++). Timing when text first appears needs a screen
  recording of each editor: capturing windows was tried and is not reliable (BigText's OpenGL
  window comes out blank, half-painted windows fool a pixel test), so no first-screen times are
  published for other editors, and the summary's first-screen times are BigText's own
  measurement.
- **VS Code and Notepad++ were left at their defaults.** VS Code's limit can be raised and
  Notepad++'s warning answered; then they load the file into memory, which these runs did not
  measure. VS Code's memory above is its own, with the file not loaded.
- The editors ran with settings of their own (a new VS Code profile, Notepad++'s portable
  folder, BigText without saved state; klogg's settings were put back after), one at a time,
  with every process ended after each run.
- Frames of each editor's window at the end of each run were checked by eye and not kept.

## Rejected: workspace search cache

A manifest-scoped search cache was built and benchmarked on 31 December 2026 against the live
`workspace search`: 8,000 small text files (30 lines each) under 10 folders, a rare search term
with 83 matching lines, the release `verilume-cli` of 0.27.0 on macOS arm64, three measured runs
after one warm-up, each run using an isolated empty `HOME` so the default cache location was the
run's own state folder. Warm results and live results printed identical JSON and the same exit
code. Measured medians:

| What | Wall time |
|---|---|
| Cold `workspace cache sync` (first fill) | 1,674 ms |
| Warm `workspace cache sync` no-op validation | 518 ms |
| Warm total (no-op sync plus cached search) | 1,084 ms |
| Live `workspace search --no-cache` | 413 ms |

The warm path was **0.38×** the live scan (2.6 times slower), far below the 1.5× threshold set
before measuring. On a corpus of small files in the OS page cache the live parallel scan is
already faster than re-validating every entry and walking a cache file, so the persistent cache
and its GUI/CLI wiring were removed instead of being shipped. The measurement and this decision
are the record; no cache commands or automatic sync remain in the product. `workspace search`
stays a read-only live scan.

## Not measured yet

- A cold disk, a hard disk, a network drive or a USB stick.
- Linux and macOS on a real PC (only on shared GitHub runners so far, see above), and the GUI
  benchmark on them.
- Files larger than RAM.
- The time to present the first frame, after its cause is understood.
- `jsonl-50g.jsonl`. The 50 GB text files were measured; the JSONL generator accepts the same
  `--only jsonl-50g`, but 50 GB of records plus the copy Replace All writes needs the disk for it.
- The GUI half of the gate has a runner (`bench/run.sh --suite gui`) and 18 judged keys, but no
  committed baseline, so nothing on `main` is yet checked against a window promise. Recording one
  needs a machine quiet enough that a frame time means something; `bench/gate/README.md` states the
  load it refuses.
- Durations in `FEATURES.md` that no baseline holds: the about 1 GB/s background index pass, the 0.6
  s and ~2 MB for a 1 GB versus 1 GB diff, the 7 µs a rendered table row costs, the 40 ms a folder
  walk takes. Each is one run on the machine of the commit that wrote it; a `bench/run.sh --record`
  median is what turns a figure into a promise, and none of these keys exists in `thresholds.json`
  yet.
- Runner baselines. `bench/gate/baseline-linux-x64.json` and the other three classes come from
  a `--record` run on that class, which only `bench/run.sh` is allowed to make; until each is
  committed, that class's gate step fails with the file to commit instead of passing.
