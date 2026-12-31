# The benchmark gate

One command, one verdict: `bench/run.sh`. It warms up, repeats, takes the median, and judges that
median against a committed baseline under a committed budget. What is here is the record of what the
gate actually does, measured rather than intended, and the rules for changing it.

`BENCHMARKS.md` explains what each number measures and why the budgets are where they are. This file
is about the machinery: which files it reads, which budgets can fire, what the exit codes mean, and
what is not yet gated.

## The files

| File | What it holds |
|---|---|
| `thresholds.json` | 56 entries: 5 `_`-prefixed notes and 51 rules, one per metric |
| `baseline-<class>.json` | the median run of the core suite on one machine class |
| `baseline-gui-<class>.json` | the median run of the window suite on that class |

A budget is read only for a metric the baseline names, so the two suites cannot share one file: a
core baseline has no `first_paint_ms` and a window baseline has no `regex1_mb_s`. The classes are
the four CI runners (`linux-x64`, `macos-arm64`, `macos-x64`, `windows-x64`) and `desktop-*` for a
developer machine; `bench/run.sh` derives its own class from `uname -sm`.

## Closing a change on the desktop

`data/gate.sh <tag>` is the tracked desktop closure script: its six build and test steps are
followed by `7-bench-cli` (`bench/run.sh --suite cli --runs 3`) and `8-bench-window`
(`bench/run.sh --suite gui --runs 3`). Each bench step prints the runner's `core:` and `window:`
verdict lines and fails the round when the run breaches; when its binary, the 1 GB fixture or (for
the window step) a display is unavailable it prints `SKIP <step>: <reason>` and the round
continues. The runner's own guards remain: a busy machine or a volume below 25 GB stops the step
with exit 2 unless `GATE_BENCH_FORCE=1` is set, which passes `--force` through for verifying the
wiring and records `"forced": true` in `machine.json`. Logs and run directories stay under
`data/tmp/`.

## What the gate fails on

Three things, all of them measured rather than assumed, each exit 1:

```
first_screen_ms: 0.126 -> 0.186 (over the 1.35x budget)                 a number that moved
regex1_mb_s is no longer reported (was 18930.975)                       a number that vanished
no budget for brand_new_metric: add a rule to the thresholds file       a number nobody budgeted
```

A judged run also ends with the tally, naming the file the promise lives in:
`15 benchmark regressions against "bench/gate/baseline-desktop-macos-arm64.json"`.

The second and third are the reason the gate is worth having: a metric that stops being reported has
not been optimised away, and a cost nobody wrote a rule for is not free. Verified by injecting each
one into a copy of a run document; the committed baseline was not touched.

`bench/run.sh` exits 0 inside budget, 1 on any of the three, and 2 when nothing was judged — no
binary, no fixture, no baseline, no display for a window-only run, or not enough room on the volume.
`verilume-bench` uses the same three codes: 2 for a file it cannot read and for a call missing an
argument, with the usage line on standard error rather than a panic.

## Which budgets can actually fire today

Of the 51 rules, 47 are reachable by a suite run: 24 through the core baseline, 16 more through the
window baseline (`first_paint_ms`, `startup_first_frame_ms`, `open_worker_ms`, `goto_after_p99_ms`,
`scroll_idle_avg_ms`, `scroll_idle_max_ms`, `scroll_idle_p99_ms`, `binary_bytes`, and the launch
family — the four distances `startup_window_created_ms`, `startup_fonts_applied_ms`,
`startup_targets_dispatched_ms`, `startup_first_paint_ms`, the four costs `startup_fonts_applied_cost_ms`,
`startup_targets_dispatched_cost_ms`, `startup_first_frame_cost_ms`,
`startup_first_paint_cost_ms`), one (`light_binary_bytes`) through a light build's window run — its
absolute `max` is judged even without a baseline — one (`long_line_max_ms`) through the default scroll
window run, one (`repair_verify_overhead_pct`) through every core run, their absolute `max` judged
even though the committed baseline predates the keys, and the four `cycle_*` rules through the
cycles scenario. `cycle_rounds` and `cycle_growth_pct`
are judged inside that scenario itself, which exits 1 on a growth breach with no baseline needed; `cycle_first_idle_bytes` and `cycle_last_idle_bytes` are
judged only against a cycles baseline recorded with `--base-gui FILE`, which no class has yet.
Four are not, and the reason is a property of the window suite rather than of the budget file:

- `goto_before_p99_ms` and the three `scroll_indexing_*` keys measure frames taken while the index
  job is still running. On a machine that indexes a cached 1 GB file in a few tens of milliseconds,
  the job is finished before the scenario reaches those steps, so the run simply does not report
  them. The window suite can emit 28 keys on a default build (22 on a quiet machine — the committed
  baseline's 21 plus `long_line_max_ms` — plus six busy-only `goto_before_*` and
  `scroll_indexing_*` keys; `light_binary_bytes` adds a 29th only on a light build). The first
  attempt at recording the committed baseline reported 21, 21 and 27 keys on its three repeats: the
  sets differ in exactly those six busy-only keys. `goto_before_avg_ms`
  and `goto_before_max_ms` are still judged because the core baseline names them. A run on a
  machine busy enough to still be indexing reported all 27 before the over-long-line key existed
  (28 now), so the four are unreachable on a quiet one rather than unknowable.
- Therefore those four have no entry in a baseline a quiet machine can produce, and nothing judges
  them. They are kept in `thresholds.json` because a loaded or slower class does report them.

A launch is reported twice on purpose. `startup_<stage>_ms` is how long the process had been
running when that stage was reached, which is the wait a person counts. `startup_<stage>_cost_ms`
is what the stage's own work took, from the previous stage the run did reach. Most of a start is the
platform bringing the window up — on the run quoted above the window existed at 2253 ms of a 2561 ms
first paint — so a few hundred milliseconds added to the application's own setup is a rounding error
against a distance and the whole of a cost; only the second question has a budget that can
see it.
`startup_window_created_cost_ms` is absent by design, because the window's cost is its distance from
the origin and one number under two keys is two numbers waiting to disagree.

The launch family has one measured stage with no rule, on purpose: `startup_settings_loaded_ms` and
its cost are reported by every ordinary start, but a gated window run begins with persistence off so
that it cannot read or write a person's settings, and such a launch never reaches that stage. The
clock leaves it out rather than reporting zero, because a zero would pass every budget written for
it. `bench/run.sh --suite gui --with-state` is the run that does read a settings file — the
warm-up fills the run's own state folder and the measured repeats return to it — and it reports the
stage, so the gate then asks for the rule by name: `no budget for
startup_settings_loaded_ms: add a rule to the thresholds file`. That is how the number becomes a
promise later rather than quietly going unjudged; until someone writes the budget, the switch is for
measurement and a recorded baseline stays on the run the gate can repeat without it.

This is also why `bench/run.sh --record` refuses a window baseline whose repeats did not agree on
their own metric set: the median would then promise a number this machine only produces while it is
busy, and the next quiet run would fail with "no longer reported". The check is `same_keyset`, and
it was proven to answer both ways on the documents from the committed recording rather than
assumed: the three repeats that all reported 21 keys pass it, the 21/21/27 set of the first attempt
fails it (exit 2), and the core repeats pass. Writing it the first time used `tr -d ''` instead of
`tr -d ' '`, which made the comparison always unequal and the refusal always fire; the both-ways
test is what caught it, so both halves belong in this file.

## The run that is recorded here

2026-12-29, Apple M5 (10 cores, 16 GB), Darwin 27.2.0, Verilume 0.27.0,
`testdata/random-lines-1g.txt` (1,073,741,834 bytes, the size the baseline names):
**15 of the 24 core budgets fired**, exit 1.

The 15 are every latency and throughput rule that moved: `open_ms`, `first_screen_ms`,
`open_to_first_screen_ms`, `index_s`, `index_mb_s`, `goto_before_avg_ms`, `goto_before_max_ms`,
`goto_after_avg_ms`, `goto_after_max_ms`, `literal1_mb_s`, `literal1_icase_mb_s`, `regex1_mb_s`,
`regex2_mb_s`, `replace_s`, `replace_mb_s`. The 9 that held are all memory (`idle_bytes`,
`index_memory_bytes`, `index_pct_of_file`, `memory_indexed_bytes`, `memory_open_bytes`,
`replace_peak_bytes`, `replace_memory_before_bytes`) plus the two exact fixture counts
(`index_lines`, `replace_bytes_out`).

That split is the finding: nothing about the code's memory behaviour or its output changed, while
every wall-clock number moved 3–8×. The load average during that run was 23–30 on 10 cores — other
work on the same machine. A breach measured while the machine is busy is a reason to run again,
which is why `bench/run.sh` refuses a loaded machine by default (`--force` runs it anyway and
records `load_at_start` and `load_at_end` in `machine.json` so the record says what it was measured
under).

On 2026-12-30 the same desktop recorded the window baseline. The first
`sh bench/run.sh --suite gui --runs 3 --record` exited 2 because the three repeats reported 21, 21
and 27 keys — the index job finished mid-scenario in the third — and the refusal printed `a
baseline must be a stable promise: record it on a quieter machine` while leaving the documents in
the out directory. The retry exited 0 with all three repeats at the same 21 keys, 1-minute load
5.98–6.49 on 10 cores (accepted without `--force`; the runner's ceiling is the core count), and
`verilume-bench --gate` judged the median `within budget (1 runs, median judged)`. The run
directory is committed as `bench/2026-12-30-desktop-macos-arm64-gui/`; it carries the three repeats,
their median and `machine.json` (`load_at_start`, `load_at_end`, `state: isolated-home`, `forced:
false`). A `--with-state` recording the same day produced 23 keys in all three repeats, exit 0,
load 6.90–9.84; `bench/2026-12-30-desktop-macos-arm64-gui-with-state/` is committed as the
returning-launch evidence, while its baseline target stayed local because the two settings keys
have no rule.

## Re-baselining

Only `bench/run.sh --record` writes a baseline, and only from 3 or more repeats of the commit
being recorded, with the repeats agreeing on their metric set. The record itself is one
`verilume-bench --merge` call, and that call prints what the median does to the promise it replaces
— `delta` over the document already on disk — before it writes: one line per metric, biggest
movement first, and a refusal instead of a delta when the target belongs to another machine or
another file. The block below is real output from the committed baseline against a median measured
on 2026-12-29, on the loaded machine described above:

```
goto_after_max_ms: 0.421 -> 42.332 (+9960.1%)
index_mb_s: 48964.064 -> 17350.088 (-64.6%)
replace_s: 0.481 -> 0.792 (+64.9%)
idle_bytes: 268985088 -> 301433648 (+12.1%)
index_lines: 9069553 -> 9069553 (+0.0%)
```

A record taken on a busy machine reads as an accusation in the first line and an exoneration in the
last: `goto_after_max_ms` moved 100×, the two exact fixture counts did not move at all. That is why
the printout exists — a widening that survives being looked at line by line is a decision, and one
that does not is a reason to run again.

Two shapes a gate will fail on have their own line, and both came out of two median window documents
this machine recorded an hour apart — one while it was busy enough to still be indexing when the
scenario sampled, one while it was not:

```
goto_before_p99_ms: gone (was 4.369)          the busy recording named it, the quiet one does not
goto_before_p99_ms: new at 4.369              the same pair, read the other way
```

A metric that left the document is shown as `gone` because the next gate spells the
same fact as a failure — `index_lines is no longer reported (was 9069553)`, exit 1,
measured on a copy of a run document with that key removed. A metric that appears only
stops the gate if it has no rule: on a copy carrying an invented key, the gate says
`no budget for brand_new_metric: add a rule to the thresholds file`, and the diff says
`brand_new_metric: new at 5`. The lines above are the same facts `git diff` shows afterwards; the
difference is that these are readable as percentages at the moment the decision is made, and the run
ends with `review the diff before committing it: a baseline is a promise, not a receipt`. It writes
the median document into the run directory as well (`median-cli.json`, `median-gui.json`) so what
was recorded can be read beside the run it came from.

A baseline of zero gets its own wording rather than a percentage: `a: 0 -> 5 (from zero)`. The
first version of `delta` divided through `f64::MAX` and printed `+inf%`, which is what the unit test
`a_zero_baseline_is_not_a_division` caught; disabling the branch now fails that test with `+0.0%`,
which is the other way to state something that did change.

Never edit a baseline by hand to silence a red gate, and never widen a rule in `thresholds.json`
without naming the metric, the measured before and after values, and the cause in the same commit.
`git log -p bench/gate` is the history of what this product promised; an unexplained change there is
the first thing to ask about in review.

## The machine a budget belongs to

A budget is a promise about one machine, so there are two names in play and one table:

| Name | Spelled | Where it lives |
|---|---|---|
| class | `desktop-macos-arm64`, `linux-x64`, `windows-x64` | the baseline file name, `machine.json`'s `platform` |
| platform | `macos-aarch64`, `linux-x86_64` | inside every run document, stamped by `bench_report::run_json` from `std::env::consts` |

`bench/run.sh` maps one to the other in `stamp_of` and nowhere else, and derives this machine's
class from `uname`. `--platform` may name the class you want the numbers filed under (`macos-arm64`
and `desktop-macos-arm64` are the same machine) but it must be a machine this box is:

```
linux-x64 is a linux-x86_64 machine and this box is macos-aarch64: a baseline written here would be
a promise this machine cannot keep                                            exit 2, no override
```

There is deliberately no `--force` for that one. `--force` means the machine is busy; it does not
mean the machine is somewhere else. The platform comparison itself lives in the binary, which is the
only place that can stop a hand-made merge:

```
gate: the baseline is from linux-x86_64 and these runs are from macos-aarch64; a budget belongs to
     the machine that produced it                                             exit 2
gate: the baseline "…json" does not say what machine it was measured on, so nothing here can be
     judged against it                                                        exit 2
gate: these runs do not agree on one machine (macos-aarch64, linux-x86_64), so they have no median to
     judge                                                                    exit 2
merge: these runs do not agree on one machine, so their median belongs to neither
       (macos-aarch64, linux-x86_64)                                          exit 2
```

Each was produced by editing a copy of a real document under a scratch directory, not by reading
the branch, and each is backed by a unit test: `the_document_names_the_machine_that_measured_it`
ties the reading code to the writing code, `runs_from_two_machines_agree_on_no_platform` and
`a_document_that_does_not_name_its_machine_has_no_platform` cover the two refusals. With the
agreement check inside `bench_report::agreed_platform` replaced by "take the first run's stamp", the
first of those fails — the test bites.

## What the runner refuses, and with what words

The gate is only worth having if a run cannot pass by accident, so every way to make a hollow number
is a refusal rather than a warning. Observed on 2026-12-29:

```
recording a baseline needs at least 3 runs (--runs 3 or more); a median of two is not a baseline
a baseline must be a stable promise: record it on a quieter machine …
unknown machine class: riscv-bogus — the vocabulary is [desktop-]os-arch, os in macos/linux/windows, arch in arm64/x64
no committed baseline at bench/gate/baseline-desktop-macos-arm64.json — make one with: bench/run.sh --record
only 23 GB free here; a benchmark run needs 25 GB of headroom (--force to run anyway)
load average 23.98 on 10 cores: this machine is busy and its numbers are not evidence (--force to record it anyway)
cannot read a load average on Linux: this script does not know this kernel's numbers, and an unknown
    machine is not a quiet one (--force to measure it anyway)
--record and --report-only contradict each other: one writes a promise, the other says none is made
linux-x64 is a linux-x86_64 machine and this box is linux-aarch64: a baseline written here would be a
    promise this machine cannot keep
```

All exit 2. The disk line is not hypothetical: it fired on the machine writing this, twice, at 22
and then 23 GB free, and the runner measured nothing until the regenerable build caches brought the
volume back above the water mark. A benchmark that fills the volume halfway leaves a half-written
report and a replace pass that cannot finish, which is a worse use of an afternoon than waiting.

The load line has two halves because the first version of this runner had a hole in it. `vm.loadavg`
is a BSD key; Linux keeps the same number in `/proc/loadavg` and has no such sysctl, so on a runner
the reading came back empty, `awk` scored an empty string as `0`, and the guard written to refuse a
busy machine passed *because* the machine ran an unfamiliar kernel. One function now reads whichever
place this kernel keeps it, and an unreadable load is a refusal instead of a quiet machine. Both
branches were exercised on the macOS box that wrote this, by putting a `uname` that answers `Linux`
and `x86_64` earlier on `PATH`: the refusal above fired word for word, `--force` went on to measure,
and the run directory recorded `"load_at_start": null` rather than inventing an idle zero. A real
Linux run is still owed — the file says so under "What is not gated yet" — but it can no longer pass
by being unreadable.

The deleted-key case is not a refusal but the point of the gate, and it was proven by deleting
`index_lines` from a copy of a run document: `index_lines is no longer reported (was 9069553)`, exit
1. A budget removed from `thresholds.json` instead leaves the metric unjudged — the gate reads a
rule only for a metric the baseline names — which is why the third failure line above ("no budget
for X") exists: a metric nobody budgeted stops the gate the moment it appears in a run.

## Running the window half without touching the desk

The window suite opens a real window, so it has to be measured from the machine a person is working
on. Three things make that safe, all of them in the binary rather than in the shell script, because
a script cannot be trusted to remember them:

- `stay_unseen()` (`src/main.rs:83`) sets the AppKit activation policy to `Prohibited` before the
  event loop starts, and tells the vendored winit via `claim_activation_policy()` that this is the
  policy to keep — otherwise winit answers for an un-bundled binary and makes the process a regular
  application again, with a Dock tile and a menu bar. Prohibited is stronger than `Accessory`: the
  window server will not hand the process the keyboard or the menu bar at all.
- `veil_windows()` (`src/main.rs:102`) sets every window of the process to alpha 0 and
  `ignoresMouseEvents`, each frame, so nothing is composited and the mouse reaches what is behind.
  The window stays "visible" as far as the toolkit is concerned, which matters: a window the toolkit
  considers hidden is painted on a slow timer, and the frames being counted would no longer be the
  frames a person gets.
- The scenario itself places the viewport where no screen reaches it (`src/main.rs:381` onward).

`--self-test` asserts this from inside the process, every run, as the step
`the run itself is off the desktop: not activatable, no window drawn or clicked`
(`src/self_test.rs:828`): the policy must answer 2 and no window may remain drawable or clickable.
Outside the process, a three-repeat window round on 2026-12-29 left `lsappinfo front` reporting the
same ASN before and after, so the frontmost application never moved.

## What relocates user state

The runner's isolation claim is that a measured run cannot read or write the settings a person uses,
because the next run would otherwise inherit an index cache, a window size and a recent-files list.
`bench/run.sh` exports four variables into a throwaway folder; this is what each one actually does,
read out of `src/settings_file.rs` and now asserted by `settings_file::tests` rather than trusted.

| Platform | The variable that owns the folder | The folder |
|---|---|---|
| macOS | `HOME` | `$HOME/Library/Application Support/Verilume` |
| Linux | `XDG_CONFIG_HOME`, else `HOME` | `<xdg>/Verilume`, or `$HOME/.config/Verilume` when it is unset |
| Windows | `APPDATA` | `%APPDATA%\Verilume` |

The file inside is `state.txt`. Three things outside that table also decide the answer:

- `VERILUME_NO_STATE` (or the older `BIGTEXT_NO_STATE`) short-circuits before any of it and the app
  remembers nothing. Any value counts, including the empty string, because the test is `is_some()`.
- A folder named `Verilume-data` next to the executable beats every variable
  (`settings_file::PORTABLE_DIR`). Isolation therefore means the binary's directory too: the runner
  uses `target/release`, which has no such folder, and would silently measure a portable install if
  one were ever created there.
- `XDG_CACHE_HOME` relocates no state at all — nothing in the sources reads it for settings — and
  `LOCALAPPDATA` is read only to find Git's bash (`src/pipe.rs:43`), never for state. The runner
  sets `XDG_CACHE_HOME` anyway, so a host whose owning variable is not the one it expects still
  cannot reach a real profile.

The line-index cache is not a separate decision: `app::extras::cache_folder()` builds it as
`state.txt`'s parent joined with `lineindex`, so it lives inside the state folder and moves with
it, and the setting that switches it on (`index_cache`, default `true` at `src/app/mod.rs:1195` and
again when `state.txt` is missing at `src/app/extras.rs:1624`) is itself read from that folder. The
effect on a measured pass is worth being exact about, because it changes what the budgets mean: the
isolated folder is empty when the pass starts, so the warm-up run pays for a cold index and writes
the cache, and the measured repeats share it. That is the shape of a normal working day — an opened
file is usually opened again — and it is the shape the committed baseline was recorded under. What
the runner removes is the *person's* cache: their real profile cannot flatter a number, and a run
cannot leave a count behind that the next measurement would find.

Proven by flipping a branch, not by reading it: with the macOS arm changed to read `appdata` and the
Linux arm changed to prefer `home` over `xdg_config`, all three of
`state_dir_reads_one_variable_per_platform`,
`home_alone_names_a_folder_on_mac_and_linux_and_none_on_windows` and
`only_the_owning_variable_moves_the_state_folder` fail. On the unmodified rule, 8 of 8 pass.

## Proving the window half judges

The committed window baseline (`bench/gate/baseline-gui-desktop-macos-arm64.json`, 21 keys,
`macos-aarch64`, median of the three repeats in `bench/2026-12-30-desktop-macos-arm64-gui/`) was
judged against copies of a real run document rather than asserted. Every one of its 21 keys was
breached in turn (exit 1, named on its own line, tenfold or past its cap), and a removed key, a
light binary on both sides of its ceiling, an unknown key and an ungated settings key were tried
too.

```
binary_bytes: 41238544 -> 412385440 (over the 1.05x budget)            exit 1
first_paint_ms: 3000 over the 1500 limit                               exit 1
startup_first_frame_cost_ms: 3000 over the 1500 limit                  exit 1
startup_fonts_applied_ms: 107.446 -> 9000 (over the 1.35x budget)      exit 1 (every baseline key did)
startup_fonts_applied_ms is no longer reported (was 107.446)           exit 1
light_binary_bytes: 34000001 over the 34000000 limit                   exit 1
within budget (1 runs, median judged)                                  exit 0 (light 33,000,000)
no budget for brand_new_metric: add a rule to the thresholds file      exit 1
no budget for startup_settings_loaded_ms: add a rule to the thresholds file   exit 1
```

The baseline's bytes were unchanged after the proofs (sha256 `e1875e4d7d7e9681…`), so nothing was
judged against a baseline the proofs had moved. The two suites cannot share a file: the same
committed window median judged against the committed core baseline reports `21 benchmark
regressions`, starting with `first_screen_ms is no longer reported (was 0.126)` and
`goto_before_avg_ms is no longer reported (was 0.117)` — keys the window scenario never emits — and
the reverse reads as window keys missing from a core run. Two suites, two files.

### The launch family judges on its own

The committed baseline now names the launch stages and their costs (five distances including the
window, four setup and frame costs), and the synthetic proof above breached every one of them by
name. The launch lines from that proof, each on a copy of the committed median, exit 1:

```
startup_fonts_applied_cost_ms: 500 over the 250 limit                    exit 1
startup_targets_dispatched_cost_ms: 300 over the 150 limit               exit 1
startup_first_frame_cost_ms: 3000 over the 1500 limit                    exit 1
startup_first_paint_cost_ms: 4000 over the 2000 limit                    exit 1
startup_window_created_ms: 106.996 -> 8000 (over the 1.35x budget)       exit 1
startup_first_frame_ms: 117.242 -> 12000 (over the 1.35x budget)         exit 1
startup_first_paint_ms: 13000 over the 6500 limit                        exit 1
```

A cost is the number a total cannot see. Earlier proof on documents made for the purpose added 300
ms to the font path while every distance grew by the same amount — 17% on a launch whose first
second belongs to the window server, inside every distance ratio the file holds. Only the cost
noticed, which is why the family reports both numbers rather than one.

### The cycles scenario judges its own footprint

`--scenario cycles` (also reachable as `bench/run.sh --suite gui --scenario cycles`) opens the
fixture, waits for its first paint and for the index job, lets 30 frames settle, and samples the
operating system's private-memory counter (`verilume::sysinfo::private_bytes`); it then closes
every tab, lets 60 frames settle, samples again, and repeats for `CYCLE_ROUNDS` (6) rounds. The run
passes only when all six rounds were sampled and the last round's post-close idle is at most
`CYCLE_GROWTH_ALLOWANCE_PCT` (10%) over the first round's; otherwise it prints `cycle verdict:
FAIL …`, records every round's open and closed idle in the report, writes `cycle_rounds`,
`cycle_first_idle_bytes`, `cycle_last_idle_bytes` and `cycle_growth_pct` to the JSON, and exits 1.
The exit code does not depend on a crash: `bench_ui::FAILED` is read in `src/main.rs` beside
`self_test::FAILED`, and `bench/run.sh` turns a `cycle verdict: FAIL` from the warm-up or from a
measured repeat into a breach (`verdict: "breach"`, exit 1) rather than a "did not finish" error.

The verdict lives in the scenario rather than only in the gate because a cycles run reports keys
no ordinary window baseline names — `cycle_rounds`, `cycle_first_idle_bytes`,
`cycle_last_idle_bytes` and `cycle_growth_pct` — and no cycles baseline is committed yet: the
scenario's own assertion is what fails a growing run today. The four `cycle_*` rules in
`thresholds.json` judge a cycles baseline the day one is recorded (`--base-gui`), and the gate's
absolute pass means `cycle_growth_pct` (≤10) and `cycle_rounds` (=6) would also be checked by name
on the first cycles document that is gated; `bench/run.sh` still turns the scenario's FAIL into a
breach before the gate is reached. The constants and the file cannot drift apart: a
unit test reads `thresholds.json` (`the_cycle_rules_name_the_committed_rounds_and_allowance`) and
fails if `cycle_rounds` or `cycle_growth_pct` disagree with them.

Measured 2026-12-29 on Apple M5 (10 cores, 16 GB), Darwin 27.2.0, `testdata/random-lines-1g.txt`
(1,073,741,834 bytes), through `bench/run.sh --suite gui --scenario cycles --runs 1 --force
--report-only` (the machine was busy — load 13.6 to 44.0 — so `--force` was passed and recorded):

```
cycle verdict: PASS after 6 rounds: growth +4.41 MB (+2.8%) against the 10% allowance      exit 0
  over the first round's closed idle 159.41 MB (last round's closed idle 163.81 MB)
cycle verdict: PASS after 6 rounds: growth +7.19 MB (+4.2%) against the 10% allowance      exit 0
  over the first round's closed idle 169.61 MB (last round's closed idle 176.80 MB)
cycle verdict: FAIL after 6 rounds: growth +3.73 MB (+2.1%) against the -100% allowance    exit 1
  over the first round's closed idle 173.97 MB (last round's closed idle 177.70 MB)
```

The third line is a red proof, not a real budget: the allowance constant was mutated to `-100.0` so
every run breaches, the release binary rebuilt, and the runner reported `window: cycle verdict:
FAIL …`, `run directory: … (breach, exit 1)` and `"exit": 1, "verdict": "breach"` in `machine.json`
— despite `--report-only`. That is the intended shape: the scenario's verdict is a finding about the
run, not a promise about a baseline, so `--report-only` cannot silence it. The two passing runs span
the observed range of growth on this machine (probes over the same day measured +0.8% to +5.2%
against first-round closed idle footprints of 160–174 MB), which is why the allowance is 10% rather
than a tighter number. Three unit tests on the verdict
(`a_cycle_that_returns_to_its_first_footprint_passes`,
`a_footprint_that_grows_past_the_allowance_fails`, `an_incomplete_or_unmeasured_cycle_never_passes`)
pin both sides of the boundary and the "no counter, no pass" rule; on a platform with no
private-memory counter the report prints `not measured`, the verdict is absent and no pass is
claimed.

## A budget is for one file too

The machine is only half of what a baseline names: `index_mb_s` on a 1 GB fixture is not a promise
about a 10 GB one, and the difference between them is the size of the file rather than of the code.
So a document's `file` field is read the same way its `platform` is, and both refusals live in
the binary, so a hand-made merge meets them too. Observed 2026-12-29 by editing copies of a real
run document under a scratch directory, which is not kept so that a reader cannot be pointed at a
path that only existed while the numbers were taken; the commands are the ones in
[BENCHMARKS.md](../../BENCHMARKS.md), and what the four cases printed is:

```
merge: these runs do not agree on one file, so their median measures nothing (BENCHMARKS.md,
       jsonl-1g.jsonl)                                                                     exit 2
merge: "…/target-file.json" promises BENCHMARKS.md and these runs measured jsonl-1g.jsonl;
       record a file for these numbers instead of overwriting a promise                    exit 2
gate: the baseline measured BENCHMARKS.md and these runs measured jsonl-1g.jsonl; a budget
     is for one file, not for whichever one is convenient                                  exit 2
…/happy.json: the median of 3 runs on macos-aarch64, over testdata/random-lines-1g.txt    exit 0
```

The last line is the case that must keep working: three real runs of the file the committed
baseline names, merged into a copy of that baseline, write the file and say what it covers.
`bench/run.sh --record` now goes through `--merge` rather than copying the median over the
baseline, so the runner cannot do the one thing the binary refuses. `agreed_fixture` shares its one
implementation with `agreed_platform`, and `runs_over_two_files_agree_on_no_fixture` is the test
that holds them apart; taking the first document's file instead of the agreed one fails it.

## What is not gated yet

- No committed baseline exists for any CI class. `.github/workflows/build.yml` (job `bench-gate`)
  runs `bench/run.sh --suite cli --platform linux-x64 --force --report-only` against the packaged
  binaries and judges nothing, because a runner's own neighbours move a latency further than most
  commits: the numbers are filed as an artifact and the job says out loud that `linux-x64` is
  measured, not promised. Adding `bench/gate/baseline-linux-x64.json` flips that step into a real
  gate with no workflow change, because the job only passes `--report-only` when the file is absent.
- `desktop-macos-arm64` is the only class with a window baseline committed
  (`bench/gate/baseline-gui-desktop-macos-arm64.json`, 21 keys, median of three repeats recorded
  30 December 2026 and filed in `bench/2026-12-30-desktop-macos-arm64-gui/`), so `first_paint_ms`,
  `startup_first_frame_ms`, `open_worker_ms`, the `scroll_idle_*` and `goto_after_p99_ms` budgets,
  the launch family and `binary_bytes` are judged there. No other class has a window baseline. The
  two settings keys are deliberately ungated: only a `--with-state` run reports them, and the gate
  refuses them by name until a rule is written; the committed baseline stays on the fresh launch.
  The two `cycle_*_idle_bytes` rules wait for a cycles baseline (`--base-gui`); the cycle run's own
  growth verdict needs none and already blocks a growing run (above). `light_binary_bytes` is
  reachable from a light build's window run through its absolute ceiling. The four keys unreachable
  on a quiet machine are listed under "Which budgets can actually fire today".
- `bench.yml` runs the window suite nowhere; its jobs are core-only by design (a shared runner
  has no display), so the window half is gated on a developer machine or not at all. It can now
  be dispatched against a `ref` rather than a published release, which is the difference between
  catching a slowdown before it merges and reading about it in the next release notes.

`--report-only` is the runner's word for "this class makes no promise": it measures,
files the repeats, the median and `machine.json` (with `"mode": "report-only"`, so an
artifact cannot be mistaken for a verdict) and exits 0 without judging. It refuses to
combine with `--record`, and it stops being honest the moment a baseline exists for the
class — which is why the workflow passes it conditionally instead of keeping two copies
of the same commands. Observed on 2026-12-29, both ways: with no committed baseline the
run exits 0 printing `core: reported, not judged (no desktop-macos-arm64 baseline)`,
and with a baseline the same numbers do not hold it still judges and exits 1 with
`core: 6 benchmark regressions against "…/small-base.json"`. The flag removes the promise, never the
judgement.
