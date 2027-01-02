# Changelog

All notable changes to Verilume. Verilume is an independent project building on the
open-source BigText foundation by Erkin Pardayev and contributors; earlier entries describe inherited
editor work and are kept for history, with product and command names updated to current Verilume naming.
Current release notes and downloads live in
[this repository](https://github.com/guangzhuwu/Verilume/releases).

## Unreleased

### Added

- **The hidden Finder comes back, and any pane can open another folder**: the toolbar now carries a
  labeled **Side bar** button beside **Files**, so closing the tree with **×** is no longer a dead
  end — one click brings the same root back (View → Side bar and the shortcut still work). Each
  workspace pane gains an **Open folder…** button in its tab strip that asks the system picker
  starting at the pane's folder and opens the choice as a new tab, and the side bar header gains the
  same **Open folder…** button to switch the tree's root. No new commands: the buttons surface the
  existing side-bar toggle and open-folder dialog where the eye already is.
- **Finder-first launch: Verilume opens into the file browser**: a fresh start now lands in the
  two-folder workspace instead of the empty editor welcome, so the better-Finder shell is the first
  thing seen rather than a hidden mode. Opening a file — from a pane, the Open dialog, a recent
  entry, the command line, an archive member or raw bytes — hands off to the editor; closing the
  last document returns to the browser; **New** opens a buffer in the editor. The toolbar control is
  now a labeled **Files** button beside its icon, so the way back to the browser is named, not a bare
  glyph (View → File workspace and Ctrl+Alt+E still toggle it). Resuming a session with saved tabs
  opens the editor on the last document, since resume is opening files.
- **A file workspace: two folders side by side around the editor** (View → File workspace,
  Ctrl+Alt+E, the columns button in the toolbar): each pane reads its folder on a worker (the
  latest navigation wins) and draws only the rows on screen, so a folder of a million files
  never stalls the window. A pane keeps its own folder tabs — **+** opens one, **×** closes it, a
  click switches, and **⇉** opens the current folder as a tab in the other pane — and a tab always
  names a folder, never a document. **Filter names** narrows the listing as you type (`*.md`,
  `a?.txt` or a plain substring, case-insensitive); Esc clears it. The path bar accepts a typed
  path, `~` and a pasted `file://` url, with Tab completion; ←/→/↑ walk the back/forward trail and
  the parent. Double-click opens a file as a document tab or steps into a folder; F5 copies and F6
  moves the choice into the other pane, and Option+Tab hops panes. Copies and moves run through a
  queue panel: one job at a time on a worker, per-job progress, Cancel, Pause and Resume — asked
  between items and between the chunks of one file, so a large copy answers while it is still
  moving — Retry for a failed job's remaining pairs, and one Keep Both / Replace answer applied to
  the whole batch when names collide. A finished job offers **Undo** — a move puts every item back
  where it was, a copy sends the copies to the Trash — and **Verify copies** hashes source and
  destination after each copy (a move across volumes verifies before removing the source),
  failing the job on a mismatch. The panes refresh when a job lands, and a pane inside a moved
  folder follows it.
- **The toolbar says which view a Markdown file is in, and chooses it**: while a `.md` file (or any
  file shown as Markdown) is in front, **Edit**, **Split** and **Preview** stand between two lines
  at the right of the top bar — in the toolbar when it is shown, otherwise on the menu bar row
  beside File, Edit and the rest — with the view in force pressed. A click sets that view; clicking
  the view already in force changes nothing, so a segment can never turn the current view off by
  accident. The text view is a command of its own (**Markdown source**, in View → View mode, the
  command palette and the keymap), so all three views are commands while `Ctrl+Alt+P` and
  `Ctrl+Alt+M` keep flipping their view on and off. A file that is not Markdown has no control, the
  editor's own Split view stands a line away from it, and a window too narrow for the control shows
  a compact **Edit ▾** / **Split ▾** / **Preview ▾** menu naming the view in force and listing the
  three views. A Markdown file still opens as its own text, and the chosen view is not saved with
  the session.
- **The side bar works like a Finder for everyday files**: while a row was clicked last and no
  text field has focus, its keys follow IntelliJ IDEA's keymap where it has the action and
  Finder's where it does not. Arrows, Home/End and PageUp/PageDown walk the tree, Right/Left opens
  or closes a folder or steps to the child or parent, and Shift+Arrow extends the choice. F4 (or
  Ctrl/Cmd+Down) opens; Shift+F6, F2 or Return renames; F6 moves to a folder picked in the system
  dialog; Ctrl/Cmd+Delete, Ctrl/Cmd+Backspace or Delete moves the whole choice to the Trash after
  one confirmation; Ctrl/Cmd+D or F5 duplicates; Ctrl/Cmd+C/X/V copy, cut and paste;
  Alt/Option+Ctrl/Cmd+V moves clipboard items into the chosen folder; Ctrl/Cmd+A selects all;
  Ctrl/Cmd+Shift+N or Ctrl+Alt+N (Control+Option+N on macOS) makes a folder; Control+Command+N on
  macOS makes a New Folder with Selection; and Ctrl/Cmd+I opens Get Info. Menus show the primary
  chord for the current platform. Paste and drag/drop ask Keep Both, Replace or Cancel when a
  plain name is taken, never replacing a file copied into its own folder; Replace removes the
  destination explicitly while Keep Both keeps both names. The context menu gains Get Info,
  Compress, Move Here and New Folder with Selection, and Trash moves the whole choice after one
  confirmation, refusing the batch before any tab closes when one file has unsaved edits.
  Compress writes a free-named zip on a worker with progress and Cancel, keeping nested folders
  and empty directories and removing a partial archive on cancel or failure. Explicitly out of
  scope: Quick Look previews, Finder tags, Share/AirDrop, the system's "Open With…" chooser,
  aliases, undoing copy, move or trash beyond the OS Trash and external Finder drag sources.
- **One command runs the benchmark gate**: `bench/run.sh` warms up, repeats a suite, takes the
  median and judges it against `bench/gate/baseline-<class>.json`, with the window half behind
  `--suite gui` against its own `baseline-gui-<class>.json`. It refuses to measure anything on a
  machine whose load average is above its core count or on a volume below the 25 GB water mark,
  runs each pass in an isolated state directory so a benchmark cannot read or overwrite the
  settings and line-index cache of the person running it, and files the repeats, the median and a
  `machine.json` (version, class, platform, fixture, load before and after) into one dated run
  directory, exiting 0 inside budget, 1 on a breach and 2 when nothing could be judged. `--record`
  needs three or more repeats, refuses a metric set that moved between them, and prints what every
  number does to the promise it replaces.
- **`verilume-bench --diff OLD NEW`** prints the per-metric movement, largest first, and names a
  metric that appeared or vanished, so widening a promise is visible at the moment it is made, and
  `--merge` prints the same movement against the document it is about to replace before it writes,
  so a recorded baseline cannot land without saying what it changed. The tool refuses to judge or
  merge numbers that name different machines, and answers a missing argument or an unreadable file
  with a usage line and exit 2 instead of a panic; `scripts/bench.sh` delegates its judged pass to
  the runner rather than repeating it in shell.
- **A budget belongs to one file as well as one machine**: a run document has always named the
  file it measured, and the tool now reads that name — `--merge` refuses runs over two files and
  refuses to overwrite a baseline made for another one, `--gate` refuses to judge across them, and
  `--record` goes through `--merge` instead of copying a median over a promise, so the runner cannot
  do the thing the binary refuses. Two defects fell out of writing the guards: the runner compared
  a padded metric count against a stripped one, which made every window record refuse whatever the
  repeats did, and the delta printout answered a metric growing out of a zero baseline with `+inf%`.
  Both were red before the fix and green after, each with a test that fails when the branch is
  flipped.
- **`settings_file::state_dir`** is a pure function of the environment values, so the rule each
  platform uses to find its settings folder is asserted by tests rather than read. Red first: a
  two-repeat record, a merge of runs from two machines, a gate against another platform's baseline
  and a `--record` aimed at a class this machine is not each failed to be refused before the guard
  existed; restored and green. `bench/gate/README.md` records the message every refusal prints, the
  exit codes, which of the 39 budgets can fire on a machine this product ships to, what relocates
  user state on each OS, and how a window run stays off the desktop it was started from.
- **The result tables say what they are evidence of**: `BENCHMARKS.md` leads with the medians the
  committed gate holds, key for key, so any row can be checked with `verilume-bench --diff` against
  a run of your own. The inherited 2026-11-24 Windows run is labelled history where it is quoted,
  the 24 December JSONL pass is labelled a single run whose raw reports were never committed,
  and `README.md` splits the same way — every 50 GB figure there now names the BigText 0.14.0
  measurement it came from, and `FEATURES.md` says up front that its durations are observations
  rather than promises. One number went the other way: an index rate quoted as a cold-pass
  measurement was replaced by the cache-evicted figure the file actually records, because nothing in
  the repository showed 5,400 MB/s.
- **CI stops promising a gate it cannot hold**: `build.yml`'s `bench-gate` job runs the tracked
  runner instead of three shell loops, and passes `--report-only` while a class has no committed
  baseline — the repeats, the median and a `machine.json` marked as unjudged are filed, nothing
  is judged, and committing `bench/gate/baseline-linux-x64.json` turns that same step into a gate
  without editing the workflow. `bench.yml` gains a `ref` input that builds and benches that source
  rather than a published release, and its comment says no workflow writes a baseline. Writing the
  Linux step found a hole in the runner: it read its load average from the BSD `vm.loadavg` key
  only, so on Linux the answer was empty, an empty string scored as zero, and the guard meant to
  refuse a busy machine passed on the platform it was written for. An unreadable load now stops an
  unforced run, and a forced one files `null` rather than an idle zero.
- **A slow launch names the stage that grew**: `src/startup.rs` keeps a clock over one start — from
  the moment the process began to the window existing, the settings read, the fonts in the context,
  the launch targets dispatched, the first frame, and the frame that first drew the document's own
  text. The window benchmark reports every stage that run reached, under its `startup_*_ms` key, and
  what each stage's own work took, under `startup_*_cost_ms`, and `bench/gate/thresholds.json`
  budgets both. Most of a start is the platform bringing the window up, so a few hundred
  milliseconds added to the application's own setup is a rounding error against a distance and all
  of a cost: a change that hides time inside a total that still fits is caught on the stage
  instead. A stage a launch never reaches is absent from the document rather than reported as zero,
  because a zero passes every budget written for it. That is why the settings read, unreachable from
  a gated run that starts without persistence, is listed as ungated in `bench/gate/README.md` with
  its reason. Red first: the stage tests failed as `cannot find type 'Clock'` and `'Stage'` before
  the module had an implementation, and two mutations of the cost walk turned their tests red (8 ms
  becoming 11 ms, and a cost invented for the first stage). Against the committed thresholds file, a
  run document with a stage dropped, a stage past its ratio and a stage past its absolute cap each
  exited 1 naming it. The case a total cannot see — 300 ms added to the font path, every distance
  still inside budget — failed as `startup_fonts_applied_cost_ms: 300 over the 250 limit`.
- **Batch line repair with an undo journal**: `verilume-cli jsonl-fix` and `csv-fix` now take
  `--ledger FILE` with `--in-place` to append a portable line-fix journal entry for every changed
  file before its target is replaced. Each entry stores the target path relative to the journal,
  before and after SHA-256 digests and only the changed byte ranges, so a journal stays small for
  large files, and a quarantine sidecar written with the repair carries its own path, byte count
  and digest. `--revert JOURNAL` restores the recorded files in reverse order after checking each
  target's digest, refuses a file changed since the repair, removes an unchanged sidecar, keeps a
  modified one, and accepts only `--dry-run` (which writes nothing) and `--json`. Both formats can
  share one journal, each restoration appends an undo record so a second revert reports entries as
  already undone and exits 0, and a refused entry or an unreadable journal exits 2. USAGE.md and
  FEATURES.md describe the journal, switches and exit codes, and FORMATS.md documents the journal
  contract beside the `tests/formats/line-fix-journal.jsonl` fixture. Red: the journal encoding,
  reversal, undo and write-ahead tests failed before the module and shared engine existed; reverse
  mutations skipping the target digest check, dropping the edit bounds check, skipping the undo
  record and skipping the sidecar digest guard each turned their test red; restored and green.
  Green: the focused `fix_journal`, `repair_workshop`, `json_fix`, `csv_fix` and CLI suites pass.

- **Repair JSON Lines or CSV in one window**: **File → JSON/CSV repair workshop…** discovers
  JSON Lines and CSV/TSV files in a folder or among chosen files, with recursion, name and exclusion
  patterns, and runs **Scan**, **Preview**, **Apply** and **Undo** without blocking the editor.
  **Preview** reports every file's changes and writes nothing; **Apply** repairs through temporary
  copies with a required journal and an optional quarantine folder that keeps each target's
  relative layout for bad lines or records; **Cancel** stops between files and keeps what was
  already written. Per-file rows show Changed, Would change, Clean, Refused or Cancelled with
  record and repair counts and totals, options cover JSON string unwrapping, backups, overwrite,
  CSV dialect and header settings, and **Save report…** writes the newest preview, apply or undo
  result as a redacted Markdown and JSON pair. Interface text is translated into all shipped
  languages. Red: the row mapping, export and undo tests failed before the window adapter existed;
  reverse mutations skipping the target digest check, stale-file check, existing-sidecar refusal
  and temporary-file cleanup each turned their test red; restored and green. Green: the window,
  engine and report tests pass, and the GUI self-test step passes preview without writes, apply
  with journal and quarantine, undo and both report exports while closing the window on every exit
  path.

- **Proposal inbox keeps its history and a script can read it**:
  Each row in **File → Audit & Repair → Patch proposals…** now shows its
  lifecycle state — **Pending**, **Applied** or **Dismissed** — with the
  applied time and relative ledger, an undone marker when the records file
  no longer satisfies the patch, and counts of pending, applied, dismissed
  and undone; dismissed pairs stay in the history with no actions. Applying
  from the inbox writes `<id>.applied.json` beside the proposal without
  touching its metadata, naming the ledger relative to the workspace root
  or omitting it when the ledger lies outside, and never an absolute user
  path; previews, failures and zero-change runs write nothing. Restoring a
  records file marks an applied proposal undone while keeping its time and
  ledger, and reapplying it shows **Applied** again.
  `verilume-cli proposal list [ROOT] [--json]` reads the same model without
  creating, changing, renaming or deleting anything, exiting 1 on problems
  and 2 when the root is missing, not a folder or unreadable, and the MCP
  server withholds it in favor of `verilume_propose`. The MCP boundary is
  now stated in USAGE.md and server instructions and held by
  `tests/mcp_boundary.rs`, which drives the real binary over stdio with
  temporary folders and no network: traversal, outside absolute paths,
  links leading out and malformed or encoded spellings stay inside the
  roots, in parameters, `args` tokens and output paths; secrets are hidden
  by default with `bytes`, `truncated` and `hidden` reported, and
  `--no-redact` never raises the cap; rewriting switches are refused in
  every mode including `--allow-write`; outputs only create a new file that
  is not a link and never overwrite; `verilume_propose` is refused without
  `--allow-write` and validates every parameter; malformed JSON, batches,
  unknown methods, invalid parameters and unsupported versions return
  JSON-RPC errors while the server keeps serving, cancellations get no
  reply, and closing stdin exits 0. FORMATS.md, FEATURES.md, USAGE.md and
  the `proposal-application` fixture describe the contracts. Red: the
  proposal lifecycle tests failed before the state and application model
  was added. Reverse mutations: disabling the rewriting-switch refusal let
  `jsonl-fix --in-place` repair a file; disabling the root link check let a
  link to an outside file be read; disabling the proposal `--allow-write`
  check filed a proposal in read-only mode; all restored and green.
  Green: full gates pass: lib 1391, bins 370, self-test 495 passed and
  49 skipped, `cargo test --test format_spec` 16 passed, the selective
  proposal inbox self-test passed 2 with 0 failed, and
  `python3 scripts/check_public_materials.py` reports 100 files clean.

- **Agent proposals wait for a person**:
  `verilume-cli mcp --allow-write` adds `verilume_propose`, which files a
  correction as `<id>.proposal.json` plus `<id>.patch.jsonl` under the
  `.verilume/proposals` folder of the root that holds the target, without
  changing a records file. It takes
  `target`, `patch`, `key` (text or list, default `id`) and `reason`, and
  refuses a target outside the root, a path that already exists, a malformed
  patch or a server started without `--allow-write`. **File → Audit & Repair
  → Patch proposals…** lists each proposal's records file, key fields, rows,
  time and reason; **Preview** opens the patch in Repair records under the
  proposal's own key, composite keys included, so applying it keeps the
  ordinary ledger undo; **Dismiss** renames both files to `.dismissed` rather
  than deleting them. Listing, previewing and dismissing never change the
  records file, and a listing refuses a bad `id` or a target link that leaves
  the root. FORMATS.md, FEATURES.md, USAGE.md, README.md, README.zh.md, the
  fixture `tests/formats/proposal.json` and the GUI self-test step describe
  the contract. Red: the listing tests for a spaced `id` and an out-of-root
  target link failed before the checks were added. Reverse mutation: changing
  the default key in the normalizer to `changed` failed the empty-key test;
  restored and green. Green: full gates pass: lib 1385, bins 369, self-test
  495 passed and 49 skipped, cargo test --test format_spec 15 passed.

- **Dotted dates stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep dotted dates
  (`02.01.2024`, `2024.01.02`, `1.2.2024`, a trailing time such as
  `02.01.2024 12:30` or `2024.01.02 12:30 PM`, in objects, arrays and
  top-level scalars) as one string value while versions and decimals
  (`1.2.3`, `12.34`, `2024.01.02.1`, `2024.123.4`) stay unchanged.
  USAGE.md, FEATURES.md, module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because
  dotted dates stayed unrepaired. Reverse mutations: restricting the
  numeric date helper to slashes, dropping the year-first branch,
  dropping the group-width guard or bypassing the date-value call each
  failed the dotted-date test; the trailing-dot guard was not
  observable on these fixtures; all restored and green. Green: full
  gates pass: lib 1373, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.

- **Month-name dates stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep spaced
  month-name dates (`2 Jan 2024`, `02 January 2024`, `Jan 2, 2024`,
  `September 15 2023`, `Jan 2,2024`, lower-case `2 jan 2024`, and a
  trailing time such as `2 Jan 2024 12:30` or `Jan 2, 2024 3:45 PM`)
  as one string value instead of splitting `2 Jan 2024` into
  `"d": 2, "Jan": 2024` or leaving `Jan 2, 2024` unrepaired; arrays and
  top-level scalars carry the same shape while a bare day and month
  without a year stays unchanged. USAGE.md, FEATURES.md, module doc,
  embedded help and the format spec fixture describe the rule. Red:
  the new unit test failed because day-first dates split and
  month-first dates stayed unchanged. Reverse mutations: disabling the
  helper, making the month match case-sensitive, dropping the comma
  form, dropping the optional time or narrowing the day range each
  failed the named-month test; all restored and green. Green: full
  gates pass: lib 1372, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.

- **Slash rate units stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep spaced
  slash rate units (`60 km/h`, `5 m/s`, `10 MB/s`, `500 KB/s`,
  `12 MiB/s`, `9.8 m/s`, `12 km/hr`, `3 ft/min`) as one string value
  instead of leaving the value unrepaired or splitting the array
  `[60 km/h, 5 m/s]` into false fields; attached forms such as
  `60km/h` keep working and an unknown unit like `60 foo/bar` stays
  unchanged. USAGE.md, FEATURES.md, module doc, embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed
  because spaced slash units stayed unchanged and the array split.
  Reverse mutations: removing `km/h`, `m/s`, `MiB/s`, `km/hr` or
  `ft/min` from the unit table each failed the rate test; all restored
  and green. Green: full gates pass: lib 1371, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.

- **Slash-date times and spaced zones stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep a slash-date
  time (`01/02/2024 12:30`, `01/02/2024 12:30:45`), a time with a spaced
  upper-case zone (`12:30 UTC`, `12:30:45 UTC`, `12:30 GMT`, `9:00 am
  EST`) and a slash date with both (`01/02/2024 12:30 UTC`) as one
  string value instead of splitting `01/02/2024 12:30` into a false
  `"12"` field or leaving zoned times unrepaired. Arrays and
  top-level scalars carry the same shape. USAGE.md, FEATURES.md, module
  doc, embedded help and the format spec fixture describe the rule.
  Red: the new unit test failed because slash-date times split and
  zoned times stayed unchanged. Reverse mutations: removing the early
  helper call, requiring a suffix on dated times, disabling the spaced
  zone, the dotted marker, the comma boundary or the scalar zone each
  failed the time tests; all restored and green. Green: full gates
  pass: lib 1370, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.

- **Spaced AM/PM times stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep unquoted
  times with a spaced AM/PM marker (`12:30 PM`, `3:45 pm`,
  `12:30:45 PM`, `12:30 p.m.`, `9:00 a.m., "ok": true`,
  `12:30 PM EST`, and a date before the time such as
  `2024-01-01 12:30 PM` or `01/02/2024 3:45 PM`) as one string value
  instead of leaving the value unrepaired or splitting `PM: EST` into a
  false field. A lower-case or dotted marker and a short uppercase zone
  stay with the time, and an array or top-level scalar carries the same
  shape. USAGE.md, FEATURES.md, module doc, embedded help and the format
  spec fixture describe the rule. Red: the new unit test failed because
  `12:30 PM` was left unrepaired and `12:30 PM EST` split into two
  fields. Reverse mutations: removing the early helper call, the dotted
  marker, the zone, the comma boundary, the date branch or the
  single-value meridiem each failed the new test; all restored and
  green. Green: full gates pass: lib 1369, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.

- **Trailing and single-command double dashes stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep trailing and
  separating `--` in shell commands (`ls --`, `git log --`, `echo --`,
  `ls -- "file"`, `ls -- /tmp`, `tar -- directory`, `./deploy.sh -- prod`,
  `/bin/ls -- /tmp`, and `ls --, "ok": true`) as one string value instead
  of dropping everything from `--` onward. A boundary character such as
  `}` or `,` right after `--` no longer turns it into a comment, a single
  known command or command path before `--` stays a command, and `--`
  does not absorb the following JSON comma. A single plain prose word
  such as `{"note": hello -- comment}` or `https://example.com -- note`
  still strips its comment. USAGE.md, FEATURES.md, module doc, embedded
  help and the format spec fixture describe the rule. Red: the new unit
  test failed because all eight lines lost `--` and their arguments, and
  `ls --, "ok": true` lost the member. Reverse mutations: dropping the
  single-command rule, reverting the boundary characters, or allowing
  `--` to absorb a comma each failed the new test; all restored and
  green. Green: full gates pass: lib 1368, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.

- **Spaced colon phrases stay in shell commands**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep unquoted
  shell commands with a spaced colon phrase (`echo key: value`,
  `echo foo: bar`, `echo status: ok`, `echo note: check logs`,
  `curl -H X-Test: value https://example.com`) as one string value
  instead of splitting them into false JSON fields, including inside
  arrays and before another member (`echo key: value, "ok": true`).
  An unquoted word followed by a colon, space and bare prose word no
  longer ends a command, while a quoted key such as `"ok": value` or a
  `true`/`false`/`null` literal after the colon still starts a member,
  so `{"a": foo b: 2}` keeps its missing-comma split. USAGE.md,
  FEATURES.md, module doc, embedded help and the format spec fixture
  describe the rule. Red: the new unit test failed because all six
  lines split into false fields or array elements. Reverse mutations:
  removing the prose exemption failed all six lines; dropping the
  quoted-key guard, allowing literal values as prose, or dropping the
  word-start guard each failed the new guard lines or existing
  missing-comma tests; all restored and green. Green: full gates pass:
  lib 1367, bins 368, self-test 494 passed and 49 skipped, cargo test
  --test format_spec 14 passed.

- **Double-slash paths stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep
  double-slash paths such as `//server/share` in unquoted shell
  commands, bare values and array elements (`echo //server/share`,
  `cp //server/share/file /tmp/`, `//server/share/file.txt`) and
  protocol-relative URLs such as `//cdn.example.com/app.js` whole
  instead of stripping them as comments or leaving values missing.
  A `//` token with an inner slash after a value boundary, not after
  `}` or `]`, is preserved as a path while `//note` and trailing
  `//see/docs` comments still strip. USAGE.md, FEATURES.md, module
  doc, embedded help and the format spec fixture describe the rule.
  Red: the new unit test failed because three commands truncated and
  three double-slash values stayed unrepaired. Reverse mutations:
  removing the comment exemption truncated three commands and dropped
  an array element; removing the path branch left four values
  unrepaired; dropping the inner-slash check kept `echo //note`;
  removing the closing-bracket guard kept two trailing comments; all
  restored and green. Green: full gates pass: lib 1365, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec
  14 passed.

- **Colon-bearing shell arguments stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep
  colon-bearing arguments in unquoted shell commands (`echo foo:bar`,
  `echo localhost:8080`, `make target:dep`, `docker pull nginx:latest`,
  `git show HEAD:file.txt`, `docker tag app:latest myimage:v1`) as
  one string value instead of splitting them into false JSON fields.
  A shell token longer than one byte that contains a colon now counts
  as a marker, while a standalone `:` remains unchanged. USAGE.md,
  FEATURES.md, module doc, embedded help and the format spec fixture
  describe the rule. Red: the new unit test failed because all eleven
  lines split into false fields. Reverse mutation: restoring the
  IPv6-only marker rule failed all eleven lines again, then restored
  and green. Green: full gates pass: lib 1364, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.

- **IPv6 addresses inside shell commands stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep bare IPv6
  arguments in unquoted shell commands (`ping -c 1 ::1`, `ssh ::1`,
  `nc -z ::1 22`, `echo 2001:db8::1`, `echo fe80::1`) as one string
  value instead of leaving the line unrepaired or splitting it into
  false fields. Colon-address tokens inside shell commands are now
  shell markers, and a colon that starts an IPv6 or MAC address no
  longer ends command parsing. USAGE.md, FEATURES.md, module doc,
  embedded help and the format spec fixture describe the rule. Red: the
  new unit test failed because five lines stayed unrepaired and two
  split into fields. Reverse mutation: disabling the address marker
  rule failed the test on the two `echo` lines; restoring it and
  disabling the colon-start rule failed it on the five `ping`/`ssh`/
  `nc` lines; both restored and green. Green: full gates pass: lib
  1363, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.

- **Option and assignment colons keep later quotes single**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep later
  single-quoted shell arguments single-quoted when an earlier option or
  assignment contains a colon (`awk -F: -v OFS=, '{print $1}' file`,
  `awk -F, -v OFS=: '{print $1}' file`, `cut -d: -f1 -f2 'a b'`)
  instead of rewriting their quotes as double quotes or splitting the
  line into false fields. Shell colon classification now treats an
  option word or assignment word as part of the command regardless of
  what follows its colon, and a bare key candidate containing `=` is
  no longer read as a JSON key. USAGE.md, FEATURES.md, module doc,
  embedded help and the format spec fixture describe the rule. Red: the
  new unit test failed because all four lines rewrote the quotes or
  split fields. Reverse mutation: disabling the option and assignment
  colon rule failed the test; restoring it and disabling the `=` key
  guard also failed it; both restored and green. Green: full gates pass:
  lib 1362, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.

- **Spaced colon options keep quoted arguments whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep quoted
  arguments after an option's colon and a space (`cmd --opt: 'a b'`,
  `git log --pretty=format: '%h %s' -1`, `cmd --opt: $'a b'`) whole
  instead of rewriting their single quotes as double quotes. Only
  option words keep the colon in the shell command, so dirty JSON keys
  such as `b: 'two'` still become fields. USAGE.md, FEATURES.md, module
  doc, embedded help and the format spec fixture describe the rule.
  Red: the new unit test failed because all four lines rewrote the
  quotes; a first unrestricted version regressed a dirty-JSON quoting
  test, so the rule now requires the word before the colon to start
  with `-`. Reverse mutation: disabling that option check failed the
  test; restored and green. Green: full gates pass: lib 1361, bins 368,
  self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.

- **ANSI-C options after a colon stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep ANSI-C
  quoted words attached after a colon (`cmd --opt:$'a b'`,
  `git log --pretty=format:$'%h %s' -1`, `echo foo:$'it\'s'`) whole
  instead of turning their single quotes into double quotes. Shell colon
  classification now recognizes `$'` the same way it already recognized
  a directly following quote. USAGE.md, FEATURES.md, module doc,
  embedded help and the format spec fixture describe the rule. Red: the
  new unit test failed because three lines rewrote the quotes. Reverse
  mutation: disabling the `$'` colon check failed the test; restored and
  green. Green: full gates pass: lib 1360, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.

- **ANSI-C quotes inside shell expansions stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep ANSI-C
  quoted words inside command substitutions, process substitutions,
  parameter expansions and brace expansions (`echo $(printf $'it\'s')`,
  `echo "$(printf $'it\'s')"`, `echo ${A:-$'it\'s'}`,
  `echo {a,$'b\'c'}`, `diff <(printf $'a\tb') <(echo x)`) whole instead
  of rewriting their quotes or leaving the line unrepaired. The shell
  parenthesis and brace scanners now skip `$'...'` tokens through
  backslash escapes. USAGE.md, FEATURES.md, module doc, embedded help
  and the format spec fixture describe the rule. Red: the new unit test
  failed because four lines rewrote quotes and one stayed unquoted.
  Reverse mutation: disabling the parenthesis `$'` branch failed the
  test; restored and green. Green: full gates pass: lib 1359, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec 14
  passed.

- **ANSI-C quoted shell words stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep ANSI-C quoted
  shell words (`echo $'it\'s'`, `echo $'can\'t stop'`,
  `grep -F $'it\'s' file`, `printf '%s\n' $'a\tb'`,
  `echo $'it\'s'; echo x`) whole instead of turning the embedded quotes into
  JSON double quotes or splitting the command. The shell tokenizer reads
  `$'...'` through backslash escapes, backward quote discovery matches the
  closing quote to its `$'` opener, and the raw pass leaves the token as shell
  text. USAGE.md, FEATURES.md, module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because every
  escaped-apostrophe line was rewritten with double quotes and the semicolon
  line split into an extra key. Reverse mutation: treating backslash as an
  ordinary byte inside `$'...'` failed the test; restored and green. Green:
  full gates pass: lib 1358, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.

- **Attached shell quotes stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep shell words
  whose quotes are attached to letters (`echo foo"bar"`, `echo foo'bar'`,
  `echo pre"mid"post`) whole instead of splitting them into extra fields or
  leaving the line unrepaired. Shell tokens that contain quoting now count
  as shell markers even when the quote is not the first character. USAGE.md,
  FEATURES.md, module doc, embedded help and the format spec fixture
  describe the rule. Red: the new unit test failed because two lines split
  and two stayed unrepaired. Reverse mutation: dropping quotes from the
  marker check failed the test; restored and green. Green: full gates pass:
  lib 1357, bins 368, self-test 494 passed and 49 skipped, cargo test
  --test format_spec 14 passed.

- **Semicolons after shell brace tokens stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep shell commands
  whole when a semicolon or comma follows a brace expansion or parameter
  expansion (`for i in {1..5}; do echo $i; done`, `echo ${HOME}; echo x`,
  `echo ${HOME:-/tmp}; echo x`). Backward command-start discovery now
  recognizes the matching shell `{...}` token instead of treating its `}`
  as a JSON boundary, so the separator is no longer read as a field break.
  USAGE.md, FEATURES.md, module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because every
  line split at the brace token. Reverse mutation: removing the backward
  brace step failed the test; restored and green. Green: full gates pass:
  lib 1356, bins 368, self-test 494 passed and 49 skipped, cargo test
  --test format_spec 14 passed.

- **Escaped apostrophes in shell words stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep shell words
  that escape an apostrophe by closing and reopening single quotes
  (`echo 'it'\''s'`, `echo 'can'\''t stop'`, `grep -F 'it'\''s' file`)
  whole instead of turning the quotes into double-quoted JSON pieces.
  The shell tokenizer now scans quoted tokens through adjacent quoted
  and escaped segments, and quoted JSON keys still stop at their
  closing quote. USAGE.md, FEATURES.md, module doc, embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed
  because all three lines stayed unquoted. Reverse mutation: restoring
  the single-quote shortcut failed the test; restored and green. Green:
  full gates pass: lib 1355, bins 368, self-test 494 passed and 49
  skipped, cargo test --test format_spec 14 passed.

- **Empty C-style for loop headers stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep C-style
  `for` loops with empty headers (`for ((;;)); do break; done`,
  `for (( ; ; )); do echo x; break; done`) whole instead of leaving the
  value unquoted. The arithmetic scanner now accepts a header with two
  semicolons even when it contains no operator character. USAGE.md,
  FEATURES.md, module doc, embedded help and the format spec fixture
  describe the rule. Red: the new unit test failed because both empty
  header lines stayed unquoted. Reverse mutation: requiring three
  semicolons failed the test; restored and green. Green: full gates
  pass: lib 1354, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.
- **Compact shell operators stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep shell
  commands joined by operators without surrounding spaces whole
  (`a&&b`, `foo||bar`, `a&&b&&c`, `echo a&&echo b`, `true||false`,
  `echo a&& echo b`) instead of stopping at `&` or `|` and leaving the
  value unquoted. The shell tokenizer now ends a word at `&` and `|`, and
  the command scanner consumes `&&`, `||`, `&` and `|` as command
  operators. USAGE.md, FEATURES.md, module doc, embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed
  because all six compact operator lines stayed unquoted. Reverse
  mutation: disabling the operator branch failed the test; restored and
  green. Green: full gates pass: lib 1353, bins 368, self-test 494 passed
  and 49 skipped, cargo test --test format_spec 14 passed.
- **Letter-prefixed single-quoted options stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep single-quoted
  shell options attached to prefix letters whole
  (`awk -F',' '{print $1}' file`, `awk -F',' -v x=1 '{print $1}' file`,
  `grep -F'foo bar' file`, `grep -f'pattern' file`). The raw normalizer
  no longer reads `F'`, `f'` and similar option text as Python string
  prefixes when the quote belongs to a shell command, so the letter and
  single quotes stay intact. USAGE.md, FEATURES.md, module doc, embedded
  help and the format spec fixture describe the rule. Red: the new unit
  test failed because the letter was dropped and single quotes became
  double quotes. Reverse mutation: bypassing the shell-quote guard failed
  the test; restored and green. Green: full gates pass: lib 1352, bins
  368, self-test 494 passed and 49 skipped, cargo test --test format_spec
  14 passed.
- **Shell double quotes with nested substitutions stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep double-quoted
  shell arguments containing nested quotes inside command substitutions
  or parameter expansions (`cd "$(dirname "$0")"`,
  `cd "$(dirname "$0")" && pwd`, `echo "$(date "+%Y-%m-%d")"`,
  `echo "$(printf "%s" x)"`, `echo "${HOME:-"fallback"}"`) as one
  string. The double-quote scanner now steps over `$(...)`, `${...}`
  and backtick substitutions instead of closing at their inner quotes.
  USAGE.md, FEATURES.md, module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because those
  lines stayed unquoted or split at the inner quote. Reverse mutation:
  restoring the old double-quote scanner failed the test; restored and
  green. Green: full gates pass: lib 1351, bins 368, self-test 494 passed
  and 49 skipped, cargo test --test format_spec 14 passed.
- **Shell dot and colon builtins stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep shell dot
  sourcing and colon builtins whole (`. env.sh`, `. .env`,
  `while :; do sleep 1; done`, `if true; then :; fi`,
  `case $x in a) :;; esac`, `: > out.txt`, `! :`,
  `for ((i=0; i<10; i++)); do :; done`) as one string. Dot and colon
  tokens are recognized at shell word starts, standalone colon after a
  command word does not end the command, and backward scans skip over a
  standalone colon instead of treating it as a JSON key separator.
  USAGE.md, FEATURES.md, module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because all
  eight lines stayed unquoted. Reverse mutation: making the standalone
  colon check always false failed the test at the `while :` line;
  restored and green. Green: full gates pass: lib 1350, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec 14
  passed.
- **Shell option delimiters with commas and colons stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep common
  delimiter options whole (`cut -d, -f1 file`,
  `awk -F, '{print $1}' file`, `cut -d: -f1 file`, `cut -d,`) as one
  string. Trailing commas in option tokens and colons inside option
  tokens are read as part of the shell word rather than as JSON
  separators or bare keys, and single-quoted format arguments after a
  delimiter option stay single-quoted. USAGE.md, FEATURES.md, module
  doc, embedded help and the format spec fixture describe the rule.
  Red: the new unit test failed because comma options split into JSON
  keys and colon options stayed unquoted. Reverse mutation: dropping the
  option-comma token branch failed the test; restored and green. Green:
  full gates pass: lib 1349, bins 368, self-test 494 passed and 49
  skipped, cargo test --test format_spec 14 passed.
- **Shell redirections to bare filenames stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote shell
  commands whose only marker is a single `>` or `<`
  (`echo hi > out.txt`, `pwd > out`, `cat < in.txt`,
  `echo hi < in`) as one string. Standalone `>` and `<` are now
  counted as shell command markers. USAGE.md, FEATURES.md, module doc,
  embedded help and the format spec fixture describe the rule. Red: the
  new unit test failed because all four lines stayed unquoted. Reverse
  mutation: removing `>` and `<` from the marker list failed the test;
  restored and green. Green: full gates pass: lib 1348, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec 14
  passed.
- **Negated plain shell commands stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep negated
  commands whole even when they have no flag or punctuation
  (`! true`, `! false`, `! pwd`, `! echo hi`). A `!` followed by
  whitespace now scans the command after it as a plain shell command,
  accepting a single bare command or JSON literal name after the
  negation. USAGE.md, FEATURES.md, module doc, embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed
  because all four lines stayed unquoted. Reverse mutation: restoring the
  negation branch to pass the outer plain flag failed the test; restored
  and green. Green: full gates pass: lib 1347, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.
- **C-style shell for loops stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep C-style
  shell for loops (`for ((i=0; i<10; i++)); do echo $i; done`,
  `for ((i=0; i<10; i++)) do echo $i; done`) as one string instead of
  splitting the header at its semicolons into extra keys. The shell
  command scanner treats arithmetic groups (`((...))`) as single tokens,
  allows semicolons inside them, and steps back over the full arithmetic
  group when finding the command start after `))`. USAGE.md, FEATURES.md,
  module doc, embedded help and the format spec fixture describe the rule.
  Red: the new unit test failed because the first and third lines split at
  the header semicolons. Reverse mutation: removing the backward jump over
  arithmetic groups failed the test; restored and green. Green: full gates
  pass: lib 1346, bins 368, self-test 494 passed and 49 skipped, cargo test
  --test format_spec 14 passed.
- **Negated shell commands stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote commands
  that start with `!` (`! grep -q foo file`, `! test -f a`,
  `! [ -f a ]`, `! [[ $x == a* ]]`, `! git diff --quiet`,
  `! grep -q 'foo bar' file`) as one string. The shell command scanner
  reads `!` followed by whitespace as a negation prefix and scans the
  command after it, keeping quoted arguments and test brackets intact.
  USAGE.md, FEATURES.md, module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because all
  lines stayed unquoted. Reverse mutation: disabling the negation branch
  failed the test; restored and green. Green: full gates pass: lib 1345,
  bins 368, self-test 494 passed and 49 skipped, cargo test --test
  format_spec 14 passed.
- **Shell arithmetic commands stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep shell
  arithmetic commands whole (`((i++))`, `((--count))`,
  `((total += value))`, `((count++)) && echo ok`) as one string
  instead of stripping their parentheses or leaving them unrepaired.
  The scanner recognizes a doubled parenthesis group with arithmetic
  operators, while Python tuple literals still become JSON arrays.
  USAGE.md, FEATURES.md, module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because
  `((i++))` lost its parentheses and `((--count))` and a chained command
  stayed unrepaired. Reverse mutation: returning no arithmetic span
  failed the test; restored and green. Green: full gates pass: lib 1344,
  bins 368, self-test 494 passed and 49 skipped, cargo test --test
  format_spec 14 passed.
- **Shell single-quoted options after colons stay single-quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep
  single-quoted shell options after a colon
  (`git log --pretty=format:'%h %s' -5`, `git log --pretty:'%h %s' -4`,
  `cmd --opt:'a b'`) single-quoted. The shell colon classifier no longer
  treats a colon immediately before a quote as a JSON key separator, so
  the raw pass recognizes the shell span and leaves it as shell text.
  USAGE.md, FEATURES.md, module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because all
  three lines converted single quotes to double quotes. Reverse
  mutation: treating a colon before a quote as a key failed the test;
  restored and green. Green: full gates pass: lib 1343, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec 14
  passed.
- **Quoted shell assignment chains stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep
  double-quoted assignment values and commands in chains
  (`IFS=" " read -ra a b <<< "$line"`, `FOO="a b"; echo "$FOO"`,
  `x="a b"; y="c d"; echo "$y"`, `export FOO="a b"; echo "$FOO"`,
  `echo "a b"; echo "$label"`) as one string. The raw pass treats a
  double-quoted span inside a recognized shell command as shell text
  instead of a JSON string, so later commands are repaired by the
  command scanner. USAGE.md, FEATURES.md, module doc, embedded help
  and the format spec fixture describe the rule. Red: the new unit
  test failed because all five lines escaped inner quotes and kept
  literal backslashes. Reverse mutation: returning no shell span for
  a double quote failed the test; restored and green. Green: full
  gates pass: lib 1342, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.
- **Shell words with commas stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep commas
  inside shell words and assignment values (`IFS=, read -ra parts`,
  `export IFS=,`, `FOO=a,b`, `foo=bar,baz; echo "$foo"`,
  `IFS=,`, `echo a,b`, `cp a,b c`) as one string. The token scanner
  consumes a comma after an assignment `=` or before a word character,
  a token carrying a comma marks a shell command, and the raw pass
  keeps a comma that belongs to a recognized command instead of
  treating it as a JSON separator. USAGE.md, FEATURES.md, module doc,
  embedded help and the format spec fixture describe the rule. Red: the
  new unit test failed because five lines stayed unquoted or lost their
  comma and `cp a,b c` was split into two keys. Reverse mutation:
  requiring both comma conditions failed the test; restored and green.
  Green: full gates pass: lib 1341, bins 368, self-test 494 passed and
  49 skipped, cargo test --test format_spec 14 passed.
- **Shell function declaration variants stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote function
  declarations with space-separated parentheses or subshell bodies
  (`foo () { echo hi; }`, `function foo () { echo hi; }`,
  `foo() ( echo hi )`, `function foo () ( echo hi )`,
  `foo () { echo hi; }; foo`) as one string. The command scanner accepts
  `()` as a function token, and a subshell body can hold a plain command
  without a chain marker. USAGE.md, FEATURES.md, module doc, embedded
  help and the format spec fixture describe the rule. Red: the new unit
  test failed because all five lines stayed unquoted. Reverse mutation:
  refusing a plain command in a function subshell failed the test;
  restored and green. Green: full gates pass: lib 1340, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec
  14 passed.
- **Shell double-bracket tests stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote `[[ ... ]]`
  test commands as one string (`[[ $x == a* ]]`,
  `[[ $path =~ ^/usr/(bin|sbin) ]]`, `[[ -n "$x" && -f "$x" ]]`,
  `[[ $a == b* ]] && echo yes`, `[[ $x =~ "foo bar" ]]`), and a
  double-bracket test at the start of a value is no longer read as a
  nested JSON array. A double-bracket close counts as a test-command
  marker, balanced parentheses inside a token are consumed for regex
  groups, and the raw pass copies a recognized bracket command untouched.
  USAGE.md, FEATURES.md, module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed with
  `[[ $x == a* ]]` turned into a nested array and the regex query
  unrepaired. Reverse mutation: refusing double-bracket closure failed
  the test; restored and green. Green: full gates pass: lib 1339, bins
  368, self-test 494 passed and 49 skipped, cargo test --test format_spec
  14 passed.
- **Shell brace expansions stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote shell
  brace expansions (`echo {a,b,c}`, `mkdir -p /data/{raw,processed}`,
  `cp file.{txt,bak} dest/`, `echo {1..5}`, `echo file{01..03}.log`,
  `echo {a,{b,c}}`, `echo {"a","b"}`, `--exclude={tmp,log}`) as one
  string. The token scanner consumes nested brace expansions with quoted
  items, and the raw pass copies a recognized expansion untouched. Guard
  checks reject JSON-shaped braces that carry `:`, `=`, full-width
  separators or only commas. USAGE.md, FEATURES.md, module doc, embedded
  help and the format spec fixture describe the rule. Red: the full
  library suite failed 43 JSON repair tests when the brace match was too
  broad, and rejecting `:`, `=`, full-width separators and comma-only
  bodies restored them. Reverse mutation: dropping the range check failed
  the new unit test; restored and green. Green: full gates pass: lib
  1338, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.
- **Shell array assignments stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote shell array
  assignments (`array=(a b c)`, `arr=("one" "two")`, `empty=()`,
  `arr+=(more)`, and `declare -a items=(one two); echo "${items[0]}"`)
  as one string. The token scanner consumes `=(...)` with nested quotes
  and nested parentheses, and append assignments accept a trailing `+`
  before `=`. USAGE.md, FEATURES.md, module doc, embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed
  because those lines stayed unquoted. Reverse mutation: removing the
  `=(` paren scan failed the test; restored and green. Green: full gates
  pass: lib 1337, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.
- **Shell brace groups and function bodies stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote shell
  brace groups and function definitions as one string
  (`function foo { echo hi; }`, `foo() { echo hi; }`,
  `{ echo a; echo b; } | cat`, `if true; then { echo yes; }; fi`,
  `time { echo a; }`) while keeping inner semicolons, single quotes and
  quoted arguments. The command scanner tracks brace depth, accepts
  `name()` tokens and requires balanced braces; the raw pass copies a
  recognized shell brace span untouched so its semicolons are not turned
  into JSON separators. USAGE.md, FEATURES.md, module doc, embedded help
  and the format spec fixture describe the rule. Red: the new unit test
  failed because those lines stayed unquoted or were mangled. Reverse
  mutation: removing the raw brace skip failed the test; restored and
  green. Green: full gates pass: lib 1336, bins 368, self-test 494 passed
  and 49 skipped, cargo test --test format_spec 14 passed.
- **Shell brace placeholders stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote shell
  commands that use `{}` placeholders (`find . -name '*.log' -exec rm {} \;`,
  `find . -exec echo {} +`, `xargs -I {} cp {} dest/`, `echo {}`,
  `rm -f {}`) as one string, including placeholders inside quoted
  `sh -c 'echo {}'` arguments and escaped `\;` terminators. The token
  scanner consumes `{}` as a single token and treats it as a shell marker.
  USAGE.md, FEATURES.md, module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because those
  lines stayed unrepaired. Reverse mutation: consuming only `{` failed
  the test; restored and green. Green: full gates pass: lib 1335, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec
  14 passed.
- **Shell `case` statements stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote a
  `case` statement as one string (`case "$x" in a) echo a;; b) echo b;; esac`,
  `case $x in a|b) echo yes;; esac`, nested and chained case
  statements), preserving raw single quotes and backticks inside it.
  The command scanner tracks case depth, pattern openers and closers,
  `;;` terminators and `esac`. USAGE.md, FEATURES.md, module doc,
  embedded help and the format spec fixture describe the rule. Red:
  the new unit test failed because those lines stayed unrepaired.
  Reverse mutation: disabling `)` pattern handling failed the test;
  restored and green. Green: full gates pass: lib 1334, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec
  14 passed.
- **Backslash-escaped shell tokens stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted
  shell commands whose arguments contain escaped characters
  (`echo a\;b`, `echo a\ b`, `echo a\"b`, `echo foo\,bar`,
  `echo C:\\temp\\file`, `echo a\&b`) instead of leaving the line
  unrepaired. A token carrying a backslash counts as a shell marker,
  so the whole command is preserved with each backslash escaped in the
  JSON string. USAGE.md, FEATURES.md, module doc, embedded help and
  the format spec fixture describe the rule. Red: the new unit test
  failed because those lines stayed unrepaired. Reverse mutation:
  removing the backslash marker failed the test; restored and green.
  Green: full gates pass: lib 1333, bins 368, self-test 494 passed
  and 49 skipped, cargo test --test format_spec 14 passed.
- **Semicolon chains into shell tests stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote a `;`
  chain whose next command is a bracket test (`echo a; [ -f b ]`,
  `[ -f a ]; [ -d b ] && echo yes`, `cd /tmp; [ -d x ] && echo yes`)
  and a JSON-literal command chained by an operator (`true; [ -f a ]`,
  `true && echo ok`, `false || echo fallback`) instead of splitting the
  line or leaving it unrepaired. The backward scan returns the opening
  test bracket itself, while non-test array openers still start at the
  first element. USAGE.md, FEATURES.md, module doc, embedded help and
  the format spec fixture describe the rule. Red: the new unit test
  failed because those lines split or stayed unrepaired. Reverse
  mutation: removing bracket-test lookahead after `;` failed the test;
  restored and green. Green: full gates pass: lib 1332, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec
  14 passed.
- **Shell conditionals and bracket globs stay whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote `if` and
  `while` commands whose tests use `[ ... ]` or `[[ ... ]]`
  (`if [ -f a ]; then echo yes; fi`, `while [ -f a ]; do rm a; done`),
  a leading test command (`[ -f a ] && echo yes`) and bracket globs
  (`ls [ab]*.log`, `cp file[0-9].txt backup/`, `echo [ab]`). The
  backward command scan carries past test brackets and chain operators,
  while a bracketed test at value start needs a flag so JSON arrays are
  untouched. USAGE.md, FEATURES.md, module doc, embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed
  because those lines stayed unrepaired. Reverse mutation: disabling
  the test-bracket close failed the test; restored and green. Green:
  full gates pass: lib 1331, bins 368, self-test 494 passed and 49
  skipped, cargo test --test format_spec 14 passed.
- **Shell assignment commands become strings whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote a bare
  shell assignment value as one string (`x=$(date)`, `x=$(cd /tmp && ls)`,
  ``x=`date` ``, `PATH=$(pwd)/bin:$PATH`, `FOO='a b'`, `FOO="a b"`,
  `name='Alice'`) instead of leaving the line unrepaired. Quoted pieces
  embedded in a shell token stay part of that token, and raw single
  quotes and backticks inside the assignment are preserved. USAGE.md,
  FEATURES.md, the module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because the
  assignment lines stayed unrepaired. Reverse mutation: requiring two
  tokens in the command scanner failed the test; restored and green.
  Green: full gates pass: lib 1330, bins 368, self-test 494 passed and
  49 skipped, cargo test --test format_spec 14 passed.
- **Chained subshell commands stay parenthesized**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote
  parenthesized subshell commands that appear after `&&`, `||`, `;` or
  `|` in one unquoted command (`pwd && (cd /tmp && ls)`,
  `echo hi | (grep h && wc -l)`, `cd /tmp; (ls -la)`) instead of
  leaving the line unrepaired. Raw single quotes and backticks inside
  such chained subshells are preserved too. USAGE.md, FEATURES.md, the
  module doc, embedded help and the format spec fixture describe the
  rule. Red: the new unit test failed because chained subshell lines
  stayed unrepaired. Reverse mutation: disabling group tokens inside
  the command loop failed the test; restored and green. Green: full
  gates pass: lib 1329, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.
- **Shell glob commands are quoted whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted
  shell commands whose arguments are filename globs (`ls *.log`,
  `ls *.log *.txt`, `cat file?.txt`, `git add *.rs`) instead of
  leaving the line unrepaired. Glob-shaped tokens (`*` at an edge or
  with path punctuation, and `?` before the end) count as shell
  markers. USAGE.md, FEATURES.md, the module doc, embedded help and
  the format spec fixture describe the rule. Red: the new unit test
  failed because glob commands stayed unrepaired. Reverse mutation:
  disabling the glob marker failed the test; restored and green.
  Green: full gates pass: lib 1328, bins 368, self-test 494 passed
  and 49 skipped, cargo test --test format_spec 14 passed.
- **Shell single-quoted tokens stay single-quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep
  single-quoted shell tokens verbatim inside unquoted commands
  (`echo '$HOME'`, `find . -name '*.log'`, `sh -c '...'`, subshells)
  instead of rewriting them as double-quoted JSON escapes, which would
  expand `$` and backticks and change what the command does. Standalone
  single-quoted JSON strings still convert to double quotes. USAGE.md,
  FEATURES.md, the module doc, embedded help and the format spec fixture
  describe the rule. Red: the new unit test failed because shell single
  quotes became double quotes. Reverse mutation: disabling span
  preservation failed the test; restored and green. Green: full gates
  pass: lib 1327, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.
- **Parenthesized shell commands keep their parentheses**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote a
  parenthesized subshell command whole (`(cd /tmp && ls)`, including
  pipelines, chains, semicolons, redirects, quoted arguments, backticks
  and nested groups) instead of stripping the parentheses as a Python
  tuple wrapper, which changed the command's meaning. Tuples such as
  `(1, 2)`, `(1,)` and `(1)` still repair as before. USAGE.md,
  FEATURES.md, the module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because
  `(cd /tmp && ls)` became `cd /tmp && ls` and backticks were rewritten.
  Reverse mutation: disabling group support failed the test; restored
  and green. Green: full gates pass: lib 1326, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Backtick shell substitutions are quoted whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep command
  substitutions written with backticks intact inside unquoted shell
  commands (spaced arguments, pipes, embedded quotes and semicolon
  chains) instead of rewriting them as literal double-quoted strings.
  Standalone backtick values still become JSON template strings.
  USAGE.md, FEATURES.md, the module doc, embedded help and the format
  spec fixture describe the rule. Red: the new unit test failed because
  backtick substitutions became literal strings. Reverse mutation:
  disabling raw backtick preservation failed the test; restored and
  green. Green: full gates pass: lib 1325, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Shell substitutions and expansions are quoted whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep unquoted shell
  command substitutions (`echo $(date)`, nested and piped forms), parameter
  expansions (`echo ${HOME}/bin`, `${HOME:-/tmp}`, nested `${A:-${B}}`) and
  process substitutions (`diff <(sort a) <(sort b)`, `cat <(ls) | wc -l`)
  whole as one string instead of turning `$()` into bogus object members or
  leaving the line unrepaired. The raw normalizer now copies these expansions
  verbatim. USAGE.md, FEATURES.md, the module doc, embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed because
  `$(date)` split into a `$` member and expansions stayed unrepaired. Reverse
  mutation: disabling balanced paren scanning failed the test; restored and
  green. Green: full gates pass: lib 1324, bins 368, self-test 494 passed and
  49 skipped, cargo test --test format_spec 14 passed.
- **Numeric-led prose phrases are quoted whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted prose
  values that start with a number (`10 out of 10`, `2 slices of bread`,
  `3 retries remaining`, `1 in 10`, `3 times faster`, `5 more items`) as one
  string instead of splitting them into bogus JSON members. Numbers whose
  trailing words look like keys still repair missing commas and keys
  (`{"a": 1 b 2}`), and unknown unit-like suffixes (`5 minutesx`) stay
  unrepaired. USAGE.md, FEATURES.md, the module doc, embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed
  because numeric-led phrases split into keys or stayed unrepaired. Reverse
  mutation: disabling the numeric phrase guard failed the test; restored and
  green. Green: full gates pass: lib 1323, bins 368, self-test 494 passed
  and 49 skipped, cargo test --test format_spec 14 passed.
- **Semicolon-separated shell commands are quoted whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep semicolons
  inside unquoted shell commands instead of splitting the command into
  bogus JSON members (`echo a; echo b`, `cd /tmp; ls -la`,
  `for i in 1 2; do echo $i; done`) while semicolon JSON separators
  (`{"a": 1; "b": 2}`), bare-key JSON dirt (`{"a": foo; b: 2}`),
  quoted semicolons and trailing semicolons keep their existing repairs.
  Arrays of one shell command also stay whole. USAGE.md, FEATURES.md, the
  module doc, embedded help and the format spec fixture describe the rule.
  Red: the new unit test failed because commands split at semicolons.
  Reverse mutation: disabling semicolon preservation failed the test;
  restored and green. Green: full gates pass: lib 1322, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec 14
  passed.
- **Shell commands are quoted whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted shell
  commands with flags, paths, quoted arguments, pipes, redirects and `&&` / `||`
  chains as one string (`kill -9 1234`, `git status --short`, `npm run build --
  --watch`, `curl -s https://example.com`, `FOO=bar npm test`), escaping inner
  double quotes and keeping `--` options instead of truncating them as comments.
  Ambiguous prose and math (`hello world`, `a = b`, `a + b`) and JSON literals
  still take their existing paths. USAGE.md, FEATURES.md, the module doc,
  embedded help and the format spec fixture describe the rule. Red: the new unit
  test failed because commands stayed split or truncated. Reverse mutation:
  disabling the shell guard failed the test; restored and green. Green: full
  gates pass: lib 1320, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.
- **Spaced measurement units are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted
  measurements whose unit is separated by a space (`30 °C`, `-5 °C`, `98.6 °F`,
  `60 mph`, `100 W`, `60 Hz`, `10 kg`, `5 km`, `10 KB`, `1.5 MB`, `50 Mbps`)
  as one string, preserving spacing and case. A unit followed by `:` or `=` is
  left as a separate key so missing commas still repair
  (`{"missing": 5 kg b: 2}` becomes `{"missing": "5 kg", "b": 2}`), and attached
  junk (`30°Cx`) stays unrepaired. USAGE.md, FEATURES.md, the module doc,
  embedded help and the format spec fixture describe the rule. Red: the new
  unit test failed because spaced units stayed unquoted and the missing-comma
  key was split. Reverse mutation: disabling spaced unit matching failed the
  test; restored and green. Green: full gates pass: lib 1318, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Spaced durations are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted
  durations with a space and a time word (`5 minutes`, `500 ms`, `3 hrs`,
  `10 MINUTES`, `2 days ago`) as one string, preserving case and spacing.
  Seconds, minutes, hours, days, weeks, months, years and their common
  abbreviations are covered. A word followed by `:` or `=` is left as a
  separate key so missing commas still repair (`{"missing": 5 min b: 2}`
  becomes `{"missing": "5 min", "b": 2}`), and unknown suffixes (`5 minutesx`)
  stay unrepaired. USAGE.md, FEATURES.md, the module doc, embedded help and
  the format spec fixture describe the rule. Red: the new unit test failed
  because spaced durations stayed unquoted and arrays or keys were split.
  Reverse mutation: disabling duration word matching failed the test;
  restored and green. Green: full gates pass: lib 1317, bins 368, self-test
  494 passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Percentages with spacing and trailing words are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted
  percentage values with spaces before the sign (`50 %`, `-3.5 %`) and trailing
  words (`50% off`, `20% discount`, `10% per year`) as one string, preserving the
  original spacing. A word followed by `:` or `=` is not consumed, so a missing
  comma before a bare key is still inserted (`{"missing": 50% b: 2}` becomes
  `{"missing": "50%", "b": 2}`), and attached words (`50%bad`) stay reported.
  USAGE.md, FEATURES.md, the module doc, embedded help and the format spec
  fixture describe the rule. Red: the new unit test failed because spaced and
  phrase percentages stayed unquoted and `10% per year` was split into members.
  Reverse mutation: stopping trailing-word consumption failed the test;
  restored and green. Green: full gates pass: lib 1316, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Full User-Agent strings are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted `Mozilla/5.0 (...)`
  user-agent values with balanced parentheses, keeping semicolons and commas inside
  parentheses as part of the string instead of splitting them as container separators.
  Desktop, mobile, Firefox, Chrome and bot forms are covered, `Mozilla/5.0` alone and
  existing slash-bearing values keep their shape, and a missing comma before a following
  object member is still inserted. Semicolons inside parentheses outside braces and
  brackets are no longer converted to commas. USAGE.md, FEATURES.md, the module doc,
  embedded help and the format spec fixture describe the rule. Red: the new unit test
  failed because every full User-Agent line stayed unquoted. Reverse mutation: disabling
  the user-agent guard failed the test; restored and green. Green: full gates pass: lib
  1315, bins 368, self-test 494 passed and 49 skipped, cargo test --test format_spec 14
  passed.
- **Phone numbers are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted phone numbers inside
  objects and arrays: international forms (`+1-555-123-4567`, `+44 20 7946 0958`,
  `+86 138 0013 8000`, `+1 555-123-4567`, `+1 (555) 123-4567`), parenthesized forms
  (`(555) 123-4567`, `(555)123-4567`), and local dash or dot forms (`555-123-4567`,
  `555.123.4567`). Too few digits (`+1-555-123`, `555-12-3456`), trailing letters
  (`555-123-4567x`) and plain numbers (`555`) stay as reported or numeric, and existing
  date, tuple, number and other value rules keep their shape. Each quoted value is counted
  once under `unquoted_value`, and USAGE.md, FEATURES.md, the module doc, the embedded help
  and the format spec fixture describe the rule. Red: the new unit test failed because all
  phone forms stayed unquoted. Reverse mutation: disabling the phone guard failed the unit
  test; restored and green. Green: full gates pass: lib 1314, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Currency amounts are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted currency amounts
  inside objects and arrays: symbol prefixes and suffixes (`€20`, `£5`, `¥100`, `$19.99`,
  `₹250`, `₩15000`, `₽100`, `₿0.5`, `99¢`), signs and spacing (`-$5`, `$-5`, `$ 5`),
  grouped thousands (`$1,299.99`), and ISO code prefixes or suffixes (`100USD`, `50 EUR`,
  `USD 100`, `EUR50`, `25gbp`). A bare symbol, a trailing letter (`100USDX`) or a bad sign
  (`-$x`) stays reported, and existing number, unit, dimension and percentage rules keep their
  shape. Each quoted value is counted once under `unquoted_value`, and USAGE.md, FEATURES.md,
  the module doc, the embedded help and the format spec fixture describe the rule. Red: the
  new unit test failed because currency values stayed unquoted. Reverse mutation: disabling
  the currency guard failed the unit test; restored and green. Green: full gates pass: lib
  1313, bins 368, self-test 494 passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Measurement units and dimensions are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted measurements
  inside objects and arrays: temperatures (`30°C`, `-5°C`, `98.6°F`, `90°`, `30℃`,
  `98.6℉`), mass and length (`10kg`, `5cm`, `10km`), speed (`60mph`), power and voltage
  (`100W`, `5V`), frequency (`60Hz`), pressure (`101kPa`), data rates (`50Mbps`) and
  dimensions such as `1920x1080`, `8x10` and `3840×2160` (up to five digits a side). A
  trailing letter (`30°Cx`) or a space (`30 °C`) stays reported, and ambiguous numeric
  type suffixes (`3L`, `4m`), hex literals (`0x10`) and existing duration, size, percentage
  and status rules keep their shape. Each quoted value is counted once under
  `unquoted_value`, and USAGE.md, FEATURES.md, the module doc, the embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed because all
  measurement values and dimensions stayed unquoted. Reverse mutation: disabling the
  measurement unit path and disabling the dimension path each failed the unit test;
  restored and green. Green: full gates pass: lib 1312, bins 368, self-test 494 passed
  and 49 skipped, cargo test --test format_spec 14 passed.
- **Hash-bearing values are quoted instead of stripped as comments**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep a `#` or `＃` that starts a
  value after a colon or a list position instead of cutting the line there:
  `{"tag": #urgent}`, `{"id": #123}`, `{"color": #ff00aa}`, `{"todo": [#todo]}`,
  `{"tags": [alpha, #bar]}` and `{"fw": ＃urgent}` quote the whole value, while `# banner`,
  indented comments, trailing comments after a value or object such as `{"a": 1} # note`
  and `{"a": 1}#tight` are still removed, and `{"hash": #banner trailing}` stays reported.
  Each quoted value is counted once under `unquoted_value`, and USAGE.md, FEATURES.md, the
  module doc, the embedded help and the format spec fixture describe the rule. Red: the
  new unit test failed because `#` in value positions was stripped, emptying
  `{"todo": [#todo]}` and `{"colors": [#fff, #000]}`. Reverse mutation: disabling the hash
  value guard failed the unit test; restored and green. Green: full gates pass: lib 1311,
  bins 368, self-test 494 passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Slash-bearing values are quoted whole**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted tokens that hold a
  slash, such as `1/2`, `3/4`, `100km/h`, `text/plain`, `application/json`, `Mozilla/5.0`,
  `foo/bar`, `users/42` and paths with queries `a/b/c?d=e`, keeping the whole token instead
  of leaving the line reported. Tokens ending in `/` such as `foo/` or `api.example.com/`
  and tokens with a colon stay as they were, so invalid ports like `localhost:70000/x` are
  still reported, and URL, path, comment, marker and date rules keep their shape. Each
  quoted value is counted once under `unquoted_value`, and USAGE.md, FEATURES.md, the
  module doc, the embedded help and the format spec fixture describe the rule. Red: the new
  unit test failed because `1/2`, `text/plain`, `Mozilla/5.0` and `foo/bar` stayed
  unquoted. Reverse mutation: returning no slash value failed the unit test; restored and
  green. Green: full gates pass: lib 1310, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.
- **Comment markers attached to unquoted values stay**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep `#`, `＃`, `//` and `/*`
  markers attached to an unquoted word instead of cutting the line at them: `C#`, `F#`,
  `foo#bar`, `foo//bar` and `C#/dotnet` are quoted whole, and an attached `/*` such as
  `foo/*x*/bar` leaves the line reported instead of turning it into `foobar`. Markers
  after whitespace or a closing delimiter still start comments (`# banner`, `# trailing
  note`, `{"a": 1}#tight`), strings are untouched, and URL and comment rules keep their
  shape. Each quoted value is counted once under `unquoted_value`, and USAGE.md, FEATURES.md,
  the module doc, the embedded help and the format spec fixture describe the rule. Red:
  the new unit test failed because `C#` became `"C"`, `foo//bar` became `"foo"` and
  `foo/*x*/bar` became `"foobar"`. Reverse mutation: returning no attached-marker value
  failed the unit test; restored and green. Green: full gates pass: lib 1309, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Colon messages are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted colon messages inside
  objects and arrays, such as `ERROR: failed`, `WARN: retry later` and label-like text
  `note: check logs`, when a colon directly follows the first word, a space or tab follows
  it, and at least one word comes after, including `!` and `?` endings. Tight pairs
  (`aa:bb`, `ERROR:failed`), spaced colons (`key : value`) and a colon with no message
  (`INFO:}`) stay reported, while URL and Ruby symbol rules are unchanged. Each message is
  counted once under `unquoted_value`, and USAGE.md, FEATURES.md, the module doc, the
  embedded help and the format spec fixture describe the rule. Red: the new unit test failed
  because colon messages stayed unrepaired. Reverse mutation: returning no colon message
  failed the unit test; restored and green. Green: full gates pass: lib 1308, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Query-like values with `=` are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted values containing `=`
  inside objects and arrays, such as query strings (`a=b&c=d`, `user_id=42&active=true`),
  filter expressions (`page=2`, `x=1+2`) and empty values (`a=`). A leading `=` (`=foo`) or
  spaced equals (`a = b`) stays reported, URL values keep their own rule, and quoted strings
  are untouched. Each value is counted once under `unquoted_value`, and USAGE.md,
  FEATURES.md, the module doc, the embedded help and the format spec fixture describe the
  rule. Red: the new unit test failed because query-like values stayed unrepaired. Reverse
  mutation: ignoring the seen equals failed the unit test; restored and green. Green: full
  gates pass: lib 1307, bins 368, self-test 494 passed and 49 skipped, cargo test --test
  format_spec 14 passed.
- **Unquoted words ending in punctuation are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted words that end in
  `!` or `?` inside objects and arrays, keeping the punctuation: `done!`, `retry?`,
  `完成了!` and multi-word messages such as `hello world!` and `is it ready?`. Double
  punctuation (`done!!`) and a spaced mark (`done !`) stay reported, and quoted strings are
  untouched. Each value is counted once under `unquoted_value`, and USAGE.md, FEATURES.md,
  the module doc, the embedded help and the format spec fixture describe the rule. Red: the
  new unit test failed because punctuated values stayed unrepaired. Reverse mutation:
  returning no punctuation length failed the unit test; restored and green. Green: full
  gates pass: lib 1306, bins 368, self-test 494 passed and 49 skipped, cargo test --test
  format_spec 14 passed.
- **Bracketed IPv6 endpoints are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted bracketed IPv6
  values inside objects and arrays: `[::1]`, `[::1]:8080`, `[fe80::1]:443` and
  `[::1]:8080/health`, with ports from 1 to 65535. An out-of-range port (`[::1]:70000`) or
  a non-hex host (`[zzzz::1]`) stays reported, and quoted endpoints are untouched. Each
  endpoint is counted once under `unquoted_value`, and USAGE.md, FEATURES.md, the module
  doc, the embedded help and the format spec fixture describe the rule. Red: the new unit
  test failed because bracketed IPv6 endpoints stayed unrepaired. Reverse mutation: ignoring
  a bracketed IPv6 port failed the unit test; restored and green. Green: full gates pass:
  lib 1305, bins 368, self-test 494 passed and 49 skipped, cargo test --test format_spec 14
  passed.
- **HTTP status phrases are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted HTTP status phrases
  such as `200 OK`, `404 Not Found` and `500 Internal Server Error` inside objects and
  arrays, for three-digit codes from 100 to 599 followed by a reason phrase. A code outside
  that range (`99 Bad`, `600 Weird`), a glued phrase (`200OK`) and trailing punctuation
  (`200 OK!`) stay reported, and quoted phrases are untouched. Each phrase is counted once
  under `unquoted_value`, and USAGE.md, FEATURES.md, the module doc, the embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed because status phrases
  stayed unrepaired. Reverse mutation: stopping the phrase after one word failed the unit
  test; restored and green. Green: full gates pass: lib 1304, bins 368, self-test 494 passed
  and 49 skipped, cargo test --test format_spec 14 passed.
- **Log durations and byte sizes are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted duration values
  (`12ms`, `1.5s`, `350µs`, `250ns`, `2h`, also signed) and byte sizes (`10KB`, `1.5MB`,
  `2GiB`, `512B`) inside objects and arrays. A token followed by more letters (`12msx`) or
  spaced from its unit (`12 ms`) stays reported, quoted values are untouched, and the existing
  numeric type suffix rule (`4m`, `-2.5d`) is unchanged. Each value is counted once under
  `unquoted_value`, and USAGE.md, FEATURES.md, the module doc, the embedded help and the
  format spec fixture describe the rule. Red: the new unit test failed because durations and
  sizes stayed unrepaired. Reverse mutation: dropping the unit suffix failed the unit test;
  restored and green. Green: full gates pass: lib 1303, bins 368, self-test 494 passed and 49
  skipped, cargo test --test format_spec 14 passed.
- **Scheme-less endpoints with a path are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted scheme-less
  endpoints that carry a path, such as `api.example.com/v1/users`, `example.com/home` and
  `localhost:8080/health`, including query strings like
  `api.example.com/v1/items?page=1&limit=10` and several in an array. A port still has to be
  1 to 65535, a host without a port needs a dot, and a plain `example/status` or an empty path
  (`api.example.com/`) stays reported; quoted endpoints are untouched. Each endpoint is
  counted once under `unquoted_value`, and USAGE.md, FEATURES.md, the module doc, the embedded
  help and the format spec fixture describe the rule. Red: the new unit test failed because
  scheme-less endpoints stayed unrepaired. Reverse mutation: dropping the dot-host check let
  `example/status` through and failed the unit test; restored and green. Green: full gates
  pass: lib 1302, bins 368, self-test 494 passed and 49 skipped, cargo test --test format_spec
  14 passed.
- **Unquoted host:port endpoints are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted `host:port` values
  inside objects and arrays, including service names (`redis:6379`), dotted hosts
  (`db.internal:5432`, `api.example.com:443`), hyphenated names (`my-service:9000`) and IPv4
  endpoints (`10.0.0.1:8080`), with ports from 1 to 65535. A non-numeric part (`foo:bar`), an
  out-of-range port (`host:70000`) and a spaced colon (`host: 8080`) stay reported, and quoted
  endpoints are untouched. Each endpoint is counted once under `unquoted_value`, and USAGE.md,
  FEATURES.md, the module doc, the embedded help and the format spec fixture describe the
  rule. Red: the new unit test failed because host:port values stayed unrepaired. Reverse
  mutation: returning no host:port end failed the unit test; restored and green. Green: full
  gates pass: lib 1301, bins 368, self-test 494 passed and 49 skipped, cargo test
  --test format_spec 14 passed.
- **Unquoted percentages are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted percentage values
  such as `50%`, `-3.5%`, `.5%` and `+2%` inside objects and arrays, keeping the sign and
  digits as written. A spaced value like `50 %` and a token such as `50%bad` stay reported,
  and quoted percentages are untouched. Each value is counted once under `unquoted_value`,
  and USAGE.md, FEATURES.md, the module doc, the embedded help and the format spec fixture
  describe the rule. Red: the new unit test failed because percentages stayed unrepaired.
  Reverse mutation: returning no percentage end failed the unit test; restored and green.
  Green: full gates pass: lib 1300, bins 368, self-test 494 passed and 49 skipped, cargo
  test --test format_spec 14 passed.
- **Unquoted local file paths are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote an unquoted local path inside
  objects and arrays: absolute Unix paths (`/var/log/app.log`), relative paths
  (`./config/app.toml`, `../shared/data.csv`), home paths (`~/notes/todo.md`) and Windows
  drive paths (`C:\logs\app.log` and `C:/logs/app.log`), with backslashes escaped in the
  string. Bare tokens such as `foo/bar`, `/`, `./` and `C:\` stay reported, and quoted paths
  are untouched. Each path is counted once under `unquoted_value`, and USAGE.md, FEATURES.md,
  the module doc, the embedded help and the format spec fixture describe the rule. Red: the
  new unit test failed because paths stayed unrepaired. Reverse mutation: returning no path
  end failed the unit test; restored and green. Green: full gates pass: lib 1299, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Unquoted multiword keys are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote a run of bare words separated
  by spaces or tabs before a colon as one JSON object key, so `{first name: John Doe}` becomes
  `{"first name": "John Doe"}` and spaces before a colon are kept. A key with no colon is
  left to the existing missing-colon repair, apostrophes inside keys keep working, and tabs
  in a key are written as `\t`. Keys are counted under `unquoted_key`, and USAGE.md,
  FEATURES.md, the module doc, the embedded help and the format spec fixture describe the
  rule. Red: the new unit test failed because multiword keys stayed unrepaired. Reverse
  mutation: returning the previous key end failed the unit test; restored and green. Green:
  full gates pass: lib 1298, bins 368, self-test 494 passed and 49 skipped, cargo test
  --test format_spec 14 passed.
- **Unquoted bare values keep inner apostrophes**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep an apostrophe between ASCII
  letters inside a bare word value, so `{"name": O'Brien}` and `{"msg": don't stop}` become
  quoted strings and a multiword run such as `O'Brien and Sons` stays one value. An
  apostrophe at a word edge, such as `foo'`, is still reported, and single-quoted strings
  keep their existing repair. The value is counted under `unquoted_value`, and USAGE.md,
  FEATURES.md, the module doc, the embedded help and the format spec fixture describe the
  rule. Red: the new unit test failed because apostrophe values stayed unrepaired. Reverse
  mutation: checking for a digit before the apostrophe failed the unit test; restored and
  green. Green: full gates pass: lib 1297, bins 368, self-test 494 passed and 49 skipped,
  cargo test --test format_spec 14 passed.
- **Unquoted multiword object values are quoted**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote a run of bare words separated by
  spaces or tabs in an object value as one JSON string, so `{"msg": hello world}` becomes
  `{"msg": "hello world"}`, `{"name": John Doe, "city": New York}` quotes both values and
  interior spacing is kept; tabs inside the run are written as `\t`. Arrays keep their
  missing-comma repair, so `[foo bar]` still becomes `["foo", "bar"]`, and `hello/world`,
  `1 2` and `true story` are still reported. The run is counted once under `unquoted_value`,
  and USAGE.md, FEATURES.md, the module doc, the embedded help and the format spec fixture
  describe the rule. Red: the new unit test failed because object multiword values stayed
  unrepaired, and a tab case failed until tabs were escaped. Reverse mutation: rejecting `}` as
  a token boundary failed the unit test; restored and green. Green: full gates pass: lib 1296,
  bins 368, self-test 494 passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Long Unicode escapes become characters**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now decode Python and Go `\UXXXXXXXX`
  escapes and Rust and JavaScript `\u{...}` escapes inside strings, writing the character as
  UTF-8, or as a JSON escape when it is a quote, backslash or control; out-of-range, surrogate
  or malformed forms keep their backslash as before. `\U0001F600` and `\u{1F600}` become the
  same emoji, `\U00000022` becomes `\"`, and strings containing a literal `\\U0001F600` stay
  untouched. The repair is counted under `bad_escape`, and USAGE.md, FEATURES.md, the module
  doc, embedded help and format spec fixture describe the rule. Red: the new unit test failed
  because every long escape kept its backslash. Reverse mutation: skipping one byte too far
  failed the unit test; restored and green. Green: full gates pass: lib 1295, bins 368,
  self-test 494 passed and 49 skipped, cargo test --test format_spec 14 passed.
- **Rust width and C combined numeric suffixes are dropped**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now also strip multi-letter type suffixes
  after a number when a boundary follows: Rust widths such as `2.0f64`, `2u32` and `5usize`,
  and C forms such as `10UL`, `3LL` and `4ULL`, including after radix and exponent forms;
  `2f3`, `1x` and `1u32x` stay reported and strings such as `"2u32"` stay untouched. The
  repair is counted under `number_syntax`, and USAGE.md, FEATURES.md, the module doc, the
  embedded help and the format spec fixture describe the rule. Red: the new unit test failed
  because every multi-letter suffix stayed invalid. Reverse mutation: uppercasing the suffix
  token before matching failed the unit test; restored and green. Green: full gates pass:
  lib 1294, bins 368, self-test 494 passed and 49 skipped, cargo test --test format_spec 14
  passed.
- **Single-letter numeric type suffixes are dropped**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now strip the C, Java, C# and
  JavaScript-style type suffix after a number when a boundary follows it, so `1.5f`, `2D`,
  `3L`, `10u`, `4m`, `5n`, `0xFFL`, `0b1010u`, `1_000L` and `1e3f` become plain JSON numbers;
  strings such as `"1.5f"` stay untouched, and `1x`, `2f3` are still reported. The repair is
  counted under `number_syntax`, and USAGE.md, FEATURES.md, README.md, README.zh.md, the module
  doc and the embedded help describe the rule. Red: the new unit test failed because every
  suffixed number stayed invalid. Reverse mutation: returning a zero suffix length failed the
  unit test; restored and green. Green: full gates pass: lib 1293, bins 368, self-test 494
  passed and 49 skipped, cargo test --test format_spec 14 passed.
- **SQL-style `--` and full-width `＃` comments are stripped**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now treat `--` outside strings at a line
  start or after a delimiter as a comment to the end of the line, and full-width `＃` like `#`,
  so trailing comments after values or strings are removed and comment-only lines are dropped;
  `foo--bar` stays a bare value quoted as text and `"a -- b"` strings stay untouched. The repair
  is counted under `comment` (and `full_width` for `＃`), and USAGE.md, FEATURES.md, the module
  doc and the embedded help describe the rule. Red: the new unit test failed because both
  comment markers stayed in place. Reverse mutation: matching `!!` instead of `--` failed the
  unit test; restored and green. Green: full gates pass: lib 1292, bins 368, self-test 494
  passed and 49 skipped.
- **Full-width signs before non-finite words become null**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now repair non-finite values written with a
  full-width `＋` or `－` sign, with or without spaces after it, so `{"a": ＋inf}`, `{"b": －NaN}`
  and `[＋ Infinity]` become `null`, while `"＋inf"` strings stay untouched. The repair is counted
  under `non_finite` and `full_width_number`, and USAGE.md, FEATURES.md, the READMEs, the module
  doc and the embedded help describe the rule. Red: the new unit test failed because full-width
  signed non-finite values stayed unrepaired. Reverse mutation: disabling the full-width sign
  check failed the unit test; restored and green. Green: full gates pass: lib 1291, bins 368,
  self-test 494 passed and 49 skipped.
- **Full-width equals signs in JSON Lines become separators**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now normalize a full-width `＝` outside
  strings like ASCII `=` and `=>`, so `{"a" ＝ 1}`, `{"a"＝>2}` and `{'a' ＝ 'b'}` become valid
  objects while `"a＝b"` strings stay untouched. The repair is counted under `full_width` and
  `equals_separator`, and USAGE.md, FEATURES.md, the module doc and the embedded help describe
  the rule. Red: the new unit test failed because full-width equals stayed bare. Reverse
  mutation: writing `#` instead of `=` failed the unit test; restored and green. Green: full
  gates pass: lib 1290, bins 368, self-test 494 passed and 49 skipped.
- **Spaces after a leading sign in loose numbers are normalized**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now repair values like `{"n": - 1}`,
  `{"n": + .5}` and `{"n": - 0x10}`, and non-finite words written with a space after the sign
  (`- Infinity`, `+  nan`) become `null`; `"- 1"` strings stay untouched. The repair is counted
  under `number_syntax` and `non_finite`, and USAGE.md, FEATURES.md, the READMEs, the module doc
  and the embedded help describe the rule. Red: the new unit test failed because spaced signs
  stayed unrepaired. Reverse mutation: dropping the sign-space skip failed the unit test;
  restored and green. Green: full gates pass: lib 1289, bins 368, self-test 494 passed and
  49 skipped.
- **Leading commas and semicolons in JSON containers are dropped**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now drop a stray `,` or `;` at the start of an
  object or array, including full-width `，` and `；`, so `{, "a": 1}`, `[; 1]` and
  `{； "a": 1}` become valid while `", 1"` strings and repeated commas keep their existing
  handling. The repair has a new `leading_separator` / `leading separator N` count, and USAGE.md,
  FEATURES.md, the READMEs, FORMATS.md, the module doc and the embedded help describe the rule.
  Red: the new unit test failed because leading separators stayed bare. Reverse mutation:
  disabling the start-of-container guard failed the unit test; restored and green. Green: full
  gates pass: lib 1288, bins 368, self-test 494 passed and 49 skipped.
- **Missing closing brackets in JSON Lines are added at the end of a line**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now close an object, array or tuple left open
  at the end of a line when the rest reads as JSON, so `{"a": 1`, `{"a": [1, 2`, `[1, 2` and
  `{"a": 1 // note` become valid; a trailing comma before an added closer (`{"a": 1,`) is dropped,
  and unclosed strings stay reported. The repair has a new `missing_bracket` /
  `missing bracket N` count, and USAGE.md, FEATURES.md, the READMEs, FORMATS.md, the module doc
  and the embedded help describe the rule. Red: the new unit test failed because truncated
  containers stayed unrepaired. Reverse mutation: removing the closing block failed the unit
  test; restored and green. Green: full gates pass: lib 1287, bins 368, self-test 494 passed
  and 49 skipped.
- **Semicolons inside JSON objects and arrays become commas or vanish**: `verilume-cli jsonl-fix`
  and **Save fixed copy…** now write member or element separators like `{"a": 1; "b": 2}` and
  `[1; 2]` as commas, drop trailing semicolons before `}` or `]`, and accept full-width `；` the
  same way, while `"x;y"` strings stay untouched. The repair has a new `semicolon_separator` /
  `semicolon separator N` count, and USAGE.md, FEATURES.md, the READMEs, FORMATS.md, the module
  doc and the embedded help describe the rule. Red: the new unit test failed because container
  semicolons stayed bare. Reverse mutation: writing `;` instead of `,` failed the unit test;
  restored and green. Green: full gates pass: lib 1286, bins 368, self-test 494 passed and
  49 skipped.
- **Space-split date times and slash dates in JSON Lines become strings**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now quote unquoted values like
  `2024-01-01 12:30`, `2024-01-01 12:30:45.123`, `2024-01-01 12:30:45+08:00`, `01/02/2024` and
  `2024/01/02` as single strings, instead of splitting `12:30` into a bogus `"12":30` field.
  Ambiguous forms such as `1/2`, `1/2/3`, `2024-01-01 nope` and `2024-01-01 12` stay reported.
  The repair is counted under `unquoted_value`, and USAGE.md, FEATURES.md, the READMEs, the
  module doc and the embedded help describe the rule. Red: the new unit test failed because
  the space-split time produced a fake field and slash dates stayed bare. Reverse mutation:
  disabling the time check failed the unit test; restored and green. Green: full gates pass:
  lib 1285, bins 368, self-test 494 passed and 49 skipped.
- **Ruby symbols in JSON Lines become strings**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now write bare symbols like `:ok` and quoted symbols like `:"in progress"`
  inside objects and arrays as JSON strings, while `"x:y"` strings and a compact key colon such
  as `{"compact":ok}` stay untouched. The repair has a new `ruby_symbol` / `ruby symbol N`
  count, and USAGE.md, FEATURES.md, the READMEs, FORMATS.md, the module doc and the embedded
  help describe the rule. Red: the new unit test failed because symbols were left unquoted.
  Reverse mutation: skipping the character after a symbol failed the unit test; restored and
  green. Green: full gates pass: lib 1284, bins 368, self-test 494 passed and 49 skipped.
- **Ruby `nil` in JSON Lines becomes null**: `verilume-cli jsonl-fix` and **Save fixed copy…**
  now write bare `nil` values as JSON `null` inside objects and arrays, while `nilly` and
  `a-nil` are still treated as words and quoted, and `"nil"` strings stay untouched. The repair
  has a new `ruby_literal` / `ruby literal N` count, and USAGE.md, FEATURES.md, the READMEs,
  FORMATS.md, the module doc and the embedded help describe the rule. Red: the new unit test
  failed because `nil` was quoted as a string instead of becoming null. Reverse mutation:
  disabling the `nil` arm failed the unit test; restored and green. Green: full gates pass:
  lib 1283, bins 368, self-test 494 passed and 49 skipped.
- **Unquoted URLs in JSON Lines become strings**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now quote bare `scheme://` values inside objects and arrays before
  comment stripping, so `{"url": http://example.com/a?b=1#frag}` and
  `[ftp://files.example.com/pub/file.txt]` become valid JSON while `#` and `//` inside quoted
  strings stay untouched and `http://` without a body stays reported. The repair is counted
  under `unquoted_value`, and USAGE.md, FEATURES.md, the READMEs, the module doc and the
  embedded help describe the rule. Red: the new unit test failed with URL values left bare.
  Reverse mutation: breaking the `://` scheme check failed the unit test; restored and green.
  Green: full gates pass: lib 1282, bins 368, self-test 494 passed and 49 skipped.
- **Unquoted network addresses in JSON Lines become strings**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now quote bare IPv4 addresses, colon-separated MAC addresses and IPv6
  addresses inside objects and arrays, so `192.168.1.1`, `aa:bb:cc:dd:ee:ff` and `fe80::1`
  become strings while `1.2.3` and malformed `aa:bb` stay reported. The repair is counted under
  `unquoted_value`, and USAGE.md, FEATURES.md, the READMEs, the module doc and the embedded
  help describe the rule. Red: the new unit test failed with network tokens left unquoted.
  Reverse mutation: disabling the colon-address condition failed the unit test; restored and
  green. Green: full gates pass: lib 1281, bins 368, self-test 494 passed and 49 skipped.
- **Trailing commas after JSON Lines values are removed**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now drop a comma left after a line's top-level value, so `{"a": 1},`
  and `[1, 2],   ` become valid lines while commas before a closing bracket and between
  values keep their existing handling, and prose after a value stays reported. The repair is
  counted under `trailing_comma`, and USAGE.md, FEATURES.md, the READMEs, the module doc and
  the embedded help describe the rule. Red: the new unit test failed with top-level commas
  left in place. Reverse mutation: disabling the trailing comma branch failed the unit test;
  restored and green. Green: full gates pass: lib 1280, bins 368, self-test 494 passed and
  49 skipped.
- **Java and Ruby key separators `=` and `=>` become colons**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now rewrite `{a=1, b=2}`, `{"a"=>1, "b"=>2}` and `{'a'=>1, 'b'=2}` as
  valid objects while `=` and `=>` inside strings stay untouched. The repair has a new
  `equals_separator` / `equals separator N` count, and USAGE.md, FEATURES.md, the READMEs,
  FORMATS.md, the module doc and the embedded help describe the rule. Red: the new unit test
  failed with the map lines left unchanged. Reverse mutation: disabling the `=` branch failed
  the unit test; restored and green. Green: full gates pass: lib 1279, bins 368, self-test
  494 passed and 49 skipped.
- **Unquoted dates, times and UUIDs in JSON Lines become strings**: `verilume-cli jsonl-fix`
  and **Save fixed copy…** now quote bare date-like tokens inside objects and arrays, so
  `2024-01-01`, `2024-01-01T12:30:00Z`, `12:30:00` and UUIDs become strings while malformed
  numbers such as `1.2.3` stay reported and valid numbers like `1e-2` stay numbers. The repair
  is counted under `unquoted_value`, and USAGE.md, FEATURES.md, the READMEs, the module doc
  and the embedded help describe the rule. Red: the new unit test failed with the tokens left
  unquoted. Reverse mutation: disabling the date-like scan failed the unit test; restored and
  green. Green: full gates pass: lib 1278, bins 368, self-test 494 passed and 49 skipped.
- **Leading zeros in JSON number integer parts are dropped**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now strip leading zeros from integer parts, so `007` and `02134`
  become `7` and `2134`, and `[00, -007, 00.5]` becomes `[0, -7, 0.5]`, while zeros in
  strings, fractions and exponents stay untouched. The repair is counted under
  `number_syntax`, and USAGE.md, FEATURES.md, the READMEs, the module doc and the embedded help
  describe the rule. Red: the new unit test failed with leading-zero numbers left unchanged.
  Reverse mutation: disabling the stripping loop failed the unit test; restored and green.
  Green: full gates pass: lib 1277, bins 368, self-test 494 passed and 49 skipped.
- **Full-width quotation marks in JSON Lines become string delimiters**: `verilume-cli
  jsonl-fix` and **Save fixed copy…** now treat `＂` and `＇` outside strings like the curly
  quotes, so `{＂name＂: ＂Alice＂, ＂n＂: 1}` and `{＇a＇: ＇b＇}` become valid JSON while
  full-width quotes inside strings are untouched. The repair is counted under `full_width`,
  and USAGE.md, FEATURES.md, the READMEs, the module doc and the embedded help describe the
  rule. Red: the new unit test failed with full-width quote lines left unchanged. Reverse
  mutation: disabling the `＂` closer failed the unit test; restored and green. Green:
  full gates pass: lib 1276, bins 368, self-test 494 passed and 49 skipped.
- **Full-width digits and number signs in JSON Lines become ASCII**: `verilume-cli
  jsonl-fix` and **Save fixed copy…** now rewrite full-width digits `０`–`９`, plus `＋`,
  minus `－` and decimal point `．` outside strings as ASCII, so `{"a": １２３, "b": ４．５}`
  and `[－１, ＋２, ０．２５]` become valid JSON while full-width characters inside strings
  stay untouched. The repair has a new `full_width_number` / `full-width number N` count,
  and USAGE.md, FEATURES.md, the READMEs, FORMATS.md, the module doc and the embedded help
  describe the rule. Red: the new unit test failed because the `full_width_number` count
  did not exist yet. Reverse mutation: disabling the numeric helper failed the unit test;
  restored and green. Green: full gates pass: lib 1275, bins 368, self-test 494 passed
  and 49 skipped.
- **Full-width braces, brackets and parentheses in JSON Lines become ASCII**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now rewrite `｛`, `｝`, `［`, `］`, `（`
  and `）` outside strings as ASCII `{`, `}`, `[`, `]`, `(` and `)`, so `｛"a": 1｝`,
  `［1， 2］` and `（1, 2）` become valid JSON while the same characters inside strings
  stay untouched; commas before full-width closers are seen as trailing or repeated. The
  repair reuses the `full_width` / `full-width punctuation N` count, and USAGE.md,
  FEATURES.md, the module doc and the embedded help describe the rule. Red: the new unit
  test failed with the full-width forms left unchanged. Reverse mutation: disabling the
  full-width brace arm failed the unit test; restored and green. Green: full gates pass:
  lib 1274, bins 368, self-test 494 passed and 49 skipped.
- **All horizontal Unicode spaces in JSON Lines become ASCII spaces**: `verilume-cli
  jsonl-fix` and **Save fixed copy…** now also rewrite no-break, Ogham, en/em/thin/hair and
  related spaces, narrow no-break, medium mathematical and ideographic spaces (`U+00A0`,
  `U+1680`, `U+2000`–`U+200A`, `U+202F`, `U+205F`, `U+3000`) outside strings as ASCII
  spaces, while spaces inside strings stay untouched. It reuses the `unicode_space` /
  `Unicode space N` count, and USAGE.md, FEATURES.md, the READMEs, the module doc and the
  embedded help describe the rule. Red: the new unit test failed with the extra spaces left
  unchanged. Reverse mutation: disabling the shared Unicode-space helper failed the unit
  test; restored and green. Green: full gates pass: lib 1273, bins 368, self-test 494
  passed and 49 skipped.
- **Full-width and no-break spaces in JSON Lines become ASCII spaces**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now rewrite `U+3000` (ideographic space)
  and `U+00A0` (no-break space) outside strings as ASCII spaces, so `{　"a":　1}` and
  `[1,　2]` become valid JSON while spaces inside strings stay untouched and trailing
  commas can be seen across wide spaces. The repair has a new `unicode_space` /
  `Unicode space N` count, and USAGE.md, FEATURES.md, the READMEs, FORMATS.md, the module
  doc and the embedded help describe the rule. Red: the new unit test failed with wide
  spaces left unchanged. Reverse mutation: removing the scanner arm failed the unit test;
  restored and green. Green: full gates pass: lib 1272, bins 368, self-test 494 passed
  and 49 skipped.
- **Unquoted non-ASCII keys and values in JSON Lines are quoted**: `verilume-cli jsonl-fix`
  and **Save fixed copy…** now quote bare identifiers from other scripts, so
  `{姓名: 张三, 城市: 北京}`, `{名称：值}`, `[你好, 世界]` and `{café: naïve}` become valid
  JSON while strings and symbols such as `{emoji: 😀}` stay untouched. The repair reuses the
  `unquoted_key` and `unquoted_value` counts, and USAGE.md, FEATURES.md, the READMEs, the
  module doc and the embedded help describe the rule. Red: the new unit test failed with the
  lines left unchanged. Reverse mutation: disabling the Unicode word-start check failed the
  unit test; restored and green. Green: full gates pass: lib 1271, bins 368, self-test 494
  passed and 49 skipped.
- **Uppercase SQL literals in JSON Lines become JSON values**: `verilume-cli jsonl-fix`
  and **Save fixed copy…** now rewrite bare uppercase `TRUE`, `FALSE` and `NULL` as `true`,
  `false` and `null`, so `{"a": TRUE, "b": FALSE, "c": NULL}` and `[TRUE, FALSE, NULL]`
  become valid JSON while quoted `"TRUE"` and Python `True`/`False`/`None` keep their own
  handling; a name with letters around it stays untouched. The repair has a new
  `sql_literal` / `SQL literal N` count, and USAGE.md, FEATURES.md, the READMEs, FORMATS.md,
  the module doc and the embedded help describe the rule. Red: the new unit test failed with
  uppercase literals quoted as strings. Reverse mutation: removing the three scanner arms
  failed the unit test; restored and green. Green: full gates pass: lib 1270, bins 368,
  self-test 494 passed and 49 skipped.
- **Runs of trailing semicolons in JSON Lines are removed**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now strip a run of trailing semicolons after a JSON value, so
  `{"a": 1};;`, `{"a": 1}; ;` and `[1, 2];;;` become valid JSON while `{"a": 1}; {"b": 2}`
  stays unrepaired; spaces around the semicolons are kept. The repair uses the same
  `trailing_semicolon` / `trailing semicolon N` count, one per semicolon, and USAGE.md,
  FEATURES.md, the module doc and the embedded help describe the rule. Red: the new unit
  test failed with semicolon runs left unchanged. Reverse mutation: turning the loop back
  into a single strip failed the unit test; restored and green. Green: full gates pass:
  lib 1269, bins 368, self-test 494 passed and 49 skipped.
- **Repeated commas in JSON Lines are dropped**: `verilume-cli jsonl-fix` and **Save fixed
  copy…** now collapse runs of commas outside strings, turning `{"a": 1,, "b": 2}` and
  `[1,, 2,,, 3]` into valid JSON, including full-width comma runs; a run before a closing
  bracket becomes one trailing-comma fix and the extra commas are counted too. The repair
  has a new `duplicate_comma` / `duplicate comma N` count, and USAGE.md, FEATURES.md,
  FORMATS.md, the module doc and the embedded help describe the rule. Red: the new unit
  test failed with repeated commas left unchanged. Reverse mutation: disabling the duplicate
  branch failed the unit test; restored and green. Green: full gates pass: lib 1268, bins
  368, self-test 494 passed and 49 skipped.
- **Byte order marks after leading whitespace in JSON Lines are stripped**: `verilume-cli
  jsonl-fix` and **Save fixed copy…** now drop a UTF-8 BOM at the start of a line or after
  leading spaces or tabs, keeping the indentation and any text after it; BOMs inside strings
  stay untouched. The repair uses the same `bom` / `BOM N` count, and USAGE.md, FEATURES.md,
  the module doc and the embedded help describe the rule. Red: the new unit test failed with
  the BOM lines unrepaired. Reverse mutation: disabling the leading-whitespace check failed
  the unit test; restored and green. Green: full gates pass: lib 1267, bins 368, self-test
  494 passed and 49 skipped.
- **Full-width Chinese punctuation in JSON Lines becomes ASCII**: `verilume-cli jsonl-fix`
  and **Save fixed copy…** now rewrite full-width commas, colons and semicolons outside
  strings (`，`, `：`, `；`) as `,`, `:`, `;`, including trailing commas and top-level
  semicolons; text inside strings stays untouched. The repair has a new `full_width` /
  `full-width punctuation N` count, and USAGE.md, FEATURES.md, the READMEs, FORMATS.md, the
  module doc and the embedded help describe the rule. Red: the new unit test failed with
  full-width lines left unchanged. Reverse mutation: disabling the colon branch failed the
  unit test; restored and green. Green: full gates pass: lib 1266, bins 368, self-test 494
  passed and 49 skipped.
- **Unescaped apostrophes in single-quoted JSON Lines strings stay literal**: `verilume-cli
  jsonl-fix` and **Save fixed copy…** now keep an apostrophe between letters inside a
  single-quoted string, so `{'text': 'it's fine'}` becomes `{"text": "it's fine"}`; the same
  `unescaped_quote` / `unescaped quote N` count covers it, and USAGE.md, FEATURES.md, the
  module doc and the embedded help describe the rule. Red: the new unit test failed with the
  apostrophe lines unrepaired. Reverse mutation: disabling the rule failed the unit test;
  restored and green. Green: full gates pass: lib 1265, bins 368, self-test 494 passed and 49
  skipped.
- **Python string prefixes in JSON Lines are dropped**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now turn `b"bytes"`, `u'unicode'`, `f"hello {name}"`, `r"raw\n"` and
  `rb`/`br`/`fr`/`rf` strings into JSON strings; raw strings keep backslashes literal and an
  unclosed prefixed string stays unrepaired. The repair has a new `string_prefix` /
  `string prefix N` count, and USAGE.md, FEATURES.md, the READMEs, FORMATS.md, the module doc
  and the embedded help describe the rule. Red: the new unit test failed with prefixed
  strings left unchanged. Reverse mutation: disabling prefix detection failed the unit test;
  restored and green. Green: full gates pass: lib 1264, bins 368, self-test 494 passed and 49
  skipped.
- **Backtick template strings in JSON Lines become JSON strings**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now rewrite `` `text` `` as `"text"`, escaping double quotes and
  backslashes, keeping `${name}` as literal text and leaving an unclosed backtick unchanged.
  The repair has a new `template_string` / `template string N` count, and USAGE.md, FEATURES.md,
  the READMEs, FORMATS.md, the module doc and the embedded help describe the rule. Red: the
  new unit test failed with backticks left unchanged. Reverse mutation: removing the opening
  backtick branch failed the unit test; restored and green. Green: full gates pass: lib 1263,
  bins 368, self-test 494 passed and 49 skipped.
- **Unquoted emails and at-keys in JSON Lines are quoted**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now accept `@` and `+` inside bare word values and bare keys, so
  `{email: alice+tag@example.com}` and `{@type: note}` become valid JSON while strings are
  untouched. The repair uses the same `unquoted_key` and `unquoted_value` counts, and USAGE.md,
  FEATURES.md, the READMEs, the module doc and the embedded help describe the rule. Red: the
  new unit test failed with email lines left unchanged. Reverse mutation: removing `@` and `+`
  from bare word characters failed the unit test; restored and green. Green: full gates pass:
  lib 1262, bins 368, self-test 494 passed and 49 skipped.
- **Hash comments in JSON Lines are stripped**: `verilume-cli jsonl-fix` and **Save fixed copy…**
  now strip `#` to the end of the line outside strings, trim spaces before it, and drop a line
  that held only a comment; `#` inside valid or single-quoted strings stays part of the text.
  The repair uses the same `comment` / `comment N` count, and USAGE.md, FEATURES.md, the
  module doc and the embedded help describe the rule. Red: the new unit test failed with hash
  comments left in place. Reverse mutation: removing the `#` branch failed the unit test;
  restored and green. Green: full gates pass: lib 1261, bins 368, self-test 494 passed and 49
  skipped.
- **Python tuple literals in JSON Lines become arrays**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now rewrite `()` and `(1, 2)` as `[]` and `[1, 2]`, `(1,)` as `[1]`,
  and unwrap grouping `(1)` to `1`, nests included; missing commas or unclosed tuples stay
  unrepaired. The repair is counted as `python_literal` / `python literal N`, and USAGE.md,
  FEATURES.md, the READMEs, the module doc and the embedded help describe the rule. Red: the
  new unit test failed with tuples left unchanged. Reverse mutation: disabling the tuple
  branch failed the unit test; restored and green. Green: full gates pass: lib 1260,
  bins 368, self-test 494 passed and 49 skipped.
- **Signed NaN in JSON Lines becomes null**: `verilume-cli jsonl-fix` and **Save fixed copy…**
  now map `+NaN` and `-NaN` to `null` like `NaN`, `+Infinity` and `-Infinity`, keeping quoted
  text and longer words untouched. The repair uses the same `non_finite` / `non-finite N`
  count, and USAGE.md, FEATURES.md, the module doc and the embedded help describe the rule.
  Red: the new unit test failed with signed NaN left unchanged. Reverse mutation: removing the
  signed `NaN` prefix failed the unit test; restored and green. Green: full gates pass: lib
  1259, bins 368, self-test 494 passed and 49 skipped.
- **Digit separators in JSON Lines removed from numbers**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now rewrite `1_000`, `0.000_1`, `1_0.2_5e1_0` and `0xFF_FF` as `1000`,
  `0.0001`, `10.25e10` and `65535`, while leading, trailing, doubled or misplaced underscores
  stay unrepaired. The repair uses the same `number_syntax` / `number syntax N` count, and
  USAGE.md, FEATURES.md, the READMEs, the module doc and the embedded help describe the rule.
  Red: the new unit test failed with separators left unchanged. Reverse mutation: disabling the
  underscore step failed the unit test; restored and green. Green: full gates pass: lib 1258,
  bins 368, self-test 494 passed and 49 skipped.
- **Radix integers in JSON Lines written as decimal**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now rewrite `0x1F`, `0b101` and `0o17` as `31`, `5` and `15`, with
  optional sign, upper- or lowercase prefix, and up to 128 bits; malformed digits, trailing
  fractions and larger values stay unrepaired. The repair is counted as `number_syntax` /
  `number syntax N`, and USAGE.md, FEATURES.md, the READMEs, the module doc and the embedded
  help describe the rule. Red: the new unit test failed with radix integers left unchanged.
  Reverse mutation: disabling the radix branch failed the unit test; restored and green. Green:
  full gates pass: lib 1257, bins 368, self-test 494 passed and 49 skipped.
- **Bare keys without colons in JSON Lines repaired**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now quote bare object keys that lack a colon and insert the colon, so
  `{a 1, b 2}` becomes `{"a": 1, "b": 2}` and `{"a": 1 b 2}` becomes `{"a": 1, "b": 2}`;
  keys with no value stay unrepaired. The repair uses `unquoted_key` and `missing_colon`, and
  USAGE.md, FEATURES.md, the module doc and the embedded help describe the wider rule. Red: the
  new unit test failed with bare keys left unchanged. Reverse mutation: disabling bare key starts
  failed the unit test; restored and green. Green: full gates pass: lib 1256, bins 368, self-test
  494 passed and 49 skipped.
- **Loose numbers in JSON Lines normalized**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now rewrite JSON5-style numbers when the rest of the line is plain JSON:
  `+1` becomes `1`, `.5` becomes `0.5`, `-.5` becomes `-0.5`, `1.` becomes `1.0` and `1.e2`
  becomes `1.0e2`, while `+01` and `1.2.3` stay unrepaired. The repair is counted as
  `number_syntax` / `number syntax N`, and FORMATS.md, USAGE.md, FEATURES.md, the READMEs, the
  module doc and the embedded help describe the rule. Red: the new unit test failed with loose
  numbers left unchanged. Reverse mutation: removing the plus and dot value starts failed the
  unit test; restored and green. Green: full gates pass: lib 1255, bins 368, self-test 494 passed
  and 49 skipped.
- **Trailing semicolons in JSON Lines removed**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now drop a trailing semicolon after a line's JSON value, so `{"a": 1};`
  becomes `{"a": 1}` and `{'b': 2};` combines with the single-quote repair. A semicolon followed
  by more JSON, repeated semicolons and a line with no value stay unrepaired. The repair is
  counted as `trailing_semicolon` / `trailing semicolon N`, and FORMATS.md, USAGE.md,
  FEATURES.md, the READMEs, the module doc and the embedded help describe the rule. Red: the new
  unit test failed with trailing semicolons left unchanged. Reverse mutation: disabling the
  semicolon branch failed the unit test; restored and green. Green: full gates pass: lib 1254,
  bins 368, self-test 494 passed and 49 skipped.
- **Missing colons in JSON Lines objects repaired**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now insert a missing colon between a quoted object key and its value when
  the rest of the line is plain JSON, so `{"a" 1, "b" 2}` becomes `{"a": 1, "b": 2}` and
  `{"a" "x"}` becomes `{"a": "x"}`; keys with no value, an empty value and a key followed by
  another key with a colon stay unrepaired. The repair is counted as `missing_colon` /
  `missing colon N`, and FORMATS.md, USAGE.md, FEATURES.md, the READMEs, the module doc and the
  embedded help describe the rule. Red: the new unit test failed with missing colons left
  unchanged. Reverse mutation: disabling the missing colon branch failed the unit test;
  restored and green. Green: full gates pass: lib 1253, bins 368, self-test 494 passed and
  49 skipped.
- **Numeric and signed keys in JSON Lines quoted**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now quote bare object keys that start with a digit or a minus sign before
  a digit, so `{1: "one"}` becomes `{"1": "one"}`, `{1.5: "x"}` becomes `{"1.5": "x"}` and
  `{-2: "y"}` becomes `{"-2": "y"}`. The repair uses the same `unquoted_key` / `unquoted key N`
  count, and USAGE.md, FEATURES.md, the module doc and the embedded help describe the rule.
  Red: the new unit test failed with numeric keys left unchanged. Reverse mutation: disabling
  the digit start path failed the unit test; restored and green. Green: full gates pass: lib
  1252, bins 368, self-test 494 passed and 49 skipped.
- **Hyphens and dots in unquoted JSON Lines keys**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now treat hyphens and dots as part of bare object keys, so
  `{user-name: alice}` becomes `{"user-name": "alice"}` and `{user.name: bob}` becomes
  `{"user.name": "bob"}`; keys that were already identifiers keep working. The repair uses the
  same `unquoted_key` / `unquoted key N` count, and USAGE.md, FEATURES.md, the module doc and
  the embedded help describe the rule. Red: the new unit test failed with dotted and hyphenated
  keys left unchanged. Reverse mutation: scanning bare keys with identifier characters again
  failed the unit test; restored and green. Green: full gates pass: lib 1251, bins 368,
  self-test 494 passed and 49 skipped.
- **Lowercase Python non-finite words in JSON Lines become null**: `verilume-cli jsonl-fix`
  and **Save fixed copy…** now map lowercase `nan`, `inf`, `-inf` and `+inf` to `null` like
  `NaN` and `Infinity`, using word boundaries so names such as `info` are still bare words and
  quote as `"info"` when the rest of the line is plain JSON. The repair is counted as
  `non_finite` / `non-finite N`, and USAGE.md, FEATURES.md, the module doc and the embedded help
  describe the rule. Red: the new unit test failed with lowercase words left unchanged.
  Reverse mutation: disabling the lowercase `inf` branch turned `inf` into the string `"inf"`
  and failed the unit test; restored and green. Green: full gates pass: lib 1250, bins 368,
  self-test 494 passed and 49 skipped.
- **Hyphens and dots allowed in bare JSON Lines values**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now quote bare word values that contain hyphens or dots inside objects
  and arrays (`{"model": gpt-4o}` becomes `{"model": "gpt-4o"}`,
  `{"version": v1.2.3}` becomes `{"version": "v1.2.3"}`), while tokens that begin with a JSON
  literal (`true-ish`) and numeric tokens with extra dots (`1.2.3`) still stay unrepaired. The
  repair uses the same `unquoted_value` / `unquoted value N` count, and USAGE.md, FEATURES.md,
  the module doc and the embedded help describe the rule. Red: the new unit test failed with
  hyphenated and dotted values left unchanged. Reverse mutation: dropping `-` and `.` from the
  bare-word scanner failed the unit test; restored and green. Green: full gates pass: lib 1249,
  bins 368, self-test 494 passed and 49 skipped.
- **Bare word values in JSON Lines quoted**: `verilume-cli jsonl-fix` and **Save fixed copy…**
  now quote bare identifier values inside objects and arrays (`{"role": assistant}` becomes
  `{"role": "assistant"}`, `[foo, bar]` becomes `["foo", "bar"]`) when the rest of the line is
  plain JSON, combining with missing-comma insertion. Exact `true`, `false` and `null` stay
  literals; identifier tokens that begin with those words and top-level bare words are left as
  they were, so ambiguous or dirtier lines stay unrepaired. The repair is counted as
  `unquoted_value` / `unquoted value N`, and FORMATS.md, USAGE.md, FEATURES.md, the READMEs and
  the embedded help describe the rule. Red: the new unit test failed with bare values left
  unchanged. Reverse mutation: disabling the quoting branch dropped every bare value back to
  unrepaired and failed the unit test; restored and green. Green: full gates pass: lib 1248,
  bins 368, self-test 494 passed and 49 skipped.
- **Missing commas in JSON Lines inserted**: `verilume-cli jsonl-fix` and **Save fixed copy…**
  now insert a missing comma between two object members (`{"a": 1 "b": 2}`) or two array
  elements (`[1 2 3]`, `["a" "b"]`) when the rest of the line is plain JSON, so the common
  hand-edited record can be repaired instead of staying invalid. Commas are inserted only when
  a strict parse of the line succeeds after them, so ambiguous or dirtier lines (`[truefalse]`,
  trailing commas, comments) are left as they were and counted as unrepaired. The repair is
  counted as `missing_comma` / `missing comma N`, and FORMATS.md, USAGE.md, FEATURES.md, the
  READMEs and the embedded help describe the rule. Red: the new unit test failed with missing
  commas left unchanged. Reverse mutation: removing the inserted comma from both branches left
  the lines unchanged and failed the unit test; restored and green. Green: full gates pass:
  lib 1246, bins 368, self-test 494 passed and 49 skipped.
- **Unknown backslash escapes kept as literals**: `verilume-cli jsonl-fix` and **Save fixed
  copy…** now repair a backslash before a character that is not a JSON escape (`\q`, `\d`), a
  short `\u`, or a malformed `\xHH` by writing the backslash as a literal backslash, so text
  with unescaped folder separators or regexes can be repaired instead of staying invalid; the
  byte after the backslash is read again as content, so a raw control character or UTF-8 byte
  takes its usual path. The repair is counted as `bad_escape` / `bad escape N`, a line that
  still fails validation is left as it was and its tentative repairs are not counted, and
  valid JSON Lines are copied byte for byte. USAGE.md, FEATURES.md and the embedded help
  describe the rule. Red: the new unit test failed with unknown escapes left invalid. Reverse
  mutation: writing a single backslash instead of a literal one failed the unit test; restored
  and green. Green: full gates pass: lib 1244, bins 368, self-test 494 passed and 49 skipped.
- **Unescaped quotes in JSON Lines strings escaped**: `verilume-cli jsonl-fix` and **Save fixed
  copy…** now escape a double quote inside a double-quoted string when the text after it cannot
  end the string, so records with inner quotation marks (`"say "hi" now"`) can be repaired
  instead of staying invalid. A quote followed by another string opener is left alone unless
  the quote after it closes the string, strings in arrays, objects and keys are handled, a quote
  that still leaves the line invalid is not counted, and valid JSON Lines are copied byte for
  byte. The `fixes` object gains
  `unescaped_quote`, the text report says `unescaped quote N`, and FORMATS.md, USAGE.md,
  FEATURES.md, the READMEs and the embedded help describe the rule. Red: the new unit test
  failed with unescaped lines unchanged. Reverse mutation: disabling the quote escape left the
  lines unchanged and failed the unit test; restored and green. Green: full gates pass:
  lib 1242, bins 368, self-test 494 passed and 49 skipped.
- **Double-encoded JSON Lines unwrapped on request**: `verilume-cli jsonl-fix --unwrap` and a
  batch run with the flag now rewrite a valid JSON string whose decoded content is one
  single-line JSON object or array back into that inner value, one layer per run, so datasets
  where every record was serialized twice can be recovered without touching ordinary JSON
  Lines or strings holding plain text. The `fixes` object gains `unwrapped`, the text report
  says `unwrapped string N`, a wrapped line counts as repaired and rewritten, and a string
  holding a line break, invalid JSON or another value is left as it was. FORMATS.md, USAGE.md,
  FEATURES.md, the READMEs and the embedded help describe the option, and `--unwrap` works in
  preview, copy, in-place, quarantine and batch modes. Red: the new unit test failed while the
  wrapped lines stayed quoted. Reverse mutation: making the unwrap helper return `None` left
  wrapped lines unchanged and failed the unit test; restored and green. Green: full gates pass:
  lib 1240, bins 368, self-test 494 passed and 49 skipped.
- **Comments in JSON Lines stripped and comment-only lines removed**: `verilume-cli jsonl-fix` and
  **Save fixed copy…** now remove `//` line comments and same-line `/* ... */` block comments
  outside strings, and drop a line that held only a comment together with its line break, so
  JSONC-style annotations no longer leave records invalid. Comment markers inside valid JSON
  strings stay content, a block comment without a closing `*/` is left alone and leaves the line
  unrepaired, and trailing-comma detection looks past comments before a closing bracket. The
  `fixes` object gains `comment`, the text report says `comment N`, and FORMATS.md, USAGE.md,
  FEATURES.md and the READMEs describe the rule. Red: the new unit test failed on lines still
  carrying comment text. Reverse mutation: letting the `//` arm advance one byte instead of
  skipping to the end left comments in the output and failed the unit test; restored and
  green. Green: full gates pass: lib 1238, bins 368, self-test 494 passed and 49 skipped.
- **Smart-quoted JSON Lines repaired**: `verilume-cli jsonl-fix` and **Save fixed copy…** now read
  typographic quote pairs (`“…”`, `‘…’`) outside an ASCII-quoted string as string delimiters and
  write them as ASCII double-quoted JSON, so JSON Lines copied from chats or word processors can
  be repaired instead of staying invalid. Typographic quotes inside a valid JSON string stay as
  content, ASCII quotes inside a typographic-quoted string are escaped, and an unmatched
  typographic quote leaves the line unrepaired instead of guessing. The `fixes` object gains
  `smart_quote` beside `single_quote`, the text report says `smart-quoted string N`, FORMATS.md,
  USAGE.md, FEATURES.md and the READMEs describe the rule, and FORMATS.md also names the CSV
  `got`, `want` and `message` fields explicitly so the format contract's word check passes. Red:
  the new unit test failed on lines still carrying curly delimiters. Reverse mutation: opening a
  typographic string without its closing mode made the unit test fail again; restored and green.
  Green: full gates pass: lib 1236, bins 368, self-test 494 passed and 49 skipped.
- **Batch repair quarantines each file's bad lines or records**: `verilume-cli jsonl-fix` and
  `csv-fix` now take `--quarantine-dir DIR` for a batch repaired with `--in-place`: every input
  gets its own sidecar at `DIR/<file name>.bad.jsonl`, unrepaired lines or wrong-count records are
  left out of the repaired file, and a clean input still writes an empty sidecar replacing a stale
  one. `DIR` is created if missing, may not be a file, and refuses two inputs with the same file
  name, a sidecar that would land on an input, `--quarantine` or `--dry-run`. A recursive run
  skips files discovered inside `DIR`, so sidecars are not ingested as new inputs. The batch
  report names `DIR` once as `quarantined: N line(s)/record(s) to DIR`, every per-file JSON record
  carries `quarantine` and `quarantined`, and the exit code is 0 when every invalid line or
  differing record went to its sidecar. FORMATS.md, USAGE.md, FEATURES.md and the READMEs describe
  the mode, and the format contract test holds its JSON records and exit codes. Red before the
  batch wiring: the new CLI tests failed on the unknown option and, after the first draft, the
  read-only sidecar case; green: all quarantine tests pass. Reverse mutation: passing no sidecar
  to the batch in-place rewrite left the bad line in the repaired file and failed the batch
  quarantine CLI test after a clean build. Green: full gates pass: lib 1234, bins 368, self-test
  494 passed and 49 skipped.
- **Wrong-count CSV records moved to an auditable sidecar**: `verilume-cli csv-fix` now takes
  `--quarantine BAD` on one file repaired with `-o OUT` or `--in-place`. Every record whose field
  count differs from the table's is left out of the cleaned output and written to `BAD` as a JSON
  Lines record `{"line","at","got","want","message","text"}` with its 1-based line, starting byte,
  counts, message and text without the trailing line break, so a table is clean while each bad
  record stays inspectable; a clean file still writes an empty sidecar, replacing a stale one. The
  switch refuses a batch, `--dry-run`, a `BAD` naming the input or output, and a read-only sidecar
  unless `--force` goes with `--in-place`; both temporaries are staged atomically, so a sidecar
  that cannot be written leaves the input and output untouched. With `--quarantine`, exit code 0
  means every differing record was quarantined, the text report prints `quarantined: N record(s)
  to BAD`, and `--json` adds `quarantine` and `quarantined`. FORMATS.md, USAGE.md, FEATURES.md
  and the READMEs document the record, switch and exit code, and the format contract test holds
  them. Red before the wiring: the unit test saw bad records still in `out` and the CLI tests
  failed on the unknown option. Reverse mutation: changing the quarantine branch to copy the bad
  record instead of dropping it made `csv_fix_quarantine_moves_bad_records_to_a_sidecar` fail after
  a successful build. Green: full gates pass: lib 1230, bins 368, self-test 494 passed and 49
  skipped.
- **Malformed JSON Lines lines moved to an auditable sidecar**: `verilume-cli jsonl-fix` now
  takes `--quarantine BAD` on one file repaired with `-o OUT` or `--in-place`. Every line that
  cannot be repaired is left out of the cleaned output and written to `BAD` as a JSON Lines record
  `{"line","at","message","text"}` with its 1-based line, starting byte, repair message and text
  without the line break, so a training or upload file is clean while each bad line stays
  inspectable; a clean file still writes an empty sidecar, replacing a stale one. The switch
  refuses a batch, `--dry-run`, a `BAD` naming the input or output, and a read-only sidecar unless
  `--force` goes with `--in-place`; both temporaries are staged atomically, so a sidecar that
  cannot be written leaves the input and output untouched. With `--quarantine`, exit code 0 means
  every remaining invalid line was quarantined, the text report prints `quarantined: N line(s) to
  BAD`, and `--json` adds `quarantine` and `quarantined`. FORMATS.md, USAGE.md, FEATURES.md and the
  READMEs document the record, switch and exit code, and the format contract test holds them. Red
  before the wiring: the unit test saw bad lines still in `out` and the CLI tests failed on the
  unknown option. Reverse mutation: changing the quarantine branch to copy the bad line instead of
  dropping it made `jsonl_fix_quarantine_moves_bad_lines_to_a_sidecar` fail after a successful
  build. Green: full gates pass: lib 1227, bins 368, self-test 494 passed and 49 skipped.
- **Workspace manifests follow symbolic links only when asked**: manifests are version 3 with an
  optional `follow_links` header member. Versions 1 and 2 still read, and `workspace refresh`
  upgrades any manifest it rewrites to version 3 without reporting changes that did not happen,
  keeping `follow_links` when the old header asked for it. By default a directory link is not
  walked and a file link is listed only when its target resolves inside the workspace root; a link
  that leads outside is skipped. `--follow-links` on `workspace index` and `workspace refresh` walks
  directory links whose targets stay inside the root, skips a link back to an ancestor or to itself
  so sibling cycles terminate, and refuses a directory link leading outside the root with an error
  naming that escape; an outside file link is still skipped. Manifest entries are validated on read
  so a `path` with `..`, an absolute path or a backslash is refused with its line number. Search,
  audit and diff resolve each path and treat a target outside the root as unreadable, so a link
  retargeted after indexing cannot be read. FORMATS.md, USAGE.md, FEATURES.md, README.md and a
  version 3 fixture describe the policy. Red before implementation: the manifest, search, CLI and
  fixture tests failed on the old walk, version and read path. Reverse mutation: disabling the
  outside-root refusal fails `follow_links_opt_in_walks_a_folder_link_and_refuses_outside`, and
  disabling the search confinement fails `search_refuses_a_link_that_leads_out_of_the_root`. Green:
  full gates pass: lib 1224, bins 368, self-test 494 passed and 49 skipped.
- **CSV / TSV quote repair**: `verilume-cli csv-fix FILE... [-o OUT | --in-place [--bak]
  [--force] | --dry-run] [--json]` streams a CSV / TSV file and rewrites only fields whose quote
  syntax the format cannot read back — a quote inside an unquoted field, text after a field's
  closing quote and an unclosed quoted field at the end of the file — encoded in the file's own
  encoding and copying every other byte, line endings included. Records whose field count differs
  from the table's are counted and listed, not rewritten. `--delimiter`, `--quote`, `--skip`,
  `--header` and `--no-header` describe the table; `-o`, guarded `--in-place`, `--dry-run`,
  batches and `--json` records and totals follow `jsonl-fix`. Red before the wiring: the unit
  test failed to compile until `expected_fields` was shared and then read the unclosed field's
  trailing newline differently, while the CLI tests failed on record and fixture field counts.
  Reverse mutation: making `wrong_quotes` return `None` fails 8 of 9 csv-fix tests, and dropping
  the `unrepaired` counter fails the field-count test. Green: 4 unit and 5 CLI tests pass.
- **Fixed CSV / TSV copy from Check rows**: **Save fixed copy…** in the Check rows panel writes a
  separate repaired copy when rows have a stray or unclosed quote, using the same streaming quote
  repair as `csv-fix`, refusing to overwrite a file that is open and leaving the source untouched.
  Red before wiring: the focused self-test failed because saving over the open source was not
  refused. Reverse mutation: refusing every output while a file is open fails the step with the
  open-file error. Green: full gates pass: lib 1216, bins 368, self-test 494 passed and 49 skipped.
- **Batch totals in `keydiff` and `eval-check` JSON**: `keydiff --json` and `eval-check --json`
  batches now close with the same `{"status":"total","files","clean","with_findings","skipped",
  "failed","findings"}` record as `schema` and `shapediff`, after the per-pair or per-file totals.
  Red: the batch tests read one record fewer than they expect; green after the closing records
  were written; dropping the eval-check closure fails its batch test again.
- **Batch totals in `schema` and `shapediff` JSON**: `schema --json` and `shapediff --json`
  batches now close with a `{"status":"total","files","clean","with_findings","skipped","failed",
  "findings"}` record, matching `jsonl-fix` and `keydiff`, and FORMATS.md documents it. Red: the
  batch tests read two records where they now expect three; green after the total record was
  added; dropping the shapediff total fails the contract test again.
- **JSON contracts for finding commands**: FORMATS.md now documents the JSON records and exit
  codes of `schema`, `shapediff`, `keydiff` and `jsonl-fix`, member by member, and the contract
  test runs each command to hold those records to the document; USAGE.md lists `--json` in
  their synopses.
- **Deterministic JSON Lines syntax repair**:
  `verilume-cli jsonl-fix FILE... [-o OUT | --in-place [--bak] [--force] | --dry-run] [--json]`
  streams a JSON Lines file line by line and repairs its usual syntax dirt: a trailing comma
  before a closing bracket, Python's `True`, `False` and `None`, JavaScript's `undefined`
  (written as `null`), `NaN`, `Infinity`, `-Infinity` and `+Infinity` (written as `null`),
  single-quoted strings and
  objects whose bare keys are identifiers, raw control characters inside strings, `\'` and `\xHH`
  escapes, and a byte order mark at the start of a line. A line that is already valid, and every
  blank line, is copied byte for byte with its own line ending, and the file's own byte order mark
  is kept. A line is rewritten only when the repaired bytes pass strict JSON validation again; a
  line that cannot be made valid stays exactly as it was, is listed on stderr with its line
  number, and none of its tentative repairs are counted. The report on stderr gives the line
  counts and the fixes by kind; `-o OUT` writes the result to `OUT`; naming `FILE` itself or
  giving `--in-place` rewrites it through a temporary copy, refusing a file marked read-only or
  one another program wrote while the run worked (`--bak` keeps the old copy, `--force` goes past
  both checks), and a compressed file cannot be rewritten in place. `--dry-run` reports the same
  counts and lists without writing anything or printing repaired lines, over one file or a whole
  folder (`-r DIR --dry-run`). Several files, or every file `-r DIR` reaches (limited by `--names`,
  cleared by `--except`), are repaired in place in one run: `--in-place` is required to write,
  `-o` has no meaning for a batch, Verilume's own work files (`.verilume.tmp`, `.bigtext.tmp`,
  `.bak.tmp`, `.bak`) are skipped, a file that fails is reported while the rest continue, and each
  changed or still-invalid file is named before the totals. The exit code is 0 when every line is
  valid after the run, 1 when any line remains invalid and 2 for an error or a failed file.
  `--json` writes the same report on stdout as one record per file naming its mode, whether it
  changed, line counts, fixes by kind and unrepaired lines, and for a batch a closing total record;
  it goes with `--dry-run`, `-o OUT` or `--in-place`, since repaired lines written to stdout leave
  no room for a report.
  **Save fixed copy…** in **Check JSON** writes the same result from the window for the JSON Lines
  document being checked, refusing to overwrite a file that is open.
- **A folder checked file by file**: `verilume-cli validate FILE... [-r DIR [--names PAT]
  [--except PAT]]` checks several files or every file a folder reaches in one run, each as the
  kind it looks like (or the kind `--as` names). Problems keep the single-file `line: problem`
  form with the file in front, a file that cannot be read is named while the rest continue,
  Verilume's own work files are skipped, and closing counts on stderr say how many files were
  clean, had problems, were skipped or failed, with the total problems listed. The exit code is
  0 when every file is clean, 1 when any file has a problem and 2 when a file failed; `--names`
  and `--except` go with `-r` and name the files to take and to leave out.
- **A folder's shape audited file by file**: `verilume-cli schema -r DIR [--names PAT]
  [--except PAT]` checks every file a folder reaches in one run, skipping Verilume's own work
  files and naming a file that cannot be read while the rest continue. Closing counts on stderr
  say how many files were clean, had findings, were skipped or failed, with the total findings
  listed; the exit code is 2 when a file failed, 1 when any file has a finding and 0 otherwise.
  `--names` and `--except` go with `-r` and name the files to take and to leave out.
- **A corpus shape checked against a reference**: `verilume-cli shapediff --against REF FILE...
  [-r DIR [--names PAT] [--except PAT]]` compares each file's record shape against `REF` in one
  read-only run: each report names the file and the reference, Verilume work files are skipped, a
  file that cannot be read is named while the rest continue, and closing counts on stderr give
  the clean, finding, skipped and failed files and the total findings; `--json` writes one record
  per file. `-o` writes one comparison, so a batch refuses it, and the exit code is 2 when a file
  failed, 1 when any shape differs and 0 otherwise.
- **A folder's records checked against a reference**: `verilume-cli keydiff --against BEFORE
  FILE... [-r DIR [--names PAT] [--except PAT]] [--key F[,F...]] [--all-findings]` compares each
  file's records against `BEFORE` in one run: each report names the file and the reference, work
  files are skipped, a file that cannot be read is named while the rest continue, and closing
  counts on stderr give the clean, finding, skipped and failed files and the total findings;
  `--json` writes each finding naming both files and then that pair's total record. `--patch` and
  `-o` write one pair's output, so a batch refuses them. `--patch-dir DIR [--force]` writes one
  merge patch per changed file that turns that file back to `BEFORE`, named for
  `verilume-cli repair --patch-dir` to apply, written whole through a temporary file and refused
  over an existing patch unless `--force`; the closing lines count the patches and print the
  command that puts the files back, and the total JSON record names `patch_file` beside `patched`.
  The exit code is 2 when a file failed, 1 when any record differs and 0 otherwise.
- **Evaluation-set near-duplicate and leakage check**: `verilume-cli eval-check EVAL
  [--against TRAIN] [--field PATH] [--threshold 0.8] [--top N]` streams JSON Lines evaluation
  records through a MinHash and banded-LSH index, without holding the records in memory. Without
  `--against` it names records that repeat or nearly repeat an earlier record in the same file;
  with `--against` it names evaluation records that also appear in a training file, which is the
  leakage a benchmark must not have. The text is read from `messages`, `conversations`,
  `prompt`/`completion`, `instruction`/`input` or a common field such as `text`, `question` or
  `input`, and `--field` names another field (a dotted path reaches nested values). Each pair is
  reported with its lines, offsets and estimated similarity at or above the threshold, JSON gives
  one record per pair and a closing total, and the text report lists ten pairs unless `--top` says
  otherwise. With `--keep OUT`, it writes the evaluation file again without the matched records,
  copying every other line byte for byte, and compares each record only with earlier kept records
  (or with the training records under `--against`); the report names the lines kept and records
  dropped. With `--keep-train OUT` (which needs `--against TRAIN`), it indexes `EVAL` and streams
  `TRAIN`, writes the training file without the records that match `EVAL`, and counts the training
  lines kept and records dropped. It leaves its inputs untouched and refuses to write over them or
  its report, and exits 1 when a pair is found. Several `EVAL` files, or every file `-r DIR`
  reaches (limited by `--names`, cleared by `--except`), are checked in one run: each report is
  printed in turn, work files are skipped, a file that cannot be read is named while the rest
  continue, and closing counts on stderr give files and total matches. A batch refuses `--keep`,
  `--keep-train` and `-o`, and exits 2 when a file failed. **View → JSON findings…**
  runs the same check as a **Duplicates** kind, with **Text field** and **Similarity** boxes,
  **Export eval JSON…** writes the same JSON Lines as `--json`, **Save clean copy…** writes
  the cleaned evaluation file that `--keep` makes, and **Save clean training copy…** writes the
  cleaned training file that `--keep-train` makes when a second file is chosen.
- **Chat dataset validation**: Check JSON gains a **Chat records** box and
  `verilume-cli validate FILE --chat` checks each JSON Lines record as a conversation instead of
  only as JSON. It accepts `messages` with known roles (`system`, `developer`, `user`, `assistant`,
  `tool`, `function`) and string or part-array content, assistant `tool_calls` with a `function`
  name and arguments, `tool_call_id` on tool messages, ShareGPT `conversations`, and the legacy
  `prompt`/`completion` pair; a record missing both sides of the dialogue, carrying an unknown
  role or malformed content, is named with its line and offset and jumps there from the window.
  `workspace audit --chat` and the workspace window's **Chat records** box run the same check
  across a manifest or selection, with `chat` in the JSON output and report notices.
- **A gate on the public materials**: `scripts/check_public_materials.py` scans README.md,
  README.zh.md, FEATURES.md, USAGE.md, CHANGELOG.md, FORMATS.md, CONTRIBUTING.md, SECURITY.md,
  BENCHMARKS.md, PLAN.md, prompt.md, the site builders and pages under `docs/`, and the GitHub
  issue and pull-request templates for wording that belongs to private plans or a separate
  edition. A hit prints `file:line:column`, the rule and a snippet and exits non-zero;
  `--self-test` plants one line for every rule and checks that clean text naming other products
  and operating systems passes. The `public-materials` CI job and the release checklist run it
  before a tag.
- **Read-only boundaries and limits named where they are met**: the READ-ONLY field in the status
  bar now says why a tab is held read-only — a Parquet / Arrow row copy, an unpacked or downloaded
  temporary copy, a remote file, a read-only file on disk, a merged log or a copy still being
  unpacked — and the copy boundaries say nothing is written back to the source; the Parquet /
  Arrow info window and the SQLite window say they read only the footer or the database pages, and
  the unpacked, growing and cancelled banners call the view a read-only copy that writes nothing
  back. Row previews and before-and-after previews now say when only the first rows or lines are
  shown, when longer lines were cut for the preview, and when non-object lines were left out or the
  field listing was capped, so a shortened view is never taken for the whole answer.
- **Windows long paths in every Verilume executable**: the application manifest embedded in
  `verilume.exe`, `verilume-cli.exe`, `verilume-bench.exe` and `gen-testfiles.exe` now declares
  `longPathAware`, so opening, indexing and saving a file past the old 260-character limit works
  in the window, the console and every package once Windows has long paths enabled.
  `assets/verilume.exe.manifest` holds the manifest, `build.rs` embeds it with the icon and
  version strings through `winresource`, and the crate package includes it. The workspace index,
  refresh and diff are also covered by a nested path past that limit with a Unicode name.
- **File formats written down**: `FORMATS.md` documents the workspace manifest versions 1 and 2,
  patch and merge-patch files, the append-only repair ledger, the shared report JSON and Markdown,
  command `--json` fields and exit codes, the MCP handshake and tool schema, and the settings and
  session headers that still read older BigText files. Byte-for-byte fixtures under
  `tests/formats/` and `tests/compat/` are read through the public library, command and MCP entry
  points by `tests/format_spec.rs`, which also checks the document names every fixture and every
  contract field.
- **One report a person reads and a script trusts**: a repair, a repair check, a workspace audit and
  a campaign reconcile now share one answer written two ways, Markdown with a row per file and JSON
  with each path, count, refusal, verification and unprocessed count as its own field rather than
  pasted into a sentence. **Export report…** saves the pair from the window, the audit report entry
  is in the command palette under Audit & Repair, and the command line gains `--report OUT` on
  `repair` and `workspace audit`, where `OUT` names the pair and a name ending in `.json` picks
  which half it is. A preview or a check is never written as a repair that happened, a run that
  stopped says what it did not reach, every value read from a file or a refusal passes the sharing
  redactor first, and a report that would overwrite a file the run is reading or writing is
  refused before anything is written.
- **An investigation case saved as both a report and a script input**: **Save report…** in the
  case window and `verilume-cli case CASE report --report OUT` now write a Markdown and JSON pair
  named by either half (`OUT.md` and `OUT.json`), where the Markdown keeps the incident report a
  person reads and the JSON carries `kind: "verilume.case-report"`, the checked states, each
  source's path, relative path, archive member and unpacked marker, and for each piece of evidence
  its source, line, span, time, note and excerpt. Every value read from the case passes the
  settings redactor per value with one salt across both halves, and the window refuses to
  overwrite either half while it is open. The two halves are checked as
  `tests/formats/case-report.json` and `tests/formats/case-report.md` fixtures by
  `tests/format_spec.rs`.
- **A batch rename planned from the workspace choice**: **Rename selection** in the Workspace window
  builds a plan for the chosen rows, says how many files it reaches, and hands them to Rename files
  only when **Apply** is pressed, where the rule is shown as a row per file with any refused row
  named before the batch writes. The batch runs on the rename window's own worker, so a stop leaves
  the names already written and **Undo the last rename** brings the whole batch back.
- **A duplicate check planned from the workspace choice**: **Find duplicates in selection** in the
  Workspace window builds a plan for the chosen rows and hands exactly those files to Find duplicate
  files only when **Apply** is pressed. The panel compares the chosen files by their bytes and says
  what repeats, without walking a folder or asking the hidden and name filters twice; a chosen file
  that went missing is named rather than counted as read, and a late answer for a scope already
  replaced is dropped. Nothing is written, and the existing folder scope remains one button away.
- **A batch repair planned from the workspace choice**: **Repair selection** in the Workspace window
  builds a plan for the chosen rows and hands exactly those files to Repair records only when
  **Apply** is pressed. The window keeps one patch list, one set of rules and one preview per file,
  names every file's changes, refusals and failures beside the totals, and writes nothing until its
  own **Repair**. A batch run records one shared ledger beside the first file so **Undo this
  repair** and **Put the rounds back** touch only the files it changed; a run stopped partway keeps
  the undo record of the files it already wrote, and a choice holding an unsaved tab is refused
  first.
- **A workspace list narrowed without losing the choice**: the Workspace window now prints the total
  bytes, the extension breakdown and when the manifest was written above its rows, and filters the
  list by path or name, extension, minimum and maximum bytes, and status word. Range selection
  follows only the visible rows, while chosen rows hidden by a filter stay in the choice and the
  selection note says how many are hidden; **Clear filter** brings every row back. The window's
  open state, manifest and filters are saved with the session and restored on the next launch,
  reloading the manifest when the window was left open.
- **A workspace list drawn a screenful at a time**: the Workspace window's rows are virtualized and
  carry status, path, extension, size and modified time, so only the rows in view are drawn. One
  click chooses a row, a double-click or Enter opens it in the main window, and the right-click
  menu opens it, shows it in its folder or copies its path. Refresh and diff rows take their size
  and time from the newer side.
- **Search the manifest's own files from the window**: the Workspace window searches the files a
  manifest names on a worker through the same bounded parallel search the CLI runs, with match
  case, whole word, regular expression, file-name and except masks. Hits are grouped under each
  file and a click opens that file at the matched line, while the summary reports files searched,
  changed, missing, unreadable, binary or over the size cap. Cancel keeps the hits found so far.
- **Japanese and Korean files open as themselves**: Shift-JIS and EUC-KR joined the encodings a file
  can be read as, and a log in either is now sniffed from its own bytes instead of landing in a
  Western code page, where every third character is a mark. The two pages trail with bytes the reader
  expects to be punctuation — a backslash and a tilde inside a Japanese character, an ASCII letter
  inside a Korean syllable, because the page is read as the Windows-949 superset every current decoder
  is — so which bytes form one character, and which byte can safely start a decode, are asked of the
  decoder that renders the file rather than guessed from a table in the standard, and every one of the
  65 536 byte pairs of both pages is checked against it. Searching, line breaking, the byte offsets of
  a match and the boundaries a wrapped row breaks at all use those answers.
- **KOI8-R and Windows-1254 for the files that say what they are**: a mail from 1998 in KOI8-R and a
  Turkish log in Windows-1254 reopen correctly from the encoding menu, and the Save-with-encoding menu
  now offers every page the reader offers instead of three, so a file can be written back in the
  encoding it came from. These two are not guessed: no pattern of bytes tells KOI8-R from
  Windows-1251 at a glance, and a wrong guess would trade readable Cyrillic for garbage.

- **A wrong encoding says so where the encoding is shown**: the bytes of a file that make no
  character in the encoding it was sniffed as are counted when the text is installed — over the
  first 128 KB of a large one, over the whole of a small one — and the count appears next to the
  encoding's name in the status bar, in the colour of a problem. The name already opened the menu
  that changes it, so the number and the fix sit in the same click, and a file that only *looks*
  damaged is no longer read as damaged. Reopening under another encoding counts again.
- **The body of a private key is hidden before a file is shared**: a key is base64 lines between a
  `-----BEGIN … PRIVATE KEY-----` marker and its end, so no line of it holds a name a rule could
  find, and the old rules passed a pasted key straight through. The markers are kept, so the hidden
  file still shows that a key was there and of which kind, and every line between them becomes a
  label like `<key-3f9a2c>`; a key written on one line, as a JSON dump holds one, is hidden too. A
  line that is not base64 closes the block, so documentation that merely quotes a marker is left
  readable. The label salt now comes from the operating system's random source rather than from a
  clock, a process id and an address, which is the property that keeps labels from being undone.
- **A benchmark that can block a merge**: `verilume-bench FILE --json RUN.json` writes a run's
  numbers as one JSON object, `verilume-bench --merge BASELINE RUN...` reduces several runs to the
  median that gets committed, and `verilume-bench --gate BASELINE THRESHOLDS RUN...` judges them
  against a committed budget. Three things fail it rather than one: a number past its budget, a
  number the baseline reports that a run stops reporting, and a reported number nobody gave a budget
  to — so a limit cannot be dodged by disappearing. The median of three to four runs is what is
  judged, because the worst run on a shared machine blames the code for a noisy neighbour and the
  best hides a real slowdown. `verilume --bench-ui FILE --bench-json RUN.json` reports the same
  shape for the window: first frame, worker start, and the average, 99th percentile and worst frame
  while indexing and while idle. The budgets live in `bench/gate/thresholds.json` and the accepted
  numbers in `bench/gate/baseline-<machine-class>.json`; every pull request is judged by a
  `bench-gate` job that benches the binaries the build packaged, and the weekly run judges the
  published ones on all four platforms. See [BENCHMARKS.md](BENCHMARKS.md), "The benchmark gate".
- **Memory a Mac reports in bytes**: the program's own private memory and its lifetime peak come
  from the same record Activity Monitor and the jetsam limit use, so `verilume-bench` prints a real
  number there instead of `n/a` and a memory budget can hold on macOS as it does on Windows and
  Linux. Resident size is not used, since it counts the file cache a mapped file pulls in and turns
  every large open into what looks like a leak.
- **A JSONL corpus to bench**: `gen-testfiles --only jsonl-1g` writes a gigabyte of service-log
  records — `ts`, `level`, `svc`, `pod`, `req_id`, `latency_ms`, `bytes`, `msg`, one JSON object per
  line, about one line in 4096 multi-byte — from a fixed seed, so the file is the same bytes on any
  machine and `jsonl-1g.jsonl` is the head of `jsonl-10g.jsonl`. Log-shaped text was measured
  before; structured logs, which is what most people actually open, were not.
- **An index that keeps up with the folder**: `workspace refresh INDEX` updates a workspace
  manifest in place and prints the paths that moved — added, removed, changed — while everything
  that still agrees is counted, not listed. The new manifest is built beside the old one and
  replaces it only once it is complete, so interrupting a refresh over a million files leaves the
  index you had intact rather than a half-written one. A folder that moved away is an error until
  `--root DIR` says where it went, because guessing would quietly rebase an index onto a different
  corpus. Exit code 0 means nothing moved and 1 means something did, so a scheduled walk over a
  corpus answers as a check rather than as a log line.
- **Two ways to ask what disagrees**: `workspace diff A B` compares two manifests of the same
  folder — a week-old index against today's, or the index a repair round left behind against the one
  before it — and `workspace diff INDEX` checks a manifest against the folder itself, naming the
  paths with no file there. Both are read-only and neither opens a file, so the answer costs a
  listing and a stat per name. `--limit` caps the rows printed while the counts still cover the
  whole comparison, and `--json` gives one record with a `rows` array of
  `{path, status, from, to}`, where each side carries the size and modification time it was seen at.
- **The question a folder of exports is really asked**: `workspace audit INDEX` opens every file the
  manifest names and prints one row per file saying what the format's checker saw (`findings`,
  `changed`, `missing`, `unreadable`, `skipped` and `skipped_binary`) so a caller learns which
  records files cannot be trusted rather than only which ones disagree with the index. The audit
  shares one per-file measuring with `workspace search`, so a search and an audit cannot disagree
  about what a changed or a binary file is; it opens only the extensions a checker exists for, so a
  clean row is a checked file rather than an unchecked one. `--max` caps files opened, `--jobs`
  workers, `--limit` the rows a person is shown, and `--quiet` keeps the summary line for the
  did-it-pass form. Exit code 0 means nothing needs attention, 1 means a file has findings, changed,
  missing or unreadable, 2 means the run itself failed.
- **A workspace audit that asks the repair ledger too**: `workspace audit INDEX --ledger LEDGER...`
  checks each readable file against the newest round that ledger records without writing anything:
  a clean file stays clean, while a file that says otherwise, lost a record or was undone becomes
  a finding naming the key, field and expected value. `--json` adds `ledgers` and a `ledger`
  object on each row, and the report notices name the ledgers checked. The workspace window
  offers the same check with **Use repair ledgers…** and **Clear**, shows the chosen ledgers above
  the audit rows, and exports them in the same JSON and Markdown reports.
- **JSON schema drift and shape checks in a workspace audit**: `workspace audit INDEX --schema`
  counts what JSON records do not agree on — fields missing from some records, fields holding
  more than one kind of value, and close names that read as each other misspelled — while
  `--shape REF` compares each audited JSON file's shape with the JSON records of a reference file,
  naming fields dropped, added, changed in kind and held by every record on one side only. Both
  are opt-in and write nothing; `--json` carries `schema` and `shape`, the exported report notices
  name them, and the workspace window offers **JSON schema findings** and **Use shape reference…**
  with **Clear** above the rows.
- **JSON findings in one window**: **View → JSON findings…** runs parse, schema drift, shape
  difference and key difference over a chosen file and an optional second, lists every finding with
  its kind, file and line, and lets chips and a text filter cut the list. Clicking a row opens the
  file the finding names, at the line a parse finding gives; each check exports JSON Lines that
  match the same command line `--json` byte for byte, built by the same library code rather than a
  second writer. Nothing is written to the checked files, and an export writes only the file picked.
- **A folder of exports seen whole in one window**: **File → Workspace / Corpus manifest…** opens a
  manifest, walks every path it names on a worker, and lists the file with the same status word
  the CLI comparison prints for it (`same`, `changed`, `missing`, `unreadable`), so the answer a
  `workspace diff` gives a script is here for a person reading a folder. Counts cover every file
  while the list itself stays bounded, so a manifest of a million names is browsable without the
  window waiting on all of them. When the manifest is not there, the window says so and offers to
  index a folder in its place, writing the fresh manifest through the same atomic path the CLI
  uses; the walk opens no file and writes none. The batch audit workflow over the manifest comes
  next.
- **Refresh and a row that opens** in the same window: the **Refresh** button rewrites the manifest
  in place from the folder it names, atomically through the same temp path the CLI already uses,
  and then lists only the paths that moved (`added`, `removed`, `changed`, `missing`,
  `unreadable`), so one press answers "what did this folder do since the last snapshot" without
  the person opening a terminal. Clicking any row opens the file it names: the path is joined
  through the manifest's own root, so a deep name like `sub/c.jsonl` opens from where the manifest
  says it lives, not from where the window was launched.
- **Two snapshots of a folder, compared in the window**: the **Diff…** button picks a second
  manifest and walks it against the one in the field, listing only the paths that moved and writing
  neither file, so a person can ask what changed between two exports without a terminal and without
  putting either manifest at risk. The manifest in the field is the older side and the picked one is
  the newer, which is the order and the direction the CLI's `workspace diff A B` already uses, and
  the window names the other path under the root so the pair the counts describe is on screen.
- **A batch that says what it will do first**: rows in the workspace window are chosen the way
  the side bar chooses them, by command-click and shift-click, and **Open selection** turns the
  choice into a plan shown before anything happens: how many files it reaches, what they weigh
  together, which names they are, and how many of them the 50-tab cap leaves out. **Apply** opens
  exactly the files the preview named, through the same entry a tab, a drag and the command line
  use, so an archive member keeps the handling it already had. **Discard** leaves the choice on
  screen. A new read of any manifest drops the choice with the list it was chosen from, because
  row numbers from one list would open different files in the next.
- **Searching the batch instead of opening it**: **Search selection** turns the same choice into a
  plan over a read, and **Apply** puts exactly the listed files into Find in Files as the whole
  of its scope. No folder is walked and the name rules are not asked twice, so the panel searches
  what the preview named even when the folder field still points at the directory they came from.
  The dialog says how many files it was handed and offers one button back to the folder walk,
  because a scope a person cannot see is a result that misleads. The line under the match count now
  names which of the three scopes ran, folder, open tabs or workspace choice, so a folder the field
  still holds cannot take credit for hits it was never asked about. Asking for the open tabs drops
  the list rather than quietly searching both, and the search itself, with its hits, jumps and save,
  stays the one panel that already owns them.
- **Replacing inside the planned batch**: **Replace selection** turns a choice of rows into the same
  kind of plan, and **Apply** hands exactly the listed files to Replace in files. Nothing is written
  by the plan. The sweep counts the matches of every file it was handed first, on a worker, and
  writes only when **Replace in these files** is pressed, which is the order that makes a batch edit
  worth agreeing to. A name rule is not asked twice, because the list is the scope: the count names
  no left-out file and no rule that fitted nothing, as there was no walk for either to describe,
  and a file the list named that has gone missing is passed over and said so rather than counted as
  read. The answer line under the match count says whether it looked in a folder or in the workspace
  choice, and giving the choice up, or asking for the folder walk instead, takes the count made from
  it down with it, so a list nobody is holding cannot be swept a minute later.
- **A manifest that notices a write inside the same second**: entries now keep `mtime_ns` beside
  `mtime` when the filesystem reports a nanosecond, so a file rewritten to the same length in the
  same second is a change rather than a file the index still believes. Manifests written without it
  are read as they are, and a manifest from a newer build is refused by name instead of being
  quietly rewritten.
- **The audit in the window, not only in the terminal**: the workspace window opens every file a
  manifest names, or only the rows chosen, on a worker with a bar that fills as files are answered,
  and groups the answer by the status word the command line prints for the same condition. Chips
  narrow the list to the files that need a look, and clicking a line opens that file through the
  manifest's own root. A row with findings carries `first_line`, the line where its first complaint
  sits, and clicking it opens the file there rather than at the top; the Markdown and JSON exports
  and the CLI's `--json` rows carry the same line. A run holds 50,000 rows and counts the index past
  them, so the header says how many files were never opened rather than implying they passed; a run
  cut short keeps the
  rows it finished and says so in both exports, which go through the same temp path and space guard a
  save uses. A file the folder refuses to open carries the folder's own words beside its name and in the
  report instead of an empty cell, because a silent row reads as a file that was fine.
- **One group for the questions about a corpus**: File → Audit & Repair now holds the commands a
  records campaign asks in order: Find duplicate files, the workspace manifest with its refresh and
  diff, Apply patch, Repair records from a patch file, and Reconcile a campaign. They sat under
  "Comparison", where a person looking for the repair would not think to look. The group is a name
  the command palette answers to too, so typing "audit" lists all of them.
- **Verify file… asks the question a round leaves behind**: after a patch lands, what a campaign
  wants to know is whether the file on disk already says what the patches say. File → Verify file…
  opens the repair window armed for that check rather than for a preview, so the rules that shaped
  the answer, the key fields and the fields held back, are on screen instead of inside a refusal
  that cannot show them. The run reads the file and writes nothing, so unsaved edits in the tab are
  no reason to withhold an answer about what is on disk.
- **Which round wrote this record over**: File → Audit & Repair → Ledger browser… reads the ledgers
  a campaign left behind and lists one field of one record per row, naming the round that wrote it,
  the line the record stood on, the field, and the value before and after. The rows come from the
  same reader an undo trusts and in the order the rounds ran rather than the order the files were
  named, so a list that says a field changed cannot disagree with the run that could put the value
  back. A line number is the button that opens the records file at that line. The two filters, one
  on the field's name and one on the record's key, answer when the word is typed out rather than on
  every keystroke, because the same folder is read again after each round lands. The list holds 400
  changes and says how many entries it read to reach them, which is the difference between the head
  of a campaign and a person concluding from forty rows that nothing else changed; a ledger whose
  rounds find their records by another key is refused by name, because two rounds keyed apart cannot
  both be undone.
- **The same question from a script**: `verilume-cli ledger-entries LEDGER... --field answer
  --record '{"id":7}'` lists one field of one record to a line, oldest first, the value on
  each side in full, a field a round took out or first wrote named as that rather than as the
  marker the ledger keeps for it, and a closing count of the entries held against the ones read.
  It opens only the ledgers, so an edit made to the records file afterwards cannot move the
  answer, and it writes nothing, which is the half a program that may read but not change can be
  handed: `ledger` is withheld from the MCP server for the patches it can write. `--limit N`
  is how many are listed, 100 unless told and 0 for all of them, and a list that stopped says
  so; `--json` is one record per change and then the totals.

- **A server that says how to be reached**: `verilume-cli mcp --print-config` prints the setup an MCP
  client asks for as JSON — the program to run and the switches that name the folders it may read —
  beside a `verilume` key that says the same in words: which roots, whether it may write, whether
  secrets are hidden, how much comes back, and which commands it refuses and why. It starts no
  server and reads no input, so a script can run it and paste the answer before anything is
  launched, without reading the manual to find the switches. `verilume --mcp --print-config` says the
  same from the windowed program.
- **The same answer read out in the window**: AI settings gained a group, "An agent asking from
  another program", that names what an MCP caller would hold with these folders open — which
  folders it may read, whether it may create a file that is not there yet, whether secrets come
  back hidden, how much file text one answer carries, and how many of the commands are offered
  because the rest would change a file, spend credits or start another server. *Copy client
  config* puts that JSON on the clipboard, and both it and `verilume-cli mcp --print-config`
  assemble it from one function, so the window cannot promise a narrower access than the command
  hands out. A checkbox adds `--allow-write` to that one paste; it is a choice about the config
  being copied, not a setting, and the next copy is read-only once the window has closed. The
  group says plainly that nothing is listening: Verilume starts no server of its own, and the one
  that launches it is a program the user already trusts.

### Changed

- **Stop and Pause answer inside a copy, and a copy that did not finish leaves nothing named**: a
  transfer used to look at the button only when a file ended, so Cancel on a five-gigabyte move
  waited for the file to cross, and a copy broken half way — by Stop, by a volume with no room left
  or by a read error — left the short file wearing the name of the whole one. Bytes now move in
  8 MiB chunks into a sibling temp carrying the source's permission bits, and one rename puts the
  finished file on its name; anything short of that rename is removed. A volume that shares blocks
  is still asked first, so a big paste keeps its speed: a 1 GiB copy through the queue's own `run`
  measured 0 ms with the byte count intact. The counts a stopped run reports are the files whose
  bytes are on the disk, which is what the completion message now says — *2 files* where a folder
  holding five was selected — and a move across volumes whose copy was stopped keeps its source:
  the delete used to follow a partial copy, which leaves neither place holding the file.
- **A workspace index that stopped early says so in the file**: the manifest is version 4 and a walk
  cut by `--max` ends with a `{"trailer":{"capped":N}}` record. The fact used to live only in the
  stderr of the run that wrote the index, which nobody re-reads before `workspace stats`; now the
  readers answer from the file. `stats`, `diff` and `audit` carry `partial: N` in their JSON and the
  words "the index stopped at a --max of N" in prose and in the exported report, so a folder of two
  million files no longer reads as the thousand the index names, and a capped index beside a full
  walk no longer reads as growth. An older build reads versions 1 to 3 and refuses a version 4 file
  by its version, which is the better failure: the alternative is an unknown header field it ignores
  while answering that the folder is whole.
- **Five helpers that nothing called are gone**: `enter_actor` and `with_origin` in the attribution
  module, `MappedFile::mapped_views`, `journal_exists` and `hunk_range` — thirty-six lines, each
  proven unreferenced by counting its name across source, tests and docs. No command, key or
  documented behaviour moved.
- **The Markdown rendering reads like a document, not like lines**: emphasis and strong are drawn
  by bundled bold and italic faces instead of a stroke over the regular one; an inline `` `code` ``
  span sits on a quiet rounded chip; a fenced block is one framed background whose own fences are
  hidden and whose words are coloured by the language it names, read on the background thread beside
  the blocks; a table's columns are shared by every row and measured on its words (a square-script
  letter counting as two), its cells aligned as the colon dashes ask and its grid drawn under each
  row; the first two heading levels carry a hairline and the words stop at a comfortable measure
  rather than spanning the pane. The framing a scan leaves out of its blocks — a fence's marks, a
  table's line of dashes, a setext underline, a reference definition — paints nothing, while the
  words it frames still paint. The preview's scroll bar now waits for the whole read before a press
  lands on a block, so a press answers the block the mark opens rather than a partial snapshot
  mid-scan, and the wheel climbs as it descends.
- **The menu bar starts with File**: the V mark and the name Verilume no longer take room to the
  left of File, so the window's top bar begins with the menus themselves. The app icon, window
  title and installers keep the brand.
- **Workspace search keeps scanning live, without a cache**: a manifest-scoped search cache was
  built and measured against the live `workspace search` on 8,000 small files, with identical
  output on both paths. The warm cached path took 1,084 ms against the live scan's 413 ms
  (0.38×, against a 1.5× threshold), so the cache integration was removed rather than shipped;
  `workspace search` remains a read-only live scan with no cache commands or automatic sync
  (details in `BENCHMARKS.md`).
- **A returning start shows its document before it does its housekeeping**: the launch used to
  compile every saved log format's regexes, and make the journal folder with its directories, its
  lock file and its listing, between reading `state.txt` and painting the window — measured 358 ms
  before the first frame on a profile holding 600 saved formats. `logformat` now keeps the saved
  lines beside the compiled ones and builds them once, on the first thread that asks: a worker
  parsing a log, the formats window, a command-line run that wants to know what a file is. The
  journal folder is queued as `AfterPaint::Recovery` and opened at the end of the frame that first
  reports a frame, so a session that opens nothing still journals. The settings that change
  appearance — theme, scale, font, interface language, code theme — still land inside the creation
  callback, because a window that restyles itself after appearing is worse than one that waits:
  `src/app/launch_tests.rs` plants a profile and asserts frame one is drawn in the saved look, that
  the start compiled none of its 600 expressions, that it opened no folder, and that draining the
  queue changes nothing the person has seen. `VerilumeApp::new` takes a `Startup` — `FromFile`,
  `Fresh`, or a test-only `Planted` — instead of deciding by environment sniffing, so a test can
  take a person's launch path with no settings file behind it.
- **The automatic update check waits for a painted frame**: the tick ran from the app's `ui` before
  anything had been painted, and a launch with no recorded check date started its worker, or a first
  start its consent question, on that very first frame. `update_tick` now returns until a frame has
  been reported and the schedule reads as one named predicate, `check_due`, which is the sort of
  thing a test can break; the request itself is untouched — `check_for_updates` spawns a worker and
  answers over the app's own channel, so a slow or unreachable feed costs that worker its timeouts
  and costs the window nothing, and Help → Check for updates reports what it always did.

### Inherited from BigText 0.27.0

- **Chinese encodings** (upstream #46, by @FreshFeel1ng): GBK (which also reads GB2312), GB18030 and Big5
  are detected when a file is opened, and can be chosen with File → Reopen with encoding or the encoding
  menu in the status bar. Search, replace, editing, saving and File → Save with encoding work in them;
  characters a target cannot represent are written as `?` and counted in the message. Searching a legacy
  encoding decodes each read window once and maps every match back to the exact source bytes, so a Big5
  character whose trailing byte is an ASCII letter cannot be matched inside another character, and lines
  and Find snippets break at character boundaries rather than through a multibyte letter.
- A remote file in GBK, GB18030 or Big5 is searched locally rather than asked of a server that cannot
  decode it, so the answer is the same as for a file on disk.
- **Menus inside menus** (upstream #47, by @workpro): a group opened from a menu, and a right-click
  menu, scrolls by itself, so the rows past the bottom of a long list — recent files, saved
  patterns, a folder's actions — are a wheel away instead of outside the window. The row Tab stops
  on is kept in view, and the wheel or a click on that menu's own scrollbar does not close it. Each
  one remembers its own place, so scrolling a group does not move the menu that holds it. Verilume
  keeps its own measure of the room a top-level menu has under the bar.

Verilume renders Markdown with its own engine, and this sync did not replace it: upstream's preview
subsystem was measured against ours and set aside for a separate port, so the commands, the shortcuts and
the appearance of the Markdown pane are the ones described under 0.27.0 below. Upstream's scrollable
heading, table and outline menus belong to a formatting toolbar that the Verilume pane does not
have, so that file stays removed, and the bullet above covers the menus our own pane does draw.

### Inherited from BigText 0.27.1 and 0.27.2

- **Undo works across a save**: Ctrl+Z after a save goes on to the edits from before it, so text
  cut and saved away comes back, and nothing is written until the next save. Deleted text up to 256
  MB is kept for this in memory, the status bar says when older steps were dropped, and a save under
  another encoding or line ending still clears the history (upstream #48, #49, by @Bountyacaunt).
- **A save cut off at its last moment on Windows leaves the file there**: the replace now runs on a
  second name of the old file and one atomic rename puts the result in place, so a process killed
  between the two renames of `ReplaceFileW` no longer leaves no file under the name. Disks without
  hard links, such as FAT, keep the older path.
- **A saved file keeps its owner, group and mode on Linux and macOS**: a service's file saved by
  root stayed the service's instead of becoming root's, and a group-shared file kept its group.
  Where the set-user-ID or set-group-ID bits cannot be carried over they are dropped rather than
  widened, and a file system without Unix permissions does not stop the save.
- **A save target that is a folder or a device is refused**: writing to `/dev/null` as root used to
  put a file where the device was.
- **A refusal says which refusal it was**: a full disk, a used-up quota and a read-only volume each
  get their own sentence, and the Windows error numbers are read as Windows numbers, so a plain I/O
  error on Linux or macOS is no longer reported as "Access denied".
- **An emptied untitled tab closes without asking to save it** and does not count as unsaved on
  exit; an emptied file still asks (upstream #50, by @Bountyacaunt).
- **In a small window a notice with buttons fits**: the notice after a save or an export no longer
  covers the line, selection and other fields on the left of the status bar, and its buttons move
  into an **Open…** menu.
- Saving through a symbolic link keeps the link, which Verilume already did on every path: the
  window takes the same route as Ctrl+S here, and this sync adds the case the upstream report named,
  an export or `verilume -o` onto a link. A file marked read-only is a different choice upstream
  made and Verilume did not: upstream refuses the write in the save itself, while Verilume refuses
  it where the user can be asked (the window, and the command line without `--force`), because
  `--force` has to mean something, and a write that does go through leaves the read-only mark on the
  file it wrote.

### Fixed

- **`verilume-bench` names the fixture it cannot read**: an unreadable path made the harness panic
  inside `Source::open`, which fails a gate closed but leaves a stack trace where a script wants a
  reason. A missing fixture, the `VERILUME_DIFF_WITH` peer and the `VERILUME_IO_TEST` read now print
  the path, the OS error and the usage line, and exit 2 as the harness documents.
- **Non-ASCII text no longer panics a byte slice**: moving a folder whose name is a prefix of a
  sibling's name split the sibling at a character boundary (moving `中` into `中文` now plans the
  move normally); an AI tool field query ending a field with non-ASCII text (`name 中文`) sliced the
  tail by ASCII keyword length and now returns the parse error; the detail result window cut its
  first `SHOW_MAX` bytes before backing up to a character boundary on long multi-byte results; and
  search error text trimmed shared indentation by a byte count that could split a Unicode space.
  Each fix has a regression test that panicked on the old code.
- **The side bar keeps the keys and the clipboard**: clicking a Finder row that opens a file no
  longer moves keyboard focus into the editor on the right, so copy, cut, paste, select all and
  undo there act on the chosen files; editor-only chords are ignored while the side bar owns the
  keyboard, the Edit menu and tool bar show the side bar's state, and clicking the menu bar, tool
  bar, status bar or side bar seam keeps that ownership. Hiding the side bar returns focus to the
  editor.
- **The clipboard shortcuts reach the side bar and every other key consumer**: on macOS and
  Windows the window layer turns Cmd/Ctrl+C, X and V into clipboard events before egui sees a
  key press, and an empty system clipboard leaves only the paste key's release. The side bar's
  Finder keys, file:line copy, paste history, registers, macro keys and shortcut capture now read
  those forms too, so Cmd/Ctrl+C/X/V, Cmd+Alt+V move-here and the Shift/Alt history chords act
  from the keyboard as their context menus do, while the text editor keeps the keys when it owns
  focus.
- **A remote file's first screen no longer reads its first block twice**: opening a web, S3 or SSH
  file in place could read its first megabyte for the encoding and line lengths, bypass the block
  cache, and then load block 0 again for the first screen, so the open counted up to 256 KiB more
  than the sample and a slow connection paid a second request. The sample now fills the block
  cache, and a blocking read across neighbouring blocks asks for them in one request.
- **A folder in the way is refused in words**: a repair, a merge or a replace whose file is a folder
  printed `Is a directory (os error 21)`, the operating system's own text with its capital and its
  number, while the window named the same thing in a plain phrase. Both now say "is a directory".
  The same wording covers a file that is not there, one that may not be touched, a full disk and a
  read-only volume, so the sentence a run stops on reads alike on either side of the interface.
- **An unpacking could fill the disk on the way in**: the free-space question asked at open is only as
  good as the size the file's header states, and a damaged or hostile one states a small number. The
  writers that produce the temporary copies — opening a compressed file, taking one file out of an
  archive, exporting a table, comparing two folders — now ask the volume how much is left every 8 MB
  and stop when it falls under the smaller of 128 MB and what the run has already written, with what is
  free and what was written in the message, instead of writing until the operating system refuses and
  everything else on the machine pays for it. A modest extraction on a tight disk is still allowed to
  finish; a runaway is stopped the moment it has taken as much room as remains. A copy stopped this way
  is removed together with its folder, so a run that could not finish does not hold on to the room it
  took, and the part already written stays readable in the tab that opened it. The same guard now covers
  the files a comparison spills to disk when the data does not fit in memory (a table diff, an external
  sort, a set or key diff, a JSON flatten), which are as large as the files being compared and were
  never measured against the volume at all. A run folder left empty behind a copy that lived a level
  deeper is taken with it rather than standing in the unpack folder until the two-day sweep. A
  step of `verilume --self-test` now opens an archive whose header promises a few kilobytes and
  delivers sixty megabytes onto a volume with a few bytes left, and reads the answer back where a
  person reads it: the banner says how much was free and how much was written, the part already
  unpacked stays readable, and closing the tab takes the copy off the volume.
- **A save or an export could fill the volume it writes to**: the guard that stops a runaway
  unpacking now sits on the two writers everything else reaches the disk through. Save, Replace in
  files, a re-encoding, a sort and a column edit stream their temp file through it, so a document
  larger than the disk stops part way with its original still on the volume, and every export that
  makes a table of its own — filter rows, split a log into columns, join two tables, a pivot, a
  table diff, a SQL or SQLite dump, a log report, merged logs, JSON to CSV, the values of a field,
  the lines a search found — is opened through the same constructor instead of writing until the
  operating system refuses. The half file goes with the run, as the half copy does. Where the guard
  stopped a save, the notice says how much was left and how much had been written, which the
  operating system's own full-disk sentence cannot; a volume that refused for a different reason
  keeps the plain message it always gave. A guarded writer can also be seeked through, so an export
  that comes back to patch a count it wrote at the top works as it did before. A test reads the
  app's own sources and names the file that opens a working file without the guard, so a new export
  cannot reopen the hole quietly.
- **A split into small parts asked the volume nothing**: the guard watches the file it wraps, and
  a part is a file of its own, so cutting a large log into 4 MB parts wrote one part after another
  and each of them ended far before the eight megabytes at which a writer first looks at the disk.
  The volume filled and the run said nothing, and it was the folder of parts, not any one of them,
  that had taken the room. A split now carries its own total across its parts and asks the volume
  at the end of every part once that total passes eight megabytes — the same grace, measured
  against the run instead of against one file — and the parts written before the refusal go with
  the run, which is what a person who has just lost a folder of parts to a full disk wants back. A
  part whose name is already taken still stops the split rather than being cut down to size, so
  both answers now come from one constructor.
- **The files the app writes for itself are watched as well**: the word counts and duplicate-line
  counts a document answers with, what a command prints, a copy fetched from a server or a log
  followed as it grows, and the gigabyte the welcome page offers as a sample each opened a file of
  their own and wrote into it without asking the volume anything, so a run bigger than the disk was
  found out at the end — or, for the sample, on a machine that had never been asked to hold a
  gigabyte and was not going to be told which part of it did not fit. All of them write through the
  guard now, and a sample the volume could not hold takes its part file back rather than leaving it
  beside a log that was never opened; a self-test step fills the volume with one and reads both the
  notice and the empty folder back. The rule is read from the sources, which name a plain create as
  readily as an unguarded working file; the two files exempt from it write a session record and a
  journal, both of them kilobytes and both wanted before a document could be opened at all.
- **The library's own writers are watched as well**: the index cache a long log leaves beside
  itself, the document piped in on standard input, the word list a headless count builds, the patch
  a key difference writes, an SQL dump, and both files an update makes, the archive as it is
  downloaded and the program lifted out of it, each brought their file into being plainly and
  wrote into it without asking the volume, so a run larger than the disk was answered by the
  operating system partway through, or not answered at all. They write through the guard now. The
  pipe says what reached the file before the refusal instead of leaving a short document with no
  explanation; a cache that could not be finished takes its temp back, which the old code left
  beside the previous cache for good; a patch the volume refused is named instead of being counted
  as written; and the repair ledger, which grows one round at a time, is wrapped from the byte it
  appends. The rule that says so reads the whole of `src` now instead of the panels alone: it walks
  every folder, knows the three spellings by which a file is created, and cuts a file before the
  attribute that opens its tests, including the qualified spelling a module of tests behind a
  feature carries, which the plain match let through. Fourteen files stay exempt by full path, each
  with what it writes said beside it: the guard's own constructors, the temp every save shares with
  its caller, the small records a person's notes and a session make, and the fixtures a test wants.
- **A file written under your own is watched and synced**: `create_temp` hands its handle back
  plainly, which is what a save that has to move the file into place needs, and six callers put
  a writer behind it without ever asking the volume. The two manifests a folder comparison
  builds, the `-o` of a headless run, and the three files a repair writes, a patch, a merged
  ledger and the corrected copy of the records themselves, all wrap their writer now, so a run
  that outgrows the disk stops with the room named instead of filling it. The same three repair
  paths moved their file over the original without bringing its bytes to the disk first, which
  after a crash reads as a repaired file that holds nothing; they sync before they move, as the
  save and the export trunk already do. Two rules in the test that reads the sources say so: a
  handle the constructor gives back is wrapped by the statement that takes it, and a function
  that creates such a file and finalizes it names a sync between them. Where a writer is typed
  to need the guard, the code refuses to compile without it, so the rules are read for the sites
  the types cannot reach.
- **One file could open in two tabs on a Mac**: the name a person types, drags, or gets back from the
  system rarely spells one file the same way twice. A volume that ignores the case of letters, Apple's
  decomposed spelling of an accent, and a symlink in the path each give a file a second name, and the
  check for "this is already open" compared only the words, so it added a tab beside the one that
  existed. A tab now also answers to the volume and number its file carried when it opened, which costs
  one stat of the file being opened instead of one per tab, and the open raises the tab instead of
  duplicating it. Two tabs of one file were more than a mess on the tab bar: text saved from either
  overwrote bytes the other had never read, and neither said so.
- **`cargo install verilume` from the source archive failed to build**: the published crate carried
  neither `tests/sqlite` nor `tests/ai_eval.rs`, and the program embeds several of those database files
  so that `verilume --self-test` can answer questions about SQLite, so the archive a source install
  downloads stopped at the first compile, on every platform. The list of packaged paths names them now,
  which also stops packaging from warning about the dropped test in the publish job's log.
- **A Mac building from the source archive could not link at all**: opening a document from Finder and
  passing punctuation from a Chinese or Japanese input method go through the two functions the vendored
  winit adds, and publishing drops the `[patch]` table that selects that copy, so the calls in
  `src/open_docs.rs` and `src/main.rs` named a function that the published winit does not have. The
  build script now asks whether the vendored copy is the one being linked and the two calls are built
  only when it is, with a warning that says which of the two behaviors such a build is missing; the
  release binaries and an install from the repository keep both.
- **A decoded payload showed as hex in a file that is not UTF-8**: Base64 decoding or inflating a run
  whose bytes are not UTF-8 fell back to a hex dump, even when the code page the document is shown in
  reads those bytes as ordinary characters, so the answer to a question about the file's contents
  arrived as numbers. The result is now read back through that same code page, the way the file on
  disk is read, and only a page that cannot hold the bytes either, because one of them has no
  character or a control character is among them, keeps the hex dump. Copying the result gives what was
  on screen, where the bytes of such a payload used to reach the clipboard as replacement marks.
- **A long menu entry folded into two rows**: the text menu's widest entry was drawn over two lines,
  which made the menu look broken and pushed its last entries toward the bottom of the window. Text
  wraps by default in the vertical layout a popup uses, and the pass that sizes a popup measures a
  folding label at the width guessed before it folded, so the popup kept a width too narrow for the
  label that caused it. A menu now asks for one line per row, which is what a menu is on every other
  platform too, and the right-click step of `verilume --self-test` names the entry that folded.
- **A background job that died left the window waiting for it**: a worker that panicked took its answer
  with it, and everything that had disabled itself for the run — the task row in the status bar, the
  buttons of the panel that started it — went on waiting for a thread that no longer existed, which
  reads as a slow machine rather than as a broken program. A panic now arrives as the failure a job
  could already report, so the wait ends and the buttons come back; the last one is kept with the name
  of the job that died, and `verilume --self-test` fails a run in which any worker died.
- **The keyring was readable while it was written**: the encrypted keyring and the key file beside it
  share a stem, so both writes renamed from one fixed temporary, and either could move the other's
  bytes into place; the temporary was created with the machine's usual permissions and tightened
  afterwards, which leaves a moment in which any local user can read a key. The temporary is now named
  for the process and the moment, is created readable by its owner alone, and its bytes reach the disk
  before the name changes; a write that cannot finish removes it.
- **A name the handover could not carry opened a different file**: a second launch writes its files as
  tab-split records, one per line, and a POSIX name may hold a tab, so such a path arrived cut short
  and the running window opened a file nobody asked for. A request whose paths the framing cannot carry
  is refused now, which is the answer that opens a second window showing the name as it is.
- **A cut list read like the whole list**: four places answered with part of the file and nothing
  that said so. **Complete word** keeps the 20,000 most used words of the first 16 MB and lists 120
  rows at a time, and the popup now names which of the two cut it — that a rare word is missing
  because the file had more words than the list holds, or that more words begin with the letters
  typed than there are rows. **Find in Files** calls its 100,000 names a stop, "(stopped listing at
  100,000 files)", and `verilume-cli` writes the same on stderr when a folder or a pattern fills the
  walk, so a campaign that repairs what a search shows knows whether it saw the corpus or the first
  hundred thousand names of it. An agent's `find_all`, `filter_lines` and `field_query` results
  carry `"sampled": true` when the 20 lines or 3,500 bytes they list are fewer than the matches, and
  `read_lines` adds the line count it was asked for. Each cut is pinned by a test that fills the
  limit exactly and one that passes it.
- **`convert --to xlsx` past Excel's limits wrote a quiet partial workbook**: a table with more than
  1,048,576 rows or 16,384 columns exports the part a spreadsheet can hold, which the app's export
  has always said; the command line printed nothing, so a script that piped the workbook into the
  next step could not tell a whole sheet from a cut one. The sentence is on stderr now.
- **An alert line that was cut looked like a short message**: a notification showed the first 180
  characters of a line with nothing at the end, so the first frame of a stack trace read as the
  whole alert. The cut carries `…`, the mark the editor uses wherever a long line is clipped.
- **A refused pattern left nothing to write instead**: look-around and backreferences are not in
  this engine, and the error said only that, so a `(?<=\$)100` ended the edit. The message now
  names the rewrite — match the wider text, capture the part that matters, and reuse it in the
  replacement with `$1` — and it is appended where the pattern is compiled, so the find bar, the
  command line and a script that forwards stderr say the same sentence. A remote search runs on
  another engine, the server's `grep -P`, and that difference is written down where the rest of
  the limitation is.
- **Whole word told one half of its own rule**: an ASCII pattern is bounded by ASCII, which is
  why a whole-word `caf` matches the start of `café` and why `error` is a whole word inside
  `出现error提示`, while a pattern with a letter outside ASCII is bounded by the words the engine
  knows, so `数据` does not match inside `数据库`. Only the first half was documented; both now sit
  on the tooltip of every **Whole word** switch, and each half is pinned where a search bounds a
  word and where a bulk-replace list does.
- **A count said nothing about the rows it swallowed**: one stray quote makes every line after it
  part of one field, so **Column statistics**, **Groups**, `csv stats` and `csv group` reported two
  rows for a file with three, and the number read as a property of the data. The scan now carries
  that the text ended inside a quote, and every report says so in one sentence — in the panel, in
  warning colour beside the totals; on stderr, where it also names **Check rows…** as the command
  that finds the row the quote opens on; and as `unclosed_quote` in `--json` and in the agent's
  tool result, where a short table is the kind of fact an agent would repeat.
- **A save through a symbolic link replaced the link with a copy**: the swap renamed a new file over
  the link's own name, so the new text sat on a plain file wearing it, the file behind it kept the
  old lines, and the way the user reaches it was gone. The new file, its `.bak` and the original's
  permission bits are named where the link leads, and the link stays a link, which is what a
  `logs/current.log` or a file linked out of a home directory asks of an editor. A sweep
  (`replace -r DIR --in-place`) passes a link over as before, and the MCP server still refuses a
  write onto one: that gate holds a name a caller chose inside the roots rather than following it.

- **A file whose name fills the filesystem's limit could not be saved**: the temp file a save writes
  is named after the file with a dot, the process id and a marker added, so a name already at the
  limit left no room for the difference and the save refused a file it could have written. The name
  is cut to fit, at a character boundary, so a Chinese name at the limit does not end in half a
  character.

- **A full disk answered with the operating system's own words on Unix**: the curated messages for
  an out-of-space, read-only-volume or folder-in-the-way failure were keyed to the Windows error
  numbers, so a Mac or Linux user read `No space left on device (os error 28)`. The three refusals
  now go by what the error means, which is the same on every system, and each names the file the
  save was asked about.

- **The pattern window kept a promise the switch had broken**: the find bar's **AI** button wrote a
  pattern with whichever provider the last question had used, so a setup switched off still sent
  the description, the selected lines and the file's first eight lines to a cloud model. It reads
  the switch now: off opens the AI settings and sends nothing, which is what the window itself says
  when no provider is chosen.
- **`verilume-cli ask` stopped previewing an edit it cannot finish**: a step that would change the
  file came back as waiting for a confirmation that this command has no button for, so the model
  went on to report an edit that never happened. The step is refused with the reason, and the
  answer stays a reading of the file.
- **The roots now hold whichever token named the file**: the MCP server confined the path in each
  tool's own parameter but passed the free-form `args` list to the command untouched, so
  `{"args": ["/any/file"]}` read a file outside every `--root`, and `-o` through a link whose target
  did not exist yet wrote outside one, because a link that goes nowhere is not "already there".
  A name that is on disk is now held to the roots wherever it was spelled, given back to the
  command as the whole path so a relative name cannot mean one file to the check and another to the
  run, and a write onto a link is refused. The tests around the roots say what the answer is for the
  sibling folder named after a root, the percent and full-width separators, the NUL in a name, the
  switch glued to its value and a link out with a way back in.
- **A line that was not a message ended the session in silence**: a client that wrote bytes no UTF-8
  decoder accepts got no answer and a server that stopped reading, and a line of any length at all
  was buffered whole. Each line is now held to one megabyte and both cases are answered with a parse
  error that names the limit, after which the stream keeps going — which is what a caller waiting on
  the line back needs.
- **Hints name the submenu the command is in**: after the menus were grouped, the tooltips that send the
  reader to a command still wrote `File → Compare with…`, `View → Table view`, `View → Log level bar` and
  `File → Open log as table`. They now say `File → Comparison → Compare with…`,
  `View → View mode → Table view`, `View → Toolbars → Log level bar` and
  `File → Convert data → Open log as table`, in every language the interface speaks.

### Documentation

- **Where the two macOS input fixes come from**: `Cargo.toml` and `vendor/README.md` now say what
  publishing does to the vendored winit. The `[patch]` table is dropped from the published manifest, so
  an install from the source archive builds stock winit and gets the input-method punctuation and the
  open-a-file-from-Finder fixes only from the release binaries, until winit merges the backport or the
  fork is published under its own name. `CONTRIBUTING.md` → Releasing adds the check that found both
  packaging faults here: package the crate and compile the archive on a Mac.
- **The ceilings a run stops at are written down with their reach**: Find in Files's two limits, the
  sample marks on the agent's read tools, and the alert learner's 2,000-byte comparison and 200,000
  learned patterns each say what they cut, what the answer looks like when one bites, and what to do
  instead, so a count that came back short is understood without reading the source for the
  constant.
- **Two limits say how far they reach**: a regex match that needs text past a 16 MB window to close
  at all — `"[^"]*"` around a 2 MB field — is missed rather than reported short, because a match that
  cannot start leaves the growing window nothing to chase, and a line past 16 MB is read in pieces.
  Neither moved in the engine, so what was added is the proof and the way around: one test finds the
  value at 512 KB inside the overlap, finds nothing at 2 MB, and finds it again whole when the
  searched span holds the value, which is what selecting a block around the field does. The line
  tests pin the piece count, the offsets that step by each piece's own length, and that a cut backs
  off rather than falling through a three-byte character. A duplicated **Unreleased** heading left
  from the upstream sync is gone, so the next release cuts from one list.
- **A self-test step gives back what it borrowed**: `CONTRIBUTING.md` says that a step which lends
  itself a volume hands it back on every way out, and that the harness takes it back too when a step
  runs out of patience. A step that failed part-way through a near-full-disk scenario used to leave
  the borrowed volume set, so every step after it opened its files onto a drive with a few bytes
  free and read the previous step's refusal as its own finding.
- **The site generator keeps the IDEA keymap guide**: regenerating the website dropped the cards,
  the "more guides" links and the sitemap entries that pointed at the published keymap guide,
  because its tables fit neither the step list nor the tips and the generator never knew it. Its
  article HTML for the eight languages now lives in `scripts/site_keymap.py`, which
  `scripts/build-site.py` appends to the guides, and regenerating the site leaves `docs/` as it
  was. `CONTRIBUTING.md` says where the keymap guide's texts are kept.
- **Three guides for the searches people type**: the website now has a guide for each of three
  jobs a general-purpose editor makes awkward — repairing garbled GBK, Big5 or GB18030 text by
  reopening it in its real encoding and saving a UTF-8 copy; finding and replacing across many
  files with a preview first, a `.bak` copy and an atomic write per file; and diffing two huge
  files without loading them into memory, with `F7` navigation, a unified diff and patch apply.
  Each exists in all eight site languages, with the same slugs and the same steps, and the menu
  paths and key names are the ones the interface actually shows. `scripts/build-site.py` checks
  that the slug order and each guide's fields match English before writing anything.

### Fixed

- **Double-dash separators stay inside shell commands**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now keep standalone
  `--` separators in unquoted shell commands instead of truncating the
  command as a SQL comment (`git checkout -- file.txt`,
  `git diff -- README.md`, `git diff --stat -- src/main.rs`). URLs and prose
  with one token before `--`, and trailing comments after a closing brace,
  keep their comment repair. USAGE.md, FEATURES.md, the module doc,
  embedded help and the format spec fixture describe the rule. Red: the new
  unit test failed because commands were cut at `--`. Reverse mutation:
  disabling the multi-token `--` fallback failed the test; restored and
  green. Green: full gates pass: lib 1321, bins 368, self-test 494 passed
  and 49 skipped, cargo test --test format_spec 14 passed.
- **Percentages with a tab before `%` repair as valid JSON**:
  `verilume-cli jsonl-fix` and **Save fixed copy…** now escape a tab
  between the number and the sign (`50\t% off`, `-3.5\t%`) as `\t` inside
  the quoted string instead of keeping a literal tab that made the line
  invalid. The format spec fixture covers the tab form. Red: the new unit
  test failed because the repaired span kept a literal tab and stayed raw.
  Reverse mutation: writing the raw span back failed the test; restored and
  green. Green: full gates pass: lib 1319, bins 368, self-test 494 passed
  and 49 skipped, cargo test --test format_spec 14 passed.

## 0.27.0 — 2026-12-23

### Added

- **First Verilume binary release and independent logo**: Verilume now publishes compiled releases from this repository and carries its own V-and-light brand mark in the app, installers, website, screenshots and demo, replacing the inherited BigText mark. The demo animation and site screenshots are regenerated with Verilume branding and neutral fixture paths.
- **A Markdown rendering shows the words an image was written with**: the pane dropped an image
  altogether, so a badge, a chart or a screenshot left a hole in its sentence and a reader never
  learned that a picture had been put there at all. Its alt text now stands where the picture
  would have been, holding the bytes it was marked across and carrying its address, so a click
  hands the picture to the system the way a link hands its page. An image written without words is
  read out by its own address instead, which is the only name the file gave it. The release notes
  over the empty document render badges the same way, so a build status there is a name a pointer
  can rest on rather than a gap in the paragraph.
- **A fenced block opens on tildes as well as on backticks**: a file that set its code apart with
  `~~~` showed the marks as an ordinary paragraph and every line under them as markup, because only
  three backticks opened a block. Either mark opens one now, and the line that shuts it is that same
  mark again, at least as many of it and nothing else on the line, so the backticks a tilde fence
  holds are the block's own text. A run of two marks is still the file's punctuation, and the
  release notes read a fence the way the pane does.
- **A line of marks divides the document however long its marks are**: only a line of exactly three
  dashes, stars or underscores was read as a division, so the forty-dash rule a plain-text file
  leans on, and the `- - -` a hand left room between, both stayed words in the rendering. Any line
  of three or more of one of the three marks is the division now, in the release notes as in the
  pane, and a shorter run, a run of two marks mixed together, or a line with a word in it is still
  the file's own text.
- **A bare `www.` address in a Markdown rendering is a link**: a download page listed as
  `www.example.com/get` showed its four letters and dots as ordinary text, so a reader copied it
  into a browser instead of clicking it. It now takes the link colour with the `www.` left in the
  words and `https://` put on the address a click hands over, and its path, query and fragment come
  along while the full stop that ends the sentence stays outside. A name written inside brackets,
  and one hung off a longer word, is the file talking about an address rather than pointing at one,
  so it shows as written. The release notes link one the same way.
- **Words between a pair of tildes are struck in a Markdown rendering**: `~~no longer true~~` came
  out as a sentence with four tildes sitting in it, because the reading knew no mark for text a
  file had written off. Its words now carry a line drawn through them and the tildes go the way the
  stars of `**bold**` go, and a link or a span of code held inside keeps what it is, since a word a
  click reaches matters more than the stroke about it. One tilde, and a pair the file never shut,
  are punctuation of the file's own and show as written. The release notes strike a deprecated line
  the same way.
- **An email address in a Markdown rendering is a link to its mailbox**: a bare web address was
  already a link, but an address written in brackets as `<ops@example.com>` or simply standing in
  its sentence stayed plain text, and a reader had to copy it by hand. An email address, and one
  written with `mailto:`, now takes the link colour on the preview and on the release notes, and a
  click opens a letter to it with the word beside it left as ordinary text. What is not an address
  — a name with no host dot, an underscore in the host, a last label that names nothing — stays as
  it was written.
- **Escape closes the find from a Markdown rendering, and the rendering keeps the keyboard after
  its bar is pressed**: the source pane answers Escape by taking the find's field away, while the
  rendering asked for nothing, so the key did nothing there at all. A press out on the strip made
  it worse, because the strip stands over the pane and the press counted as a click elsewhere, so
  the page was left without the keyboard for its keys too. A rendering now takes the keyboard back
  on the frame after such a press, and Escape from it closes the find's field and then leaves zen
  mode, the way the source's does.
- **The Markdown preview's bar answers a press the way the source's bar does**: a press on the
  strip beside a rendering moved the page to whatever byte its pixels named, which between two
  marks is the middle of nothing a person was aiming at, and a pointer resting there was told
  nothing about the row under it. A press coming down near a lit row now takes the block that
  row's mark opens, and a pointer come to rest on a row reads out what it holds and which line
  the mark sits on, in the same words the source pane has always used, because both bars lay the
  file's bytes along their length in one step.
- **A search lights its hits on the Markdown preview's own scroll bar**: the strip beside a
  rendering had said only where the page stood in the file, so a Find All of a hundred matches
  left a preview as dark as a file nobody had searched. The source pane's bar already places the
  file's bytes along its length in one step, and the rendering's strip places the same bytes the
  same way, so it carries the same marks now: every hit of a search, the lines a filter kept, the
  lines a change touched, and a bookmark. Closing the find's field keeps them, since the marks
  belong to the search rather than to the box it was typed in.
- **A find lights its match inside the Markdown preview**: the rendering followed the caret to the
  line a search answered on and left the page with nothing to see, because only the source pane
  tinted what the document had chosen. The words a match covers are now set in the same colour the
  source gives a selection, behind the text rather than over it, and on every line its words broke
  over. The markup they were written across takes no mark, because nothing of it stands on the page:
  a find of `bold` inside `**bold**` lights the word and passes over the stars, and one of a
  backslash that only hides its mark lights nothing, which is what makes the tint land where a
  click on the same characters puts the caret.
- **`verilume-cli gaps --bursts` lists the storms the same sweep already found**: ten or more
  timestamps within a second of one another is one flood of events rather than a hundred lines, and
  the scan had been painting them on the scroll bar while the command printed only the silences
  between lines. Each row is the lines a storm covers, how many of them wore a timestamp, how long
  it took, and the time it opened with as the file writes it. `--top` takes the first of them in the
  file's order; `--min`, which decides only what counts as a gap, has no part in a burst. The panel
  lists the same two halves now: **Quiet** and **Burst** switch it between the silences and the
  storms without a second pass over the file, and a storm row is read for how many lines came, the
  time it opened with, and how long it took.
- **A log splits by the clock it prints** (`verilume-cli split --time 1h FILE`, and `--time 30s`,
  `5m`, `2d`): every part holds the lines of one window of the timestamps, and the windows lie on
  the multiples of the span — an hour each cut on the whole hour, not wherever the part before it
  happened to end, so the hours a reader wants are the hours the files are. A line with no
  timestamp of its own stays with the line above it, which is what keeps a stack trace with the
  exception that threw it, and a log of times without dates rolls over midnight into the next
  window instead of pretending the day turned back. A document with no timestamps at all answers a
  refusal rather than one part holding all of it, and a CSV is refused the same way: a record whose
  field holds a line break has no line to read a time from, so records stay with `--size` and
  `--lines`. The same run now reads `--csv` and `--repeat-header` too, which the documentation
  promised while the parser answered them as unknown options: no flag had ever asked for a record
  split or a repeated header, whatever the file was called.
- **A link in the Markdown preview leads somewhere you can go**: its label takes the hand cursor and
  its address shows while the pointer stands on it, and a plain click hands an `http`, `https` or
  `mailto` address to the system, which is what shows a web page and what writes a mail. An address
  whose scheme would run something, or read a file the person did not mean to open — `javascript:`,
  `data:`, `file:`, a `#heading` of its own page — is painted as a link all the same and answers a
  click the way the words around it do,
  because a rendered file is words somebody wrote rather than a program. A label that wraps is
  clickable on every line it broke over, the blank end of a line still belongs to the paragraph, and
  a link inside a table's cell is a link too instead of markup shown as words.
- **A file of any size prints as the pages it would occupy on paper** (`verilume-cli print FILE`,
  `verilume --print`): a sheet named by `--paper A4|A3|A5|LETTER|LEGAL|TABLOID`, turned by
  `--landscape`, measured with `--margins MM` and `--font-size PT` — or with `--cols N` and
  `--rows N` said outright. What comes out is text with a form feed between the pages, which is
  the shape `lpr` and `enscript` have always been cut on and so goes straight into a queue, or
  with `--html` one file whose `@page` rule tells the browser where its own sheets end: the
  document carries the text's characters rather than a font's glyphs, which is what lets Chinese
  arrive as Chinese instead of boxes. `--numbers` prints the file's line numbers, `--no-wrap` cuts
  a line that runs past the edge instead of continuing it below, and `--header` / `--footer`
  answer `{file}`, `{page}`, `{pages}`, `{date}` and `{time}` on every page, a tab moving the
  words to the centre or the right edge where a band usually carries a name, a title and a number.
  The widths are the editor's own, so a page at 120 columns holds the text the window at 120
  columns shows, a Chinese character taking the two places it is drawn in. `--pages 3-9` prints a
  range, and a range the file does not reach closes with exit code 1 rather than printing silence.
  `--pdf` prints the sheet itself: the page is set in a real TrueType face — `--font PATH`, or the
  first installed one that has Chinese in it — and only the glyphs the file needed travel inside
  the document, so the pages read the same on a machine with no Chinese font and still give their
  text back to be copied and searched. The columns are counted from that face rather than from a
  terminal's 0.6 em, which is why a serif Roman holds fewer places across a sheet than a monospace
  one, and a sheet tighter than its font says so instead of crowding the letters unannounced.
- **The same sheet from a window** (**File → Print…**, **Ctrl+Alt+Shift+P**): the paper and its
  direction, the margins in millimetres and the type size in points, the line numbers and the
  wrapping, and the **Header** and **Footer** bands answering `{file}`, `{page}`, `{pages}`,
  `{date}` and `{time}` — the fields of the command as boxes, with how much of the document a page
  holds answered while they are being typed (`A4 portrait: 80 places across, 52 rows down`) rather
  than after the fact. **Write it as** chooses what the run makes: a PDF set in a real face, with
  **Font** naming one whose shapes the document needs (a Chinese file prints in a Chinese face or
  it prints boxes), a print-ready HTML file, or plain text with a form feed between the pages.
  **Send it to the default printer** is the sheet going to the queue as well — `lp` on macOS and
  wherever CUPS answers, `lpr` where it does not, the file type's own print verb on Windows — and
  because a queue can refuse a job the notice then names the file that was written rather than
  leaving a person to guess where the page went. Everything goes through a worker with the status
  bar's progress and Cancel, and a run that is cancelled leaves no file behind.
- **Verilume's own commands are tools another program can call** (`verilume-cli mcp`, `verilume
  --mcp`): the server side of the Model Context Protocol, revision `2026-07-28` with the older
  `initialize` handshake understood, over the process's standard input and output. The reason an
  editor of huge files wants this is specific — the file does not leave. An agent asked to say what
  is in a 4 GB log would otherwise have to be shown the log; here it asks `stats`, `gaps`, `filter`
  or `csv` and gets the few hundred bytes of what Verilume found, with the secrets in those bytes
  hidden the way the user's own **AI → AI settings** say, capped at 16K unless `--limit` says
  otherwise. The commands were already written, already named and already documented in one place,
  so this is a translation layer and it stays one: every tool, its parameters and their descriptions
  are read back out of the help text, which is what lets a command added next month be callable here
  without a second list to keep in step (and what makes the help drift visible to a test). It is
  stdio rather than a socket because whoever launched the process is already trusted, so there is no
  port to defend and no token to keep, and nothing listening once that program closes the pipe. Only
  the commands that read are offered: `replace`, `rename`, `repair`, `ledger`, `case`, `split`,
  `sqldump` and `ask` would change files or spend the user's credits, and a call that names one is
  told which and why. Of the rest, an output switch writes nothing unless the server runs with
  `--allow-write`, and then only to a name that is not there yet; a path given to a tool is taken
  from a `--root` folder; one that reaches past every root, or a link that leads out of one, is
  refused rather than run.
- **A Markdown file reads as the document it describes** (View → Markdown preview, Ctrl+Alt+P, and
  **View → Markdown preview beside the text**, Ctrl+Alt+M): the `#` and the `*` were always shown as
  they were written, which is what an editor is for and not what a reader wants. The blocks are found
  on a worker thread rather than in the frame, because a pane that paints a document has to know where
  its blocks begin before it paints any of them, and a file of any size should be open before its last
  line was looked at; the read streams, so the headings near the top are on screen while the tail is
  still being counted, and a file that outgrows a million blocks says so instead of pretending to be
  finished. The rendering hangs on the same byte the text view is scrolled to, which is the whole
  reason a split pair cannot drift apart: the source is drawn first, and the document beside it starts
  where that one did. A block's own characters are taken out of its words and hung in its indent — a
  heading without its hashes, a bullet painted as a bullet, a task's box as ☐ or ☑, an ordered item
  keeping the number that tells a reader which one they are on — so a click on a word means the byte
  that word starts at, and the fence that keeps its `#` is the one place those characters stay,
  because inside a fence they are the text. Two hundred lines are painted a frame whatever the file,
  a table's columns are measured on the words rather than glyph by glyph, and turning the view off and
  on again re-reads nothing, while an edit has its blocks counted again about half a second after the
  typing stops, so a keystroke in the middle of a word costs no pass over the file.
- **The bar reads the log's time too: a seam of silence, the band of a storm** (Search → Find
  time gaps…): the pass that lists where a log stopped writing now keeps their opposite as well,
  because a file where nothing happened for four minutes and a file where eleven things happened
  in two hundred milliseconds are the same kind of news, and both of them were invisible until
  someone opened a panel and read a list. A **burst** is ten or more lines that wear a
  timestamp, all of them within a second of the run's first: a stack trace under an event lies
  inside the storm's stretch of the file without being one of its events, a time that leaves the
  window or jumps back ends the run, since the thing that restarted is not the storm that was,
  and a hundred thousand bursts is the ceiling, named as such when a log runs out of it. Neither
  kind of time mark gets a lane of the scrollbar's own, because neither one is a place: the
  silence is a cold thread a pixel across the row its line stalled on, and a storm is a
  translucent band two pixels tall over every row its events cover, with the counted kinds — the
  matches, the kept lines — painted on top of them rather than beside. A hover says what that
  row measured, which is why the span of a silence reads `3 m 05.120 s` instead of the signed
  **Δ** the status bar uses, and a press near one of them goes to the line the scan found — the
  first line after the silence, the first event of the storm — but only after every point mark
  sharing that row has been asked, since a seam between two lines is not what a person means
  when they aim at the bar. The marks are the document's own, so the list can be closed and they
  stay; a second scan at a wider threshold takes back the seams it no longer finds while the
  storm keeps its band. Proving that last rule found a real defect: the bar decided which scan
  it was booking from the *address* of the results bundle, and the gaps panel frees the old
  bundle before it allocates the next, so the allocator handed the new scan the same address and
  the bar went on painting a dead scan's silence. Each scan now carries its own number and the
  bar keys on that; the search and filter bundles were safe only because they happen to keep the
  old one alive a moment longer, and they read the same way now. The two names are in all 9
  languages. Three library tests hold the burst itself — a storm against a calm stream, where a
  run ends, and the trace line that is covered but not counted — four more hold the bar's side
  (the seam's row, every row a band covers, the counts being the bar's own business, and a match
  keeping a press from a seam), one holds the span's reading, and a self-test step of five marks
  holds the live panel: the seam and band appearing, the band having no hole in it, where two
  presses land, a bookmark winning its own row back from a seam, both kinds surviving the list's
  closing, and a rescan at an hour taking the seam away. Listing a run shorter than ten lines
  turns the storm red; so does keeping a storm open across a clock that jumped back; painting
  only the band's first row, counting one line wherever it fell, and letting a band row answer
  no press each turn the band red; never booking the seam, forgetting how long the silence ran,
  and letting a seam write the row's own byte turn the seam red, the last of them because the
  seam would then steal the presses the match owns; swapping the order a press asks its marks
  turns the precedence test red; printing a span as a difference turns its test red; and the two
  rounds that leave the scan's identity out of the bar's key — the number, and the address that
  stood for it before — both leave a seam standing on the bar after the scan that made it was
  gone. The library counts 853 passed with 7 ignored, the binary 239, and the interface
  self-test 431 passed, none failed, 45 skipped.
- **Eight registers, so one field travels between files** (Edit → Registers…, Ctrl+Alt+V): the ring
  of copies remembers the last thirty texts and drops the oldest as the thirty-first arrives, which
  is the wrong shape for the work this product is for — carrying a header, an id, one column of a
  file open in one tab to a file open in another, an hour later. A register is a slot with a number
  on it that holds its text until it is put elsewhere: **Copy** takes the selection without touching
  the file, **Append** adds a second selection to what the slot already holds, which is how the two
  halves of one field are gathered before either is moved, **Cut** keeps the text and takes it out,
  **Swap** gives the slot the selection and writes the slot's former text over it, and **Paste**
  puts it back at the caret. A swap is one edit rather than a removal and an insertion, so one undo
  returns the line it moved; undoing does not empty the slot, because a register is not part of the
  file's own history. A cut into a read-only file is refused before the slot is written, since a
  slot holding a line the file still shows is a promise of a removal that never happened, and a
  selection longer than the ring's own 1 MB is refused by name rather than kept in halves. For the
  chosen slot the window shows the two halves of the exchange its **Swap** button offers, drawn by
  the same preview the line dialogs were given last round, so what it lists is what it changes. The
  slots are written into the settings file as `reg=<slot>=<text>` when **Keep across restarts** is
  ticked — a key an older Verilume reads as nothing at all, and a row for a slot this one has not is
  left out. The new text is in all 9 languages. Four unit tests hold the slot itself — one text per
  slot, the gather, the ceiling at each of its sides, a file's rows read back — and a self-test step
  of nine marks holds the live panel to it: the copy that costs no edit, the append across the file,
  what the swap preview lists, the cut, the one undo group, the undo that returns the text and keeps
  the slot, Enter at the caret, the read-only refusal, the ceiling, and the slots coming back
  through the settings file. Writing over rather than gathering turns the append red;
  dropping the cut leaves the line in the file; a swap that gives without taking leaves both texts
  standing; leaving the refusal to the write alone lets a read-only file's line into a slot anyway;
  cutting the ceiling lets a text over the limit into a slot, which is a unit test's failure rather
  than the panel's, since the panel reads the selection through the ring's own cap first; a dead
  arrow leaves the choice on the slot it was on; a dead Esc leaves the panel in the way; a paste
  that does not step out leaves the window open; and a builder that never writes the rows loses
  every slot at the next start. The library counts 850 passed with 7 ignored, the binary 235, and
  the interface self-test 430 passed, none failed, 45 skipped.

- **The compared panes mark the words that moved**: a changed line in a side-by-side comparison was
  bright from its first disagreement to its last, which is the whole of the phrase between two
  edits rather than the edits themselves. Where a pair of lines agrees on a word standing between
  their changes, each run of changed words is painted now — `quick` and `jumps` rather than the
  words that stay the same between them — because a reader with the red side beside the green one
  wants the word that moved. A line whose changes nothing parts keeps the band, since word by word
  it says no more than the band already said, and a line whose middle costs more than a frame is
  paid to line up keeps it too, so the square of a long line's words is never spent on a screen.
  The runs come from the engine behind `verilume-cli diff --words`, which answers a caller that must
  finish within a frame under a budget of 128 words either side of a pair's middle: prose, not a
  whole line of JSON. 1 engine test, 5 pane tests and a self-test step cover the budget as a
  product and not a length, the agreed word and the blank that is not one, the line ending no mark
  crosses, and the band a frame cannot afford.

- **The scroll bar answers a press aimed at one of its marks**: the rows a Find All, a filter, a
  bookmark or a compared difference paints on the bar of a text file are the only things on it worth
  aiming at, and until now a press went to the pixels under the pointer wherever those were. Within
  6 pixels of a mark the press goes to the mark, because between two of them a bar over a million
  lines is all filler; a mark the thumb hides does not pull a press out of the thumb, and a press
  beyond the window keeps the track's old answer of bringing the thumb's middle to the pointer. A
  drag still moves as far as the pointer moved, counted from where the thumb was taken, so a snap
  cannot eat a row of a huge file. A pointer come to rest near a mark is told what the row holds —
  how many of each of the four kinds fell there and the line the first of them sits on — in a bubble
  left of the track, which is where the drag's own `Ln` label is worn, so the bar says one thing at
  a time. The hex and table bars, which hold no marks of their own, are unchanged. The new text is
  in all 9 languages; 7 unit tests and a self-test step cover the window and its tie, the mark under
  the thumb, the row that counts the four kinds apart, the bar's own pixels, and a press that lands
  on a needle 120,001 lines into a file.

- **Replace keeps the case of the text it found** (the **Keep case** row beside the replacement box,
  the same ask in Replace in files and the pair list window, and `verilume-cli replace -k`): a
  replacement can wear the case of the match it answers instead of the case it was typed in, which
  is what a sweep that ignores case over `THE`, `The` and `the` needs to end with three shapes
  rather than one. The shape is read off the match — every letter up, every letter down, or the
  first up and the rest after it down — and a match with no letters in it, or with letters that do
  not agree, leaves the replacement as written, so a run over a column of ids is the run it always
  was. The case markers keep their say over the characters they spoke of and the shape only takes
  the characters nobody spoke of, which is what lets `\ldog` write `dOG` over `CAT` and `dog` over
  `Cat`. Both write paths read the case out of the document rather than the match alone, so a run
  small enough to stay an undoable edit and a run streamed past the limit to disk give the same
  file, in UTF-16 and GBK included. The 4 new texts are in all 9 languages; 8 engine tests, a
  command line test and a self-test step cover the three shapes, the alphabet's own rule, the
  markers, the pair list, both write paths, and the option's absence.

- **Replace with a list of pairs** (Search → Replace with a list of pairs…): the list
  `verilume-cli replace --pairs` takes, typed into a window instead of into a file — a pair a line,
  what to find and what to write apart by a tab (which is how two columns come out of a
  spreadsheet) or by `=>`, with `#` notes and empty lines left out so a list can be headed. All of
  the lines are searched in one pass over the document rather than a pass each, two lines reaching
  the same byte are settled by the order they were written in, and a line of a plain list finds the
  text it was typed as, brackets and `+` included. The list is read again as it is edited, so the
  line that has no separator between its two halves is named before anything is asked of the
  document. *Count the matches* walks the file on a worker with *Stop* beside it; *Replace all*
  writes the way Replace All writes — one undoable edit up to 50,000 replacements, the atomic
  on-disk rewrite beyond that — so Ctrl+Z takes the whole list back at once. The 12 new texts are
  in all 9 languages, and a self-test step covers the reading of a mixed list, the count, the
  escaping of a plain line, the group reference of a pattern line, the undo of both writes, and the
  refusal of a list whose line does not read.
- **File → Save options → Replacements kept undoable**: the 50,000 that decides whether a Replace
  All, a list of pairs or a Delete lines stays an undoable edit in memory or goes down the disk
  path is a setting now, taken between 1,000 and 1,000,000, kept in `state.txt` and carried with the
  exported settings. Lower it on a machine that is short of memory; raise it to keep a large
  correction undoable. A run answers with the number it was measured against rather than the setting
  as it stands when the answer arrives, so changing it while a write is on a worker cannot make the
  confirm window report a limit that was never used. The block mark of Ctrl+F2 keeps its own bound,
  which is the cost of walking a selection and holding a mark a line rather than the cost of an
  undo step.
- **The long menus are sorted into groups** (#41, the File and View menus of the bar): the rows that
  belong to one job belong behind one door, which is what EmEditor and UltraEdit do with a menu too
  long to read at a glance. File gained *Open in another way*, *Save options*, *Export*,
  *Comparison*, *Convert data* and *File in the system*; View gained *Marks*, *View mode*, *Window*,
  *Follow file*, *Toolbars*, *Text size* and *Appearance*. A door keeps the submenus it already held
  inside it, so a path reads `File → Save options → Line endings on save` now. In a 560 px window
  File opens 24 rows and View 15, every one of them under the bar and inside the window, where the
  ungrouped File menu began at a row drawn over the bar and ran to y 1,165. The 13 names are in all
  9 languages, and the "File → …" and "View → …" paths of FEATURES.md, USAGE.md, README.md and the
  entries below follow the items to their new places. Nothing else moved: the commands, their
  shortcuts, the palette and the state each row shows are as they were, since the keymap is global
  and does not care which row an item hangs under — only `menu_bar` changed. The performance overlay
  (F12) left View for Help, the menu a diagnostic belongs to. A step of the self-test walks both
  menus to a door and the door behind it, and fails on a row drawn over the bar, past the bottom or
  past the edge.
- **The words that moved** (`verilume-cli diff A B --words`, or `--word-diff`): a changed line is
  written as one line with the words that came and went inside it marked, `The [-quick-]{+slow+}
  brown fox`, because a line diff of a file whose lines are paragraphs can say only that a line
  changed, and a 4,000-word line all of it did. A word is a run of letters, digits and underscores,
  a run of blanks, or one character of anything else — which is also how a script written with no
  space between its words is read, so a Chinese line changes one character at a time rather than
  the sentence. The lines of a hunk are paired from its start and the longer side keeps its extra
  lines as a change of their own, so no mark ever crosses a break and the body still holds one line
  per line; a side that ends in mid-line, where the plain form has the note to give, and a hunk
  past a megabyte, which is more than a mark is worth holding, fall back to the plain `-` and `+`.
  A pair with more than 512 words left after the words it agrees on at either end are set aside is
  marked as one change rather than lined up word by word, since the square of both is the price of
  lining them up. Only the hunk being marked is in memory at a time, which is what the streaming
  diff was for.
- **Where the matches crowd** (the vertical scrollbar): the Find All and filter lanes of the
  scrollbar marks count what falls in each pixel and are shaded by it, so the bar is a histogram of
  the hits rather than a set of lit rows. One log answers `timeout` nine hundred times in a stretch
  the size of a line and once in each of nine other places; on the old bar those ten pixels wore the
  same yellow, and a search that hits everywhere painted a 50 GB file one color from end to end. The
  count is read on the scale of how many times it is, not of what it adds up to, so a thousand
  matches in a pixel is not ten times a hundred; the fullest row of a lane takes the color whole
  whatever the search found in all, and a row of one match keeps a third of it, which is what lets
  the lone hit be seen beside the crowd. Bookmarks and the differences of File → Comparison → Compare with… mark
  places rather than counts, so their lanes are painted as they were, and the count costs one
  addition on the walk of the results the bar already made.
- **The view kept on the bar** (the vertical scrollbar): the marks are painted over the thumb, which
  is the one thing the bar then says nothing about — where you are — so the thumb's span is
  drawn back as a line over them, in the page's own background color. The bar paints nothing in
  that color, which is why the line holds against the marks it crosses and against the fill it
  lies on, and against the rows a search barely lit, which are the track showing through. A file
  that fits the window fills the bar with its thumb and has no span left to show, so no line is
  drawn there.
- **Case in the replacement** (the find bar's Replace field, Replace in files, Replace in this
  column, and `replace` with `-E`): `\u` and `\l` put the next character written into upper or
  lower case, and `\U` and `\L` carry that to the `\E` which stops them, so `(\w+) (\w+)` with
  `$2 \u$1` turns a column of `first last` into `Last First` without a second search — the
  markers EmEditor, TextPad and UltraEdit give a replacement and this one did not, which is the
  difference between mending names where they stand and copying a column out to fix it and back.
  A reference runs to the longest string of letters, digits and underscores after the `$`, so a
  letter you meant as text belongs to the group's name until `${1}` ends it, and a group that did
  not take part writes nothing, which leaves a marker waiting for the next character instead of
  spending it. A replacement with no marker in it is built exactly as it was, and one whose
  markers hold no reference still costs one encoding for the whole run. Only a regex search reads
  them: asked of a plain-text search, `\u` and its kin stand for the text they were typed as, so a
  replacement of `C:\Users` writes the folder and not `C:SERS`.
- **A list of pairs at once** (`verilume-cli replace --pairs LIST FILE`, and the same list over a
  folder with `-r DIR --in-place`): each line of `LIST` is a pair — the text to find and the text to
  write, apart by a tab or by `=>`, with `#` for a note and an empty line for a gap — and all of
  them are searched in one pass, so a file of a million lines is read and written once rather than
  once per pair. This is what a bulk correction of a text a program wrote wants: a transcript whose
  names were misheard, a term a project renamed, the punctuation a converter dropped. Where two
  lines reach for the same place the earlier line of the list answers it, the way a person working
  down the list means it, and the text the file holds is what a match no line can write comes back
  as, so a list cannot silently delete what it did not claim. With `-E` each line is a pattern whose
  own groups its writing names with `$1`, while a plain line writes `$1` and `\u` as the text they
  were typed as; `-w` bounds every line as a word and `-i` folds the case of all of them. The list
  is read as any file here is read, so a list saved by Notepad brings its Chinese whole. A dialog
  that takes one pair at a time makes a person run the list by hand, once per pair, and cannot show
  the whole correction as one file someone else can read before it is applied.
- **Prefix and suffix on the lines** (**Edit → Text**, the right-click menu's Sort lines group):
  the text you type is written at the start and the end of the lines of the selection, or of the
  whole document, on every *nth* of them from the line you name — EditPad Pro's Block ▸
  Prefix/Suffix and the string UltraEdit inserts every nth line, which is how a column of words
  becomes `"word",` fields and a flat listing gains its indent. A backslash before `n`, `r` or `t`
  writes the break or the tab it names, so a separator line can be put between the records too, and
  a backslash before anything else is kept, so a path stays a path. Twelve lines are previewed
  before and after as the fields are typed, and the write lands as one undo step. Past the 64 MB
  that is held at once the dialog asks first and dresses the lines on disk, through a new file that
  atomically replaces this one, as a sort of the same size does.
- **Line counts kept between runs**: a file of 8 MB or more that was opened once opens again with
  exact line numbers, an exact Go to Line and an exact status bar total before its first block is
  counted, because the count of newlines per 64 KB is remembered in the settings folder under the
  file. EmEditor's advertised reopen of a 48 GB file in a fiftieth of a second is the same trick,
  and it comes with the same promise kept here: the saved count is refused the moment the file's
  witness says its bytes moved, its length changed, or the text is read by another rule for lines
  — a refused count costs a count, never a wrong number. **File → Save options → Remember line counts of big
  files** turns the habit off and empties the folder; a hundred files' worth is the most it holds,
  oldest first out. Counts and a fingerprint live there, no text ever does.
- **Merge lines** (**Edit → Text → Sort lines**, the right-click menu's same group): the whole
  text becomes one line with a single space standing where every break was, Notepad++'s and
  UltraEdit's remedy for the paragraph a PDF paste broke every 80 characters. Blank lines
  contribute their nothing between the spaces like anywhere else, so only the breaks change.
  It streams window by window, so a file of any size merges the same way it does in a
  selection, and `transform --op merge` says the same in the shell.
- **Count words…** (**Edit → Text → Sort lines**, the right-click menu's same group): the
  document's words — runs of letters and digits that may carry an apostrophe, a hyphen or a
  comma between digits inside, so `don't`, `state-of-the-art` and `10,000` are one word each
  the way a word processor counts — are written out one to a line and handed to the very
  engine that counts duplicate lines, which answers a table of each word with its count, most
  frequent first, for a document of any size. Case is folded: `And` and `and` are one word.
  `verilume-cli words FILE` gives the same listing in the shell, `count` tab `word` per line.
- **Sort lines short → long and long → short** (**Edit → Text → Sort lines**, the right-click
  menu's same group): the fewest characters first, or the most — the length key of EmEditor's
  sort dialog and the most installed of VS Code's sort extensions, for the text whose
  sentences want ordering by size and the path listing that buries its deepest lines.
  Length counts characters, so a line of Chinese stands at its spoken size and not at three
  times it, and lines of one length settle between themselves on their text. That comparison
  is the sorting engine's own, so a selection ordered in the window and a file too big for
  memory, ordered through temporary runs on disk, give the very same lines the very same
  order.
- **Toggle case** (**Edit → Text → Convert the selection → Toggle case**, the right-click
  menu's same row, and `verilume-cli transform --op toggle` on a file): upper letters fall and
  lower ones climb, letter by letter — UltraEdit's Convert inverse, for the shouty line and
  the heading that lost its caps, with the whole document taken when nothing is selected the
  way UPPERCASE takes it. For ordinary text the swap is its own inverse, so the row is safe
  to hit twice; `ß` is the one letter that grows on the way up and shrinks back on the way
  down. The op streams window by window like the other case changes, and a self-test step
  runs it over a file and takes it back with one undo.
- **Remove blank lines** (**Edit → Text → Sort lines → Remove blank lines**, the right-click
  menu's same group, and `verilume-cli transform --op noblanks` on a file): the lines that
  carry nothing — or only spaces and tabs — go out in one pass, which is UltraEdit's Delete
  Blank Lines and the sweep EmEditor offers for what a pasted diff leaves behind. The file's
  own break survives and a real line's indentation is never touched; above 64 MB the sweep
  streams window by window, cutting only at line ends so no half a blank line is ever
  judged. Library assertions cover the spaces-only line, the all-blank document and CRLF, a
  window test proves the piecewise answer matches the in-memory one byte for byte, and a
  self-test step runs the op over a file and takes it back with one undo.
- **Renumber lines 1, 2, 3…** (**Edit → Text → Sort lines → Renumber lines 1, 2, 3…**, the
  right-click menu's same group, and `verilume-cli transform --op numbers` on a file): the
  increment the column editors of EmEditor and UltraEdit offer, as a text op — each line's
  first number is written as a series rising from the first line's own, so the list whose
  lines all still read `task 1` comes out `task 1`, `task 2`, `task 3` with the rest of each
  line untouched. A number the list padded with zeroes keeps the width it was written with;
  lines without a number and numbers too long to count are passed over without stopping the
  series. The counting carries across the streaming windows, so a file of any size is
  renumbered piece by piece rather than refused for being big. Library assertions cover the
  series, the padding, the skips and CRLF, a window test proves the piecewise answer is
  byte-identical to the in-memory one, and a self-test step runs the op over a file and
  takes it back with one undo.
- **Capitalise words** (**Edit → Text → Capitalise words**, *Convert the selection* on the
  right-click menu, and `verilume-cli transform --op title` on a file): the title casing
  Multi-Rename already applies to names — each word's first letter upper, the rest lower —
  run over the selection or the whole document through the same streaming worker as
  UPPERCASE and lowercase, which is where UltraEdit and EmEditor keep theirs beside the two
  case changes. One word rule for names and text means the same string comes out the same
  either way. Two library assertions cover the ASCII and the `ß` fixtures, and a self-test
  step runs the op over a file and takes it back with one undo.
- **Hash of selection** (**Edit → Hash of selection…**): the SHA-2 digests of the selected
  bytes — SHA-224 through SHA-512 in lowercase hex, each on its own line with its own copy
  button, which is the pair to the moment someone reads a checksum out and the digits have to
  be compared without a terminal round trip to `shasum`. EmEditor keeps the conversions under
  Convert and UltraEdit under Advanced; here the numbers are taken when the dialog opens, so
  the text can go on changing underneath while they are being looked at. A selection past
  256 MB is refused with a line pointing at File → Properties…, where the whole file's
  SHA-256 belongs to a background job rather than to the UI thread, and MD5 and SHA-1 are
  deliberately absent: their collisions are already built, and a dialog that offers them as
  integrity proof makes that mistake easy. A self-test step hashes the FIPS 180-4 message
  `abc`, checks all four digests against values computed apart from the panel, refuses an
  empty selection with the banner, and shows that closing forgets the numbers. Whole files
  go headless as `verilume-cli hash FILE... [--algo sha256|all]`, printing what shasum
  prints, streamed so no file size asks more than a megabyte of memory.
- **Insert line above / below** (**Edit → Insert line above / Insert line below**,
  **Ctrl+Shift+Enter / Ctrl+Enter**): an empty line opened beside the one the caret stands on,
  carrying that line's own leading spaces and tabs — the VS Code pair, because writing one's way
  down an indented block is where a hand-built blank line is needed most, and retyping the indent
  each time is what the copy is for. The caret is left on the new line, right past the indent, so
  typing lands there at once; above and below take the same shape, and one press is one undo step
  that also takes the caret back. A file whose last line has no break keeps its bareness: the line
  below it borrows no break from nowhere, so the break that separates them is written first and
  the new line ends the file bare the way the old one did, on the file's own break width, CRLF or
  UTF-16 alike. Ctrl+Enter was free of any claim — the text view's own Enter never sees a
  shortcut the dispatcher has already consumed — so the pair sits under the hands the editors
  this comes from use. A self-test step opens a three-line fixture whose middle line is indented
  and whose last is bare, runs below between lines and above with the indent copied and the caret
  counted on the new line, runs below off the bare last line to show the break going before the
  indent at the end of the file, and undoes each run back to the fixture.
- **Reopen closed tab** (**File → Reopen closed tab**, **Alt+Shift+T**): every tab closed by its ×,
  by Ctrl+W or from the tab bar leaves its file on a thirty-deep stack, and the command takes the
  tabs back newest-first — the browser's safety net, because a mistabbed close is a moment's slip
  and not an errand back through the Open dialog. Untitled buffers, folders and unpacked archive
  copies are not put on the stack, since there is nothing on disk to take back; a path that has
  since been deleted or renamed, or that stands open again, is dropped while looking, so the key
  never strands on a file that is gone, and an emptied stack says so in the banner rather than
  silently doing nothing. Ctrl+Shift+T was already Go to time, so the reopen takes the Alt hand
  too. A self-test step closes two of three open tabs and takes them back in reverse order with
  their bytes, deletes one file and closes its tab to show the dead path is skipped and its entry
  consumed, and closes-then-reopens a third by hand to show an already-open path is stepped over.
- **Move line up / down** (**Edit → Move line up / Move line down**, **Alt+↑ / Alt+↓**): the line
  under the caret, or every whole line a selection or column block touches, swaps places with its
  neighbour above or below in one keystroke — the reordering key that VS Code, EmEditor and
  UltraEdit's *move line* all put under the hand, because retyping a line to move it is how a
  transposition gets introduced. The swap is whole lines either way, so a caret in the middle of a
  line moves all of it, and the selection or caret travels with the text it stood in, at the same
  place inside it, which keeps a second press moving the same lines again — a line walked up the
  file is a key held down, not a dance of reselecting. One press is one undo step, so walking a
  line three places over and changing one's mind is one Ctrl+Z, and the undo takes the caret back
  to where the press started. The first and last line of the file pass over silently when there is
  nothing on the other side. A file whose last line has no break keeps that bareness where it
  belongs: moving the last line up hands the break it borrows to the line that takes its place at
  the end, so the swap writes neither a missing break nor a phantom one at the end of the file,
  and CRLF files and UTF-16 files swap on their own break widths. A self-test step moves the bare
  last line up and back, asks for both pass-overs at the ends of the file, moves a middle line
  down past the bare one, and moves three lines at once with the selection spanning them, checking
  the text, the caret, and the one-group undo of every swap.
- **Find in open tabs** (**Search → Find in open tabs**, and the **Open tabs only** tick in the
  Find in Files dialog): a sweep over the files already open rather than over a folder, which is
  what UltraEdit's *Find in all open files* and EmEditor's *Find in All Documents* are for — the
  answer to "the bug is in one of these nine files I have on screen" without naming a directory
  or trusting that no third window is still listed in it. The scope rides the same worker as the
  folder walk: one hit list, one double-click to jump, one replace path afterwards, and the same
  match options, because a search that answers differently by scope is two searches pretending to
  be one. Untitled tabs, one-off converter previews and tabs still loading or mid-save are outside
  the sweep — the search needs the bytes on disk to name its results by, which is also what makes
  an untitled buffer's text findable through the panel on its own tab — and a dialog opened with
  nothing to sweep says so instead of returning an empty list that reads as "no matches". While the
  tick stands, the folder fields go dim, so a kept pattern cannot silently search a directory the
  person meant to abandon; clearing the tick restores the walk with the pattern and the files
  untouched. A self-test step opens two fixtures carrying the needle beside a third that stands
  closed, proves the ticked sweep names only the open pair with their line numbers while counting
  every tab that was on screen, then unticks and shows the closed file rejoining the results — and
  the mutants confirm the seam both ways: an always-open sweep loses the closed file, a sweep that
  ignores the scope lists the folder instead.
- **Smart order for the digits inside the text** (`verilume-cli sort --natural`, and the **Smart
  order, 1.2.9 before 1.2.10** tick in Sort by column…): a byte order puts `v1.10.0` among the
  `v1.2.` lines because `1` is the smaller first digit, which is the one ordering nobody reads a
  version listing by — folders, EmEditor's smart sort and every release page order names with their
  digit runs taken as the numbers they are written with, and now the sorting engine does too.
  `part-2` stands before `part-10`, `v1.2.9` before `v1.2.10`, and the plain spelling of one number
  before the padded one (`1` before `01`), with everything that is not a digit run keeping its
  ordinary order — case folding still belongs to **Match case** alone. The reading reaches the named
  column exactly as it reaches the whole line, and a unique run drops and keeps by the same answer
  its ordering gave, because both ask the engine's one `key_order` rather than two readings of the
  text; equal fields still fall back to the whole line and lines without the field still stand at
  the end. The dialog's preview answers under the tick before Apply, so the order on the screen is
  again the order the write makes, and the big-file path carries it through the temporary runs with
  no new rule anywhere. A unit test orders a version fixture through runs of every size, in memory,
  reversed and under a named column, pins the padded spelling behind the plain one where the text
  after the number would say otherwise, and asks a unique run to drop the twice-written value while
  both spellings of a padded one stand; the command's own test covers `--natural` with and without
  `-k`, and a self-test step reads the dialog both unticked and ticked, checks the preview against
  the byte order it turns over, and takes the whole thing back with one Ctrl+Z.
- **Replace all in every tab** (**Search → Replace all in every tab**, and the **Every tab** button
  beside the panel's Replace All): Replace All asked of every open tab at once, which is the sweep
  UltraEdit's *Replace in all open documents* and EmEditor's replace across all views make for a batch
  of files opened to fix one mistake shared between them — clicking into each tab to run Replace All is
  a round of clicks per file, and a tab quietly missed is a wrong file shipped. The sweep takes the
  panel's query and replacement and asks them of the tabs that accept edits: a read-only tab, one still
  loading, or one mid-save is passed over rather than waited on, the way the macro played on every tab
  passes them over. Each tab gets its own worker and its own undo step, so Ctrl+Z on a tab takes that
  tab's replacement back and leaves its neighbours replaced. A pattern that will not compile is refused
  before a single worker starts, because a run that found on the third tab it could not read the
  pattern would leave the first two changed. A tab whose matches are more than the undo stack will hold
  goes on to the same on-disk path its own Replace All would have taken, and counts as answered in the
  tally. The closing notice separates the matches from the tabs that held them and says where the undo
  stands ("Replaced 12 matches on 3 tabs (Ctrl+Z on each tab takes its part back)"); when no tab held a
  match that is a status line rather than a notice. The command carries no default key, and it is left
  out of what a macro can record, because a sweep over every tab is not a step to capture by surprise.
  The self-test step opens three tabs, makes the last read-only, and reads the sweep four ways: the
  summary counts four matches on two tabs while the read-only tab is holding a fifth `foo` the sweep
  must not see, both edited tabs come out as the template promised, the read-only tab keeps its bytes,
  and one Ctrl+Z takes exactly its own tab back — with the expected numbers counted over whatever tabs
  the steps before it left open, so the sweep stays honest about its real denominator.
- **One line per value** (`sort -u -k FIELD`, and the **Drop lines repeating the column's value**
  tick in Sort by column…): with a column named, `unique` reads a line by that field rather than by
  its bytes, which is the pass that wants one line per customer id out of a month of orders — the
  first line of each value in the run's order stands and the repeats drop. The field's own rules are
  the ones asked for the order, so two spellings of one value are one value under `-i` and two with
  **Match case**, and `1` and `1.0` are the same size but not the same text; a numeric field's
  repeats collapse even when the lines around them differ. Two lines the field was never found in
  never absorb each other, the same refusal the ordering makes: the lines that answer no question
  are kept rather than merged into an arbitrary one of themselves. In the window the checkbox feeds
  the same preview it already drew, so the lines about to drop are gone from the right column before
  Apply, and a whole document over the in-memory cap goes through the temporary runs with the drop
  on, asked in the same question. Without a column `-u` stays what it always was, repeated identical
  lines kept once. The answer is decided in the sorting engine (`same_key`, shared with
  `compare`), and a unit test sorts a fixture through runs of one line each as well as in memory
  under the case and numbers settings and requires one answer; the command's own test covers `-u -k`
  with and without `-i`. The self-test step's fixture gained a second line of size `9`, and the
  step now checks that the dialog's unique preview and the written file drop exactly that one line
  and that one Ctrl+Z returns the whole six.
- **Sort by column in the window** (**Edit → Text → Sort by column…**): the same column rule the
  command line learned, asked of a selection or the whole document through a dialog, which is what
  the column sorts of EmEditor and UltraEdit are — a listing of `name,size,day` ordered by the size
  column comes out 1, 9, 10 rather than 10, 9, `name`, because a byte order reads `1` before `9`
  and the header before both. The dialog asks for the column counted from 1 and the separator,
  offered as buttons for the machine-written ones (`,`, `;`, a tab, `|`, a space, the last two shown
  as ⇥ and ␣ so they are not two blanks of different widths) with a field for one of somebody's own;
  **Numbers in the column** reads the field for a number, **Match case** decides whether A and a are
  one letter, and **Reverse the order** turns the run around. A preview of the first twelve lines,
  before and after side by side, answers under the current settings, so the order on the screen is
  the order the edit will write, and the edit itself is one undo step. Lines whose field is missing
  stand at the end in both directions and equal fields are settled by the whole line, because
  ordering a log by its level column and letting the machine decide the ties differently on two runs
  is how a comparison stops meaning anything. A whole document of a saved file over the in-memory
  cap is not refused but sorted through temporary runs on disk behind the same question the
  whole-line sorts ask, with the same optional `.bak`; a *selection* that big is refused, since the
  merge has no answer for a block cut out of the middle of a file. The order is decided in one place
  — the sorting engine's own comparison, reached from the text through `compare_lines` — so the
  preview, the in-memory edit and the on-disk runs cannot answer three different ways, and a unit
  test sorts a fixture both in memory and through runs of one line each under seven settings and
  requires the two to agree. A self-test step opens the dialog, reads the preview for the second
  column with numbers on, applies it, checks the text is what the preview promised, takes it back
  with one Ctrl+Z, reverses and applies again, undoes, and shows that typing a separator sets the
  column separator without the text moving. It has no key of its own: it is a dialog, and dialogs are
  outside the recorded macros for the same reason the rename dialogs are.
- **A sort that reads one column** (`verilume-cli sort -k FIELD [-t SEP]`): the lines of a log, a
  `df`-style listing or a comma file are ordered by the field that matters rather than by their first
  byte, which is what `sort -k` has always meant and what the whole-line sort cannot answer — a column
  of sizes comes out 10, 2, 33 because the names lead. Fields count from 1 and are cut at `-t SEP` (one
  character, `tab` for a tab), or at runs of blanks when no separator is given, so an aligned listing
  sorts the way it looks; `-n` reads the column for a number, `-r` and `-i` keep their meaning, and
  equal fields fall back to the line as a whole so that rerunning the command answers the same way. A
  line the column was never found in stands at the end whichever way the run goes, the same answer a
  numeric sort gives a line without a number, because putting the lines that answer no question at the
  top is how a triage list gets read wrong. The rule is read through temporary runs as every other sort
  is, so the column order of a file that does not fit in memory is the same order. A unit test takes a
  comma column, the same column read for numbers, an aligned listing, a line with no such column and a
  batch merged from runs of one line each; the command's own test covers the flags, `-k 0`, a separator
  with nothing in it and a `-t` given on its own.
- **The batch that went wrong goes back** (**File → File in the system → Undo the last rename**): the names a run of Rename
  files… wrote are remembered with the name each file stood under before, and this command walks them
  back in the reverse order, so a file inside a folder the batch renamed comes out of it before the
  folder does, with the tabs and the folder view carried the way the run carried them. The question the
  command answers arrives after the batch, when the window is closed and the list has moved on, which is
  why the memory of the run is kept outside the window. The batch comes back whole or not at all: a name
  that moved on its own meanwhile, or one something else has claimed, is refused before the folder is
  touched and named in the message, because renaming over what stands there is a second way to lose a
  name and the person is not looking at the folder yet. A run that stopped partway is undoable up to
  where it stopped, and a refusal keeps the batch on the list so the way can be cleared and the same undo
  tried again. It is not folded into Ctrl+Z and has no key of its own: a document undo cannot reach the
  names a folder holds, and a stray keystroke that returned half of a large batch is worse than none that
  returned any. UltraEdit, Notepad++ and Directory Opus offer no undo for a batch rename at all, which is
  why their dialogs lean so hard on the preview. A self-test step writes a batch over a folder and a file
  inside it, brings the whole of it back with the tab, asks for the undo a second time and is told there
  is nothing to bring back, then moves one of the written names aside by hand and finds the batch refused
  with that file named and the rest of it standing as the run left it.
- **One file out of the batch** (**File → File in the system → Rename files…**): every row of the preview carries a tick
  beside the name, and taking it off that row leaves the file under the name it has while the rest of
  the run goes ahead. This is how the rename dialogs of Bulk Rename Utility and Directory Opus correct
  a batch, and it answers the case the preview exists for: two thousand names are right and three are
  not, and until now the choice was to fix the three by hand after the run or to throw the run away. A
  tick is held by the name the file has rather than by its place in the list, so editing the rule and
  watching the rows reorder does not move a tick onto another file, and a tick that stands on a name the
  new rule leaves alone costs the batch nothing. Files stay ticked out across the run itself: a folder
  the batch renamed moves the file inside it, and the tick goes with it, so the next pass of the same
  rule does not rename what was left out on purpose. The line under the buttons counts the hand-picked
  omissions beside the ones the folder refuses, and says plainly when the ticks have emptied the run.
  A dimmed row still shows the name the rule would have given it, so a file can be put back with a
  second click rather than from memory. Two unit tests take a file out of the run and put it back, and
  a self-test step ticks a file and a file inside a folder the run renames, checks the order the run
  takes and the count it says, writes the rest, and finds both ticks still standing afterwards.
- **The bookmarks as lines** (**Edit → Bookmarks → Copy bookmarked lines**, **Extract bookmarked
  lines to a new document**, **Delete bookmarked lines**, **Delete lines without a bookmark**): the
  marked lines themselves, which is what the marks are put on a log for. The copy is the shortlist of
  an incident on the clipboard in the order the file has it, each line with the break it arrived with,
  so it goes into a ticket without a rewrite; the extract is EmEditor's extract command, for the case
  where the marked lines are the work and the file is to stay as it was; the two deletes cut the same
  file the other way round, and each cut is one batch, so a single Ctrl+Z brings the file back whole.
  The marks and their notes move onto the lines that stay, so a kept shortlist arrives with what was
  written about it. Only the marked lines are read, so a command on a 400 MB log costs its bookmarks and
  not its size; lines whose bytes are not valid in the document's own encoding are refused rather than
  sent on changed, a file that takes no edits is refused before anything is cut, and a file with no
  marks says so instead of doing nothing. **Ctrl+F2 over a selection now marks every line it touches**,
  as the same key does in UltraEdit and EmEditor, because the lines of interest come in runs; with
  nothing selected it marks the caret's line as it did, and a click on the gutter marks the one line as
  it did. A self-test step marks a block, copies its lines, cuts them, cuts the other way round,
  extracts them into a tab of their own and takes each cut back with one undo, and is refused with no
  marks and on a read-only file.
- **Insert date/time** (**Ctrl+Shift+M**, or **Edit → Insert date/time…**): the machine's clock written
  into the text in the shape the person asks for, which is what the date menu of Notepad++, *Insert
  Current Date/Time* of UltraEdit and the insert-date command of EmEditor are for. The shape is given in
  the codes of `strftime`, so a format that writes the right string in `date +…` writes it here, and the
  dialog shows what the format in its field stands for as a sample that moves while the dialog stands
  open. Six ready formats are offered as the strings they produce rather than as names, because the shape
  a person recognises is easier to pick than the standard it comes from; **UTC** stamps the clock logs are
  kept in instead of the zone this machine sits in, and a code outside the list stands for itself, so a
  format holding `100%` writes `100%` rather than eating the percent. The text goes over the selection or
  at the caret as one undo step, so one Ctrl+Z takes it back and leaves the line as it was, and nothing is
  written where text cannot be written — the button says so instead of doing nothing. **Every line the
  selection touches** turns the write into the batch a person wants when they have selected the lines they
  looked at, which is the shape the column of EmEditor and the rectangular paste of UltraEdit serve: the
  clock is put at the start or the end of each line the selection spans, in one undo step for the whole
  block, and can leave the lines with nothing but spaces on them as they are so a stamped log keeps the
  gaps it was written with; each line keeps the break it arrived with, so a file holding the CRLF of one
  machine and the LF of another comes out holding both. A block too large to hold is refused with the cap
  named, lines whose bytes are
  not valid in the document's own encoding are refused rather than quietly rewritten, and a selection
  whose every line is empty is refused with the dialog left standing. The zone behind a
  local stamp is read from the system's own breaking of that instant into civil parts, so a zone half an
  hour east of UTC and a date inside daylight saving both come out as the machine has them without a time
  zone database riding along in the program; the format written last is kept with the other settings. A
  self-test step opens the dialog, inserts over a selection, at the caret and in UTC, stamps a block at
  its line starts and ends, skips the blank line inside it, is refused on the block of only blanks, and
  takes each of those back with one undo.
- **Word completion** (**Ctrl+Space**, or **Edit → Complete word**): the rest of the word at the caret,
  taken from the words the file already holds, which is what the *Complete Word* of UltraEdit and the
  word completion of EmEditor are for — the one completion a plain text editor can offer without a
  language server. The list is the distinct words of the first 16 MB of the file, the most used first and
  words of the same count by name, capped at twenty thousand of them, and a run longer than 64 characters
  — a digit string, a hash — is taken for data rather than a word. It is read on a worker off a snapshot
  of the buffer, because a completion asked for in a 400 MB log must not cost the frame that asked for
  it, and once per version of the document: the letters typed while the popup stands narrow the list
  rather than reading the file again, and the word being typed is read off the buffer at the caret, which
  is a row of text and not a scan. The popup hangs under the caret where an input method's window hangs,
  **↑ ↓** move the choice, **Tab**, **Enter** or a click takes it, and **Esc** leaves the word as it was
  typed; a file with nothing more to offer for the letters says so rather than standing empty. Only the
  letters the word is missing are written, as one undo step of its own, so one Ctrl+Z takes the completion
  back and leaves the letters the person typed standing. The popup holds its keys before the editor reads
  the frame, which is why Tab completes a word instead of typing a tab and a newline.
- **Keyboard macros** (**F9** to record, **F10** to play, or **Edit → Macros**): the text commands
  run while the recorder is on are gathered as one macro — the operations of Edit → Text, Select
  all, Duplicate line, Delete line, Toggle comment, Add next occurrence — and played back as many
  times as the submenu counts, up to a thousand, which is what the function key of UltraEdit and
  EmEditor is for. Nothing else is gathered: a macro that reopened a dialog would stop at it and
  wait for an answer nobody means to give it. A play runs its steps one at a time, each after the
  answer before it came back, because a text operation is done on a worker and steps sent in the
  same frame would all be answered against the text as it stood when they were sent — the document
  would take the first of them and refuse the rest as stale, so a macro of two plays would have
  changed the file once. One Ctrl+Z takes a whole run back, the way it takes a batch replace back,
  and a play that finds the document read-only partway through stops rather than refusing the steps
  it has left. **Save macro** keeps the steps under a name; the kept macros are listed under it,
  each with its steps in the hover text, and play once, are replaced by their name and forgotten
  with `×`. They are kept with the session and ride along in the portable settings, and a step an
  older version does not know is dropped when they are read back, so the file still plays the rest.
  A kept macro can wear a key of its own: **Bind a key** in its row, or the row of it under
  **Help → Keyboard shortcuts**, takes the next key pressed — a function key, or a key with Ctrl or
  Alt, because a bare letter or Shift+A is what a person types rather than what a macro is called
  with. The key gives way to the macro the way it gives way to another command, with a message
  naming what lost it, `Backspace` at the prompt leaves the macro unbound, and the key goes with the
  macro when it is deleted; the bindings are kept with the macros in the settings file.
  **Play on every tab** runs the recorded steps on each tab that takes edits, in the order of the tab
  bar, and returns to the tab the person was on: the same cleanup on this log file, the next one and
  the one after it, without clicking through them. The count of plays is per tab, and each tab's run
  is one undo step of its own, so Ctrl+Z on a tab takes that tab's run back and leaves the others
  alone. A tab that cannot take the run — closed, read-only, opened as hex, or still loading — is
  passed over rather than waited on, and the message at the end says how many tabs took it.
- **Sorting of the side bar's file tree** (the arrows button above it, next to the collapse one):
  by name, kind, size or date, with reverse order. Folders stay above files, names keep their
  natural order inside a group (`2.txt` before `10.txt`), and the choice is kept with the session.
  A folder listed once is ordered again in the same frame when it is small and re-read in the
  background when it is not, so the rows never disappear while the order changes.
- **The side bar works on files the way Finder and Explorer's windows do**: right-click a row for
  **Cut**, **Copy**, **Duplicate** and **Paste**, or drag rows onto a folder to move them there and
  hold Alt (Option) to copy instead. Several rows go at once — Command/Ctrl-click adds a row to the
  choice and Shift-click takes the run of rows down to the last one clicked, and every chosen row is
  marked. A name already in the folder is stepped over (`report 2.txt`, then `report 3.txt`) and the
  file standing there keeps its bytes; a folder refuses to go inside itself or into one of its own
  folders; a move across disks copies and then removes, as the system's own move does. The tabs of
  moved files follow the files to where they went and are read again there, and a tab with unsaved
  changes refuses the whole run before a byte is written, so a move never quietly leaves an edit
  behind on a path that is gone. A large copy is a task with its own count, bytes and Cancel:
  cancelling stops between the items, what already moved stays moved, a cut that did not finish keeps
  its clipboard so it can be pasted again, and the notice says how much was done. The clipboard is
  Verilume's own, because a list of files cannot ride in the system's text clipboard.
- **Replace in files** (`Ctrl+Alt+H`, or **Replace in files here** on a folder in the side bar):
  the pattern, what to put in its place, a folder and its file-name masks, and the list of every
  file that holds a match with how many it holds in it. The list is asked for before anything is
  written and is where the choice is made: take a file out of it and its bytes are not touched at
  all, leave it in and it is rewritten in its own encoding with the text it had left beside it as a
  `.bak`, unless that toggle is off. A file open in a tab with unsaved changes comes back locked,
  because the sweep cannot see the text in the tab, and the tabs of the files it did write are read
  again, so what is on screen is what is on disk. The run is a task in the status bar with its
  count and Cancel: cancelling stops between the files and leaves one it was partway through as it
  was, and the files it finished stay finished. Each file keeps the permissions it had, so a sweep of
  a folder of private exports does not come back a folder anyone on the machine can read.
- **Replace in files from a script** (`verilume-cli replace PATTERN REPLACEMENT -r DIR --in-place
  [--names '*.log;*.gz'] [--bak] [--force]`): one search, every file of a folder that holds a
  match, and one atomic swap each. A file is read in its own encoding and its new text is streamed
  to a temp beside it, so a folder of UTF-8 logs and UTF-16 exports is done in one run and no file
  is ever part-rewritten. A file another program wrote while the run worked is left as that program left it
  rather than written back over — a sweep of a thousand logs takes minutes, and a log is being
  written — and an archive such as a rotated `.gz` is passed over, because putting plain text where
  compressed bytes were leaves a file nothing opens. `--bak` leaves the text that was there beside
  each file it changed, and the next run passes those copies over instead of spending the way back.
- **Compare folders** (`Ctrl+Alt+D`, or **Compare folders…** on a folder in the side bar): two
  folders and the list of names they do not agree about — a file with different bytes, a name one
  folder holds alone, a folder where the other has a file, and a name neither side could answer for.
  The walk is a task in the status bar with its count and Cancel, and a folder one side holds alone
  is one counted row rather than a listing of everything inside it. Sizes answer before bytes, so a
  pair that disagrees on length is never read, and **Sizes only** stops there — two folders of huge
  files answer in seconds and nothing is read at all. Links are not climbed, and a run that hit its
  row limit, its depth limit or its Cancel says which instead of returning a short list. Nothing is
  written by the comparison: **Open both** sends a pair to the side-by-side comparison (bytes for
  files whose lines make no sense), and **Copy across** puts one missing name into the folder that
  lacks it — and refuses when the target turned up in the meantime, because that row no longer
  describes the folders on disk.
- **Find duplicate files** (`Ctrl+Alt+U`, or **Find duplicate files here** on a folder in the side
  bar): one folder and the names inside it that hold the same bytes, the copies that waste most first,
  each with what giving them up would free. The folder's own listing answers what it can — a size that
  appears once is a file that is never read — and files whose size repeats are settled by their front
  page before any of their rest is looked at, so a run costs the copies rather than the folder. The
  last word is a full SHA-256 of the bytes, so the list holds copies and not merely files that begin
  alike. Two names of one file (a hard link) are grouped but priced at *nothing to gain*, because
  freeing one frees no disk; a link to a file is read as the file it points at and a link to a folder
  is not walked into. Empty files wait until someone asks for them, and a size floor (`4 KB`, `10 MB`)
  with file-name masks keeps the one-line junk out of the way. Nothing is written by the walk: a name
  opens, **Compare with the first** puts two of them in the side-by-side comparison, **Copy the list**
  gives the digest, the size and the whole path of every name, and a row's **Move to the Trash** asks
  the same question the side bar asks, so the group keeps its bytes under the name it keeps. A run that
  reached its group limit, its depth limit or its Cancel says which and keeps the groups it had found.
- **ANSI colours** (**View → Appearance → ANSI colours**, kept with the session): a log a program coloured as it
  wrote it is read the way its author saw it — the failed line red, the passed one green, the field
  a test wanted looked at standing on the yellow it asked for. The sequences themselves stay on the
  screen, dimmed, rather than being swallowed: a colour is a fact about the text written *beside*
  another colour, and a row whose letters vanished where a code had been would no longer line up
  with the column ruler, a selection or the search matches beside it. The standard sixteen colours
  are the ones the accessibility settings may redden or thicken (colour-blind palette, high
  contrast); a 256-colour or truecolour line was chosen by the program that wrote it and is shown
  as written. Bold lifts the eight dim names to their bright pair, faint and hidden and inverted and
  underlined and struck through and italic are drawn as asked. A row begins in no colour at all, so
  a line that forgot to switch itself back off does not paint the rest of the file, and a row scrolled
  sideways still carries the colour its own line began with. **Strip ANSI escapes** (**Edit →
  Convert the selection → Strip ANSI escapes**, or `verilume-cli transform --op ansi FILE`) is the other
  answer: the codes go, the words and the line breaks stay, and an undo brings the colours back.
- **Rename files** (`Ctrl+Alt+R`, **File → File in the system → Rename files…**, or **Rename these…** on a choice of rows
  in the side bar): the names a folder holds, the names a rule would give them, and the reasons a
  name stands out of the run — all of it read before a byte is written. Take out and Put in, with
  **Pattern** for a regular expression and `$1`…`$99` for its groups (`$$` writes the dollar sign
  itself); Before and After for the ends of a name; **Whole name** to touch what follows the last dot
  as well; **Number them** with a start, a step and a digit count, where `{n}` in a rule writes the
  number where the person wants it and, with nothing else to write it into, it goes after the name;
  and **Letters** to leave the case as written or make it lower, upper or each word. The list is the
  whole point: every row shows the name beside the name it would take, and a row that cannot be
  written says why in its own colour — two names wanting one place, a name the folder already holds
  for something the batch does not give up, a rule that wrote a path rather than a name, a pattern
  that could not be read, or a swap of two names, which is refused rather than half-done through a
  temporary name. What the list can do, the run does in that order: a folder is renamed before the
  names inside it are asked for, so a batch that renames a folder and a file in it arrives with both.
  A file of the choice that is open in a tab goes with the tab: the tabs close, the names are written,
  and each tab comes back at the place its file now has. A name the system refuses stops the run
  where it stands — what is written stays, what is not keeps its name, and the notice says how many
  were done. Nothing is written by the preview, and Undo of a run is not offered: renames are the one
  edit a person reads the list for first.
- **Leaving folders out of a folder search** (the **Except** field of **Find in files** and of
  **Replace in files**, and `--except 'node_modules; *.min.js'` on the commands that take `-r DIR`):
  the same `*` and `?` names as the file masks, asked of every name the walk meets and folder names
  too — a folder named there is not entered at all, which is how a vendor tree, a build output or a
  folder of private exports stays out of a sweep that has no Undo. What the rule did is part of the
  answer: the results say how many names were left out, and a rule that left out nothing is named on a
  line of its own, because a folder whose name was typed one letter wrong otherwise looks exactly like
  a folder that was searched.
- **A write asks about a file that changed in silence**: an unedited piece of an open file is an
  offset into that file, so saving, Replace on disk, a sort, a column fill or a CSV rewrite all
  replace bytes another program may have written since. Every one of them now checks the file
  first, and the check reads the bytes rather than the metadata: the length misses an edit that
  kept it, and the change time misses one made within the second it counts and is set by a copy,
  a restore or `touch -r` besides. Three windows (the start, the middle and the end) are digested
  when a file is opened and re-read where they were taken, which costs a few kilobytes whatever the
  file is — a 50 GB log is checked as cheaply as a 50 KB one, and a 50 GB file is never hashed.
  The question says which hazard it is: *replaced* (another file behind the same name), *rewritten*
  (bytes moved under the text), *appended* (a log grew at the end — Reload keeps what was written)
  or *truncated*. Refusing writes nothing.
- **`verilume-cli replace --in-place` refuses a file it no longer owns**, for the same reason: the
  output was built from the bytes read at the start, so anything written meanwhile would be swapped
  out without a word. The message says so and names `-o OUT`; `--force` is how a script answers.
- **`verilume-cli repair` corrects records in bulk and can be undone**: a patch file of corrected
  records is merged into a JSON Lines file by key (a single field or a composite one), byte for
  byte — only the value ranges a patch names are written, so key order, escapes, numbers, the
  fields nobody mentioned, the lines that are not records and the file's own line breaks (CRLF, a
  missing final break, a BOM) come out as they went in. It refuses to guess: a key two records
  share, a patch that contradicts itself and a record that names a field twice are left alone and
  counted, and running the same patch again changes nothing. `--in-place` writes through a temp
  file, reads it back, checks that every correction holds, and only then swaps it; the file is
  checked once more where it stands. `--ledger FILE` records each change with the value that was
  there before it, and the record goes in *before* the swap, so a change that cannot be recorded
  does not happen at all; `--revert LEDGER` then puts the old records back — after two campaigns, the
  values from before the first one. The rounds can be named at once: `--patches` repeated for each
  patch file, or one name carrying `*` or `?`, merges the files into one set of corrections before
  the records file is read, so five rounds cost one pass over a large file instead of five, and two
  patches that say different things about one field of one record are refused with both files and
  lines named rather than settled by the order they were read in. A pattern that reads the records
  file among the patches is refused with that file named, because it cannot correct itself.
  `--revert` repeated for each ledger undoes those rounds of one file with one
  write, oldest recorded value first, and refuses ledgers written with another key; entries are
  stamped in milliseconds, so two rounds written in the same second still know which came first.
  One ledger can hold the rounds of several records files, because a campaign keeps its rounds where
  it chose rather than in one file each, and an undo of it puts one file back: the entries carry the
  file each change came from, so a value an earlier round left in a sibling is never written here,
  and the run names the files it held rounds for and left standing. Asked about a file none of
  several named files is, it says so and names them, because restoring nothing and reporting a
  verified round is the worse answer; a ledger of one named file still answers for a copy or a
  renamed one, which is how a round is audited after the folder moved. **`repair --revert LEDGER
  --all-files`** puts a whole campaign back: it reads the files those ledgers hold rounds of,
  writes each one back with a pass of its own, and prints the report of each under its name, so a
  round is undone across the folder instead of file by file. It takes no TARGET and refuses `-o`,
  because several files cannot be written by one output, and needs `--in-place`, `--dry-run` or
  `--verify`. A name that no longer resolves is looked for beside the ledger that recorded it, and a
  file still missing is named as skipped, with the run exiting 1 when any file was left standing.
  **`repair --replay LEDGER`** reads the same ledger the other way round: it writes what the rounds
  *left* rather than what they found, so the newest value of each field is what the file is told, and
  a field the newest round took out is taken out again. That last half is the reason it exists: a patch read
  the ordinary way can say what a field is to be told and never that a field is to go, so the drift made of a
  column a round removed is beyond the corrections an ordinary `ledger --files --patch-dir` hands back, and
  rerunning the patches is only possible while somebody still keeps them; the ledger is the artifact a campaign
  leaves behind, and this reads it without one. `--merge-patch`, below, is the answer that stays a patch, and
  this remains the answer that needs nothing but the ledger. It takes the corrections and the key from the
  ledgers, so
  `--patches`, `--patch-dir`, `--key`, `--merge-patch` and `--revert` are refused in the same run — one
  command reads a ledger one way —
  while `--no-add` is accepted, because a replay is exactly the run that could grow a field the records
  lost. Repeated for each ledger, it folds their rounds as one campaign does; `--all-files` walks every
  file of it; `--dry-run`, `--verify`, `--in-place`, `-o` and `--json` are the same questions as ever,
  with the ledgers named under `replay` in the record, and the counts line saying `replayed` where an
  undo says `restored`. A file no round of the campaign repaired is refused rather than written from the
  rounds of a sibling.
  `--dry-run` reports without
  writing; `--json` gives the counts
  and every change as one record. Where a run has no `-o`, `--in-place` or `--dry-run`, its stdout
  is the repaired records alone, so the report of what changed goes to stderr.
  A records file kept packed (**`.jsonl.gz`, `.zst`, `.xz`, `.bz2`**) is repaired where it stands: the
  run reads the records through the container and swaps back a file packed the same way, so a campaign
  over an archive costs no unpack step, and `--bak` of one is the packed file as it was. A patch file
  packed the same way is read for its corrections, an output whose name promises no container unpacks
  the records on the way out, and the container is taken from the bytes rather than the name, so a
  repair of records never repacks a plain file that happens to carry a `.gz` ending. A ledger takes
  its rounds by appending and so refuses a packed `--ledger`; `ledger --merge -o campaign.jsonl.gz`
  writes a whole file, which `--revert` then reads like a plain ledger.
  More than one TARGET at once is the walk in the other direction, because one patch set commonly
  corrects a folder of corpora: each file is repaired with a write of its own, its report printed under
  the file it counts, and its rounds appended to the one `--ledger` the command names — the very ledger
  `--all-files` then walks back. `--revert` naming several files puts each of them back apiece and
  refuses one whose rounds the ledgers do not hold, since what a run took out of one file is never
  written into another; told about only some of the files a ledger speaks of, it names the rest as left
  standing. Such a run refuses `-o` and needs `--in-place`, `--dry-run` or `--verify`, and it says a
  TARGET that is not there before it writes any file, so a mistyped last name costs a campaign nothing.
  `*` and `?` reach the records files the way they reach the patches — in a folder name as much as a
  file name, with `**` for any depth — and a file two names both match is repaired once. Either walk
  closes with the counts behind its exit code — `3 records files: 2 took a
  change or already had it, 1 refused` — because forty per-file reports state a code only by example and
  nobody counts forty of them by eye; the line separates the files that took nothing, that disagree under
  `--verify`, that are no longer where the ledgers read them, that the run refused to write, and the
  corrections none of them holds, and `--json` leaves it out, since its output is one record per file.
  **`repair --verify`** answers the question a campaign asks once its rounds are merged: does the
  file say what the corrections say? It writes nothing, names the keys that still disagree, the
  ones no record holds and the ones whose record went away after the ledger wrote them, and exits
  1 when any is left, so a script decides on an exit code instead of on a diff of its own. An
  undo reads its corrections from the ledger itself, so `repair --revert LEDGER --verify` audits
  the values the ledger put back. Asked of several files at once, it counts a correction of a record
  another of them holds as nothing this file is to disagree with, because a patch written across a
  folder names records that live in some of its files; what still disagrees, and what its ledger says
  was there and is gone, are failures either way. The corrections no file of the run holds are named
  once for the whole of it, which is the finding no single report can make: a mistyped id is missed by
  every file alike, so a folder where each of them agrees still says nothing about whether the patch
  was right — and the run exits 1 on those keys.
  **`repair --no-add`** is the rule for a campaign whose patches were written by hand: a patch field
  the record never had cannot prove it was meant as a new one, so it is refused and named on stderr
  with the patch file and line that asked for it and, when one of the record's own fields is that
  name misspelled, the field it was meant to be; the report of a round is then a list of
  misspellings with their corrections rather than words a person matches by eye. The fields the
  record does have are repaired as they were. `--verify` given the same option checks the file
  against what the run was allowed to write,
  which is how the two are asked together; `--revert` refuses it, because a ledger records values the
  file really did hold.
  **`repair --protect F[,F ...]`** is the same refusal for the columns a person decides: the answer
  key of a paper is not what a generated round gets to rewrite, so no run writes the named fields,
  whatever its patch says it found there, and every line that reached for one is named the way a
  refusal is. The rest of the record is repaired as it was, so a disputed column costs the field and
  not the round. An undo obeys the rule too, which is where it earns its keep: a round kept to it
  recorded no value of the field, so its revert has none to write back, and a round that ignored it
  left a decided value in the ledger, which an undo given `--protect` refuses to restore. The two
  kinds of refusal are counted apart in the line that totals a run, and named apart in `--json` as
  `refused` and `protected`.
  **The repair window carries both rules**: **Protect fields** sits beside **Never add a field the
  record does not have**, the list reaching the look, the write and the check afterwards as one rule
  does, and a field the rule held back is named in the preview with the round and line that reached
  for it. A run that wrote nothing because every field was protected says that instead of saying the
  work was already done.
  **`repair --write-only F[,F ...]`** is the same protection read the other way: the fields named
  are the only ones the run may write, and every other column a patch speaks of is held back and
  reported as a protected one. It is the rule a patch of whole records needs, because a regenerated
  corpus still carries the columns a round was never asked about, and unlike a denylist it keeps
  holding on the day the corpus grows a field nobody thought to name. A column named in both lists
  is held, and an undo given the list holds back every column outside it rather than restoring
  values the rule says belong to nobody. The window carries it as **Write only these fields** beside
  **Protect fields**.
- **A file pattern reaches into folders**: `*` and `?` now match inside folder names as well as file
  names, so `logs/*/access.log` and `rounds/w?/*.jsonl` name the files of a tree, and `**` stands for
  any depth — `data/**/rec.jsonl` is every corpus under `data`, hidden folders excepted the way a shell
  and the side bar except them. Only the last component used to be expanded, which left a `*` in a
  folder name to be opened as a literal file, and a campaign whose rounds sit a folder per wave had to
  be named one folder at a time. Every command that takes a list of files reads them this way: the
  records files, patch files and ledgers of `repair`, the rounds of `ledger`, and the inputs of
  `filter`, `count`, `levels` and the rest.
- **`verilume-cli schema FILE...` says where the records disagree about their shape**: the fields not
  every record has, listed rarest first with how many records held them; the fields seen as more than
  one kind of value; and the fields of one record whose names read as each other misspelled, which is
  what a hand-written patch leaves behind and what the next round is meant to fix. The items of an
  array are not counted missing when the array is empty, and a field under a field some records lack
  is named once with its parent rather than twice for one reason. `--top N` bounds each list, `--json`
  gives one record per file, and the exit code is 1 when anything was named, so a campaign checks its
  corpus in a CI step instead of by eye. The census behind it counts the records holding each path,
  which `stats --fields` now writes as its own CSV column and the JSON Schema sketch uses for
  `required`. **View → View mode → JSON fields…** answers the same question over the open document: a line names
  how many fields the records do not agree on and shows the few fields held by the fewest records,
  **Show only those** narrows the list to exactly the paths it named, and the new **Records** column
  tells a field some records omit from one a record holds twice.
- **`verilume-cli shapediff BEFORE AFTER`** compares two corpora of records rather than two
  documents, which is the question a round leaves: did the repaired file lose a field, grow one,
  change a kind, or turn a field every record held into one only some hold? Each finding carries the
  records that held the path, so a field lost from all of them reads apart from one that was already
  rare, and a share that merely moves is not reported, since two corpora of different sizes are not
  expected to fill alike. Exit code 0 when the shapes agree means the check belongs in a pipeline;
  `jsondiff` stays the tool for two files that are meant to be the same document. **View → View
  mode → JSON fields… → Compare shapes with…** does the same over the open document and any JSON
  file picked:
  the differences are listed under the fields, with the records that held each one, so a round's
  output is read where its fields were already being read.
- **`verilume-cli gaps --top N`** lists the first N gaps of a log instead of every one: a service
  whose clock drifted has thousands of quiet stretches, and the report is read on a terminal. The
  count of the ones left out goes to stderr, so a sample never reads as a census.
- **`verilume-cli ledger` reads a campaign's undo records back** without opening the records file:
  for each ledger it names the file the round repaired and says whether that file is still there,
  the other files the same ledger holds rounds of,
  the key its records were found by, how many records and which fields an undo can put back, when
  the round was written, which records a later entry changed again, and which lines an undo would
  refuse — the report a cleanup needs before anything is deleted. It writes nothing, and the
  rounds are named the way a search names its files: a ledger carrying `*` or `?` and
  `-r DIR --names 'l*.jsonl'` read a folder of rounds as one argument, with a file two names match
  read once, and `--patches` and `--revert` of `repair` take the same form.
  It gives one JSON record each with `--json`, and exits 1 when none of them holds a record.
  A ledger line now also says which fields the repair took out (`"gone":true`), which the marker
  in `after` could not tell apart from a field whose value is the single character `!`; a ledger
  written without the flag is read as it was.
  **`ledger LEDGER… --merge -o OUT`** folds the rounds of a campaign into one ledger: for each
  record it keeps what the oldest round found there and what the newest left there, so a single
  `repair --revert OUT` puts the file back the way reverting every round of it does, `repair --replay OUT`
  puts it forward the way replaying every round does, and one file is what gets archived. Each entry keeps
  the file its own round came from, so the merged ledger of a
  campaign over several records files still answers for them one at a time, and the report prints
  the undo command of every file rather than one that would leave the rest standing, besides the
  single `--all-files` commands that put them all back and forward again, each of them ending in
  `--in-place` because a line a person copies is meant to write, and an OUT named as a packed file is written
  packed. The rounds it
  read are left alone, ledgers written with another key are refused, and an OUT that already holds a
  ledger is written over only with `--force`. Reading a ledger, undoing from one and merging several
  now share a single reader, so all three agree about what an entry says and about which file each
  change belongs to.
  **`ledger LEDGER… --files`** asks the question that reading the ledgers cannot, because a records file
  is free to change after the round that recorded it: a hand edit, a replaced output, a file deleted with
  its ledger left standing. The ledgers are read as the campaign they add up to, and each records file
  they name is opened and asked whether it still says what the newest round that wrote each field left
  there — one expectation per record, so two rounds that both corrected `{"id":1}` are checked against the
  value the campaign ended with instead of twice, once per stale one. Each file gets a line of its
  rounds, entries, records and changes, then either that it holds what its rounds left or the records that
  say otherwise, each named with the field and the value the file holds there against the one the rounds
  left — a hand edit and an older copy of the file put back are two findings, and the key alone tells only
  that one of them happened — and the ones no longer in the file; a folder that drifted whole is named
  twenty records deep and counted in full, which is what the rest of the report does. A file that cannot
  be found, beside its own name or the ledger's folder or here, is said not to be there rather than to
  be clean. Drift comes in two kinds
  and the line says which: a file that says what the oldest round found rather than what the newest left
  is marked as looking undone, so a campaign that was reverted is told apart from a corpus that was
  edited. **`--patch-dir DIR`** answers the drift as well as finding it, because the rounds hold the answer
  already: each file that disagrees gets a patch in DIR holding, for each record it disagrees about, the key
  as the round spelled it and the bytes the newest round left each of its fields saying, so
  `repair TARGET --patches DIR/x.patch.jsonl --in-place` puts back what the file lost and the next audit
  agrees — and each drifted file prints that command ready to copy, the way a merge prints its undos. A whole
  folder of them goes back with `repair TARGET… --patch-dir DIR --in-place`, which pairs each file with the
  patch named for it, and the walk prints that line beside the per-file ones. A patch is named for the records file it answers, with `-2` on the name when two of them share
  one, and one already in DIR is refused until `--force`. A record the file dropped is beyond what any patch can
  say, because a patch finds its record by key and cannot make one, and a field a round took out is beyond one
  read the ordinary way: the walk counts those fields in `patch_holds_back` as the ones only an undo takes out
  again, and a drift of nothing else writes no file and no folder. `--merge-patch`, below, keeps the fields
  inside the patch as `null`s instead and prints the option on the commands it names. Where the drift is more
  than the patch carries, the report also prints the run that reads the same ledger forward,
  `repair TARGET --replay LEDGER… --in-place`, because the ledger knows every removal the rounds left; a patch
  that stops short of the drift leaves the field standing and the next audit says so. Without `--patch-dir` the
  run writes nothing;
  either way `--json` gives one record per file, the drift sample of it as `drift` and the patch as `patch`
  with its counts in `patched` and `patch_holds_back`, and under `--merge-patch` in `patch_removals`, and it
  exits 1 on drift or a missing file, 2 on a file it could not open or a patch it would not write over.
- **`repair --strict` makes a round that wrote less than it was handed fail**: the report of a run has
  always counted the corrections it could not write — a field no record has, a key two records share, a
  record that named a field twice, a key the file does not hold — and left 0 for the job unless every one
  of them was refused, which is how a run over a hundred thousand records tells a caller that three stale
  lines were fine. With `--strict` three refusals are an exit code. A field `--protect` or `--write-only`
  held back is not a finding, because holding it is what the run was told to do; of a run over several
  files the keys one file lacks are its siblings' records, so the finding is the correction no file of
  the run holds at all — one the round left unwritten wherever it was asked, which `--strict` counts and
  the report names with its patch line. A folder's tally line counts the findings beside the files it
  settled, and the campaign that must be clean in CI is `--no-add --strict`: the rule turns a misspelt
  field into a refusal, and the flag turns the refusal into a failed job.
- **`repair --quiet` passes by a file with nothing to report**: a campaign over a folder prints a counts
  line for every file it read, and the hundred that needed no change bury the two that did. The flag keeps
  the report of any file that wrote a correction, was refused one, or had a column held back, and says
  nothing of the rest; the run still names the correction no file of it holds, still closes with its tally
  of files, and moves no exit code. A `--json` run answers for every file in machine form already, so
  `--quiet` leaves it alone.
- **`ledger --files --quiet`** makes the same promise about the campaign audit: the walk prints one line for
  every records file the ledgers name, so the hundred that agree with their rounds bury the handful that
  moved. The flag keeps the files that drifted, went away or could not be read, and the count the walk
  closes with, and passes by the ones that hold what their rounds left. Its `--json` rows are the record of
  the walk rather than its report, so they are all printed, and no exit code moves. Without `--files` there
  is no file to pass by, so the option is refused rather than ignored.
- **`repair TARGET… --patch-dir DIR`** applies the folder a reconciliation cut in one command: each TARGET
  is handed the patch in DIR named for it — `x.patch.jsonl` answers `x.jsonl`, and a TARGET kept packed is
  answered by the name of the records inside it — so the dozen files an archived copy went back over are put
  back without a person copying a dozen lines, and without every file of the campaign reading every patch.
  Each file is repaired by the run it would be by alone: its report stands under its name, its findings are
  its own rather than folded into a sibling's, and `--in-place`, `--dry-run`, `--verify`, `--key`,
  `--ledger`, `--protect`, `--strict`, `--quiet`, `--all-findings` and `--json` keep their meaning. A pairing
  the folder cannot make is refused with both sides named and nothing written, because a wrong patch writes a
  real value into the wrong record: two patches of one name, or two files of the run answering to one. A patch
  no TARGET answers is named rather than dropped, the notes a campaign keeps in the folder are read as nobody's
  patch, and the run closes with the files it asked, the ones no patch here answered and the ones it could not
  pair.
- **`--merge-patch` lets a patch say a field is to go**: read the way RFC 7386 merge patches are written, a
  field whose patch value is `null` is taken out of the record and a field given a value is written as it
  always was, so the drift made of a column a round dropped has an answer that is still a patch rather than
  only an undo or a replay. The reading is asked for, never assumed, because a records file can hold a column
  of genuine nulls and a run that read them as removals would empty it unasked; a patch of such values repaired
  without the option is the run it always was. A `null` of a field the record lacks is nothing to do rather
  than a refusal, which is what keeps a merge patch idempotent and gives `--no-add` nothing to add, and a
  `null` of a `--protect` or `--write-only` field is held back the way that field's value would be. A removal
  is a change like any other: it is counted, verified after the write, drawn as `-field` in the report and the
  shape line, and recorded in the `--ledger` with the value that stood there, so `--revert` puts the column
  back and `--replay` takes it out again. `ledger LEDGER… --files --patch-dir DIR --merge-patch` is the other
  half: the walk writes each field the rounds took out into the patch as a `null` instead of counting it back
  as an undo's business, reports it under `patch_removals` rather than `patch_holds_back`, and carries the
  option on the `repair` command it prints for the file and for the folder — a patch written this way has to be
  read this way, so the command says so. A record the file lost is still beyond any patch, which finds its
  record by key. Refused where no patch is read: with `--revert` or `--replay`, whose corrections come from the
  ledger, and of a `ledger` walk given no `--patch-dir`, which writes nothing for a null to say.
- **`repair … --all-findings` and `ledger … --all-findings`** make a report name what it counted. Twenty of a
  kind is what a report read from the top wants — five hundred drifted records are decided by the count rather
  than by a page of keys — but a campaign that has to say *which* five hundred had no read-only way to learn
  it, since the full list lived only in a patch folder the audit had to write first. Asked to name everything,
  a run prints the records that still disagree, the keys no record answers, the fields it refused or held back,
  the changes the round wrote, and every line of a ledger it could not parse, with the drifted values in
  `--json` rather than the first twenty pairs of them. No finding changes and no exit code moves; the sentence
  naming which columns a round moved most stays counted, because it is prose among the counts.
- **File → Comparison → Repair records from a patch file…** brings that engine to the window: it repairs the
  open document's own file from a patch the user picks, and the window asks what would change
  before it writes a byte — the records by line number, the fields with their values before and
  after, and the counts of what is already right, missing, ambiguous or not a record. The dialog
  picks several files, and **Add files…** joins more rounds to the list, which the engine merges
  into one set of corrections the same way `--patches` does; each round is named where **Remove**
  takes it out. Applying runs on a worker with the progress and the Cancel of the status bar, goes
  through a temp file, reads the result back and checks it, keeps its undo record in a ledger beside
  the records, and reads the file again into the window when it lands, so the text on screen and the
  bytes on disk never disagree. **Verify the file** asks the same question as `repair --verify`,
  with nothing written and nothing reloaded: it names the records that still disagree with the
  corrections and the corrections whose key the file does not hold, so the window answers for a
  campaign that finished in the window. **Undo this repair** writes the values from before back from
  that ledger, and the ledger of a campaign answers for the open file alone: the entries of rounds
  repaired in other records files are named in the report rather than written into this one. A ledger
  holding the rounds of one file that is still there is refused as well, because the window's ledger
  field is what the run before left there rather than a choice made for this one, and a name that
  belongs to a file still holding its own values is no witness about this document; a ledger whose
  name leads nowhere is still read as this file under its older name, which is how a renamed file is
  put back. The command line, where both names are typed, keeps the leniency in full.
  A document whose edits never reached the file is refused with the reason, because a repair on disk
  would step over one and lose the other; so is a round that is the
  records file, which cannot correct itself. A file kept packed is repaired through its container and
  read back packed, which is what the window used to ask the person to do by hand.
  **Put the rounds back** reads that same ledger the other way, which is the run no patch file can be:
  a field a round took out of a record is missing from the patches too, so the drift is only in the
  ledger. It takes the file the ledger box names rather than a list of rounds, so an undo is not where
  the road ends, a campaign's own ledger is enough to put an open document back, and what it writes is
  itself undoable, because the ledger it read still holds the values from before. The refusals an undo
  makes about a ledger are its refusals too, restated for the direction the values are being read.
- **File → Comparison → Reconcile a campaign against its ledgers…** asks the campaign the question
  `repair … --patch-dir` answers, with the ledgers picked from a dialog instead of typed: their rounds
  fold into one answer per records file, and every file the campaign names gets one of four answers —
  it still says what its rounds left, it says otherwise, it could not be read, it is not there — counted
  first, because the count is what says whether anything is to do. A file that disagrees names each record
  it disagrees about with the field and the value the file holds there against the one the rounds left, and
  the corrections whose key the file no longer holds are counted apart from them, so a hand edit and an
  older copy put back stay the two findings they are; a file saying what the *oldest* round found is marked
  as one someone undid rather than one someone edited, which is a different answer to a different problem.
  **Patch folder** cuts an answer for each drifted file, a name of its own per file with `-2` when two
  records files share one, and a patch already there is refused until **Write over a patch already there**;
  **Carry the fields a round took out as nulls (--merge-patch)** writes what an ordinary patch cannot say,
  and the fields it still has to hold back are counted in the row. A folder that is a file is refused before
  a single records file is read, because a walk with nowhere to write should say so rather than report a
  drift it cannot answer. **Repair this file** hands that patch, the records file and the key the rounds
  used to the repair window above, so the run the command line prints for copying is a click here; **Show
  patch** opens the folder where the patch lies. The walk runs on a worker with the progress and the Cancel
  of the status bar, and a cancel caught in its middle says how many files were asked and leaves the window
  free to be asked again. One implementation stands behind both the window and `verilume-cli repair`, which
  is what keeps a campaign from reading one way on screen and another in a script.
- **The same window writes a campaign as well as reading it**: **Put the whole campaign back** and
  **Replay the campaign forward** are `verilume-cli repair LEDGER… --revert --all-files --in-place` and its
  `--replay` twin behind two buttons, so the forty files one campaign reached go back or forward without a
  command per file. The list of files comes out of the rounds themselves, in the order the rounds first
  named them, and every file is reported on its own row: the records it changed, the ones its round had
  already left standing, the lines no round spoke of, and the corrections it would not take — named a few
  at a time with the patch each came from, because a record with no such field, a key standing for two
  records and a key no longer in the file are three different things to go and correct. A file that is not
  where its ledgers read it was is counted as missing and a file that cannot be read as refused, which are
  the two the command line counts apart as well, and a refusal is printed in the engine's own sentence
  rather than a paraphrase of it, so one folder cannot tell the terminal one story and the window another.
  A file another program moved while the run worked on it is refused rather than swapped.
  The run is a worker with the status bar's progress and Cancel, and one caught in its middle reports the
  files it reached and says that it was cut short. Every open tab holding a file the run moved is read again,
  and the walk is asked again when anything moved, so the window does not go on showing a drift it wrote away.
- **A refusal that runs to a page is read where it happened**: the error dialog keeps a long report
  inside itself. Its width is fixed, because a report is laid out by indentation; its text scrolls
  inside a column bounded by the window it opened in, so a short window reads a shorter column with
  **OK** still inside it rather than a full one with the answer below what the screen shows; **Copy**
  takes the whole report to the clipboard, which also puts it in Edit → Paste from history; and
  **OK**, Escape or a click beside the dialog answers it. Before, a disagreement about twenty fields
  was cut to the head and tail of it, so the fields still to settle were in the part nobody could
  read. The status bar still keeps only the sentence that counts them, and the dialog is what the
  whole report is read in.
- **`verilume-cli keydiff BEFORE AFTER`** answers what a repair round actually changed, record by
  record, the way `diff-table` does it to a CSV table. Both files are bucketed on the field their
  records are keyed on, so a corrected file that came out in another order, or with the fields of a
  record in another order, still diffs to nothing; `--key a,b` keys on several fields at once. Each
  changed record names the fields that moved with the value each had and the value it has —
  `answer: 5 → 6`, `note: "x" → (none)` — and a value is taken for what it means, so `7`
  beside `7.0` is a change and `"7"` beside `7` is one too. `--patch OUT` writes the whole
  difference as an RFC 7386 merge patch, which is the form `repair --merge-patch` reads, so
  `repair BEFORE --patch OUT --merge-patch` reaches the second file and the diff closes to zero —
  the check that a patch said everything it was meant to. The records that came and went are counted
  and named, because no patch can say them. Lines that are no object, records that hold no key and
  keys that several records hold are counted and said rather than paired by guess, and the pairing
  runs through buckets on disk, so a corpus of any size diff. `--json` writes one record per
  finding and then the totals, and `--all-findings` names every record rather than the first 20 of
  each kind.
- **The system's own icons in the side bar** (macOS): every folder and every file kind shows the
  icon Finder shows for it, so a tree of mixed kinds reads at a glance. An icon is looked up once
  per kind rather than per file, and a few per frame at most, so a folder of a hundred thousand
  files costs a handful of lookups and no frame waits for one.
- **Replace in this column…** (a table header's menu): the matches of a pattern inside one column's
  values become the replacement text while every other column keeps the bytes it had. A value is
  searched as the whole text it is, which is what makes its edges its own: `^`, `$` and a whole word
  answer for the cell rather than for the line around it, `$1` is the cell's own group, an empty cell
  takes a fill, and a suffix lands at the end of each value rather than at the end of the file. The
  dialog previews the pairs on the rows that are on screen, and a column the pattern finds nothing in
  says that nothing matched instead of reporting a change of none. A cell is written back through the
  quoting rules, so a value with a comma, a quote or a line break inside it cannot come out as a
  record with one column too many. Up to 64 MB the whole column is one undo step; a bigger table is
  asked about first and then written as a new file that atomically replaces it, which is how the other
  table rewrites handle size too.
- **A project: the session kept in a file of the folder it works on** (**File → Sessions → Keep in a
  file…**): the open files with their positions, bookmarks, pins and filters, the highlights, and the
  side bar's folder with what was open inside it and how its rows were ordered are written to one
  `.session` file where the work is, rather than to a name in Verilume's own folder. The file is plain
  text in the same keys the program's own state uses, one line each, so it reads, corrects and versions
  beside the data it describes, and **Open a project file…** gives the whole of it back at once — the
  folder starts listing while its files are still opening, and a file that is not one of these says so
  instead of guessing at what its lines mean. The window is named for the file in its title bar, which
  **Update** writes again and **Forget** stops from naming it without closing anything, and the last six
  projects whose files are still where they were are offered in the menu to get back to. The same file
  named on the command line, or dropped onto the window, opens that work rather than the text of the
  file, which **File → Open** still reads as any other.
- **Replacing in one column from a script** (`verilume-cli csv FILE replace COL PATTERN REPLACEMENT
  [-i] [-w] [-E] [-o OUT]`): the same rewrite the header's menu does, on a file of any size and
  without a window. The pattern is asked of a cell's value rather than of the line around it, so
  `^` and `$` reach the value's own ends and `-w` will not reach into a longer word beside it, and a
  column the pattern finds nothing in leaves the exit code 1 and says the column's name on stderr
  rather than returning a table that looks like a run that did something. The other columns keep
  their bytes; a cell that changed is quoted again from its value, so a comma or a quote in the
  replacement cannot split the record.
- **Duplicate files from a script** (`verilume-cli dupes DIR [--min SIZE] [--hidden]
  [--names '*.jpg;*.png'] [--top N] [--csv] [-o OUT]`): the window's walk over a folder, answering
  which names hold the same bytes — sized, then their front page, then a full SHA-256 only of what
  still agreed — with the groups that waste most first and the totals the run cost. `--csv` is the
  form a cleanup works from: a row per name with the digest, the size, how many names share it, and
  `keep=true` on the one the window's sweep would leave in place. A folder that stopped at the
  group or depth limit, or that would not open a name, says so on stderr rather than returning a
  shorter answer that reads as a clean folder, and a folder with no copies at all is the exit code 1.
- **Two folders compared from a script** (`verilume-cli diff-dir A B [--by content|size]
  [--names '*.c;*.h'] [-i] [--hidden] [-q] [--csv] [-o OUT]`): the window's Compare folders walk with
  its own rules — a name is answered by its length first and read only where lengths repeated, so
  `--by size` settles two huge trees having read nothing — and the answer a build step wants is the
  exit code: 0 when the folders agree and 1 when they do not, with `-q` holding back the listing
  altogether. `--csv` is one row per name as `kind,path,size_a,size_b,files,bytes`, where a folder
  leaves its size cells empty because the subtree columns are what count it. What the walk could not
  see — a name it could not open, a depth it would not climb, the row limit it stopped at — goes to
  stderr, so a shortened answer is never read as an agreement.
- **Renaming a batch from a script** (`verilume-cli rename [FILES...] [-r DIR]
  [--names '*.jpg;*.png'] [--except 'vendor; *.bak'] [--take-out X --put-in Y] [-E] [--prefix P]
  [--suffix S] [--case lower|upper|title] [--number START[,STEP[,WIDTH]]] [--whole] [--csv] | --apply`):
  the side bar's Rename files… rule without the window. The answer is the plan — the name each file
  would take, and for the names the folder cannot hold the reason that stands on the row — and nothing
  is written until `--apply` says so. Reasons are counted out loud rather than skipped, because a batch
  of a thousand names that quietly lost three of them reads as a batch that finished, and a run that the
  system stops partway says how many names went through before it stopped rather than undoing them and
  risking the names it had already won. `--csv` is the same answer as `path,new,why`; exit code 1 when
  no name changes.
- **Editing bytes in the hex view**: the caret sits on a byte and the keys change it. In the columns
  two hex digits make one byte, and the first waits on the row as `F?` until its pair arrives, so a
  byte is never left half written and a discarded digit takes nothing with it; a click in the letters
  column makes the keys mean the character itself, one byte at a time, and a character too wide for
  a byte is refused rather than quietly cut. Ctrl+V writes what was copied here in the shape Ctrl+C
  gives it, plus the `0x` form, and stops at the end of the file with the notice that the rest of it
  did not fit. `+` and `-` step the byte under the caret up or down by one, wrapped the way a byte
  wraps and leaving the caret where it was so that a held key walks a value rather than the file; the
  right-click menu offers the same two beside **Fill the selection with** the caret's byte, which is
  the run of padding and the block to clear, held to the 1 MB a copy is held to because the undo of a
  fill keeps every byte it covered. Ctrl+Z gives a byte back and Ctrl+Shift+Z (or Ctrl+Y) takes it
  again, one byte to an undo step, so a run of typed digits unwinds a byte at a time instead of all at
  once or never. What changes is the bytes written and no other — the file keeps its length, which is
  what makes it safe to hold a file of any size open and still mean one byte. A comparison window
  refuses the keys, because it is a reading of two files rather than the keeping of one; so does a
  read-only file and one still loading, each with its own sentence about which of the three is being
  refused.

- **A SQLite database opens to be read without SQLite** (`verilume-cli sqlite FILE [info | tables |
  rows TABLE]`): the file's own bytes walked through its b-tree, no SQL run and no library linked.
  The reason is the file a person is handed rather than the file they made: a database from a
  phone, a browser profile, an app's cache, a copy of a production file, none of which arrives with
  a client, and most of which arrive beside a `-wal` that holds the pages the file has not been
  given back yet. `info` answers what the header says — page size, reserved space, encoding, pages,
  and each object of the schema with its root page — and reads the log beside it as part of the
  database, since one still open somewhere else keeps its newest page 1, and so often its whole
  schema, in the log; only the frames of transactions that finished are taken, and the rest are
  counted and named rather than shown as rows. `tables` writes the schema as CSV, one line per
  table, index, view and trigger, with the columns of a table and the statement that made it.
  `rows TABLE` writes a table's rows as CSV, or as JSON Lines with `--format jsonl`: the names from
  the CREATE TABLE, so a table widened by `ALTER TABLE ... ADD COLUMN` reads with its later columns
  named; a record shorter than the table
  takes its column defaults; NULL is empty in CSV and `null` in JSON; a blob is hex, having no text
  to show. Overflow pages are followed, so a value longer than a page comes back whole, and an
  interior page is walked in key order, so rows arrive as rows rather than as the order their pages
  were written. The shapes that have no rows to browse — a WITHOUT ROWID table and an index, which
  key their rows in an index b-tree, and a view and a trigger, which store nothing — are refused
  with the reason, and a file that lies about itself is refused the same way rather than followed
  past a map or into a cycle — while a page 1 that was never written past its magic and its page
  size, which is exactly what a log leaves behind it, is read out of the log rather than refused.
  Exit code 1 when a table holds no rows.
- **The database window reads the file a tab stands on** (File → SQLite database…): the same walk
  `verilume-cli sqlite` does, in the interface. A database opened as text is a tab whose bytes are a
  file format, so the window says what the header says — pages, reserved space, encoding,
  auto-vacuum, and a `-wal` read beside it — and lists each table, index, view and trigger with the
  columns its CREATE TABLE declares and where its b-tree starts. Clicking one shows its statement;
  right-clicking a table shows its first 100 rows in a grid, opens all of its rows as a table of
  their own, or saves them as CSV or JSON Lines. The shapes that store no rows to browse keep their
  place in the list and their reason, with the row actions greyed rather than hidden, because a
  schema is read whole or not at all. The file and its log are mapped read-only and nothing is
  written to either; the rows go to a temporary CSV that opens as a read-only table, as a SQL dump's
  rows do.
### Changed

- **Find and Replace is a window** (#39, #40, by @Bountyacaunt), laid out like EmEditor's: the Find and Replace with
  fields one under another, every option a named checkbox (Case sensitive, Whole word, Regular
  expression, Dot matches newline, In selection; for the filter, Lines without a match, By
  fields, Time range), and the buttons in a column on the right, with Find next as the default.
  It is a window of its own, so it can be moved past Verilume's edges or to another screen,
  and it doesn't push the text down; F3, Ctrl+F, Ctrl+H and Ctrl+Shift+F work in it too.
  Ctrl+F opens it without the replace field, Ctrl+H with it. **View → Toolbars →
  Compact find bar** brings back the row over the text; every feature and shortcut works the same in both.
- **The View menu is grouped** (#41, #45, by @Bountyacaunt), as EmEditor's is: wrapping, line numbers and rulers, then
  submenus: Marks (spaces, line breaks, right-to-left order), View mode (hex, table, JSON and
  log views), Window (split, side by side, linked scrolling), Follow file, Toolbars, Text size
  and Appearance (theme, interface scale, language, font). It went from about 40 lines to
  about 20. Every command and shortcut is the same; Performance overlay (F12) moved to Help.
- **The File menu is grouped** (#41, #45, by @Bountyacaunt) the same way: New, Open, Open recent, Sessions, Save and Save
  as stay at the top, and the rest goes to submenus: Open in another way (hex, folder, remote,
  container log), Save options (backup, recovery journal, line endings), Export, Comparison,
  Convert data (merge logs, join tables, JSON array ↔ JSON Lines, log as table, log formats,
  SQL dump) and File in the system (show in folder, terminal, default app). It went from about
  50 lines, more than a Full HD screen holds, to about 22.

### Fixed

- Linux (X11) (#43, by @erwincoumans): the launch feedback ends when the window shows its first frame (some desktops kept
  the busy cursor for 30 seconds), and a file opened while Verilume is closing starts a new window
  instead of being lost.
- A menu taller than the room under the menu bar scrolls (#41, #45, by @Bountyacaunt); before,
  egui moved it up over the bar and the button that opened it.

### Thanks

This release is mostly the work of contributors. Thank you, @erwincoumans (Markdown preview, the
Linux launch fixes), @Bountyacaunt (the find window, the grouped menus) and @FreshFeel1ng (Chinese
encodings)!

- **Every disagreement between rounds is named at once, with the values**: `repair --patches A --patches B`
  refused the first field two rounds said differently and left the rest uncounted, so a campaign with three
  of them reran three times to learn of each. The read now gathers all of them and refuses with a
  count of the fields and the records involved, followed by each one quoted with the file, line and value
  of every side, up to twenty, or all of them under `--all-findings`. A field three rounds want three ways
  is one entry naming three sides rather than two entries about one field, so the count a report leads
  with is the number of fields there is to settle. With `--json` every disagreement is
  a record of its own, `{"disagree": {key, field, said: [{patch, line, value|remove}]}}`, which is how a
  script hands the whole set back to the rounds that owe the fix. The repair window names them the same way.
- **A campaign is read once, not once per file**: `--files`, `--merge` and `--revert --all-files`
  walked every entry of every ledger again for each records file the ledgers named, so a folder of
  many small files cost more than the same bytes in a few large ones, and the audit of a corpus
  could take minutes while the repair that made it took seconds. The ledgers are now gathered once
  into the rounds of each file they name, and the folds an answer needs are made where the answer is
  asked rather than while the file is read. On a campaign of 400 000 entries over 200 records files
  the audit went from 16.4 to 1.4 seconds, the merge from 5.4 to 1.7 and the revert from 181.8 to
  5.8; the same 400 000 entries spread over 2000 files revert in 3.9. What a run costs is now what
  its entries are, not what they are filed under. Nothing about the answer changed: the revert of
  that campaign brought all 200 files back byte for byte as they stood before it.
- **A ledger of one records file says only that**: `ledger LEDGER` and `ledger LEDGER --merge` printed
  `also holds the rounds of:` with nothing after it whenever the campaign was a single file, because a
  slice past the last name is empty rather than absent, and the line read as a campaign holding a
  records file with no name at all. The line is now printed for the rest of a folder only, which is
  what it was written for.
- **A search confined to a block stays confined to it**: the find bar's `Sel` toggle said *search in
  selection* and meant Find All and Replace All only, while F3, Shift+F3 and the counter beside the
  find field went on over the whole file — so a pattern stepped through three lines of a 400 MB log
  read "7 of 1,204,893". Every part of the find bar now answers for one region, the way the *Find in
  selection* of UltraEdit and the block-limited search of EmEditor do. That region is the block which
  was selected when the toggle was set, remembered on the document rather than read off the caret,
  because the step keys select the match they found and a block read from that selection is three
  bytes wide. A click elsewhere moves it to the new selection, collapsing the selection lets go of it,
  and an edit carries its ends along the way bookmarks are carried, through undo and redo too; a
  Replace All inside it moves its end by what the replacements added, so the count after the change is
  of the block as it became.
- **The number in the counter says what it was counted over**: its tooltip claimed the matches "in the
  whole file" while `Sel` stood on a block, which is the one case where the two answers differ most.
  The tooltip of a counted block names the block instead, in every language the interface speaks.

### Fixed

- **A Markdown rendering blanked when it was moved past its last line**: the pane skips the lines
  that hold no words, so a move that left it at the byte the file ended on had nothing to draw,
  and the rendering stood as empty as a file with no document in it. `End` at the bottom of a
  long file did it, three pages down from a press on its bar did it, and a file shortened on
  disk did it to a page already open. The pane now stands back at the last block it was told of,
  which is the deepest place it has words to draw, so it always shows a page.
- **A click in a Markdown table's cell landed on nothing**: the rendered pane registers the
  words it lays out, so a pointer on them means the byte they were written at. A table's rows
  were set into columns without registering any: a click in a cell, or on its header, left the
  caret where it stood. Each cell is registered now at the byte its own words begin on, with
  the bars and the padding around them left out, so a column takes the pointer as its prose
  does. A cell reaches no further down than the line it set, so a row never claims the one
  beneath it.
- **A click in the Markdown preview landed on a different word than the one it was made on**: the
  rendering keeps a line's words without the markup around them, and the click was counted back to
  the file by the words alone — so a paragraph with any `*emphasis*`, `` `code` `` or `[label](url)`
  in it gave up a caret so many bytes before the word as there were stars, ticks and brackets
  written ahead of it — over thirty for the last word of a line that hides one address behind its
  label — and landed the caret in the middle of an earlier word. A second offset went the other
  way: the click was measured from the pane's catchment edge, eight pixels left of where the words
  were laid out, so that pulled the answer a character or two back to the right. A click is now
  walked back through the run of words it landed on to the bytes that run was written across, so
  the caret stands on the character under the pointer: an escape's backslash, a link label's own
  stars and the markup of a picture all stay where they were written instead of shifting the
  answer.
- **The manual named eight withheld MCP commands where the server holds ten**: `print` and `mcp` are
  refused as tools — one writes the sheet it is told to (`--pdf`, `--html`, `-o OUT`), the other
  would only start another server — and both were missing from the sentence a person reads to learn
  what the server will not touch. The sentence lists all ten now, and a unit test reads USAGE.md and
  asks of every entry of `HIDDEN` that the manual names it in backticks beside its reason, so the
  prose cannot drift from the array again; taking `print` out of the manual turns that test red. The
  test beside it asked which commands the instructions name for five of them, chosen by hand; it
  asks it of all ten now, because a withheld command a caller is never told about is the same defect
  one floor lower. The feature summary named two kinds of refused command where the array holds
  three kinds; it now names the one that would start another server as well.
- **The line dialogs previewed fewer lines than their button changed**: *Sort lines by column* and
  *Add prefixes and suffixes* each promise that the table on the screen is the text the write
  leaves behind, and each kept its own copy of what that text is — which bytes the selection
  covers, how far a 64 KB window reads, where a line is cut so the last row shown is not half a
  record. Two copies drift, and this one had: the cut ran whenever the text ended inside a line,
  which is wrong where the person selected as far as the middle of that line, because the button
  writes exactly as far. A selection of `two\nthree` therefore listed one line and dressed two, so
  the dialog understated its own change by the line the caret sat in. The rule is told once now:
  the range a line tool works on is `Document::selection_or_all`, and `src/app/preview.rs` reads
  the first 64 KB of it and keeps whole lines only where that window ends inside one, then pairs
  and draws the two columns. Both dialogs gave up their copies of the reading, the budget, the
  cut, the column width and the grid, which is how the next line tools inherit the promise rather
  than re-making it. Five unit tests hold the seam, and a self-test step of four marks holds the
  dialogs to it: the middle two lines selected, what the button writes, what the undo gives back,
  nothing selected, and a document whose three lines overflow the window. Taking the cut out turns
  the whole-line test red; making it unconditional reads `["two"]` for a change of two lines, which
  is the defect's own shape; ignoring the selection lists all four lines rather than the two;
  always writing `s..e` leaves a caret on nothing previewing nothing at all; and no cut at all
  draws a third of a long line as if it were a whole one. The library counts 850 passed with 7
  ignored, the binary 231, and the interface self-test 429 passed, none failed, 45 skipped.
- **A rule typed over a big batch walked the folders on the frame that took the letter**: the
  preview is what a batch of names is answered by, so *Rename files…* rebuilt it whenever a letter
  moved, and a rebuilding walks the folders the names sit in to say which places are taken — 38 to
  41 ms of it over 20,000 names across four runs of the bench, against the 16 ms a frame is given.
  The walk is a worker's now. The frame that notices the rule moved asks for it and keeps showing
  the rows it has; one walk is in flight at a time, so twenty letters typed in a row cost the folder
  one walk rather than twenty. The answer carries the batch of names and the rule it was read from,
  so an answer about names the window no longer holds, or a rule nobody is typing now, is dropped
  instead of drawn. Apply answers the preview and not the boxes, so a lagging list closes it — from
  the button and from anywhere else — while the window says what it waits for with the reading line
  it already had, the count under the buttons written weak until the walk is back. The names
  themselves are drawn a screenful at a time, one line per name, so the frames of the typing pay
  for the rows the window shows rather than for four hundred it does not; a row too wide for the
  window is cut, and the cut row says both of its names where the pointer rests, which is the only
  place a long name is told whole. The batch travels to the worker as the list the window was
  opened with rather than a copy of it. A new self-test step bounds the claim at the size that
  makes it bite: over 20,000 names the frames between a retyped rule and the answer that lands cost
  3.4 to 4.7 ms across five unseen runs of the suite. Put the walk back on the frame and the same
  step reads 59.9 to 77.4 ms and fails; build all four hundred names every frame instead of the ones
  in view and it costs 6.4 to 7.5 ms, which the budget still holds; hand the batch over as a copy
  and it moves by less than the run-to-run spread, so that last part keeps the asking cheap as names
  grow rather than being what a step turns on. The 2,000-name step's worst planning frame, which
  used to hold a walk of the folder, reads 1.1 to 2.1 ms now against the 6.4 to 11.6 ms the entry
  below measured, and the frame that asked for the walk pays 2.3 to 3.4 ms. Seven rename steps guard
  the thirteen marks where they read the list against the rule in their boxes, since a lagging list
  carries the length of the new rule and the names of the old one, and three window tests cover the
  asking that holds one walk, the answer that is not drawn, and the number that tells a stale answer
  from a fresh one. One step of the suite was corrected before any of this could be claimed: *run
  command: a 60 MiB output lands without a frame of file reading* counted every frame a sort of
  several seconds draws, so it read red at 17.0 and 35.0 ms on runs whose innocent frames were slow
  with it. It counts the frame the answer lands in now, which is the frame the step is about: 6.6 to
  14.3 ms across the five unseen runs above, 6.9 and 7.4 ms run on its own, and with the file read
  put back on the frame it reaches 35.8 ms and fails again. 425 steps of the suite ran green unseen,
  twice in a row, with 840 lib and 214 bin tests, rustfmt and clippy over all targets without a
  word, the release build, and the bench through its guards. What a frame still pays for a batch of
  that size is the summary above the list and the run list beside it, each a pass over every name,
  and the rows moving into place when an answer lands.
- **The rename preview read the same order again on every frame**: settling a plan walks the rows to
  say who claims what, and in walking them it finds the sequence a run has to take them in — the
  answer that lets `a.txt` move to `b.txt` while `b.txt` is on its way to `c.txt`. That sequence was
  thrown away at the end, and both callers read it back out of the rows they were handed: the
  *Rename files…* window on every frame it drew the list, not only the frame a letter was typed
  in, and `verilume-cli rename` right after the plan. A plan is a `rename::Plan` now, the rows
  with the order settled beside them, so the asking answers both halves once and hands both
  over. Keeping them as one value is also the reason the window can be trusted: the two fields this
  began as let a test write new rows over an order read from the old list, where the read of that
  list then walked past its end. Cost, on the machine these numbers come from: 30.3 ms for an
  asking that keeps its order against 36.7 ms for the asking with the order derived from the rows
  again, over 20,000 names, and 2.8 against 3.4 ms at 2,000 — the 6 to 7 ms the bench's two runs
  put between them is what `order` over 20,000 names measures on its own, 6.2 ms. At 500 names the
  pair reads 1.0 against 1.3 ms, which is under what a run separates. The 424-step GUI suite ran
  unseen six times across the change and passed every step each time; what it reports for the rename
  batch over 2,000 names was the frame that asked the plan at 1.7 to 3.2 ms and its worst planning
  frame at 6.4 to 11.6 ms, so inside the 16 ms a frame is given on every one of those runs. The
  number of steps a report puts over that budget moved between 0 and 2 across them, the side bar's
  expand the most often and otherwise a mouse drag, a delete banner and the tab list, never the
  rename step. rustfmt and clippy over all targets without a word, 840 lib and 211 bin tests, the
  release build. What is left of a keystroke is still the writing of 20,000 names and the
  bookkeeping of who claims what, about 20 ms of it, so a batch that size is rebuilt off the
  frame or not at all, which is the next thing.
- **A rule asked the folder about every name it was given**: what the side bar's *Rename files…*
  window rebuilds on each letter typed is a plan, and a plan asked whether a place is taken by
  looking at each name where it would be written. Over 20,000 names the bench reads 40.3 ms of it
  against the 16 ms a frame is given, and 19.8 ms of those are spent with no folder asked at all, so
  a walk of the disk once per name was just over half of a keystroke. A folder will say all of its
  names at once and say what kind of thing each one is, so `rename::plan_on_disk` reads each folder
  of the batch once and answers from that list: a name the folder carries for something that stands
  is taken without a look at it, and only an entry the folder calls a link, or will not describe, is
  looked at — a link to nowhere is in the list and not in the way. The asking is the same question
  with the same answer, and a new test says so over seven rules: a name the folder holds for a file
  the batch leaves alone, the other case of such a name, a link that goes nowhere, a link that
  reaches, a name outside every folder of the batch, a target with a slash in it, and a pattern that
  cannot be read. Cost, on the machine these numbers come from: 40.3 ms against 30.3 ms for a prefix
  rule over 20,000 names, 52.9 against 31.0 ms for the counter's chain where every name the rule
  writes is one the folder already carries, and 3.7 against 2.8 ms at 2,000 names. One allowance is
  part of the deal and is written where the function is: a folder whose names can be read is taken
  to be a folder whose files can be looked at, which is what any caller that got these paths out of
  it has already found — a folder that would not answer at all is asked name by name, as before.
  `verilume-cli rename` reads through the same form after it has checked that each input is there.
  What is left is the plan itself, since 19.8 ms of those 30.3 is the writing of the names and the
  bookkeeping of who claims what, so a batch that size still cannot be rebuilt in a frame and the
  rebuild is the next thing to move off it. The six gates ran clean: rustfmt and clippy without a
  word, 840 lib and 211 bin tests, the release build, and the 424-step GUI suite unseen twice — 0 of
  469 steps over budget on the second run, the frame the first run put over budget being the side
  bar's expand that the entry below already records as over beforehand, and the rename step
  reporting its worst planning frame at 7.5 ms over 2,000 names.
- **A batch of names held the frame it was asked in**: reading a batch through an index took the
  square out of Rename All, but the folder still answers twenty thousand renames one name at a
  time, and every one of them ran in the frame *Apply* was clicked in. The bench reads that as
  1,271 ms against the 16 ms a frame is given, so a big batch held the window still for a second
  and a half with nothing to stop it. The writes are on a worker now — `fsops::rename_all`, the
  loop the move and copy jobs already run — behind the progress bar and the *Cancel* button of the
  status bar. A name the folder refuses stops the run where it stands instead of winding the names
  before it back, and the answer the worker sends is what moves the folder tree, the tabs of the
  files carried along, and the ledger an undo reads. While a batch is on its worker the window
  offers no second run of a plan whose names are on their way and leaves the ticks alone. The loop
  the worker runs costs what the same renames cost without it, 1,200.0 ms against 1,271.2 ms over
  20,000 names, so the progress counter and the cancel check between names are free. A new
  self-test step times the frame that answers *Apply* over 2,000 names at 2.3 ms against the 16 ms
  bound, and bites when the loop is put back where it was: 98.5 ms, the step red. What stays on the
  frame is the plan's one look at the folder per name, 65–90 ms of it over 20,000 names, which is
  the next thing to move. The six gates ran clean: 839 lib and 211 bin tests, the 424-step GUI
  suite unseen with no step failed (the one frame over budget in its report, the side bar's
  expand, was over by 108.8 ms before this change too), clippy and rustfmt without a word.
- **A batch of names cost the frame the square of the batch**: Rename All read its own run the way
  a single rename does, name against name — the plan followed every row through the moves already
  built, the open tabs and the folders of the side bar were asked once per name, and the order the
  run is written in swept the whole list again for every wave. A shift-click selects a folder list
  of any length and the list carries no row cap, so a batch is as big as the directory: over 20,000
  names the walk measured 35,413 ms and a counter rule 5,187 ms for the order, which the window
  asked twice for every frame it stands in and once more per keystroke of a rule; the 2,000 names a
  comment in the code weighed came to 368 ms and 55 ms. A batch is indexed by the names it starts
  from now (`rename::Carried`), so a file, a tab or a folder is read against the names above it
  rather than against the whole run — 23.8 ms for the same 20,000 — and the order reads each row's
  chain instead of sweeping the list, answering in 6.1 ms with the sequence the old loop wrote. The
  answer is proven the same rather than believed: the loop stays in the test module as the measure,
  360 randomised batches agree with it row for row, and a thousand-name counter and a closed ring
  are read by hand. What the frame still holds is the filesystem itself — 20,000 renames measured
  1,191 ms, and the plan's one look at the folder per name 67 ms — which is the batch's own step
  onto a worker. An ignored bench prints all of these, and the six gates ran clean: 836 lib and 211
  bin tests, the 423-step GUI suite unseen, clippy and rustfmt without a word.
- **A command's answer was read on the frame that showed it**: Run command with *Replace* took the
  file the command wrote, turned it to text and back to the document's encoding and spliced it in,
  all of it in the frame the answer landed in. A 60 MiB answer measured 47.1 ms there, of which
  30.8 ms was the copying alone (9.2 to read, 19.9 to decode, 1.7 to re-encode), and the rest was
  the status bar: the replacement is one piece of the rope, so finding the caret's line start from
  its beginning walked all 62,914,560 bytes of it, 13.8 ms more. The reading and the transcode are
  on the worker now, inside the same 64 MiB bound with the same fall back to a tab of its own when
  an answer is past it, and `line_start` walks a piece from whichever end the line is nearer —
  `rfind_nl` was there for the line endings already. The landing frame measures 6.9 ms against the
  16 ms a frame is given. A new self-test step holds both halves, each proven to bite on its own:
  with the worker's read away it names the empty block and the 6,085,440 bytes left of the file, and
  with the direction forced to the piece's start it fails at 19.5 ms on the right content. The step
  first reported 1.1 ms for the same frame, which is what it costs to ask in the frame itself: a
  frame is charged when it ends, so the figure is read a frame after the answer appears. It reads a
  fixture of its own too, since the shared 69 MB one is deduplicated and saved by a step earlier.
- **A menu could not outgrow the 400 px it was measured in**: a bar menu capped to the room the
  window leaves still opened too short to reach its rows. egui sizes a popup it has not seen before
  to `Spacing::default_area_size`, which is 600 × 400, and an area keeps the size its content asked
  for on that one frame — but a `ScrollArea` asks for the height the area already has, so a menu
  carrying one is measured at 400 px, stores 400 px, and is handed 400 px again in every frame
  after, whatever room the window has. The frame a menu is measured in is the frame it opens in, so
  the scroll is left out of it: the rows ask for their own height, the area keeps the size the menu
  really is, and the scroll governs only the frames that are drawn. In a 560 px window a menu whose
  rows asked for 498 px was given 386 of them, and the door it opened hung from there with 5 of 25
  rows drawn over the bar, at y −68 to 16. With the scroll out of that frame the same step finds
  every row of the menu and of its door inside the window.
- **A long menu covered the menu bar and was cut off all the same**: the File menu needs about
  1,160 px, and a laptop window with its taskbar leaves about 520 of them under the bar. egui does
  not clip a popup that tall; it pulls the menu up to the top of the window, so its first row was
  drawn over the bar and over the button that opened it, while its last rows fell past the bottom
  anyway. Measured in a 560 px window whose bar ended at 20: the File menu ran from y 7 to y 1165.
  Each top-level menu now hangs from a body capped to the room the window leaves under the bar, so
  the menu keeps its place and the rows past the room are one wheel away. The room is the one the
  frame before showed, since it is only known once the bar has been laid out, and nothing opens on
  the frame a bar is first drawn. A submenu inside a menu keeps the behavior it had: the room of a
  row partway down the screen is not what a cap taken from the bar measures, and saying so is
  better than a number that does not hold. The self-test proves both halves, each on its own:
  with the cap away it fails on a row lying over the bar, and with that check silenced in turn it
  fails on the last row still past the window after a wheel to its end.
- **Windows did not offer Verilume for the project files it opens**: the installer registered `.txt`,
  `.log`, `.csv`, `.sql` and `.json` under "Open with", but not `.session` — the one extension whose
  double-click Verilume answers differently from every other file, opening the folder, the tabs, the
  positions and the filters the project kept instead of showing the file as text. Explorer therefore
  hid the program that wrote the file from exactly the files a person most wants to reopen, reachable
  only through the optional all-files context menu entry. `.session` is registered beside the other
  types now, in both the application's own `SupportedTypes` and the extension's `OpenWithProgids`, and
  the value is removed on uninstall like the others. The added lines differ from the registered ones
  in the extension only; Inno Setup's compiler does not run on macOS, so the file was not machine
  checked here, and the Windows installer job verifies it at the next build.
- **A batch of renames could not be run twice over the same folder**: the answer to "where does this file
  stand after that run" was built by joining the rest of the old path onto the new name, and for the
  renamed file itself that rest is nothing — which `join` writes as a separator hanging off the end.
  Reading such a path works, but `rename(2)` takes a trailing slash to mean a folder, so the second pass
  of Rename files… — edit the rule and apply again, which is the whole point of a preview — failed with
  "Not a directory" on the first plain file it came to, and had done so ever since the list began
  re-reading itself after a run. A rename that leaves nothing of the path to append now stops at the new
  name. A unit test follows the file a batch renamed, a file inside a folder it renamed, and a file it
  never touched.
- **Opening a folder while another one is still being listed left the list of the folder you left**:
  the quick-open index refused to start a walk while one was already on its way, whichever folder it was
  walking, so opening a second folder inside the time the first takes to read it left **Search → Go to
  file** (and Ctrl+P) searching the folder that was already closed. The walk in flight could not have
  answered for the new folder anyway — a listing is only taken when it belongs to the folder the index
  names — so it is dropped and the folder that is open now is walked. A unit test asks for one folder,
  asks for another before the first walk returns, and finds the second one listed.
- **Find All and Replace All in a block worked on the match the last step left**: with `Sel` on, both
  took the selection as it stood at the moment they were asked, and a selection left by Find next is
  one match. So Find All listed the single hit its own step had landed on and Replace All changed only
  the text inside those few bytes — quietly, in a file where the pattern occurs a million times, and
  with the match counter agreeing with the wrong answer because it counted the same narrowed range. The
  toggle now stands on the block that was selected before it was turned on rather than on whatever the
  caret happens to sit on. A self-test step walks a block through the toggle, the counter, Find All and
  Replace All, and it fails at the first mark when a step is allowed to leave the block.
- **Release notes are read in the window they opened in**: both dialogs that show them — the note
  after an update and the one Help's check makes when a newer version is out — sized their notes by
  the number of lines there are to read rather than the room there is to read them in, so in a short
  window the box kept its full column of notes and the row that answers it, links and Close included,
  hung below what the screen shows. Each dialog now keeps what the window has left once its own
  heading, links and answer row are counted, and where the window is too short even for those it
  keeps a line of notes rather than none, because a scroll area with nothing to scroll is the one
  thing a reader cannot do anything about. Measured rather than assumed: the offer of a version holds
  168 points of itself around its notes, the post-update note 63, which is why the two take different
  allowances from the same window. The self-test reads both dialogs from the area's own rect at three
  heights, so neither dialog carries anything for the test to check.
- **The GUI self-test leaves the desktop alone**: `verilume --self-test` opened a real window in front
  of whatever the developer was working in, took the menu bar to itself, and kept the keyboard until
  it finished, so a run nobody asked to watch could not be run while anything else was open. The
  process now says before its event loop starts that the window server may never activate it, which
  leaves it without a Dock tile, a menu bar or a keyboard, and every window it opens is drawn at zero
  opacity and passes the mouse through to what is behind it. The window is still an ordinary live one
  of its usual size and it is placed where no display reaches: a window the toolkit considers hidden
  is painted on a slow timer instead, and half the suite waits on frames and resizes.
  `VERILUME_WINDOW=1` gives the plain visible window back for the run someone wants to watch, and a
  run that takes pictures was meant to be seen and stays as it was. One of the first steps proves the
  isolation on every run, reading the process's activation policy and every window AppKit knows for
  it. Measured over a full 406-step run with the window server watched the whole time: 2725 samples,
  the run never active, never frontmost, never with one window a display could show, and the
  application front at the start still front at the end.
- **A busy machine no longer spends a step's time in the GUI self-test**: every step of
  `verilume --self-test` has a 20 s budget, and it was counted on the wall clock, so a box running a
  compile, a backup or anything else failed steps that had used nothing. The sort of the 69 MB test
  file lost its step to `timed out` while its own job was still running, and the report blamed the
  app for what the machine was doing. The budget is now counted on the time the app spent with no
  background work of its own, which is what a step really waits on: the gap between frames is
  charged to the running step only while no job, task or file read is in flight. A step waiting on
  something that will never come still fails in the same 20 s, because an app with nothing running
  is free the whole time, and 300 s of wall time ends a wait however busy the app claims to be. The
  summary line says how many steps took over 20 s of wall time, so a run that was slow because the
  box was busy says so rather than looking clean. Measured on one 10-core machine with 60 CPU-eating
  processes running: before, 361 passed and 1 failed in 77 s; after, 362 passed and 0 failed in 92 s,
  with the patient step named on the line. On a free machine nothing changed but the line (55 s, no
  step over its budget).
- **The reconciliation printed a repair command that could not repair a campaign keyed by two
  fields**: `ledger --files --patch-dir DIR` names the run that applies each patch it wrote, and the line
  left the key out. A campaign corrected by `--key id,src` thus printed a command reading its patches by
  `id` alone — a run that finds several records of one id, refuses the patch, and leaves the file standing
  under a report that reads as answered. The command now carries the key the rounds were keyed by, and the
  `--json` row of a drifting file says the same in `key`, so a script builds the run the campaign needs.

- **A pattern with no folder in front of it matched nothing**: `ledger 'L*.jsonl'` and
  `repair --replay 'round*.jsonl'` answered `no files match` while the very same name written
  `./L*.jsonl` worked, because the listing that was to reach the files beside the command was asked
  to open a folder with no name at all, which is not a folder. A bare pattern now expands in the
  folder the command runs in, as the help has always promised, and its files come back as typed —
  `L1.jsonl` rather than `./L1.jsonl` — so one file named two ways is one round of a campaign
  instead of two.

- **A field a repair added came out packed, whatever the record looked like**: `repair` promises
  that what the file says about the fields nobody mentioned comes out as it went in, and a record
  written `{ "id" : 1,  "q" : "old" }` kept that spacing everywhere except in the member the repair
  appended, which arrived as `,"n":3`. The added field now takes the separator and the colon of
  the record it is joining, read from that record's own last member, and a removal takes the
  whitespace around its comma with it, so undoing an add gives back the bytes that were there
  rather than those bytes with a gap left behind.

- **A refusal named the round that first mentioned the record, not the one that asked about the
  field**: with `--patches` several rounds merge into one set of corrections, and each report
  carried the line and file where the record was first named. A campaign that adds a field in the
  second
  round was therefore told `{"id":2} has no field explaintion (line 1 of round1.jsonl)` while the
  first round never mentioned `explaintion` at all, which sends anyone auditing a campaign to the
  wrong file. Every field remembers the round it was said in, and the refusals, the fields no rule
  would write and the fields already correct are all reported against it.

- **Saving wrote over a file marked read-only**: the mark is what makes a document read-only, and
  the status bar's READ-ONLY switch turns that off, but nothing asked the file again when the write
  came — and an atomic save would not: it writes a new file and renames that over the target, which
  needs the folder's permission only. The result was a file still marked read-only holding different
  bytes, which is neither of the two things anyone meant. Every write (Save, Replace on disk, a
  sort, a column fill, a CSV rewrite) now says what it found and writes nothing: the edits stay in
  the window, and clearing the mark or File → Save As is the way on. The command line agrees:
  `replace --in-place` and `repair --in-place` name the mark and write nothing, and `--force`,
  which already answers a file another program changed, is how a script answers it.

- **`schema` named no field inside an object**: a path was compared against its parent with the dot
  still on it, so `user.age` was measured against a field called `user.`, none exists, and the rule
  meant to skip a field whose parent some records lack skipped every nested field instead. A record
  whose every object lacks `age` now says so, while `meta` missing outright is still named once as
  `meta` rather than as its three paths — the same suppression `shapediff` applies to the fields it
  names as added, dropped and turned optional.

- **Undoing a round that added two fields to one record restored nothing**: taking an entry out
  means taking its comma with it, and two neighbours reaching for the same byte were read as two
  corrections crossing, which the writer refuses. Only an undo named removals then, since a patch of values has
  no way to ask for one, and it met this on every record a round had grown by two fields or more — which is the
  byte a `--merge-patch` null reaches today, so the join is what makes that reading safe to write too. The run reported
  `restored 1 record of 3`, its own read-back found the fields still there, and the file stayed
  repaired with no way back short of editing it by hand. Entries going to one place are now joined
  into a single gap that takes one comma, so a round of any size is undone whole: 20 000 records
  with up to five added fields each come back byte for byte in 0.16 s. A record left alone for
  naming a corrected field twice is counted in the line that totals the run, since that count is
  the only sign a round did less than it was told to.

- **`repair --json` could not tell a new field from one that held `null`**: a record that never had
  the field and a record whose value was `null` both wrote `"before": null`, so the one thing a
  campaign reads out of that report — whether the round grew the corpus — was the thing it could
  not see. Each change now carries `added`, the same word the ledger uses for the same difference,
  and the run adds up the fields it gave to records and the ones an undo took out as `added_fields`
  and `removed_fields`. The text report says them in the notation its record lines already use:
  `+explaintion in 5 records, -tmp in 2 records`, one line naming up to six fields each way, since a
  column invented by a misspelling says its wrong name in every record it touched.

- **`repair` printed one line for every key the records file did not have**: a patch naming a column
  the corpus lacks is refused per record, and a key that no record holds is named per patch line, so
  a round built against the wrong file poured tens of thousands of lines into a terminal read from
  the top. It names twenty of each kind and then how many were left out, the shape `--verify`
  already used, and the line that totals the run now says how many fields were refused — a round
  kept to `--no-add` that wrote nothing has to read as one that was refused, not as one that ended.

- **`verilume-cli gaps` hid that its list can stop early**: the scan records a million gaps at most
  and marks the result, but no reader of the text report saw the mark, so a log with ten million
  gaps and a log with exactly a million printed the same thing. Where the list stopped is now said
  on stderr.

- **Two more reports ended at their limit in silence**: `validate` lists ten thousand JSON problems
  and `csv group` counts a million distinct values, and past either the output simply stopped, so a
  file with a hundred thousand bad lines read as a file with ten thousand, and a grouping whose rows
  did not add up looked like arithmetic rather than a ceiling. Where a run stopped is now said on
  stderr, the way the gaps list says it; the exit code was already 1, so no pipeline was ever told a
  truncated check was a clean one.

- **A repair could not say which round of a campaign asked for a key the file does not have**: with
  six patch files read at once the report named only the key, so finding the stale round meant
  opening all six, and an undo — which has no patch file at all — counted the miss without a line to
  go by. A key the file does not hold now carries the file and line that asked for it, which is the
  patch file of a round or the ledger an undo was read from, and `--json` writes `missing` as
  records with `key`, `patch_line` and `patch` rather than bare keys, the way `refused` and
  `protected` already do.

- **Chinese in file names was thin and blurred**: when the interface needed a system font for
  characters its built-in fonts lack, the Mac's list began with a font that is no longer there
  and fell through to its thinnest face, which reads as a smudge at interface sizes, and to
  Arial Unicode, which is wide and soft. The screen fonts of a script come first now (Hiragino
  Sans GB, then STHeiti Medium), and the thin and wide faces last.

- **File names in Chinese, Japanese, Korean and other scripts showed as boxes** (`季□□□.txt` in
  a tab): the interface looked for a system font only for the characters of a file's *text*, so
  a name in a script the built-in fonts lack stayed boxes until some text in some open file
  happened to ask for exactly those characters. The names the window is built around are asked
  for now — the tabs, the path, the recent list — and the long listings (the folder tree, quick
  open, search results, the members of an archive) a screenful at a time as they are drawn. With
  a Chinese interface nothing changed: it already loaded a font with its characters.
- **macOS: "Open With" Verilume said it cannot open the file**: a double-click in Finder, "Open
  With" and a drag onto the Dock icon answered that Verilume cannot open files of the Text format.
  macOS does not pass such a file in the command line: it sends an event that the application's
  delegate answers, and the window library Verilume builds with (winit 0.30) has no answer for it,
  so the file reached nothing and the launch looked like a refusal. The vendored winit takes the
  files from that event now, and they open in the window — including the file of a cold launch,
  which arrives before the window exists (`vendor/README.md`).

- **Go to symbol drew every symbol of the file and rebuilt the list every frame**: a file of 6,000
  functions asked the panel for 6,000 rows, and each frame it stayed open it copied the whole list
  and every name in it before finding the matches again, whatever had been typed. *Go to file*
  beside it caps its results at 60 and finds them again only when the query or the folder listing
  changes. An empty query lists the first 300 symbols now, with a line under the list saying so,
  the names are built once when the worker's reply lands, and the match is kept between frames. A
  typed query still reaches a symbol the window does not show, since the window is only what an
  empty query lists. One self-test step over a fixture of 6,000 definitions measures both ways: with
  the window 300 rows and a worst frame of 0.8–1.2 ms over its runs, without it 6,000 rows and
  9.9 ms, on this machine — a listing bounded rather than one that grows with the file. The one new
  text is in all 9 languages, and the step asserts the row count and that a query still reaches the
  6,000th symbol.
- **The Bookmarks window paid for every mark instead of the marks it showed**: Ctrl+F2 bookmarks
  every line a selection touches, up to the 50,000 a block takes, and the window listed all of them
  — line number, note box, the line's text, a remove button — while its cache of rows read a line
  of the file for each mark every time the document or its marks changed. Marking a whole log was
  therefore a window that could not be drawn: at 50,000 marks its worst own frame measured 631.3 ms
  against the 16 ms the design gives a frame. The list is virtual now, as the comparison, the
  archive and the folder lists are, drawing the rows the window has room for and reading a mark's
  line as its row is drawn, so the rows off screen cost nothing but the length of the scroll bar. A
  row's height and the width of the text column are settled before the list is walked, since a grid
  measured from the rows in view alone moves the note box under the cursor as the reader scrolls,
  and the row a note is asked for is revealed by the helper the keyboard-driven lists use. One step
  measures the parts apart: 631.3 ms with every row drawn, 93.5 ms drawn from a cache of 50,000,
  0.8–2.0 ms as it stands, and with the reveal taken away it finds no note at all — so the half
  that cannot be counted in milliseconds is proven by its absence rather than by the code.

## 0.26.0 — 2026-12-16

### Added

- **More ways to make multiple cursors, as in Sublime Text** (Edit → Multiple cursors):
  **Ctrl+Alt+Up / Down** adds a cursor on the line above or below, in the same column, which
  it keeps through shorter lines. **Alt+F3** selects every occurrence of the selection, or of
  the word at the caret, at once. **Alt+Shift+I** splits the selection into one per line, with
  the caret at each line's end. **Ctrl+click** adds a cursor too (Cmd+click on macOS), and a
  Ctrl+drag adds a selection. The search for Alt+F3 runs in the background, so it never blocks
  the window on a large file; up to 10,000 cursors at once (Find all lists more matches).
- With several cursors, **Up / Down** move them all, each keeping its own column, and
  **Ctrl+← / →** and **Ctrl+Backspace / Delete** move and delete by words at every cursor;
  with Shift the arrows select. Before, these keys went back to one cursor.

### Fixed

- **macOS: Chinese punctuation from Sogou, WeChat and other input methods** (#37): `。`, `，`,
  `！` and the rest came out as `.`, `,`, `!`. These input methods insert punctuation without
  composing it first, and the window library Verilume uses (winit 0.30) passed on only the key
  that was pressed. Verilume now builds with a copy of winit 0.30.13 that takes such text from
  the input method (`vendor/README.md`). Plain typing and keyboard layouts such as Russian
  still arrive as keys.
- **Zip files from Chinese, Japanese, Korean and Russian Windows** (#38): their file names
  were garbled in the list of files (`╨┬╜¿╬─╝■╝╨` for `新建文件夹`). Zip tools there write
  names in the system's code page (GBK, Big5, Shift_JIS, EUC-KR, CP866) without marking it.
  Verilume now tells which one from all the names in the archive, with the system's language
  as a hint, and the unpacked file's tab gets the real name too. Names in UTF-8 and Western
  names (code page 437) read as before.

## 0.25.0 — 2026-12-13

### Added

- **Compare binary files** (#33, File → Compare binary files…): two files compared byte by byte
  at the same offsets, of any size, side by side in the hex view. They scroll together, the
  bytes that differ are marked on both sides and on the scroll bar, F7 / Shift+F7 go through
  the differences, and a panel lists them with their offsets, lengths and first bytes, how many
  places and bytes differ, and whether the sizes do. Archives and compressed files are compared
  as they are on disk. The Compare two texts window switches to it when a file opened on a side
  looks binary, and File → Compare with… does it for a file in the hex view or a binary one;
  before, that compared their "lines". In scripts: `verilume-cli diff-bytes A B` (`-l` lists the
  places as CSV).

## 0.24.0 — 2026-12-12

### Added

- **The window opens where it was closed** (#35): at the same position and size, and maximized
  if it was. If that place is on no screen any more (a monitor was unplugged), the window opens at
  the usual place. On Wayland, where a program does not place its window, the size and the
  maximized state come back.
- **Compare two texts** (#33, File → Compare two texts…, also on the toolbar and the start
  screen): two sides, each a pasted or typed text or a file. A paste or a file that fills the
  second side, or the Compare button, opens side A as a tab with B beside it, in the side-by-side
  comparison with F7 / Shift+F7 and Save as .diff…. Before, the second side had to be a file
  saved on disk, and File → Compare with… did nothing without an open file; now it opens this
  window.

### Added (contributed by audichuang)

- **Traditional Chinese (Taiwan)** joins the interface languages (View → Language → 繁體中文). A
  first start on a system set to `zh-TW`, `zh-HK`, `zh-MO` or `zh-Hant` picks it; before,
  these got Simplified Chinese. On Windows it prefers Microsoft JhengHei for Chinese characters.

### Fixed (contributed by Bountyacaunt)

- On Wayland, a file opened from the file manager or another program brings the Verilume already
  running to the front, also when it is minimized. The file used to open in a window that stayed
  where it was.
- A file opened while an older Verilume is still running (after an update) goes to that window
  instead of a second one.
- On X11, a file handed to the running Verilume ends the launch feedback at once: a GTK desktop
  or program (Telegram, for example) kept the busy cursor for 30 seconds.

## 0.23.0 — 2026-12-09

### Added

- **Investigation cases** (File → Investigation case…): the lines of an incident from several
  files, local or remote, in a `.verilume-case` file to keep or hand on. **Edit → Add line to
  case** (Ctrl+Alt+F2) adds the caret's line or the selected lines with a note, and the Bookmarks
  window adds a file's bookmarks. The case keeps where each line is, its timestamp and zone, a
  hash and a short excerpt, never the files. **Check** tells which files grew, changed or were
  replaced and which lines are still in place, **Find moved lines** finds them again after lines
  were written above them, a click opens the file at the lines, and the case is sorted by time
  and saved as a Markdown report. `verilume-cli case CASE add FILE:LINE`, `show`, `check
  [--relocate]` (exit code 1 when a line is not in place) and `report`.
- **Search → Trace waterfall…**: the distributed traces of an OpenTelemetry (OTLP JSON), Jaeger
  or Zipkin JSON export, or of JSON log lines with trace and span ids and durations, listed
  slowest first, and the chosen one as a waterfall: each span under its parent with a bar for
  when it ran, errors in red, spans whose parent is not in the file marked. A click goes to the
  span's record, ▸ folds its children, and the log can be filtered to the trace. The caret's
  trace is chosen when the window opens. `verilume-cli traces FILE` lists the traces as CSV and
  `verilume-cli traces FILE TRACE_ID` prints one as text.
- **Private S3 objects**: `s3://bucket/key` (File → Open remote file or URL…, or on the command
  line) is read with the AWS keys of the environment or of `~/.aws/credentials` and
  `~/.aws/config` (`AWS_PROFILE`, session tokens too), each request signed with Signature
  Version 4: in place like a web file, or downloaded whole. The bucket's region is learned from
  S3's answer, `AWS_ENDPOINT_URL` points at MinIO, Ceph, R2 or another S3-compatible store, and
  without keys public objects open as before. The keys stay in memory and are never logged;
  errors name the problem (a wrong secret key, an unknown access key, an expired token, no
  permission) and where the keys came from. Investigation cases check S3 sources too.
- **Parquet and Arrow files**: a `.parquet` file, an Arrow IPC file (Feather v2) or an `.arrows`
  stream opens as a read-only table of its rows (CSV in a temporary copy, the first rows shown
  while the rest are read), with times in their zone, decimals exact and lists, structs and
  maps as text. **File → Parquet / Arrow file info…** shows its columns with their types, nulls
  and min / max from the footer's statistics, how Parquet stores each leaf (physical type,
  compression, sizes), its row groups (an Arrow file's record batches), its key-value metadata
  and schema; the columns checked open in a new tab as a table, or the file as JSON Lines with
  the nesting kept. Only the columns asked for are read, a row group at a time, so memory stays
  small. `verilume-cli parquet FILE` prints the same information (`--json`), and `--rows`,
  `--jsonl`, `--columns A,B` and `--head N` write the rows. A damaged file is an error that
  says so, never a crash. Parquet and Arrow support is the `parquet` Cargo feature, on by
  default.
- **Right-to-left text in reading order**: lines with Arabic or Hebrew are laid out by the
  Unicode Bidirectional Algorithm, each line on its own with its first letter's direction:
  right-to-left words read right to left with Arabic letters joined, and numbers and Latin words
  keep their order inside them. The caret, clicks and the selection follow the letters as they
  show, table cells are laid out the same way (aligned right when they start in Arabic or
  Hebrew), and rows without right-to-left letters cost nothing more. Explicit direction controls
  are not applied, so they cannot rearrange code ("Trojan Source"). **View → Right-to-left text
  in reading order** turns it off; kept across sessions.

### Added (contributed by Bountyacaunt)

- **Right-click menus in the text**: cut, copy, paste, delete and select all; highlight, filter by
  or filter out the selection or the word at the caret; submenus for converting the selection,
  encoding and decoding, bookmarks, folding and sorting. On the line numbers the menu works on
  whole lines (cut, copy, delete, duplicate) and bookmarks.
- **Right-click menus in the table**: a cell's value to copy or filter by, and on a row number the
  same line commands on the whole record, also one that spans lines.

### Fixed

- The id chips of a long line in the status bar (an OpenTelemetry export has several span ids on
  a line) no longer run under the fields on the right: as many as fit are shown.

### Fixed (contributed by Bountyacaunt)

- A right click with the menu already open, on a table header or in the hex view, opens it again at
  the pointer instead of only closing it.

## 0.22.0 — 2026-12-08

### Added

- **File → Log formats…**: a log format of your own, as a regular expression with a named group
  per column (`(?P<time>\S+ \S+) \[(?P<thread>[^\]]+)\] (?P<level>\w+) (?P<msg>.*)`). The
  window tries the pattern on the open log as you type it: what is wrong with it, the columns,
  how many of the first lines match, and the first rows split into the columns. A log whose
  first lines mostly match a saved format opens with **File → Open log as table**, field
  queries use its columns (`.level = ERROR and .logger = com.shop.Pay`), and `verilume-cli
  convert` and `query` read it too. The known formats come first. The formats are kept with the
  settings and go along with Help → Export settings.
- **Notes on bookmarks**: Edit → Note on this line… (Ctrl+Shift+F2) bookmarks the line and puts
  a note on it, shown over the line numbers. **Edit → Bookmarks…** lists the bookmarked lines
  with their notes, goes to one with a click, and copies or saves them as Markdown (a heading
  per bookmark with its line number and note, and the line in a code block). The notes are kept
  with the session and named sessions, and AI → Incident report from bookmarks reads them.
- **Search → Compare logs (before / after)…**: two open logs, or two time ranges of one (before
  and after a deploy), side by side: lines, time span and message patterns, and for web server
  logs the requests, 4xx and 5xx rates and p50 / p95 / p99 request times; then each message
  pattern's lines and share on both sides with the change in percentage points, biggest first,
  or only the patterns new in B or gone from A. N/A where a side has no data. A click on a
  pattern shows its first line, and the report copies or saves as Markdown.
  `verilume-cli compare-logs BEFORE AFTER` (or one log with `--a-to` and `--b-from`) prints it.
- **Smart alerts** in View → Alerts on new lines…: **more than N error lines in M minutes**
  (ERROR / FATAL / CRITICAL lines and a web log's 5xx responses, by the lines' times; once, and
  again only after they fell to half), **a message pattern the log has not had before** (against
  the last 32 MB before the alerts started; only warning and error lines unless unchecked), and
  **a request that takes longer than N seconds** (web logs with request times). **Mute** for 15
  minutes, an hour or until resumed; the lines are still listed and counted. The numbers are
  kept with the settings.
- **A SQL dump table's rows as a grid, CSV or JSON Lines**: right-click a table in File → SQL
  dump tables… for **Show its rows** (the first 100 in a grid under the list), **Open its rows
  as a table**, and **Save its rows as CSV… / JSON Lines…**. The INSERT values (several rows per
  statement, MySQL's backslash escapes, `_binary '…'`, `X'…'`, function calls) and COPY lines
  are split into columns named by the CREATE TABLE or the column list; NULL stays NULL, and
  numbers of number columns (and PostgreSQL's `t` / `f` of boolean ones) are numbers and
  booleans in JSON. `verilume-cli sqldump FILE rows TABLE [--format jsonl] [--limit N]`.
- **File → Open in hex view…** opens files straight in the hex view, and `verilume --hex FILE`
  does it from the command line (also into the Verilume already running). The hex view selects:
  Shift+arrows, Shift+click, dragging (past the edge it scrolls) and Ctrl+A; Home and End go to
  the start and end of the row. **Ctrl+C** copies the selected bytes as hex pairs, 16 to a line
  (up to 1 MB of bytes), and the right-click menu has Copy as hex, Copy the offset and Select
  all. The status bar counts the selected bytes.
- **A .rpm package** for Fedora, RHEL 10 and its rebuilds (AlmaLinux, Rocky) and openSUSE
  Tumbleweed, next to the .deb and from the same binaries: `sudo dnf install
  ./verilume-linux-x64.rpm`, on openSUSE `sudo zypper install --allow-unsigned-rpm
  ./verilume-linux-x64.rpm`. It requires the window libraries by name, so dnf and zypper bring
  them along, and the glibc version the binaries need, so RHEL 9 and Leap 15 refuse it instead
  of installing a program that does not start. The update window tells a copy installed from
  it the command and offers the download page. Contributed by Bountyacaunt (#28, after #27).

### Changed

- **The AI windows have room**: AI → AI settings… opens in the middle of the window instead of
  its corner, wider, with its fields in three framed groups (Connection, How it works, Privacy),
  wider fields with space between the text and their border, and rows and buttons apart. The
  find bar's Pattern from a description window and the Ask Verilume panel got the same padding;
  the panel's question field is three lines tall with a larger Ask button on the right, and the
  buttons under an answer are no longer squeezed.
- **Threads read a large file on Windows through handles of their own**, so the background line
  index and whole-file searches are no longer held back by one another: Windows serializes the
  reads of a file handle opened for synchronous I/O. On a 24-core PC with a 4 GB file in the
  cache, the line index went from 4.7 to 16.5 GB/s and a literal search from 4.6 to 8.3 GB/s;
  reading past the cache from an SSD, eight threads went from 0.6 to 0.9–1.1 GB/s.

### Fixed

- **Undo and redo move bookmarks back** with the text: after undoing a typed line above a
  bookmark, the bookmark used to stay at its new offset, in the middle of another line, and
  disappear from the line numbers.
- **`verilume-cli` reads a time without seconds** in `--from` and `--to` (`filter`, `count`,
  `levels`, `slice`), as the help shows it: `--from 14:30` used to stop with "not a time".
- **serde_json 1.0.157** for two advisories (RUSTSEC-2026-0649 and -0650): a reply from an AI
  provider nested deeply enough could overflow the stack.

## 0.21.0 — 2026-12-07

### Added (contributed by Bountyacaunt)

- **View → Toolbar**: icon buttons under the menu for new, open, save, cut, copy, paste, undo,
  redo, find, replace, go to line, find in files, filter, word wrap, font, line numbers, the
  column ruler, spaces and tabs, line breaks, the table, hex and split views, read-only, follow
  and the command palette. Toggles show pressed while on, and the buttons that do not fit the
  window go into a » menu. Off by default. Edit → Cut, Copy and Paste are in the menu too.
- **A CSV toolbar under the tab bar** takes the place of the table's own bar: Text, Comma,
  Semicolon, Tab, Pipe and Custom (a character of your own) split the document into columns,
  Columns ▾ has the selected column's commands, and the rest checks rows, sorts, removes or
  counts duplicate lines, joins tables, exports and opens the Header menu. It is always there
  over a table; View → CSV toolbar shows it over text too.

### Changed (contributed by Bountyacaunt)

- **The result of a save goes to the status bar** and fades, like exports and copies, instead of
  a banner over the text that pushed it down and stayed until dismissed. The same goes for
  replace, sort, deleting columns and the other writes to disk. A save that took under a second
  no longer says how long it took. A save in another encoding that had to write some characters
  as `?` or `�` still shows a banner, since that is a loss.

## 0.20.0 — 2026-12-06

### Added

- **Find All: Matching lines ▾ and Matches ▾ menus** save to a file, copy, or open in a new tab
  every line with a match, or only the matched text (or a capture group of it), one per line.
  The new tab is a document of any size to edit and save (Save asks where); Copy takes up to
  100 MB. The Save lines…, Copy lines and Save matches… buttons moved into these menus.
- **A + button on the tab bar** opens a new tab (Ctrl+N). It comes right after the last tab,
  followed by the ▾ list of all tabs, and both stay at the right end once the tabs do not fit.

### Added (contributed by Bountyacaunt)

- **View → Column ruler**: a scale above the text with a tick for every column, a number every 10
  (counted from 0) and the caret's column marked. It follows tabs, wide characters, wrapped rows
  and horizontal scrolling, and each pane of a split or comparison has its own. Off by default.
- **View → Show line breaks and end of file** is a switch of its own: LF, CRLF and CR show as
  `↓`, `↵` and `←`, and the end of the file as `[EOF]`. **View → Show whitespace and line
  breaks** is now **Show spaces and tabs**. Whoever had whitespace shown keeps seeing the line
  breaks. The marks have a colour of their own, so they no longer look like control characters.
- **The line numbers stand apart from the text**: a tinted gutter with a thin line next to the
  text, and a background behind the caret's line number. In the light theme the gutter and the
  text had almost the same background.

### Fixed

- **A double click on a table cell right after another click** opens the cell for editing. egui
  counted it as a triple click when the earlier click came less than 0.6 s before, and nothing
  happened. The same goes for a double click on a column's border, which fits the column to its
  content.

## 0.19.1 — 2026-12-05

### Fixed

- **An Anthropic API key of the organization** (not scoped to a workspace) no longer fails with
  HTTP 400 asking for the `anthropic-workspace-id` header: **AI → AI settings…** has a
  **Workspace ID** field for Anthropic, sent with every request and with the model list (empty:
  `ANTHROPIC_WORKSPACE_ID`, if it is set), and `verilume-cli ask` takes `--workspace ID`. The
  error now says where to enter it.
- **Esc in the table view closes the find bar**, as in the text view. The first Esc drops the
  selected columns and the next one closes the bar. The Esc that cancels a cell edit only
  cancels the edit.

## 0.19.0 — 2026-12-05

### Added

- **Ask Verilume** (**AI → Ask Verilume…**, Ctrl+K): an optional AI assistant for reading,
  searching and editing the open file in your own words. It never reads the file: a request such
  as "find all errors" becomes Verilume's own steps (the level filter, Find All with a regular
  expression it writes, a field query, the time histogram, message patterns, the lines around a
  line, the values a pattern matches counted like `grep -o | sort | uniq -c`, and for CSV
  tables the rows that meet conditions, a column's statistics and rows per value), which run on
  your computer and show their results where they always appear; the model
  gets only the file's first lines and the steps' short results (counts and at most 20 lines
  each), so a 50 GB file costs as little as a small one. Steps that only read run without
  asking (with a cloud provider once you allow it); a change to the file (Replace All, deleting
  lines, replacing a few lines) is shown with a preview and made only when you click **Apply**,
  and Undo takes it back. Answers link to the lines they mention. A question may take up to 8
  steps, so it can investigate ("when did the errors start?"), or one step for small models.
  **Bookmark these lines** under an answer turns the lines it names into bookmarks (the
  evidence, F2 between them), and ★ on a step saves its search to the saved searches.
  **AI → Explain the selection** explains the selected lines (what they say, the likely cause,
  what to check next); **AI → Incident report from bookmarks** writes a Markdown report from the
  bookmarked lines and their context, and **Open in a new tab** puts an answer in a new document
  to edit and save.
- **`verilume-cli ask FILE QUESTION`**: the assistant for scripts, with the provider set up in the
  app (or `--provider`, `--model`, `--url`): the steps run on your computer, each is printed on
  stderr and the answer on stdout (`--json`: the answer, the steps with their counts and lines,
  and the tokens). `--plan` prints the first step planned without running it. It never changes
  the file.
- **AI → AI settings…**: providers through their own API: Anthropic (Claude) natively, and
  OpenAI, Google Gemini, Mistral, DeepSeek, xAI, Groq, OpenRouter, Qwen, Kimi and GLM, or a model
  on your own computer with Ollama, LM Studio, llama.cpp or vLLM, through the OpenAI-compatible
  API; models are listed from the provider, and **Test connection** checks that the model can
  call tools (otherwise it plans one step as JSON). Off until you choose a provider; nothing is
  sent before. Keys stay in the system keychain (Windows Credential Manager, the macOS keychain,
  the Secret Service) or, in portable mode, in an encrypted file that moves with the copy,
  optionally locked with a passphrase; a key in the provider's environment variable works too.
  Lines sent to a cloud provider pass through Share safely's redaction first, one question sends
  at most 16 KB of file text (adjustable), Verilume shows what it will send before the first
  request to each provider, and a journal of what was sent is kept only if you turn it on.
- **AI** button in the find bar: describe what to find ("IPv4 addresses", "durations over 2
  seconds") or select example lines, and the AI writes the pattern. Verilume compiles it (an
  error goes back to the model to fix), checks that it matches every example line and says how
  many of the file's first lines it matches; **Use** puts it in the find field, **Find All**
  runs it.

## 0.18.0 — 2026-12-04

### Added

- **Select lines from the line numbers**: a click on a line number selects the whole line, a
  drag over the line numbers selects whole lines, and Shift+click selects from the anchor's line
  to that one, as in VS Code and Notepad++. A press in the narrow gap between the line numbers
  and the text puts the caret at the line's start; before, a press there did nothing, and a
  selection from a line's first character had to start on that character (suggested in
  discussion #20).

### Changed

- A double click on a table cell edits it in place, as Enter does, the way spreadsheets work.
  Before, it opened the cell in the text view; Ctrl+T (or the toolbar's **Text view**) still
  shows the cell there. A value with line breaks, a very long row and a read-only file open in
  the text view as before (suggested in discussion #19).

### Fixed

- With word wrap off, a selection dragged past the right or left edge of the text scrolls the
  text that way while the button is held, faster the farther out the pointer goes; Alt+drag
  does too. Before, the view stayed put while the selection went on past the edge, out of
  sight (issue #21).
- **Esc** closes the find bar again. Pressed in the find or replace field, it closes the bar and
  the text keeps its selection; in the text, an Esc with no selection or extra cursors to drop
  closes the bar (then zen mode). Before, Esc only took the focus out of the field, and the bar
  closed only with its × button (suggested in discussion #20).
- In the table view, Find next (and Go to line, a Find All result, an undo) scrolls sideways to
  the cell it lands on. Before, only the row came into view, and a match in a column out of
  sight had to be found with the horizontal scroll bar (discussion #20).
- A click on a scroll bar's thumb no longer moves the view: the thumb stays where it was
  grabbed, and a drag moves it as far as the pointer moves. Before, the view jumped to put the
  thumb's middle under the pointer. A click on the track elsewhere still goes there. This holds
  for the text, table and hex views (discussion #20).
- File dialogs (Open, Open folder, Save as, Compare with and the others) belong to Verilume's
  window. Before, a click on Verilume while one was open put the dialog behind it, and Verilume,
  waiting for the dialog, looked hung (discussion #20).

## 0.17.0 — 2026-12-03

### Added

- **Edit a table cell in place**: in the table view Enter opens the caret's cell in a text field
  over it, and typing over a cell replaces its value. Enter saves and goes down, Tab and
  Shift+Tab save and go right and left, Escape cancels, and a click elsewhere saves. Each
  saved cell is one undoable edit; a quoted field stays quoted, and a value with the delimiter,
  a quote or spaces at its ends is quoted. A value with line breaks opens in the text view, as
  a double click does (suggested in discussion #19).
- **Match counter in the find bar**: "3 of 1,204" next to the find field shows how many
  matches the whole file has and which one Find next or previous selected. The first Find next
  with a pattern starts the count on a worker, about as fast as Find All (4 GB a second on
  cached files), and the total grows while it runs; typing in the field starts nothing, and a
  new pattern or an edit cancels it. Complete Find All results give the numbers right away.
  Files read over SSH or the web are not counted (suggested in discussion #20).
- **▾ at the right end of the tab bar**: a list of every open tab, opened on the active one,
  to pick a tab with the mouse when the bar cannot show them all. It works in the text and the
  table view (suggested in discussion #20).

### Changed

- In the table view the arrow keys move the caret from cell to cell, and the table scrolls to
  keep it in view; they used to scroll the table. Home and End go to the row's first and last
  cell, PageUp and PageDown move a page of rows, Ctrl+Home and Ctrl+End go to the first and the
  last row. Up and Down keep the column through rows with fewer fields. Ctrl+arrows scroll the
  table as the arrows did (suggested in discussion #19).
- **Ctrl+F** selects the text in the find field: the old pattern, or the selected text it has
  just put there. Typing a new pattern replaces it instead of adding to it (suggested in
  discussion #20).

### Fixed

- A table whose header has one field more or less than its rows shows that header. Rows that end
  with a delimiter (`"a","b",`), or a header that names a column more or less than the rows hold,
  made Verilume take the header for a title before the table: it was hidden and the first data
  row became the header. This holds for the table view and for `verilume-cli csv`, `convert` and
  `validate` (which now reports the rows' other field count).
- **Update now**, the update check and files opened from `https://` or `s3://` go through the
  system's proxy: on Windows the one in Settings → Network & internet → Proxy, on macOS the one
  in the network settings. VPN and proxy programs (Clash, v2rayN and the like) set it, and
  Verilume connected directly, so where GitHub's download server is slow or blocked without the
  proxy, the update failed (an update failing behind a VPN was reported in discussion #19).
  `HTTPS_PROXY`, `HTTP_PROXY` and `ALL_PROXY` still come first, and SOCKS5 proxies work now too.

## 0.16.3 — 2026-12-02

### Fixed

- With more tabs than the window holds, the tab bar scrolls to the tab that becomes active: a
  newly opened file, a tab picked with Ctrl+Tab or Ctrl+1…9, or one clicked while partly out of
  sight. Before, a new file's tab was added out of sight at the end of the bar. Scrolling the
  bar by hand is left alone until another tab becomes active.
- In the light theme the table view's toolbar (Delimiter, First row is header, the column
  count) was a near-black strip with dark grey text on it. It is light now and easy to read.
- The Ctrl+Tab list fits in the window and keeps the picked tab in view. With twenty-odd tabs
  it ran past the bottom of the window. While the list is open, Ctrl+Shift+Tab steps back; it
  stepped forward.
- F4 and Shift+F4 scroll the Find All results, the filter view and the Find in files list to
  the current entry, which went out of sight after a screenful of steps. Find in files marks
  the current hit, and a new search starts F4 from its first hit instead of the old list's
  position. The arrow keys scroll the archive file picker the same way.
- A long notice in the status bar (such as “Saved the differences as … Compressed to 174 B.”
  with Open and Show in folder) no longer covers the line, selection and encoding fields: it is
  cut short with “…” and shows in full on hover.
- In a table with a header row, the vertical scroll bar's thumb fills its track when every row
  is on screen, and a click on the track no longer shows the header row as a data row.
- An untitled tab no longer shows an empty tooltip.

## 0.16.2 — 2026-12-02

### Fixed

- **Verilume.app** downloaded with a browser no longer opens as “damaged” on Apple Silicon Macs,
  with only **Move to Trash** offered. The app is now signed as a whole (ad hoc: it is still not
  notarized by Apple), so the first launch can be allowed under **System Settings → Privacy &
  Security → Open Anyway**. If macOS still calls it damaged,
  `xattr -dr com.apple.quarantine /Applications/Verilume.app` opens it.
- A file opened while Verilume was minimized (a double-click in Explorer, `verilume FILE`) now
  brings the window back and opens in a tab. Before, nothing happened until the window was
  restored by hand.
- With more tabs than the window holds, the tab bar's scroll bar no longer covers the tab
  names: it has a strip of its own under them.

## 0.16.1 — 2026-11-29

### Fixed

- Verilume closed soon after **View → Structure (JSON / XML)** was opened when the interface was
  in Russian or Uzbek: the panel's path row was wider than the panel (“Перейти” and “O'tish” are
  wider than “Go”), so the panel grew a little every frame until the text beside it had no room
  left, and the text view then stopped on an impossible position. The row now fits the panel,
  the side panels (folder, structure, fields) take at most 60% of the width beside them, and
  the text view no longer stops when it is left without room.

## 0.16.0 — 2026-11-29

### Added

- On Linux and macOS a file on a network mount (NFS, SMB, sshfs and other FUSE mounts, WSL2's
  `/mnt/c`) is read in chunks by a loader thread, as Windows reads network drives, so a slow
  server cannot stall the window. It was read like a local disk, with missing blocks read on
  the UI thread. The status bar's **File access** shows `chunked` for such a file.
- `verilume --version` and `verilume-cli --version` (or `-V`) print the version and exit with 0,
  for package managers, bug reports and scripts.
- `verilume-cli COMMAND --help` (or `-h`, also `verilume --COMMAND --help`) prints only that
  command's part of the help: its entry, the notes that apply to it (the `CONTEXT` options of
  `filter` and `levels`, `--json`, several files) and the exit codes. After `--`, or as an
  option's value (`filter -e --help`), `--help` is still text to find.
- **Share safely** and `verilume-cli redact` hide tokens that their prefix gives away, also alone
  in a line with no name in front: GitHub tokens (`ghp_`, `gho_`, `ghu_`, `ghs_` including the
  longer JWT kind GitHub has issued since 2026, `ghr_`, `github_pat_`), AWS access key ids
  (`AKIA…`, `ASIA…`), Slack tokens (`xoxb-`, `xoxp-`, `xapp-`, `xwfp-`, rotating `xoxe.`),
  Stripe secret and restricted keys (`sk_live_`, `rk_test_`, …) and Google API keys (`AIza…`).
  Publishable Stripe keys (`pk_`) are public and stay.
- More files open with colours: `.jsonc`, `.webmanifest` and Jupyter's `.ipynb` as JSON;
  `.xsl`, `.xslt`, `.rss`, `.atom`, `.kml`, `.gpx`, `.resx` and `.nuspec` as XML;
  `.editorconfig`, `.gitconfig`, `.gitmodules`, `.npmrc` and `.env` files (`.env.local`, …) as
  INI; `.envrc` as shell. JSON's highlighting shows `//` and `/* */` comments (`.jsonc`,
  `tsconfig.json`, VS Code's settings) as comments.

## 0.15.0 — 2026-11-26

### `verilume-cli` made consistent before 1.0

From 1.0 on, the commands, options, exit codes and machine-readable output will not change
before 2.0. The renamed options below keep their old names until 2.0, hidden from the help.

- `--json` always means one JSON record per line now. `format` takes `--style pretty|minify`
  (was `--json pretty|minify`) and `validate` takes `--as csv|json|jsonl` (was `--json` and
  `--lines`).
- Options Verilume invented have one name and meaning each: `convert --kind` (was `--from`, which
  elsewhere is a time), `slice --with-header` (was `--header`, which elsewhere says a table has
  one) and `diff-table --on COL` / `--left-on COL --right-on COL` as in `join` (was `--key` and
  `--key-b`). Options known from grep, diff and sort (`-n`, `-w`, `-v`, `-i`, `-q`, `-U`, `-r`,
  `-u`) keep their meaning in each command.
- The exit codes are listed per command in USAGE.md: 0 done, 1 nothing found (for the diff
  commands and `validate`: the files differ, or there are problems), 2 an error. `split` of an
  empty file now exits with 1, as it writes no parts.
- CSV headers are all snake_case: `patterns` writes `first_offset` and `last_offset` (were
  `first offset`, `last offset`), `csv … group --sum COL` writes `sum_COL`, `mean_COL`, `min_COL`
  and `max_COL` (were `sum of COL` and so on), and `pivot` ends with a `total` column (was
  `Total`). The same headers are in the app's exports.
- JSON records have no spaces, as `filter --json` always wrote them: `jsonl --fields` and CSV →
  JSON Lines write `{"a":"1","b":"2"}` (were `{"a": "1", "b": "2"}`), and CSV → JSON writes one
  record per line, as JSON Lines → JSON does.
- `values` and `gaps` write times as the file writes them (`2024-05-01T10:00:00.120Z`,
  `10/Oct/2000:13:55:36 -0700`), as log → CSV already did; they were reformatted as
  `2024-05-01 10:00:00`. The app's export of a field's values does the same.
- USAGE.md says what scripts can rely on from 1.0 until 2.0 (commands, options, exit codes, CSV
  headers and columns, JSON fields, the encoding and line breaks of `-o` files) and what can
  change in any release (text written for people, help and error messages, speed).
- The windowed `verilume` runs a script command only with two dashes (`verilume --sort FILE`), so
  `verilume sort` opens a file named `sort`. `verilume-cli` takes both forms, and `verilume --help`
  points to `verilume-cli --help` for all commands instead of listing eight.
- `split --size` takes `MiB`, `GiB` and the like too; the help says that sizes are binary
  (`100MB` is 100 × 1,048,576 bytes). `gaps --min 1M` is an error rather than a minute, since `M`
  could be a month: minutes are `m` or `min`.

### Changed

- Saving in UTF-8 or UTF-16 writes the characters that could not be read in the file's encoding
  as “�”, as the editor shows them, and says how many there were. 0.14.0 wrote them as “?”, which
  cannot be told from a real question mark afterwards. Windows-1251, Windows-1252 and ISO-8859-1
  have no “�”: saving in them still writes “?” and counts those characters with the ones the
  encoding lacks.

## 0.14.0 — 2026-11-25

### Faster (contributed by Jahongir Qurbonov)

- Counting a file's lines, which line numbers, the scrollbar and Go to line wait for, is about
  twice as fast: newlines are counted 16 bytes at a time (SSE2 on x86-64, NEON on ARM).
- A large file on a local disk has its lines counted on several threads (up to 8), in file
  order, so the top is still ready first: on Linux about three times as fast again for a file
  in the system's cache. On Windows, where the reads of one file queue up, it adds little to the
  faster counting above. Network drives, rotating disks (recognised on Linux, as are most USB
  hard disks), removable drives on Windows and remote files keep one reader, and
  `VERILUME_INDEX_THREADS=1` turns the threads off.
- Typing stays fast in a document with many pieces (after a large Replace All or paste) and
  while a search runs in the background: from milliseconds to microseconds per key, and from
  about 50 ms to about 1 µs after a 100 MB paste. A Replace All with many matches is prepared
  in a fraction of the time and no longer stalls the window when it is applied.
- Replace All with `$1` style replacements is about a third faster.
- Find All, filters and `verilume-cli` filter, grep, count and extract search a local file over
  64 MB on up to 4 threads, with the same matches in the same order: about 1.5 times as fast
  for case-insensitive text, up to 1.3 times for regular expressions with a literal part, and
  2.5 to 3 times in UTF-16 and Windows-1251 files. `VERILUME_SEARCH_THREADS` sets the number of
  threads (1 to turn it off).

### Faster column statistics

- A CSV column's statistics (the table view's column menu, `verilume-cli csv FILE stats COL`)
  take less than half the time: on a 2 GB file 6.3 s instead of 14 s for a numeric column and
  3.8 s instead of 9.7 s for a text column, with the same results.

### Fixed

- Saving in another encoding says how many unreadable bytes were written as "?", and keeps the
  choice about lone CR characters; before, they always became line breaks.
- **Convert to LF** and **Convert to CRLF** work on a file whose line breaks are CR only (old
  Mac files); before, the file was saved unchanged.
- On Linux and macOS, a file only you can read is no longer readable by others while it is
  being saved: the temporary file now has the file's permissions from the start.
- **Make portable** moves the recovery journal of unsaved edits to the portable folder too, so
  edits are journaled on the stick and offered from there after a crash.
- When a save fails and another program changed the file meanwhile, the tab says the file
  changed instead of showing your edits over the changed file.
- A running Replace preview stops when you start another one, change the search or the
  replacement, or edit or close the document, and an older preview no longer replaces a newer
  one.
- Two table comparisons started at the same moment no longer mix up each other's results.
- A log read from a command (Docker, SSH, kubectl) no longer joins a last output line without a
  line break to the next error line.
- A screen of a remote (SSH) file that spans several blocks is fetched with one request, not
  two, however the threads are scheduled.
- `verilume-cli convert --to csv` converts a JSON array written on one line, or with items spread
  over several lines, at any size; before, it wrote only an empty header.
- `verilume-cli saved --settings FILE` says when FILE is not a Verilume settings file (exit code 2)
  instead of printing nothing.

- In a UTF-16 file, a regex match longer than 1 MB that ran past the end of a 16 MB search
  window was found one character late: search showed it short, and Replace All left its first
  character unchanged.
- In a UTF-16 file, a character made of two code units (an emoji, for example) that lay across
  the edge of a 16 MB search window counted as two unknown characters, so a search could miss a
  match there.

## 0.13.0 — 2026-11-24

### Fixed: an idle window used a third of a CPU core

- With nothing happening, Verilume repainted its window as fast as it could (about 725 frames a
  second, 33–53 % of one core), because it sent the window title to the system on every frame.
  An idle window now uses no CPU, which matters most on a laptop's battery.

### Fixed: data safety (found by an audit before 1.0)

- Closing the window while a save was running exited without asking about unsaved changes. It
  asks now.
- Unsaved edits are kept in the recovery journal until a save succeeds (it went when the save
  started), and a journal restored after a crash stays until the document's own one is
  written. A journal write that failed no longer leaves the typed text in twice, and a write
  still running when the journal was dropped no longer brings it back as a false "did not close
  properly" offer.
- **Save text as** from the recovery window, for a file that changed on disk since, scrambled
  the text; it saves only what you typed and says so.
- Saving a file that another program changed after it was opened (a log that grew) asks first;
  before, the new lines were dropped.
- A failed Save As of an untitled document made its text unreachable.
- Undo and redo during a save, a large Cut copied in the background, a follow-mode reload while
  typing, and "on disk" operations on an unpacked or remote copy could lose text.
- After Replace All the caret could be left past the end of the text or inside a character,
  which could crash Base64 decode or hang typing with several cursors.
- Line commands, block Backspace, the column editor and Replace All (`^`) took a file's byte
  order mark as part of line 1. With several cursors, Backspace, Delete and the arrows split
  CRLF line breaks. The column editor's "down to the end" from inside a long line dropped the
  rest of that line.
- Searching a UTF-16 file with an odd number of bytes never ended; Replace All in a selection
  that ends at the start of a line no longer changes that line too.
- An unreadable settings file is no longer replaced by the defaults; settings and sessions are
  written whole or not at all.
- A file set to **View → Highlight as** INI in 0.4–0.6 keeps that choice again (it was dropped
  since 0.7 renamed the language). Settings, sessions and journals written by every earlier
  release are now checked by tests.

### Demos

- `verilume --demo DIR --demo-for devops|data|dba|soc` records a short demo for each kind of
  user on a sample file it makes itself.

### Command line

- `--` ends the options (a pattern may start with a dash), and negative numbers are values.
- `--json` works with several files, and `validate FILE --json` checks strict JSON again.
- `-o` with several input files is an error instead of keeping only the last file's lines;
  `--out-dir` is created when missing and never overwrites one input's output with another's.
- `replace` without `-E` uses the replacement as written (`C:\new` stays a path).
- `jsonl --fields` reads logfmt keys and web server log columns, not only JSON keys.
- `replace --in-place` works with Git Bash paths like `E:/logs/x.log`.

## 0.12.0 — 2026-11-23

### One query for every structured log

- **Field queries** (the search bar's **{}**) read logfmt lines and, by their columns, web
  server and syslog logs, besides JSON Lines: `.status >= 500 and .method = POST` on an nginx
  log. Conditions now join with `or`, `not` and parentheses as well as `and`; `in (a, b)` checks
  a list; a time value compares as a time, and one without a date with the time of day
  (`.time >= 10:00 and .time < 11:00`). A mistake is reported with the character it is at.
  `verilume-cli query FILE -q …` (also `jsonl`) does the same.

### Fixed

- Times typed without seconds (`14:30`), dates alone (`2024-05-01`) and dates with such a time are
  accepted by the time range, Go to time and Export lines by time, as their hints said; before,
  only times with seconds were.

### Share safely

- **File → Share safely…** hides secrets and personal data in the selection (or the whole
  document) before you paste it into an issue or a ticket: tokens (Bearer, Basic, JWT),
  Authorization, API key and Cookie headers, secrets in URLs (`?token=`, `&sig=`), named secrets
  (`password=`, `"secret": "…"`), e-mail addresses, and on request IP addresses and your own
  patterns. Each value becomes a label like `<email-3f9a2c>`, the same for the same value in one
  export and not reversible. A preview shows the first lines exactly as they will be written,
  with counts; then **Copy** (up to 4 MB) or **Save as…** (any size, streamed). The rules find
  common secrets, not every one, so look before you share. `verilume-cli redact FILE` does the
  same in scripts.

## 0.11.0 — 2026-11-14

### CSV records with line breaks

- **One row per record**: in the table view, a record whose quoted fields hold line breaks is
  one row, with the line it starts on in the gutter, instead of a row per line. A background
  pass (about 1 GB a second, one byte of memory per 64 KB) finds where records start, so
  scrolling, jumping and the scrollbar work from any point of a huge file.
- The delimiter, the lines before the table and the header row are detected from records
  too, so a file whose first records hold line breaks no longer takes its header for a title.
- **Split file…** cuts a CSV shown as a table only between records, so no part ends inside a
  quoted field, and a number of lines counts records; **Repeat the header row in every part**
  (on by default for a table with a header) starts each part with the column names, as Excel
  needs. `verilume-cli split` does this for `.csv` and `.tsv` files (or with `--csv`;
  `--repeat-header` for the header). Column names, the Add column preview and the
  header that Row checks writes with the problem rows read the first record, not the first
  line.
- **Filter by a column** reads records: a match counts in the field it is in, also on the
  second line of a record, and a kept record keeps all its lines.

### Files truncated while open (Linux, macOS)

- A local file is read in 64 KB blocks on demand instead of being mapped into memory, so
  another program truncating it while it is open (logrotate's `copytruncate`, a script
  rewriting it) can no longer crash Verilume with SIGBUS: reads past the new end fail and the
  file is offered for reloading. Background work already read this way. Measured on a 1 GB
  file: the first screen takes the same time, frames 0.2–0.8 ms more (well under the 16 ms of a
  frame), and the block cache holds up to 64 MB. Windows keeps the mapping, since it does not
  let a mapped file be truncated.

### Syntax colours after a jump

- In a large file of code, SQL or HTML, a background pass from the start keeps the highlighting
  state every 64 KB, so after a jump (or a scroll into the middle of a long INSERT line) the
  rows start in the comment or string they are in, instead of guessing from 64 KB above,
  which could swap the colours of strings and code. 200–700 MB a second, about 40 bytes of
  memory per 64 KB.

### Release files you can check

- Every release file has a signed build provenance (SLSA): `gh attestation verify FILE --repo
  guangzhuwu/Verilume` checks that it was built by this repository's workflow from the tagged
  source. `verilume-sbom.cdx.json` lists the Rust libraries inside Verilume (CycloneDX).

### Lone CRs

- In a file that mixes lone CRs into LF line breaks (the status bar says Mixed), **Line
  endings on save** offers **Lone CR characters become line breaks too**: converting to LF or
  CRLF then turns every CR without an LF after it into a line break, so one save makes such
  a file regular. Without it lone CRs stay as they are, as before.

## 0.10.0 — 2026-11-13

### Container and service logs

- **File → Open container or service log…** lists Docker (or Podman) containers, Kubernetes
  pods and systemd services, on this computer or on a server over SSH, and opens the chosen
  one's log: the last N lines, the last N minutes or all of it, followed as it grows or read
  once. Kubernetes pods show their status and restarts; a pod's container or all of them can be
  chosen, and its run before the last restart, where a crash's error is. A container's stderr
  comes in the same tab, and the journal's times are ISO 8601 for the time tools. Only lists
  and logs are read; closing a followed tab ends its command.

### Alerts on new lines

- **View → Alerts on new lines…**: patterns for a followed log (text or regex). Each line added
  from then on that matches one is listed, counted on the tab and in the status bar, and
  announced with a system notification and a sound — at most one every ten seconds, the lines in
  between counted in — and the taskbar button flashes when Verilume is in the background. On
  Windows a click on the notification goes to the line. Growing files, pipes, `tail -F` over
  SSH and container logs all alert.

### SQL dumps

- **File → SQL dump tables…** lists the tables of a mysqldump (MySQL, MariaDB), a pg_dump in
  plain format or an SQLite `.dump` with their rows and sizes, read in one pass (a 1 GB dump in
  about a second); a click goes to a table's CREATE TABLE. One table or several are saved as a
  file that restores on its own (with the dump's settings, and for PostgreSQL the sequences and
  the functions they need), or opened in a tab; **Split into a file per table…** writes files
  that restore the whole dump in the order of their names. `verilume-cli sqldump FILE tables`,
  `extract TABLE` and `split` do the same in scripts. Checked against real MySQL 8.4 and
  PostgreSQL 16 dumps: every table restores on its own, and the split files restore the same
  database.

## 0.9.0 — 2026-11-13

### Web server logs, summed up

- **Logs split into columns**: nginx and Apache access logs, AWS Application and Classic Load
  Balancer logs, IIS logs and syslog (RFC 3164 and RFC 5424) are recognised from their first
  lines, and **File → Open log as table** (Open logfmt as table before, which it still is for
  logfmt) splits them into a table with a column per field.
- **Web log report** (Search → Web log report…): the top URLs, the requests and 5xx errors per
  minute with a chart, and the slowest requests, from one pass over the log (a 1 GB log in under
  2 seconds). A URL filters the file to its requests, a minute or a slow request goes to its
  line, and each report opens as a table or is saved as CSV.
- **`verilume-cli report FILE`** prints the reports (`--urls`, `--minutes` or `--slow` gives one
  of them as CSV), and `verilume-cli convert FILE --to csv` converts these logs.

### Remote files without downloading them

- **Read only what is shown**: a file on the web (`https://…`, public `s3://…`) or on an SSH
  server opens without being downloaded: a 50 GB log opens with its first megabyte read, and
  jumping to its end or middle fetches only the parts around it. The status bar shows how much
  was read. A web server that sends only whole files gets a download, as before.
- **Searches run on the SSH server**: Find, Find next and Find all on a file read over SSH run
  `grep` on the server, so only the matches come over.
- The whole file and "its last N MB, then follow" are still in File → Open remote file or URL…
  Line numbers past the first megabyte are estimates (~), since counting them would read the
  whole file.

## 0.8.1 — 2026-11-13

### At home on your system

- **Light or dark like the system**: **View → Theme → Same as the system** is the default for a
  new installation: Verilume is light or dark as Windows, macOS or the Linux desktop is set, and
  switches with Windows and macOS. A theme you chose before is kept.
- **Updates the way it was installed**: a copy installed with Scoop, Homebrew, the AUR or the
  `.deb` package is told the command that updates it (`scoop update verilume`,
  `brew upgrade verilume`, …), so the package manager keeps knowing the version; before, Verilume
  replaced its own file behind the manager's back.
- **"What's new" covers every version you skipped**: after an update from 0.7.x, the note also
  shows what 0.8.0 brought.

### Linux

- **The AppImage updates itself**: **Update now** failed in the AppImage, which runs from a
  read-only mount; it now replaces the AppImage file.
- **AppImageUpdate**: the AppImage carries update information, and the release a `.zsync` file,
  so AppImageUpdate and similar tools download only what changed.
- **A description and screenshots for software centres**: the AppImage and the `.deb` carry
  AppStream metadata.

## 0.8.0 — 2026-11-13

### A first start that explains itself

- **A page over the empty document**: a fresh start no longer opens on a blank editor. The page
  offers Open, Open folder and Open remote file, lists the recent files and the main keys as
  you have bound them, and goes away as soon as you type or open a file.
- **Create a 1 GB sample log**: no big file at hand? Verilume writes a web-service log to the
  temporary folder in the background, with a progress bar, and opens it when it is complete;
  the next time it opens at once.
- **What's new after an update**: after an update, a note like this one shows what changed in
  the new version, with a link to the full release notes.

### Around Verilume

- **Open in Verilume for VS Code**: an extension opens files and folders in Verilume from VS Code's
  Explorer, a tab or the editor (at the caret's line), and offers Verilume when VS Code opens a
  file larger than 50 MB. The release carries it as `verilume-vscode.vsix`
  (`code --install-extension verilume-vscode.vsix`).
- **The website in eight languages**: Chinese, Spanish, Portuguese, German and Turkish join
  English, Russian and Uzbek, with a demo of a 50 GB file and guides for a CSV past Excel's row
  limit, a 10 GB log file and one table out of a mysqldump.

## 0.7.3 — 2026-11-12

Linux packaging only; nothing changes on Windows and macOS.

### Linux

- **Starts on desktops without libxkbcommon-x11**: on X11 Verilume needs the
  `libxkbcommon-x11` library, which a desktop without Qt or GNOME programs may not have; it then
  quit at start with “Library libxkbcommon-x11.so could not be loaded”. The AppImage now carries
  it (with `libxkbcommon` and `libxcb-xkb`), and the `.deb` depends on the window libraries
  Verilume loads (X11, Wayland, OpenGL), so `apt` installs what is missing. With the tarball,
  install your distribution's `libxkbcommon-x11` package.

## 0.7.2 — 2026-11-12

### Linux

- **Starts on older systems again**: the Linux downloads of 0.5.0 to 0.7.1 (the AppImage, the
  `.deb` and the tarball) were built on Ubuntu 26.04 and needed its C library, glibc 2.43, so on
  Ubuntu 22.04 and 24.04, Debian 12 and 13, Linux Mint 22, Fedora 43 and the like Verilume quit
  at once with “GLIBC_2.43 not found”. They are built on Ubuntu 22.04 now and need glibc 2.35:
  Ubuntu 22.04, Debian 12, Fedora 36 and later. The `.deb` states the glibc it needs, so it no
  longer installs where it cannot start.

### Updates

- **Asks before checking for updates**: the first start asks “Check for updates
  automatically?”; until you agree, Verilume sends nothing on its own (Help → Check for updates…
  works either way, and Help → Check for updates automatically changes the answer). A check
  turned off in an earlier version stays off; one left on by the old default is asked about
  once. The README and the website say what the update check and remote files send (Privacy).

### Fixes

- **Arrows in the interface**: the → in texts such as “Help → Check for updates…”, “JSON array
  → JSON Lines…” and “View → Word wrap” showed as a box, because the built-in interface font
  has no arrows; the built-in monospaced font now fills in for it.

## 0.7.1 — 2026-11-12

### Chinese input and other scripts

- **Typing Chinese with an input method** (Microsoft Pinyin and others): the caret no longer
  falls behind into the middle of the characters, the candidate window opens at the caret
  instead of at the bottom of the window, and the pinyin being composed is shown at the caret,
  underlined, until a candidate is picked. Moving the caret or the focus ends the composition.
  ([#2](https://github.com/Erkinbek/bigtext/issues/2))
- **Every script on the cell grid**: Chinese, Japanese and Korean characters and most emoji take
  two columns, accents and other combining marks none, as in terminals. A letter with its marks,
  a Hindi syllable or an emoji sequence is drawn as one, and each fills its own cells, so the
  caret, the selection and the text after it stay in step with Arabic, Hebrew, Hindi, Thai,
  decomposed Vietnamese, emoji sequences and zero-width characters too. Glyphs much wider than
  their cells (Tamil, circled numbers) are drawn smaller to fit. Left and Right step over a
  letter's marks with it, and the column in the status bar counts columns as they are shown.
- **System fonts for other scripts**: characters the built-in fonts lack (Arabic, Hebrew, Hindi
  and the other Indian scripts, Thai, Khmer, Myanmar, Korean, Japanese, Vietnamese, Ethiopic,
  Tibetan, symbols…) get a system font that has them (Segoe UI, Nirmala UI, Leelawadee UI,
  Malgun Gothic, Yu Gothic, Noto…), found on a worker the first time such a character is on
  screen, so starting up reads no big font files. Chinese text now shows in every interface
  language, not only in Chinese. Right-to-left text is still shown left to right, unjoined.

## 0.7.0 — 2026-11-11

### Working with code

- **Go to file** (Search → Go to file…, **Ctrl+P**): a few letters of a file's name or path find
  it among the open folder's files, as in Sublime Text — `ftree` finds `folder_tree.rs`. Letters
  in the file name, at the start of a word and next to each other count more, the matched
  letters are lit, and `name:42` opens the file at line 42. The folder is listed on a worker (up
  to 200,000 files, without `.git`, `node_modules`, `target`, `__pycache__`, virtual environments
  and the like); with no folder open, the open tabs and recent files are offered.
- **Go to symbol** (Search → Go to symbol…, **Ctrl+R**): the functions, methods, classes, types
  and macros of a code file, indented under their class, with their line numbers; type to filter
  and Enter goes there. A `def` inside a docstring or a comment is not listed, nor a call such as
  `return format(x);`. Markdown headings, CSS selectors, top-level YAML keys, Makefile targets
  and Dockerfile stages are listed too.
- **Toggle comment** (Edit → Toggle comment, **Ctrl+/**): the selected lines, or the caret's, get
  the language's line comment (`//`, `#`, `--`) at their common indentation, or lose it when they
  all have it. XML and HTML get `<!-- … -->`. One undo step.
- **Brackets and quotes pair themselves** in code and JSON: `(`, `[`, `{`, `"`, `'` get their
  partner after the caret, a selection is wrapped instead, typing the closing one steps over it,
  Backspace between an empty pair removes both, and Enter between `{}` opens an indented line
  with the closing bracket below. A quote does not pair after a letter (`don't`), and a Rust `'`
  never does (lifetimes).

### Files in the side bar

- Right-click in the folder side bar for **New file…**, **New folder…**, **Rename…** (the name is
  selected without its extension) and **Move to the Recycle Bin** (the Trash on macOS and Linux),
  which asks first, so a mistake can be undone there. A new file opens in a tab, the tabs of
  renamed files move with them, and a file with unsaved changes is not renamed or moved until it
  is saved or closed.

### More languages highlighted

- **Kotlin, Swift and Dart**: triple-quoted strings, Dart raw strings, annotations and Swift
  `#if` directives.
- **Ruby, Lua and PowerShell**: Ruby `@vars`, `:symbols`, `=begin … =end` and heredocs; Lua
  `--[[ … ]]` and long strings; PowerShell `$variables`, `-eq` style operators, `Verb-Noun`
  commands, `<# … #>` and here-strings.
- **CSS / SCSS / Less, Markdown, YAML, Dockerfiles and Makefiles**: selectors, properties,
  numbers and colours; Markdown headings, emphasis, links and fenced code; YAML keys, anchors,
  tags and block scalars (`.yaml` was highlighted as INI before); the commands of Dockerfiles
  and Makefile recipes as shell.

### Code colour themes

- **View → Theme → Code colours** picks the palette of code apart from the interface theme:
  One Dark / One Light (following the theme, as before), **Monokai**, **GitHub Dark**,
  **GitHub Light**, **Solarized Dark** or **Solarized Light** — background, text, line numbers,
  caret and every kind of token. Copy as HTML uses it too, and it is kept with the settings.

### Remote files and URLs

- **File → Open remote file or URL…** (**Ctrl+Shift+U**) or the command line:
  `user@server:/var/log/app.log` or `ssh://user@server:2222/path` is read with the system's
  `ssh` and your keys or agent (there is no password prompt); `https://…` and public
  `s3://bucket/key` addresses are downloaded, with progress and Cancel in the status bar.
- **Its last N MB, then follow** opens a server's log at once and keeps adding what `tail -F`
  sends, like a local log in follow mode; `verilume -f user@server:/var/log/syslog` does the same.
  The copies are temporary and go away with their tabs, closing a followed tab ends its `ssh`,
  and errors (a refused key, a missing file) are shown in ssh's own words.

### Five more interface languages

- **Simplified Chinese, Spanish, Brazilian Portuguese, German and Turkish** join English, Russian
  and Uzbek in **View → Language**. On a first start Verilume speaks the system's language when it
  is one of these; a language chosen before is kept. Chinese adds a system font with its
  characters (Microsoft YaHei, PingFang, Noto Sans CJK…) behind the built-in fonts.

## 0.6.0 — 2026-11-10

### Fixed: whitespace display

- **Code files are no longer buried under whitespace marks.** With **View → Show whitespace and
  line breaks** on, a code file was drawn with a `·` for every space, a `→` for every tab and a
  `↓` at the end of every line, so the indentation of a Python or JavaScript file turned into
  rows of dots. The setting was one switch for all files: turning it on for a log turned it on
  for code as well, and it stayed on in the next session. Now spaces and tabs in code are plain
  space, the indentation is shown by thin guides instead, and **Show whitespace is kept
  separately for code and for other text**: in code it is off by default, while logs and other
  text keep whatever you had chosen. The menu item switches the kind of file in the active tab
  and its check mark shows that kind's setting.

### Code looks like it does in a code editor

- **One palette for code, One Dark** (One Light on the light theme). Before, the colours mixed
  two palettes. Now keywords are purple, strings green, numbers and constants orange
  (`true`, `None`, `nil` and `UPPER_CASE` names), types yellow, functions blue, `self`, `this`
  and `$variables` red, decorators and attributes (`@dataclass`, `#[derive]`) cyan, comments
  grey.
- **A softer background and brighter plain text** in code instead of grey on black, **rows a
  little taller** than the font's line, and the current line's background and **line number lit**.
  The caret's line number is lit in every file.
- **Indent guides**: a thin line at each indentation level, carried over blank lines by the lines
  around them. The step (2 or 4 spaces, or tabs) is guessed from the first 64 KB of the file.
- **Edit → Copy as ▸ HTML** gives code the same background and text colour. The high-contrast
  themes keep pure black and white, and the colour-blind-safe colours cover the new kinds.

### Folder side bar

- **File → Open folder…** (Ctrl+Shift+O) shows a folder as a tree on the left, as in Sublime
  Text: folders first, names in natural order (`file2` before `file10`), file sizes, and the
  open file marked. A click opens a file or expands a folder; **Filter names** narrows the tree
  to the folders read so far. **View → Side bar** (Ctrl+Shift+E) shows or hides it and
  **File → Close folder** closes it.
- Right-click a folder for **Find in files…** in it, **Open terminal here**, **Show in folder**
  and **Copy path**; a file adds **Open with the default app**. `.git`, `.svn`, `.hg`,
  `.DS_Store`, `Thumbs.db` and `desktop.ini` are not shown.
- A folder is read only when it is expanded, on a worker, and only the rows on screen are drawn,
  so a folder of a million files or a slow network drive never stops the window. The tree is
  read again when the window gets the focus back.
- `verilume FOLDER`, a folder dropped on the window or passed to a running Verilume opens in the
  side bar instead of failing in an empty tab. The folder, its expanded subfolders and whether
  the side bar is shown come back with the session, and **Find in files** starts in it.

## 0.5.0 — 2026-11-10

### Code highlighting

- **Programming languages are highlighted**: Python, JavaScript, TypeScript, Java, C#, C/C++,
  Go, Rust, PHP and shell scripts (Bash). The language comes from the extension (`.py`,
  `.js` / `.mjs` / `.jsx`, `.ts` / `.tsx`, `.java`, `.cs`, `.c` / `.h` / `.cpp` / `.hpp`, `.go`,
  `.rs`, `.php`, `.sh` / `.bash` / `.zsh`, `.bashrc`, `.profile` …) or, for a script without
  one, from its `#!` line (`#!/usr/bin/env python3`, `#!/bin/bash`, `node`, `php`). Keywords,
  strings, numbers, comments, types, function calls, constants, variables, annotations and
  decorators, attributes and macros, regular expressions, heredocs and preprocessor lines get
  their own colours; the HTML around PHP's `<?php … ?>` is coloured as HTML. **View →
  Highlight as** lists the languages under the data formats, and **Edit → Copy as ▸ Markdown**
  tags the code block with the language.
- **Comments, strings and tags that span lines** are followed: a `/* … */` block, a Python
  docstring, a JavaScript template literal, a Java text block, a Rust raw string, a shell or PHP
  heredoc, and also an XML comment, a CDATA section or a tag whose attributes go over several
  lines, and a SQL `/* … */` comment. Each row starts in the state the row above left it in,
  remembered while you scroll; after a jump Verilume reads at most 64 KB above the screen
  (starting at a line that begins a declaration, such as `class` or `#include`), never the file
  from its start. In a 500 MB Java file a jump takes about 1 ms instead of 0.5 ms; opening and
  scrolling are as fast as before.
- Highlighting looks at the characters as they are in the file, so tabs and the dots of
  **View → Show whitespace** no longer split or join words, and **Copy as ▸ HTML** keeps a
  comment or string that began above the selection in its colour.
- Types and function calls have their own colours in every theme, including the high-contrast
  and colour-blind-safe ones.

## 0.4.1 — 2026-10-29

0.4.0 was tagged but never released: a test failed on the Windows build. 0.4.1 is that
version with the test fixed.

### Logs

- **Logs in step**: **Search → Go to this time in all tabs** (Ctrl+Alt+T) moves every other open
  text tab to the first line at or after the caret line's time, marked ◆ in the gutter; when
  both logs give UTC offsets the time is converted. **View → Link scrolling with ▸** (or a tab's
  menu) shows the active log and another one side by side, the second following the first while
  you scroll or step (F8) **by time**, **by line number** or **by position in the file**; by time,
  a **Skew** in the status bar shifts the lookup for clocks that disagree. Lookups run on a worker,
  the latest one winning.
- **Context around filter matches**: **±N** in the filter view's header shows N lines before
  and after each match, dimmed, with a rule between groups (like `grep -C`), and **Whole entry**
  keeps each log entry together — the stack trace under an ERROR line, or, for a match inside a
  trace, the entry's first line above it. The level bar, **Save lines…** and **Copy lines** use
  the same lines (files get `--` between groups); the header counts the matches and the lines
  around them; scrollbar marks stay on the matches. `verilume-cli filter` and `levels` take
  `-A` / `-B` / `-C N`, `--entries` and `-n` (line numbers, `12:` a match, `13-` context).
- **Time range**: the search bar's **Time** button opens "From / To" ("14:30",
  "2024-05-01 14:30:00"; either may be empty, To includes its second) with **±30 s** and
  **±5 min around the caret** buttons. While a range is set, Filter, Find All and the level bar
  read only the lines between those times — found with two binary searches, so a five-minute
  window of a 20 GB log is filtered in a moment — and the filter header says "between 14:30 and
  14:35". `verilume-cli filter`, `count` and `levels` take `--from` / `--to`.
- **Narrow a filter**: the filter view's **Narrow** row adds a condition on top of the current
  filter — lines that also have `timeout`, or (with **without**) that do not have
  `healthcheck` — instead of replacing it. Conditions show as chips (`ERROR › “timeout” ›
  ¬ “healthcheck”`); × removes one, the first chip goes back to the filter alone. Narrowing a
  finished filter reads only the lines it kept, so it is quick on millions of lines. Works on
  level-bar filters (changing the levels keeps the conditions) and followed ids; sessions keep
  the conditions. **Search → Narrow the filter by the search text** adds the search box's
  pattern. `verilume-cli filter` / `count` take `-e PAT` (each must match; `--any`: one of them)
  and `--not PAT`, both repeatable.
- **Follow an id**: the request, trace, span or session ids on the caret's line
  (`request_id=r-42`, `"traceId": "4bf9…"`, `[req_id: 7]`, or a bare UUID) appear as chips in
  the status bar. Click one, or press **Ctrl+Shift+I** (which takes the selected text when there
  is one), to filter the file to that id with whole log entries; the filter header shows when
  the id was first and last seen, the time between, and how many of its lines are errors, with
  a button to highlight the id everywhere. **Search → Id patterns…** edits the list of keys
  (kept with the settings).
- **View → Log fields** (Ctrl+Shift+L): a side panel with the caret's JSON Lines or logfmt
  (`key=value`, `key="quoted"`) line as a key → value table that follows the caret. Nested
  objects become `user.id`, escaped values (`"line1\nline2"`) are shown unescaped. Each field's
  menu filters the file to the lines with that value or without it, highlights it, copies it,
  or **counts the field's values** over the whole file in one streaming pass into a table
  (value, lines, percent, first and last time), most frequent first. `verilume-cli values FIELD
  FILE` prints the same table.
- **Search → Message patterns…**: groups a log's lines by template in one streaming pass —
  the leading timestamp dropped and numbers, hex ids, UUIDs, IP addresses and paths replaced
  by `<n>`, `<hex>`, `<uuid>`, `<ip>` and `<path>` — and lists the templates with their line
  counts and levels, **most lines first** (what floods the log) or **rarest first** (the one
  new message). Click a template to show only its lines; right-click to hide them instead, go
  to the first one or copy it; hover for a sample line and its first and last time. **Only
  the filtered lines** builds the list from the current filter; **Export CSV…** saves it.
  `verilume-cli patterns FILE [--top N] [--rare]` prints it as CSV.
- **Search → Find time gaps…**: a list under the text of every place where the next line with a
  timestamp is at least N seconds (30 by default) later than the one before — the service was
  down or quiet — or earlier, when the clock went back; largest first or in file order, with
  both times and the line; click one to go there. A single line with a stray time (a time
  inside a message) does not make a gap. The status bar shows **Δ** — the time since the
  previous timestamped line — for the caret's line in logs. `verilume-cli gaps FILE --min 5m`
  lists them with line numbers.
- **Level bar** above log files: **ERROR**, **WARN**, **INFO** and **DEBUG** buttons list only the
  lines of those levels in the filter view (click several to combine them). **F8** / **Shift+F8**
  jump to the next / previous error line, or to the next line of the levels shown. Upper-case
  level words count anywhere; `[error]`, `level=error` and `"level":"error"` count too, but
  "no error found" does not. View → Log level bar hides it.
- **File → Merge logs by time…**: the lines of several open logs (say `app.log` and
  `nginx.log`) in timestamp order in a new read-only document. Each line starts with its file's
  name in that file's colour (the status bar shows the legend); lines without a time, like
  stack traces, stay with the line above. Logs in different encodings can be merged, and the
  files are read once from front to back, so it works on logs of any size.
- **Search → Time histogram** (Ctrl+Shift+H): a bar chart under the text of how many lines fall
  in each second, minute, hour or day, with the errors (or the search matches) in colour. Hover
  a bar for its counts, click it to jump to its first line; the caret's time is marked. It is
  built in one pass with partial results on the way, and its buckets widen as needed, so it
  stays small for logs of any length.
- **Search → Find in files…** (Ctrl+Alt+F): the search pattern in every file of a folder whose
  name fits (`*.log *.txt`; sub-folders too, hidden ones like `.git` skipped), listed as
  `file:line` with the text around each match. Click a match to open the file with the match
  selected. Each file is searched with the streaming search in its own encoding; binary files
  are skipped and open tabs are searched with their unsaved edits.
- More timestamp formats for Go to time, Δt, the histogram and merging: **Unix times** (10-digit
  seconds with an optional fraction, or 13-, 16- and 19-digit milli-, micro- and nanoseconds)
  as a line's first word or as `"ts":`, `"time":`, `time=` values; **time zones** (`Z`,
  `+05:00`, `-0800`); 12-hour clocks with **AM/PM**; Java's `May 1, 2024 2:32:05 PM`, .NET's
  `5/1/2024 2:32:05 PM`, one-digit days and months, and `Wed May 01 14:32:05 UTC 2024`. Logs
  that all give their time zone are merged in UTC. Hovering a Unix time in the text shows it
  as a date and time (UTC).
- Files without a telling extension (`syslog`, `stdin`, `app.txt`) are recognised as logs when
  their lines start with a time, and as JSON or XML by their first line.

### Follow

- **Follow mode survives log rotation**, like `tail -F`: when the followed file is truncated and
  written again (copytruncate) or renamed away and created again, Verilume reopens it and goes on
  from its end, with a banner offering to open the rotated file (`app.log.1`) and FOLLOW ×n in
  the status bar. The file is told apart by its identity (volume and file number), not its
  creation time, and a path that vanishes for a moment is not taken as deleted.
- A followed file is read in chunks instead of mapped, so the writer can truncate it on Windows
  and a shrinking file cannot crash Verilume with SIGBUS on Linux and macOS.

### Search

- **Top values… and Save matches…** in the Find All results: count the different matched texts —
  or one capture group of a regular expression, picked by number or name — into a table, most
  frequent first (`grep -o | sort | uniq -c` in one pass; 100,000 different values at most), or
  save only the matched texts, one per line. `verilume-cli extract [-g N] [--count] PATTERN FILE`
  does the same.
- **Back and forward** (Search → Back / Forward, **Alt+Left** / **Alt+Right**, or the mouse's
  side buttons): back to where the caret was before a jump — Go to, F3, F8, a bookmark, a
  bracket jump, a click in the filter, Find All, histogram, gaps, JSON or Find-in-files lists —
  or to the tab left, across tabs; the last 100 places are kept. In a text field Alt+arrows still
  move by words.
- **Go to** (Ctrl+G / Ctrl+Shift+G) also takes `50%` (a share of the file), `+1000` / `-250`
  (lines from the caret), `$` and `$-100` (from the last line); in byte-offset mode the same
  with bytes (`+0x100`, `$-4096`). Dragging the scrollbar shows `~Ln 45,357,933 · 48 %` next to
  the pointer.
- **Saved searches**: the ★ menu of the search bar keeps a pattern with its options, the **!**
  switch and the table column under a name ("Timeouts", "5xx responses"); one click applies it
  as a filter. They are kept across sessions.

### Editing

- **Run a command on the text**: **Edit → Run command on selection…** (Ctrl+Shift+R) sends the
  selection or the whole document (as UTF-8) to a shell command's standard input and takes its
  standard output: it replaces the text (one undo step; over 64 MB it opens in a new tab), opens
  in a new tab, or only the exit code is shown. Input, output and errors are pumped on their own
  threads and the output goes through a temporary file, so huge selections do not sit in memory
  and chatty commands do not hang; Cancel in the status bar stops the whole pipeline. A non-zero
  exit changes nothing and shows the end of its error output. The shell is `cmd /C`, Git Bash or
  WSL on Windows, the login shell on macOS and `/bin/sh` elsewhere; Up and Down recall earlier
  commands. **Save as external tool** adds a command to **Edit → External tools**, which fills in
  `{file}`, `{dir}`, `{line}`, `{col}` and `{selection}` (`code -g "{file}:{line}"`).
- **Multiple cursors.** **Ctrl+D** selects the word at the caret, and each further press adds
  the next occurrence of the selection as another cursor (searched in the background, so it
  never blocks on a large file). **Alt+click** adds a cursor where you click. Typing, pasting
  (one line per cursor when the counts match), Backspace, Delete, Enter and Tab change the text
  at every cursor as one undoable edit; Left/Right/Home/End move them all; copy joins their
  selections line by line; **Esc** goes back to one cursor. The status bar shows the count.
- **Duplicate line** moves to **Ctrl+Shift+D**, and can now be rebound.
- **Matching brackets and tags**: the `()`, `[]`, `{}` pair next to the caret is highlighted, and
  in XML / HTML the opening and closing tag names. **Ctrl+]** (Search → Go to matching bracket)
  jumps to the partner, or, away from a bracket, to the bracket around the caret. Brackets
  inside double-quoted strings do not count; the jump searches the whole file in the
  background, so it works from the first `[` of a gigabyte-long JSON array too.
- **View → Show whitespace and line breaks**: spaces as `·`, tabs as `→`, and each line's break
  as `↓` (LF), `↵` (CRLF) or `←` (CR), dimmed — to see which lines have tabs or mixed line
  endings.

### JSON

- **Fold objects, arrays and tags**: **View → Folding ▸ Fold** (Ctrl+Shift+{) folds the
  object, array or XML element at the caret (or the brackets around it) into its first line with
  a ▸ in the gutter and a "… 1,234 lines …" chip; the chip or **Unfold** (Ctrl+Shift+}) opens it.
  **Fold all at level 1 / level 2** folds every object and array at that depth of a JSON document
  (at most a million), and **Unfold all** opens them. The ranges are found on a worker, scrolling,
  arrow keys and paging step over folded lines, line numbers jump past them, and a jump into a
  fold (Find, Go to) opens it. Folds are dropped when the text changes.
- **A live JSON path in the status bar**: `$ › items › [1234] › address › city` for the value at
  the caret (the last four parts; the whole path on hover), updated once the caret rests. Each
  part goes to that parent, a right-click copies the path. In files over 8 MB one background pass
  records the scanner's state every 8 MB (greyed old path and a small progress bar meanwhile), so
  the path deep in a multi-GB file is read from the checkpoint before it; JSON Lines are read
  from the caret's line. **View → JSON path in the status bar** turns it off.
- **File → Compare JSON with…** compares the JSON document with another JSON file by structure:
  `$.items[1234].price: 10 → 12`, `$.users[7].name: added "x"`, `$.gone: removed true` — key
  order and formatting do not count. Both are flattened into sorted `$.path = value` lines on
  disk and compared with the streaming line diff, so memory stays bounded; click a change to
  select it in the document. `verilume-cli jsondiff A B` prints the changes (exit code 1 when the
  files differ).
- **View → JSON fields…** (also **Fields…** in the structure panel): reads a JSON Lines file —
  or the items of a JSON array — once and lists every key path to three levels
  (`user.address.city`, array items as `tags[]`) with its types, how often it appears, nulls, the
  minimum, maximum and mean of numbers, the number of distinct values and examples; filter the
  list, **Copy as JSON Schema** (a sketch with `required` for keys every record has) or **Export
  CSV…**. `verilume-cli stats --fields FILE` prints the same as CSV.
- **View → Structure (JSON / XML)** (Ctrl+Shift+J) now also outlines XML: the element tree in the
  same side panel, opened element by element (200 at a time), each shown as `item id="42"` with
  its text, click to go there; paths like `/catalog/item[1234]/price` (1-based, as in XPath) jump
  to an element, and **Copy path at caret** gives the element's path. Only the opened element's
  children are read, so a 20 GB dump stays quick. Comments, CDATA, the prolog and DOCTYPE are
  skipped; mismatched tags are reported.
- **Search → Check JSON**: the file checked strictly in the background — bad escapes, control
  characters in strings, trailing commas, NaN and other words, numbers like `01` or `1.`,
  brackets that do not match, invalid UTF-8, text after the value — as one document (stopping at
  the first problem) or as JSON Lines (every bad line), chosen from the file and switchable. The
  problems are listed under the text with their line and byte; click to go there; "Valid JSON:
  12,345,678 values" otherwise. `verilume-cli validate` checks JSON files too (`--json`,
  `--lines`) and exits with 1 on a problem.
- **File → JSON array → JSON Lines…** writes each item of a JSON array — the top-level one, or
  the first array of the top-level object (`{"events": [...]}`) — on a line of its own, streamed
  at any size; **File → JSON Lines → JSON array…** does the opposite, and **File → Open logfmt
  as table** turns `key=value` log lines into a table (sort, group, filter by conditions,
  export). `verilume-cli convert` takes these too: `--to jsonl` for a JSON array (`--path
  $.events`), `--to json` for JSON Lines, `--to csv` for logfmt, with `--from` when a file is
  not what it looks like.
- **Filter JSON Lines by fields**: with the search bar's **{}** switch (or in a JSON file, a
  pattern starting with a dot) the filter takes a field query instead of a pattern —
  `.level == "error" and .duration > 500`, `.user.id = 42`, `.msg contains timeout`,
  `.path ~ "^/api/"`, `.err exists`, `.trace missing` — and lists the lines that meet it, with
  **!**, context lines, **Narrow**, Save lines and Copy lines as usual. Numbers compare as
  numbers; values are found without parsing whole lines, so it streams at disk speed.
  `verilume-cli jsonl FILE -q QUERY [--fields a,b.c] [--to csv] [--count]` filters and picks
  fields in one pass.
- **View → JSON structure** (Ctrl+Shift+J): the outline of a JSON file in a side panel, opened
  node by node, 200 children at a time, so even a root array of millions of items opens at
  once. Click a node to go to its value. Type a path such as `$.items[1234].id` (or
  `items[3]["a b"]`) to jump there, and **Copy path at caret** gives the path of the value under
  the caret. Everything is read in a streaming pass in the background; nothing is held as a
  tree in memory.
- **View → Open JSON Lines as table**: a `.jsonl` / `.ndjson` file becomes a table with a column
  per key (keys from the first 1,000 lines, strings unescaped, nested values as JSON), so the
  table's sorting, statistics and filters work on it. It is converted into a temporary CSV in
  the background and opens read-only.

### CSV tables

- **Chart…** (a column header's menu): a panel under the table with how many rows have each
  value of the column — in ranges for numbers (which widen as needed, so outliers do not hide
  the rest), in periods for times, and the 50 most frequent values for text — filling in while
  the file is read. Click a bar to open **Filter rows by conditions…** set to its rows (or, for
  a period, to go to its first row).
- **Add column…** (a column header's menu): a new last column computed from each row by an
  expression — `{price} * {qty}`, `substr({ts}, 0, 10)`, `regex({url}, "id=([0-9]+)")`,
  `if({status} = "ok", 1, 0)` — previewed on the rows on screen as you type, with errors shown
  where they are. Arithmetic on numbers (an operand that is not a number gives an empty cell),
  `&` to join text, comparisons, `and` / `or` / `not`, and upper, lower, trim, len, substr,
  replace, regex, if, num, abs and round. Up to 64 MB it is one undo step; larger tables are
  rewritten on disk with the usual confirmation. `verilume-cli derive FILE --name N --expr E`.
- **Pivot by this column…** (a column header's menu): a new read-only table with a row per value
  of that column — or per hour, day or month when it holds times — a column per value of another
  column, and in each cell the number of rows or the sum, mean, minimum or maximum of a third
  column, with a Total column; rows by time, or largest total first. `verilume-cli pivot FILE
  --rows COL --cols COL [--value COL --agg sum] [--by day]` does the same.
- **File → Join tables…**: picks two open tables and a key column of each, and opens a new
  read-only table with each row of the first followed by the other columns of the lookup table's
  rows with the same key (all of them when there are several; empty fields, or with **Only the
  rows with a match** none, when there is none). The lookup table is held in memory (up to
  256 MB of values), the first one streams, so it can be of any size. `verilume-cli join LEFT
  RIGHT --on COL` (or `--left-on` / `--right-on`, `--inner`) does the same.
- **Freeze and hide columns** (a column header's right-click menu): **Freeze columns up to here**
  keeps those columns on the left while the others scroll; **Hide from the view** leaves columns
  out of the table without touching the file, and the toolbar's "3 hidden · Show all" brings them
  back. Moving and deleting columns keep both in step.
- **Tables read their own layout**: Excel's `sep=;` first line sets the delimiter, and comment
  (`#`), blank and title lines before the table are skipped by the view, statistics, grouping,
  filters, checks and exports — and kept as they are by sorting, moving and deleting columns.
  **First row is header** is now decided from the data: a first row of numbers over rows of
  numbers is data. The toolbar's **Table…** menu sets **Skip lines before the table** and the
  **Quote** (`"` or `'`). `verilume-cli convert` and `validate` detect the same and take
  `--header` / `--no-header`, `--skip N` and `--quote '`.
- **Check rows…** (in a column header's menu, and View → Check table rows…) streams over the table
  once and lists, under it, every record whose field count differs from the header's (or the
  usual one), with a stray quote or a quote that is never closed, with a control character, or
  with text in the columns typed into **Number columns** — "12 of 48,000,000 rows have
  problems". Click one to go there; **Save rows…** writes the header and those rows to a file.
  Quoted fields with line breaks are fine. `verilume-cli validate FILE [--numeric 3,5]` prints
  `line: problem` and exits with 1 when something is wrong.
- **Group rows by this column…** (column header menu): the number of rows of each value, like
  `GROUP BY`, optionally with the sum, mean, minimum and maximum of another column; largest
  groups first, exportable to CSV.
- **Filter rows by conditions…**: several conditions on columns at once (contains, does not
  contain, is, is not, `>` and `<` on numbers, empty, not empty); the rows that meet all of
  them open as a new read-only table, which can be saved with Save As.
- **Export to other formats**: File → Export table as, or a column header's Export menu for some
  columns: **JSON** (an array of objects keyed by the header), **JSON Lines**, a **Markdown**
  table, or an **Excel workbook (.xlsx)** with numbers as numbers (`007` stays text). Streamed,
  so large tables export in the background; Excel's 1,048,576-row limit is reported.

### Compare

- **F7 / Shift+F7** (Search → Next / Previous difference) step the caret through the differences
  of a comparison, around the ends, with "Difference 12 of 340"; the compare panel has the same
  as ◀ ▶ buttons and **Swap A↔B** to compare the other way round. **File → Compare with tab ▸**
  lists the other open files, so a comparison takes one click.
- The compare panel can ignore **white space**, **case**, the **timestamp** at the start of
  each line, and whatever a **mask** regular expression matches (`req=[0-9a-f]+`, durations), so
  two runs of the same job compare by what they did, not when; the header says what is ignored.
  On the command line, `verilume diff A B [-w] [-i] [-t] [--mask RE]` prints `@@ -12,2 +12,3 @@`
  hunks and exits 0 when the files are the same, 1 when they differ.
- **File → Compare with the saved file** shows exactly what you changed before Ctrl+S, and
  **Compare with the backup (.bak)** what the last save changed (with Keep backup on). Every
  comparison now reads the document as you see it, unsaved edits included, so the scrollbar
  marks and jumps are right on edited files; the panel says "(outdated, run again)" after
  further edits, and a save closes a comparison that holds the file open.
- **View → Compare side by side** (or **Side by side** in the compare panel) opens the other file
  read-only beside the document: removed lines tinted red with a − in the gutter, added lines
  green with a +, the changed middle of a changed line brighter, and a line where the other side
  has extra lines. The panes keep corresponding lines at the top as you scroll either one; the
  difference list stays below for jumping.
- **Save as .diff…** in the compare panel writes a unified diff (`diff -u`, 3 lines of context)
  of files of any size, streamed from both sides, that GNU patch and git apply accept; for the
  saved file and the backup it records what was changed. **File → Apply patch…** applies a
  .diff/.patch to the document in one pass as a single undo step: each hunk where it says, or
  up to 4,096 lines away when it matches one place only; the hunks it cannot place are listed.
- `verilume diff A B` now prints a unified diff with context (`-U N`, default 3), `-q` only says
  whether the files differ, `-o OUT` writes it to a file.
- **Search → Lines only in this file…** lists the lines of one open file that occur nowhere in
  another, in the file's order whatever the other's, with how many are in both; white space,
  case, timestamps and a mask can be ignored as in Compare. The list jumps to each line, and
  Save lines… / Copy lines write them out. Any size: past 25 million distinct lines the
  comparison splits both files by hash into partitions on disk. On the command line:
  `verilume only-in A B [-w] [-i] [-t] [--mask RE] [--count] [-o OUT]`.
- **Compare table by this column…** (a column header's menu) pairs each row with the other open
  table's row with the same key, whatever the order (the n-th duplicate with the n-th), and
  opens the rows changed, removed and added as a new read-only table: status, key, the changed
  columns, and the values with `old → new` where they changed. Columns pair up by header name,
  encodings and line endings may differ; tables of any size are split by key hash into 64
  buckets on disk. On the command line: `verilume diff-table A B --key COL [--key-b COL] [--all]`.
- Fixed: a comparison where one file's last line lost its line break ("b\n" against "b")
  reported a difference in the middle of the line.

### Files

- **Compressed files open while they unpack**: a `.gz`, `.zst`, `.xz` or `.bz2` file opens as
  soon as the first megabyte of its temporary copy is written, instead of after the whole file;
  the rest arrives the way a followed log grows (line index kept), with "Unpacking 37%" and
  **Cancel** in the status bar, which stops unpacking and keeps what is there. The copy stays
  read-only until it is whole, and a damaged file shows its error with the part that unpacked.
- **Verilume remembers each file's choices**: the encoding picked with File → Reopen with
  encoding (a remembered one opens the file in one pass; a byte order mark the file has since
  gained wins), Highlight as, table, hex, follow, read-only and word wrap, and for tables the
  delimiter, the header switch, dragged column widths and the horizontal scroll. They come back
  from session restore, Open recent, a saved session or the command line; a table whose first
  line changed starts with a fresh layout. **Reopen with encoding → Auto-detect (forget)** goes
  back to detecting. Up to 200 files are remembered in `state.txt`.
- **Archives open**: a `.zip`, `.tar`, `.tar.gz` / `.tgz`, `.tar.zst`, `.tar.xz` or `.tar.bz2`
  lists its files in a picker (name, size, date; type to filter, arrows and Enter to open), and
  the file picked is unpacked into a temporary read-only copy like a `.gz`, titled
  `bundle.zip › app.log`. A compressed file inside the archive is unpacked as well, an archive
  with a single file skips the picker, and sessions reopen the same file of the archive. A
  `.tgz` used to open as one unpacked `.tar`; it now lists its files.
- **`.xz` and `.bz2`** files open directly (pure-Rust decoders; several streams back to back,
  as `xz` and `bzip2` write them, are read as one). Zip members compressed with Deflate64,
  bzip2, LZMA or xz can be read too.
- **Saving compressed**: when the name of a Save lines…, Export lines…, Save selection as…,
  table, diff or value export ends in `.gz`, `.zst`, `.xz` or `.bz2`, the file is compressed on
  the way out, with the same progress and Cancel, and the notice gives the compressed size.
  Split file… has *Compress the parts* (`app.part001.log.gz`, …). On the command line every
  `-o OUT` with such a name is compressed, and `split` takes `--gz`, `--zst`, `--xz`, `--bz2`.
- **Free space is checked first**: before a compressed file or an archive member is unpacked
  (its size estimated from the gzip or zstd header, the archive's listing, or 12× the packed
  size) and before a save writes its copy, Verilume compares the size with the free space on
  that drive and asks *Continue* / *Choose folder…* / *Cancel* instead of failing halfway with
  "disk full". **Help → Unpacked copies folder…** puts unpacked copies (and other temporary
  files) on another drive; the setting is kept, and leftovers in both folders are cleaned up.
- **File → Properties…** (Ctrl+I) shows the size, how the file is read (mapped or in chunks),
  the encoding, whether and why it is read-only, where an unpacked copy came from and when the
  file changed, and fills in from one background pass: the exact line count, LF / CRLF / CR
  counts, the longest line, NUL bytes and bytes that are not UTF-8 (each with Go to), whether
  it ends with a line break, and the first and last time. The SHA-256 is computed on request,
  with a Copy button. `verilume-cli stats` prints the new figures too.
- **Recovery journal for unsaved edits**: a couple of seconds after a pause in editing (or
  every 30 s of typing) a modified document's piece list and the bytes typed into it are
  journaled next to the settings — a few KB for a thousand edits to a 50 GB file, written on a
  worker. After a crash or a power cut the next start lists the documents with Restore (once
  the file's size and time show it unchanged), Save text as… and Discard. Each running Verilume
  holds a lock so another one's journals are left alone; journals go when the edits are saved,
  undone or discarded and on a clean exit. File → Keep a recovery journal of unsaved edits
  turns it off.
- **Delete these** and **Keep only these** in the filter panel change the open document instead
  of writing a copy — drop every DEBUG line, or keep only the errors, a level-bar filter
  included. Up to 50,000 runs of lines are one undoable edit; beyond that the document is
  rewritten on disk (temp file, atomic swap, optional `.bak`) like Replace All. They are off
  while the filter shows lines around matches, a column or a time range.
- **Text operations on files of any size**: UPPERCASE, lowercase, trimming trailing white
  space, tabs ↔ spaces and Format / Minify JSON no longer stop at 64 MB. A larger document or
  selection streams through them — whole lines at a time, each piece checked to survive its
  encoding — into a new file that replaces the document on disk, after asking, with progress,
  Cancel and an optional `.bak`. The JSON formatter now works a piece at a time, and the
  command line runs the same code: `verilume-cli transform --op upper|lower|trim|tabs|untabs`
  and `verilume-cli format FILE --json pretty|minify`.
- **Edit → Text decodes and encodes**: Base64 (standard or URL-safe, padded or not), URL
  `%xx` (`+` as a space in `a=b&c=d` forms), hex (spaces, `:` and `0x` allowed), HTML entities
  (numeric and the common named ones) and JSON string escapes (surrogate pairs included), on the
  selection or, with nothing selected, the word at the caret. Decoding a JWT shows its header and
  payload pretty-printed; bytes that are not text (as a hex dump) and characters the document's
  encoding lacks open in a result window with Copy and Open in a new tab instead of being put in.
- **Column blocks from the keyboard**: Shift+Alt+arrows (Home, End, PageUp, PageDown;
  Ctrl+Shift+Alt+Home/End to the first and last row) make and grow a column block from the
  caret, as Alt+drag does. **Edit → Column editor…** fills the block's column with a number
  sequence (first number, step, at least N digits, hexadecimal) or the same text on every row
  — on the block's rows as one undo step, or on every line from there to the end of a file of
  any size, streamed into a new file that replaces it (optional `.bak`).
- **Sorting without a size limit**: Sort lines (A → Z, Z → A, by number) and Remove duplicate
  lines on a whole document over 64 MB now sort it through temporary runs of 64 MB and a k-way
  merge (two levels past 256 runs) and replace it on disk, after asking, with an optional
  `.bak`. **Edit → Text → Count duplicate lines…** opens each line with how often it occurs,
  most frequent first, as a new table, for files of any size. On the command line:
  `verilume-cli sort [-r] [-n] [-i] [-u] FILE` and `verilume-cli uniq [-c] FILE`.

### Tabs

- **Keyboard-only moving around**: **Ctrl+1 … Ctrl+8** go to that tab and **Ctrl+9** to the last,
  **Ctrl+PageDown / Ctrl+PageUp** step through the tabs in bar order, and **F4 / Shift+F4** go to
  the next / previous entry of the list under the text — Find All (with "Match 3 of 41"), the
  filter's matches or Find in files — around the ends. All can be rebound.
- **Ctrl+Tab** shows the tabs in most-recently-used order: hold Ctrl, press Tab (Shift+Tab back)
  to step, release Ctrl to switch, so a quick Ctrl+Tab goes back to the previous tab.
- **Pinned tabs** (right-click a tab → Pin tab, or File → Pin / unpin tab) stay first, have no
  close button and are kept by **Close other tabs** and **Close tabs to the right** (also in the
  tab's right-click menu, which can copy the file's path too). Tabs with unsaved changes are
  never closed by these. Pinned tabs are restored as pinned.
- **Drag a tab** to move it.
- **File → Sessions**: save the open files with their positions, bookmarks, pins and filters,
  and the highlights, under a name ("Incident 2026-10-28"), and open them again later in one
  click. Sessions are small text files next to Verilume's settings.
- **Portable mode** (Help → Portable mode…): with a `Verilume-data` folder next to `verilume.exe`,
  the settings, recent files and sessions are kept there, so Verilume runs from a USB stick with
  its settings. The button creates the folder and moves the settings and sessions in.
- **Help → Export settings… / Import settings…**: highlights, key bindings, saved searches,
  theme, font, language and view options in one file, to take to another computer (no file
  names or tabs). Importing adds highlights and saved searches and replaces the rest.
- **Edit → Copy file:line** (Ctrl+Shift+C) copies `C:\logs\app.log:1234` for the caret's line, to
  send to a colleague: `verilume C:\logs\app.log:1234` opens it right there.

### Desktop

- **Files open in the running window**: a second `verilume app.log:120` (Explorer's Open with, a
  grep result, a script) hands its files, lines, search and follow flag to the Verilume already
  running, which opens them as tabs and comes to the front, so sessions, Copy file:line and
  the settings stay in one place. The running window listens on a loopback port named, with a
  random token, in a lock file next to the settings; `--new-window` opts out, and standard
  input always opens its own window.
- **Show in folder**, **Open terminal here** and **Open with the default app** in the File
  menu and a tab's right-click menu: the file selected in Explorer (Finder; the folder in a
  Linux file manager), a terminal in its folder, or the program the system opens it with —
  for an unpacked copy, the compressed file or archive it came from. The notice after Save
  lines, an export or a split gets a Show in folder link, and Open on an exported `.xlsx` opens
  the spreadsheet app instead of Verilume.
- **Edit → Paste from history…** (Ctrl+Shift+V) lists the last 30 texts copied in Verilume —
  their first line and how many lines — to copy and paste again with ↑ ↓ and Enter (copied
  only, in a read-only document). Texts over 1 MB are not kept, and they stay out of the
  settings file unless *Keep across restarts* is ticked.
- **Edit → Copy as ▸ Markdown / HTML**: the selection (up to 4 MB) as a fenced code block —
  with the language tag (` ```log `, ` ```json `…) and a `file:line` caption, the fence longer
  than any backticks inside — or as HTML in the theme's syntax colours, put on the clipboard
  as HTML with the plain text beside it, so it keeps its colours when pasted into mail, wikis
  and documents (plain text where the system clipboard takes no HTML).

### Interface

- **Wrap at a column, ruler**: **View → Wrap at ▸** the window width, 80, 120, 160 or any column
  (4 and up), so wrapped rows stay put when a panel or the split view changes the width; a column
  wider than the pane scrolls sideways. **View → Ruler at column** draws a faint guide line.
  Wrapped rows get a dim mark in the gutter, apart from the ↪ of a huge line's 64 KB pieces. Both
  are kept with the settings; Ctrl+D and the benchmarks now wrap exactly as the view does.
- **Full screen, zen mode, line numbers**: **View → Full screen** (F11) and **View → Zen mode**
  (Ctrl+Shift+F11), which hides the menu, tab, level and status bars for the text alone; the menu
  bar floats in while the pointer is at the top edge, and Esc (with nothing selected) or the same
  key leaves. **View → Line numbers** hides the gutter of the text and table views (kept with the
  settings). Zen mode and full screen are not kept across starts.
- **Screen reader support (AccessKit)**: menus, dialogs, the search bar, result lists and the
  command palette are exposed to screen readers, and the text view is a multi-line text field
  whose rows on screen are text runs, with the caret, the selection and "Ln N, Col M"; its
  scrollbar reports its position, and table headers their column names. A file opened, a save
  or another task finished, a Find All's match count and "No matches" are announced through a
  polite live region. Confirmation dialogs put the keyboard on Cancel. Nothing is built until an
  assistive technology asks.
- **High-contrast and colour-blind-safe themes**: View → Theme ▸ Dark, Light, High contrast dark
  or High contrast light (pure black or white, 1.5 px outlines, an opaque selection, a bright
  focus colour), and **Colour-blind-safe colours** (Okabe-Ito) for syntax and log levels (ERROR
  vermillion, WARN yellow, INFO blue, so they differ in lightness too), highlight marks, merged
  logs, scrollbar marks, search and bracket fills, diff colours, the histogram and the status
  bar. With high contrast, painted colours move away from the background and fills are stronger.
  **View → Interface scale ▸ 100–200 %** enlarges menus and dialogs while the text keeps its own
  size. All three are kept with the settings and exported with them; View → Dark theme still
  flips between dark and light, and every theme is in the command palette.
- **The status bar is clickable**: Ln/Col opens Go to line, the offset Go to byte offset, the
  encoding a Reopen with encoding list (with Auto-detect), LF / CRLF a menu of the line ending to
  save with (shown as `CRLF → LF` while a conversion is set), READ-ONLY turns it off (not for a
  merged log), and the file path, when shown, copies itself. Right-click the bar, or click **…**
  at its end, to choose the fields: byte offset, selection size, time since the previous line,
  the merged log's files (otherwise "3 files" with the colours on hover), file access, indexing
  time and the file path. The choice is kept and exported with the settings; file access and
  indexing time are now off by default.

### Command line

- **`verilume-cli csv FILE …`** runs the table view's column tools in scripts: `cut COLS` and
  `drop COLS`, `sort --by COL [--desc]` (files up to 1 GB, as in the app), `where COND...`
  (`col=v`, `col!=v`, `col~v`, `col>n`, `col<n`, or in words `col eq|ne|has|gt|lt v`, `col empty`,
  for cmd.exe), `stats COL` (also `--json`) and `group COL [--sum COL]`; columns by header name or
  1-based number (a wrong name lists the columns), the dialect detected as the app does, with
  `--delimiter`, `--no-header`, `--skip` and `--quote`.
- **`--json`** on `filter`, `levels`, `grep`, `count`, `stats`, `replace` and `saved` prints one
  JSON record per line — `{file, line, offset, text, context}` with exact line numbers for kept
  lines — and errors as `{"error": …}` with exit code 2.
- **`verilume-cli replace [-i] [-w] [-E] PATTERN REPLACEMENT FILE`** streams Replace All (`$1`,
  `${name}` with `-E`) to stdout or `-o OUT`, or `--in-place [--bak]` swaps the file atomically,
  keeping its encoding and line breaks; exit code 1 when nothing matched.
- **Saved searches on the command line**: `verilume-cli saved` lists the searches saved in the app,
  and `filter`, `count` and `grep --saved NAME` run one, from the app's settings or an exported
  settings file (`--settings FILE`, so a team can keep its searches in a repository).
- **Many files at once**: `filter`, `count` and `levels` take several files, `*.log` patterns
  (expanded by Verilume, since Windows shells do not) and `-r DIR --names '*.log;*.gz'`, put the
  file name before each output line (count: each file's count and a total), or write one
  `name.filtered.ext` per input with `--out-dir DIR`; the exit code is 2 if a file failed, else 0
  if any matched. **`verilume-cli grep PATTERN FILES... | -r DIR`** is Find in files without a
  window (`file:line:text`). Every command now reads `.gz`, `.zst`, `.xz` and `.bz2` inputs,
  unpacking them on the way.
- `verilume-cli head -n N` and `tail -n N` read only that end of the file (tail scans backwards),
  and `verilume-cli slice FILE --lines A-B | --bytes A-B | --from TIME --to TIME` cuts out a part
  — bytes widened to whole lines, times found by binary search in a time-ordered log, a `--to`
  without a date taken on `--from`'s day — with `--header` to put line 1 first (CSV samples).
  On the console the text is decoded to UTF-8; `-o` writes it as it is, with its byte order
  mark. **File → Export lines…** has a *Between times* mode.
- **Script commands without a window**, in the new console program **`verilume-cli`** (also
  `verilume --filter …`): `filter` (grep-like, `-v -i -w -E`, to a file in the original
  encoding with `-o` or to the console), `levels ERROR,WARN`, `count`, `split --size 100MB` /
  `--lines N`, `stats` (size, lines, encoding, line endings, first and last time), `merge` (logs
  in time order) and `convert --to json|jsonl|md|xlsx|csv`. Exit codes: 0 done, 1 nothing
  matched, 2 error. They stream like the editor, so they work on files of any size.
  `verilume-cli.exe` comes with the Windows zip and installer, since `verilume.exe` is a windowed
  program that consoles do not wait for.

### Packages

- **Linux**: a `.deb` package (`verilume`, `verilume-cli`, a menu entry and the icon) and an
  **AppImage**; the tarball now has `verilume.desktop` and the icon too. The window identifies
  itself as `verilume`, so desktops show its icon.
- **macOS**: `Verilume.app` (zipped, for the Applications folder) next to the plain binaries.
- **Homebrew**: a cask (the app) and a formula (built from source, Linux and macOS) ready for a
  tap; see `packaging/README.md`.
- Releases carry `SHA256SUMS.txt`.

## 0.3.0 — 2026-10-28

### Logs

- **Filter view** (Ctrl+Shift+F, or **Filter** in the search bar): only the lines with a match,
  or with **!** only the lines without one, like `grep` over the whole file, in a list under
  the text. Click a line to jump to it. **Save lines…** writes every kept line to a new file;
  **Copy lines** copies them (up to 100 MB). Find All results have the same two buttons.
- **Highlights** (View → Highlights…, or **Mark** in the search bar): patterns painted in their
  own colours in every document, kept across sessions.
- **Scrollbar marks** for Find All matches, filter lines, bookmarks and the differences from
  File → Compare.
- **Go to time** (Ctrl+Shift+T): the first log line at or after `14:32:05` or
  `2024-05-01 14:32:05`, found with a binary search that reads a few hundred KB even in a 50 GB
  log. ISO 8601, `DD.MM.YYYY`, `MM/DD/YYYY`, Apache, syslog and bare times are recognised.
  A selection over timestamped lines shows the time between them (**Δt**) in the status bar.
- **Compressed files**: `.gz` and `.zst` (also several members or frames back to back) are
  unpacked into a temporary read-only copy, with progress and Cancel.

### Search and editing

- Other occurrences of a selected word are highlighted.
- **Search history**: the ▾ button next to the find field, or Up/Down inside it.
- Regular-expression errors are shown in full under the search field, with a `^` under the
  problem (before, only "error parsing pattern 0" was shown).
- **Column (block) selection** with Alt+drag: copy it line by line; typing, Backspace, Delete
  and Tab change every row at once (one undo step).
- **Edit → Text** on the selection (or a whole document up to 64 MB): sort lines (A→Z, Z→A,
  by number), reverse, remove duplicate lines, UPPER / lower case, trim trailing whitespace,
  tabs ↔ spaces, and JSON pretty-print / minify that keeps key order and numbers as written.

### Files

- **File → Export lines…** writes a line range to a new file, **Save selection as…** the
  selection, and **Split file…** cuts the document into `name.part001.ext`, … of a given size
  or number of lines, always at line breaks.
- **File → Save with encoding**: UTF-8 (with or without BOM), UTF-16 LE/BE, Windows-1251/1252
  or ISO-8859-1; characters the target cannot represent are counted in the message.

### CSV tables

- Right-click a column header: **sort** rows ascending or descending (numbers numerically,
  text ignoring case; files up to 1 GB), **Statistics…** (rows, empty, distinct values,
  sum / mean / min / max, the most frequent values), **Filter rows by this column**,
  **Rename…**, **Move left/right**, and **Export** columns to a new CSV. Files up to 64 MB
  change in one undo step; larger files are rewritten on disk with an optional `.bak`.

### Interface

- **Command palette** (Ctrl+Shift+P): run any command by typing part of its name.
- **Help → Keyboard shortcuts**: every command with its key; click one and press new keys to
  change it.
- **View → Font…**: any installed monospaced font or font file, with a preview.
- **View → Language**: English, Russian or Uzbek.
- The status bar shows the lines, characters and bytes of the selection.
- Background tasks (exports, splitting, statistics) show their progress with Cancel in the
  status bar and a notice with an **Open** link when they finish.

### Command line

- `verilume app.log:120` (also `FILE:LINE:COLUMN`) opens at a line; `-n/--line N`,
  `--find TEXT`, `--regex RE`, `-f/--follow`, and `-` reads standard input
  (`journalctl -f | verilume -`). `verilume --help` lists them.

### Build

- The winget job of the release workflow skips itself until the package is in winget-pkgs,
  instead of failing the run.

## 0.2.0 — 2026-10-27

- **Updates from inside the app**: a daily check against GitHub releases (Help → Check for
  updates…), a dialog with the release notes, **Skip this version**, and an install that
  replaces the portable `verilume.exe` or runs the installer silently, then restarts.
- **CSV and TSV as a table** (Ctrl+T): detected delimiter, pinned header, resizable columns,
  numbers aligned right; only the visible rows are read.
- **Delete CSV columns** with their values from every row (one undo step up to 64 MB,
  rewritten on disk above that).
- `verilume.exe` no longer needs the Visual C++ runtime, and an error dialog explains when the
  window cannot open (OpenGL 2.0 is needed).
- `cargo install verilume`; releases are published to crates.io.

## 0.1.1 — 2026-10-24

- The Verilume icon in the executable, the window, the installer and the Explorer context menu.

## 0.1.0 — 2026-10-24

First release: a text editor for files of 1–50+ GB that never loads a whole file into memory.
Instant opening and go to line with a background line index, plain-text and linear-time regex
search (2.4 GB/s), Replace All streamed to disk for large jobs, piece-table editing with
undo/redo, crash-safe atomic saving, encoding and line-ending detection, a hex view, follow
mode, syntax highlighting, bookmarks, split view, a streaming file comparison, session
restore, and Windows, Linux and macOS builds.
