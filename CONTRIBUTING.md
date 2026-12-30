# Building and contributing

Bug reports and ideas are welcome, but the public issue tracker is disabled at the moment, so this
page does not advertise it as a submission route. See [DISTRIBUTION.md](DISTRIBUTION.md#intake-while-issues-are-disabled)
for the current intake state and [SECURITY.md](SECURITY.md) for private vulnerability reports.
This page explains how Verilume is built, how it works inside, and how it is tested and released.

## First run

1. Install [Rust](https://rustup.rs) and keep it on the latest stable (`rustup update stable`):
   CI builds and lints with the latest stable, and an older clippy disagrees with it (see
   [Code style](#code-style)). Then the platform's build tools from [Building](#building): the
   Visual Studio Build Tools on Windows, a few X11/Wayland/GL libraries on Linux, the Xcode
   command line tools on macOS.
2. Build and run:

   ```
   git clone https://github.com/guangzhuwu/Verilume && cd verilume
   cargo run --release -- FILE                    # the editor (a release build: debug is slow on big files)
   cargo run --release --bin verilume-cli -- --help
   scripts/gen-testfiles.sh --skip-big            # test files in testdata/, ~2.8 GB (Windows: scripts\gen-testfiles.ps1 -SkipBig)
   ```

   Without `--skip-big` the generator also writes a 10 GB file (~14 GB in all), which the
   benchmarks and the screenshots use.
3. Before a pull request, run what CI runs:

   ```
   cargo fmt
   cargo clippy --all-targets -- -D warnings
   cargo test --lib --bins
   ```

   For a change to the window (menus, the text view, dialogs), also run the GUI self-test
   (`target/release/verilume --self-test --report report.txt`, see
   [Tests and benchmarks](#tests-and-benchmarks)) and try the change on a large file.

The core (`src/lib.rs`: file access, encodings, index, piece table, search, replace, save and the
log, CSV, JSON and SQL tools) is a library that all four binaries use; the window (`app/`,
`view/`, the self-test and the GUI benchmark) belongs to the `verilume` binary. The
[architecture map](#architecture) says where each part lives, and
[the rules below](#rules-for-new-code) are the ones every change has to keep.

## Building

The workspace builds four binaries: `verilume` (the editor), `verilume-cli` (the script
commands), `verilume-bench` (core benchmarks) and `gen-testfiles` (test corpus generator).
`packaging/` has the Linux `.deb` / AppImage and macOS `.app` scripts, the AUR package, and the
Scoop bucket and Homebrew tap (see [packaging/README.md](packaging/README.md)).

### Windows (MSVC)

1. Install [Rust](https://rustup.rs) (`stable-x86_64-pc-windows-msvc`) and the Visual Studio
   Build Tools with the "Desktop development with C++" workload.
2. `cargo build --release` → `target\release\verilume.exe` is the portable executable.
3. Optional installer: install [Inno Setup 6](https://jrsoftware.org/isinfo.php), then
   `ISCC.exe /DSourceExe=%CD%\target\release\verilume.exe installer\verilume.iss`
   (adds Start-menu entry, "Open with" registration and an Explorer context-menu item).

### Linux

```
sudo apt-get install build-essential pkg-config libxkbcommon-dev libwayland-dev libxcb-render0-dev \
  libxcb-shape0-dev libxcb-xfixes0-dev libgl1-mesa-dev libegl1-mesa-dev
cargo build --release
```

These are the libraries CI installs on Ubuntu 22.04. Running under X11 also needs
`libxkbcommon-x11-0`, which desktop systems already have.

### macOS

Install the Xcode command line tools, then `cargo build --release` (Apple silicon), or
`rustup target add x86_64-apple-darwin && cargo build --release --target x86_64-apple-darwin`.

### CI

[.github/workflows/build.yml](.github/workflows/build.yml) builds Windows x64, Linux x64 and
macOS arm64/x64, runs the unit tests and uploads the binaries plus the Windows installer
(`verilume-<version>-setup.exe`) as artifacts of every run. The installer was checked with a silent
per-user install (`/VERYSILENT /CURRENTUSER`): files, "Open with" and Explorer context-menu
entries and the Start-menu shortcut are created, the installed exe runs, and the uninstaller
removes all of it.

[.github/workflows/audit.yml](.github/workflows/audit.yml) checks `Cargo.lock` against the
[RustSec advisory database](https://rustsec.org) every Monday and whenever `Cargo.toml` or
`Cargo.lock` changes. Run the same check locally with `cargo install cargo-audit` and
`cargo audit`.

## Architecture

Verilume is written in Rust with a custom virtualized text view on top of `egui`/`eframe` (glow
renderer).

```
src/
  file.rs           Source: cached mmap views (Windows) | pread blocks filled on demand (Unix) | chunked (block cache + loader) | empty
  encoding.rs       Encoding, Codec (newline search/count, decode/encode, char boundaries), detection
  index.rs          LineIndex: one u64 per 64 KB, background indexer, estimates
  text/buffer.rs    TextBuf: piece table (original mmap + add buffer), line<->offset mapping, undo swaps
  text/rebase.rs    undo history carried over a save
  text/tree.rs      the piece list: leaves of up to 512 pieces with prefix sums (edits O(P/512), O(1) clones)
  text/addbuf.rs    the add buffer in append-only chunks, so edits never copy what a snapshot shares
  text/rows.rs      bounded visual segments (64 KB soft breaks), wrap, cell math
  search.rs         Matcher (memmem / regex-automata / decoded), windowed search (parallel for whole files)
  replace.rs        templates, batch edits, streaming replace-all
  save.rs           temp file + fsync + atomic replace (ReplaceFileW), EOL conversion
  diff.rs           streaming line diff (chunk compare + hashed re-synchronisation)
  jobs.rs           cancel tokens, progress, wakers
  filter.rs         grep-like filter view: the lines with (or without) a match, streamed
  lines.rs          reading every line front to back in large chunks, for whole-file jobs
  timestamp.rs      log timestamps near the line start, binary search for a time
  loglevel.rs, logformat.rs   log levels; nginx/Apache, load balancer, IIS and syslog formats as columns
  fields.rs, jsonq.rs         fields of JSON Lines / logfmt lines; field queries (.status >= 500 and ...)
  merge.rs, correlate.rs      merging logs by time; request/trace ids that tie lines together
  csv*.rs           CSV/TSV: detection, records with line breaks, checks, diff, join, pivot, expressions
  json*.rs, xml.rs  streaming JSON/XML structure, strict JSON check, structural JSON diff
  sqldump.rs        tables of mysqldump / pg_dump / SQLite dumps, one table saved on its own
  redact.rs         Share safely: secrets and personal data replaced by labels
  decompress.rs     .gz/.zst/.xz/.bz2 and zip/tar members, unpacked to temp files
  remote.rs         HTTP(S)/S3 range reads and files over ssh, read in parts
  headless.rs       verilume-cli commands (filter, count, split, stats, query, redact, ...)
  update.rs         update check and self-update from GitHub releases
  robustness.rs     seeded random/broken input for the parsers and decompressors (tests only)
  app/              egui shell: tabs, menus, search panel, results list, dialogs, save protocol,
                    session/recent files, compare panel, the tool panels and translations (i18n_*.rs)
  view/             custom virtualized text view, CSV table view, hex view, syntax highlighting
  cli.rs            the editor's command-line options (verilume FILE:LINE, -f, --find, ...)
  self_test.rs      in-app GUI self-test driven by synthetic input
  bench_ui.rs       scripted GUI benchmark (--bench-ui)
  bin/              verilume-cli, gen-testfiles, verilume-bench
```

`app/`, `view/`, `cli.rs`, `self_test.rs` and `bench_ui.rs` are modules of the `verilume` binary
(`src/main.rs`); everything else is the library in `src/lib.rs`. Each file starts with a `//!`
comment that says what it does.

Key decisions (details in [PLAN.md](PLAN.md)):

- The view is anchored to a **byte offset**, not a line number, so it never depends on the
  index. Scrollbars are proportional to bytes.
- **Rows are bounded**: lines are soft-broken every 64 KB, so finding the row around any offset
  reads at most 128 KB. Nothing on the UI thread scans unbounded data.
- **Threading**: the UI thread only reads the visible bytes. Opening + detection, indexing,
  search, find-next, replace, save, large copies and file watching run on workers that hold
  cheap `Arc` snapshots of the piece table and report through channels.
- **Saving on Windows** requires the file to be unmapped before it can be replaced: the worker
  writes and fsyncs the temp file from a snapshot, the UI then drops its mapping, and a
  finalize worker waits until no snapshot holds the old file, swaps it in and reopens it. If
  that fails the original (untouched) file is reopened and the edits are re-attached.
- Undo history is carried over a save. It refers to the old mapping, which is released, so the
  save worker rewrites it for the new file and copies the deleted text into memory (up to
  256 MB, the oldest steps past that are dropped: `text/rebase.rs`). Saving with another
  encoding or other line breaks, and rewrites on disk, clear it. Undoing or redoing to the last
  saved state clears the modified marker.

### Rules for new code

These come from the original specification ([prompt.md](prompt.md)) and hold for every feature,
since a single whole-file read or blocking call undoes the point of the program:

- **Never read a whole file into memory.** Touch only the byte ranges needed; work that has to
  see the whole file streams it in bounded chunks. No per-line offset tables for big files:
  index memory stays under about 1 % of the file size.
- **The UI thread never blocks.** File I/O, indexing, searching, replacing, saving and encoding
  detection run on worker threads with progress and cancellation; no single UI-thread task takes
  more than about 16 ms.
- **Only what is on screen is decoded and laid out**, and only the visible part of a long line:
  a single 2 GB line must not be allocated whole. A list whose rows are read from the file — the
  comparison, the archive, the bookmarks — is drawn the same way, with `ScrollArea::show_rows` at a
  row height settled before the walk and each row's text read as it is drawn, since a cache of the
  whole answer is the cost the drawing was meant to avoid; `keynav::RowReveal` keeps the row the
  keyboard is on in view, which `scroll_to_me` cannot reach. A list that only names what a query
  found is capped instead, as *Go to file* and *Go to symbol* are.
- **The original file is not changed before a save**, and a save writes a temp file in the same
  folder, fsyncs it and atomically replaces the original; if anything fails, the original is
  untouched.
- **Everything that can be large is bounded:** result lists are capped, large clipboard copies
  ask first, match highlighting covers only the visible range.

The targets the code is measured against (first screen under 200 ms, frames under 16 ms while
background work runs, literal search at 1 GB/s or more, Replace All on 10 GB under 300 MB of
private memory) and the measured numbers are in
[README → Performance context](README.md#performance-context).

## Code style

The code is formatted with rustfmt's default settings and has no clippy warnings. CI checks both
on every push and pull request with the latest stable Rust, so run them with it too
(`rustup update stable`): an older clippy misses newer lints and reports `unknown lint` for the
ones the code allows.

```
cargo fmt                                   # formats the code (cargo fmt --check only checks)
cargo clippy --all-targets -- -D warnings   # any warning fails
```

The translation tables (`src/app/i18n_*.rs`) and the keyword lists
(`src/view/highlight/words.rs`) are marked `#[rustfmt::skip]`, so they keep one entry per line.
The code was formatted in one commit; `git config blame.ignoreRevsFile .git-blame-ignore-revs`
makes `git blame` look past it (GitHub does this by itself).

## Tests and benchmarks

```
cargo test --lib --bins              # the unit tests: index, piece table, rows, search, replace, save,
                                     # encodings, diff, highlighting, log formats, SQL dumps, CSV, ...
cargo test --lib headless            # the verilume-cli commands (src/headless.rs), on temp files
cargo test --lib update -- --ignored # downloads and unpacks the latest release (needs the network)
BIGTEXT_FUZZ_ROUNDS=50 cargo test --release --lib robustness
                                     # random and broken input for the file parsers and compressed
                                     # files, 50 times as many
cargo test --release --lib bench_a_batch_of_names_costs -- --ignored --nocapture
                                     # a Rename All batch at 500, 2,000 and 20,000 names: the plan
                                     # asked of every name against the folder read once, the order
                                     # the batch is written in and the rows settled with that order
                                     # against deriving it again, reading a name back through it,
                                     # and the renames the frame hands to a worker
BIGTEXT_FUZZ_ROUNDS=50 cargo test --release --bin verilume random_work
                                     # random edits, saves, reopens and crashes against a model
cargo test --test kill_save          # the command line killed in the middle of a save
target/release/verilume --self-test --report report.txt [--screenshot shots/x.png]
                                     # GUI checks with synthetic mouse/keyboard/clipboard input; PASS/FAIL per check in the report,
                                     # the count on stdout, and a non-zero exit when any check failed
BIGTEXT_SELFTEST_ONLY="repair records" \
target/release/verilume --self-test ...
                                     # one check (with the setup that makes its files) instead of the whole suite,
                                     # for repeating it while it is being written — the report says the run
                                     # was filtered, and only an unfiltered one proves the suite
BIGTEXT_WINDOW=1 target/release/verilume --self-test ...
                                     # put the window on the desktop, to watch the run with your own eyes
scripts/gen-testfiles.ps1            # or scripts/gen-testfiles.sh; -SkipBig / --skip-big avoids the 10 GB file
BIGTEXT_SSH_CONFIG=test/ssh_config BIGTEXT_SELFTEST_SSH=root@test-host:/var/log/app/big.log \
target/release/verilume --self-test ... # also reads a file in place over SSH and searches it on the server
BIGTEXT_SSH_LIVE="root@127.0.0.1 2222 /var/log/app/big.log KEY KNOWN_HOSTS" \
cargo test --lib ssh_live -- --ignored   # the SSH range reader and grep against a real server
BIGTEXT_SELFTEST_DOCKER="|CONTAINER|TEXT" BIGTEXT_SELFTEST_K8S="|POD|TEXT|CONTAINER" \
BIGTEXT_SELFTEST_K8S_PREVIOUS="|POD|TEXT" BIGTEXT_SELFTEST_JOURNAL="SERVER|UNIT|TEXT" \
target/release/verilume --self-test ... # container and service logs against real Docker, Kubernetes, journald
BIGTEXT_SELFTEST_NOTIFY=1 target/release/verilume --self-test ... # alerts show real notifications (otherwise kept)
target/release/verilume-bench FILE    # core benchmarks (open, first screen, go-to, index, search, replace, memory)
target/release/verilume-bench FILE --json run.json
                                     # the same run as the numbers the gate reads
target/release/verilume-bench --merge bench/gate/baseline-desktop-<class>.json run1.json run2.json run3.json run4.json
                                     # the median of the runs, as the baseline file to commit
target/release/verilume-bench --gate BASELINE bench/gate/thresholds.json RUN.json...
                                     # judge the runs: non-zero exit names what moved
scripts/bench.sh [DIR] [RUNS]        # the whole corpus, reports under target/bench/<date>/, ends with the gate
target/release/verilume --bench-ui FILE --report out.txt [--screenshot out.png] [--bench-json run.json]
        [--scenario search:TEXT|edit|view|wrap|hex|close-search|close-replace]
```

The **benchmark gate** judges those numbers: `bench/gate/thresholds.json` holds the budget of each
metric and `bench/gate/baseline-<machine-class>.json` the accepted ones, and the `bench-gate` job of
[build.yml](.github/workflows/build.yml) benches the packaged binaries of every pull request. A
change that makes search slower, the index fatter, or the window leak does not merge. If a number
moved because it *should* have — you made it faster, or the feature legitimately costs a little more
— re-baseline it in the same pull request with `--merge` and say in the description why: the diff of
`bench/gate/` is what review reads to see what the change promised. BENCHMARKS.md, "The benchmark
gate", has the budgets, the failure modes and the commands.

**Keeping the disk under a run of these.** The dev profile writes line tables rather than full DWARF
and keeps no incremental state (`.cargo/config.toml`): with Cargo's defaults one clippy-plus-test round
left 21 GB of debug info in `target/` and the machine had no room to link. Renaming the package leaves
the old name's artifacts in `target/debug/build/<old-name>/` and `target/release/build/<old-name>/`,
which nothing rebuilds and `cargo clean -p` can no longer reach, so those go by hand. `gen-testfiles`
writes its 10 GB and 50 GB corpora only when they are named (`--only jsonl-10g`, or `--skip-big` to
leave them out), and every file comes from a fixed seed, so a big one deleted to make room is not lost,
only regenerated. Unpacked copies live in `$TMPDIR/Verilume/unpacked`, come away with the tab that
shows them, and are swept by `cleanup_old` two days after a crash left them; an unpacking that outgrows
the volume stops itself once what is left falls under the smaller of 128 MB and what it has written.
A writer that makes a temporary copy takes `decompress::create_guarded` rather than a `BufWriter` over
a `File`, so the run is measured against the volume it lands on; the comparison spills (`csv_diff`,
`extsort`, `keydiff`, `setdiff`) and the JSON flat form go through it, and a test that wants to see the
stop fires sets `VERILUME_FAKE_FREE` through `test_space::with_free`, which holds one lock process-wide
because the variable is one for the whole process. A caller that keeps the handle for itself, to sync it
or move the file into place, wraps it with `decompress::guarded`. The rule is not a comment: the test
`a_file_the_program_creates_is_never_opened_without_the_guard` reads every `*.rs` under `src`, including
the binaries and the folders, cuts each file before the attribute that opens its tests, and names any
file that brings a file into being with `File::create`, `create_new(true)` or `.create(true)` without
going through one of the three constructors above. Two more rules are read from the same sources:
`a_temp_handed_back_is_wrapped_before_anything_writes_it` asks that the statement taking a handle
from `save::create_temp` put it inside `decompress::guarded`, since that constructor hands the file
back plainly for a caller that has to sync or move it. The second,
`a_file_moved_into_place_is_synced_before_it_moves`, asks that a function which creates such a
file and calls `finalize` name a sync between them, because a move without one can leave the new
name holding nothing after a crash. Where a writer is typed to need the guard the code will not
build without it, so these two rules are for the callers a generic writer lets slide. A file that
genuinely writes kilobytes, or that is a constructor or a test fixture, is exempted by its full path
with the reason said beside it; a new
exemption is a change to the rule and wants a sentence explaining what that file writes.

What the guard covers is written here instead of in a debt list, because every line of it was read
off the code on 2026-12-25 and each reading is one `grep` long. An unpacking is asked twice: at the
door about the size the header promises, and while it writes through the guard, whose first question
comes 8 MB in and whose floor is 128 MB. Every file the editor makes for itself, the temp a save
moves into place, every export the menu offers, and the tab a sort or a column edit returns, is
opened through one
of the guard's three constructors. The library's own writers are wrapped too: the index cache, a
document piped in on standard input, a headless word list, a key-difference patch, an SQL dump, and
the two files an update downloads and lifts out of the archive. `save::create_temp` still hands back
a plain handle, because its callers sync and move the file themselves, and all seven of them put it
inside a guard before anything writes. A file moved over the one a person opened is synced first,
with `sync_all` on the handle or through the `sync_temp` helper that ends with it. A bare
`File::create`, a `create_temp` handle poured into an unwrapped writer, and a rename that was never
synced are each a failing test in `src/app/tasks.rs`, which the CI runs, so a write that outgrows
the volume cannot be added to this program quietly.

For the **SSH checks**, a throwaway server is enough: an `ubuntu:22.04` container with
`openssh-server`, a test key in `/root/.ssh/authorized_keys`, port 22 published on
127.0.0.1:2222, and a test log of 64-byte lines (`printf "%-63s\n"` of `line NNNNNNN of the
remote file`, with ` ERROR disk full` on every thousandth line from line 7). `BIGTEXT_SSH_CONFIG`
points Verilume's `ssh` at a config of its own (`ssh -F`), with a `Host test-host` entry naming
the port, the key, `UserKnownHostsFile` and `StrictHostKeyChecking accept-new`, so your own
`~/.ssh` is not touched.

For the **container and service log checks** (`BIGTEXT_SELFTEST_*` above: server, empty for
this computer | text of the row to pick | text the log must show | container): a container that
prints to stdout and stderr (`docker run -d --name logtest ubuntu:22.04 sh -c 'while true; do
echo out; echo err >&2; sleep 1; done'`); a Kubernetes cluster in Docker
(`docker run -d --privileged -p 127.0.0.1:16443:6443 rancher/k3s:v1.31.4-k3s1 server`, its
`/etc/rancher/k3s/k3s.yaml` with the port changed as `KUBECONFIG`, so your own kubeconfig is not
touched) with a two-container pod and one that exits with an error (for `--previous`); and for
the journal, an `ubuntu:22.04` image with `systemd systemd-sysv openssh-server`, a small
service that prints a line a second, run with `/sbin/init` (`--privileged --cgroupns=host -v
/sys/fs/cgroup:/sys/fs/cgroup:rw`) and reached over SSH as above.

The **GUI self-test** drives the real window through `App::raw_input_hook`: clicks, drags,
double/triple clicks, shift-click, keys and shortcuts, typing, copy/paste, Ctrl+wheel. It checks
selection, smart Home/End, auto-indent, undo/redo back to the unmodified state, clipboard,
duplicate/delete line, zoom, find / F3 / Shift+F3 / Find All, replace all + undo, go to line and
offset, atomic save (no temp files left), the unsaved-changes prompt, wrap/hex/overlay toggles,
bookmarks, split view, highlighting, file comparison, the CSV table (column selection, delete
and undo), the About window, and these edge cases:
read-only files (edits blocked; saving over one fails cleanly and keeps the edits), a file
appended to while open (banner, then follow mode), a file renamed or deleted while open, a
path longer than 260 characters (open, edit, save), a Unicode path, the chunked read path
(forced, and via `\\localhost\E$` UNC), empty / no-trailing-newline / CR-only / BOM-in-the-middle
/ UTF-16 / Windows-1251 files, a binary file, and a 6 MB copy on a worker. The report's first line
counts passed, failed and skipped checks (the SSH, container and notification checks are
skipped without their variables) and its second the longest UI frame of the run beside the longest
of those frames the app spent on its own; nothing may fail, and
the same count is printed on stdout with a non-zero exit code, so `verilume --self-test` gates a
build without anyone reading a file. That header number is not the app being slow to answer: the
harness reads document state, pushes synthetic events and writes screenshots inside the very frame
it is timing, so a step that builds a 69 MB fixture reports a second-long frame the window never
spent. What the harness spent in each frame is booked apart, and the report ends with the frames
the app took for itself — the worst one of every step, worst first, counted against the 16 ms
budget of the design — so a stall in the text view or behind a panel is named by the step that
found it instead of hiding in one unattributed maximum. The same number is available to a step of
its own: `Ctx::worst_app_ms` is the worst frame the app drew since the step began, so a step that
owes its user an answer within a frame resets it where its measurement starts and reads it at the
end. A frame is charged when it ends, and a step body runs at the start of one, so a step that
watches for what a worker handed back sees it before its own frame has been counted: reading the
figure there measures the frames around the answer and not the one that carried it. The state is
taken in the frame the answer appears in and the figure read one frame later, which is the frame
after the one that did the work and the last one a step needs to wait for. A check that spans
several frames asserts its own result instead: `check` ends the step, so every step before the
last one of a multi-frame check compares and returns `Step::Fail` or `Step::Wait` on its own, or
its remaining marks are never reached and the check passes on the strength of the first frame
alone. The `close-search` / `close-replace` scenarios close the window mid-job: the process exits
within a second, no temp file is left and the original file's hash is unchanged. A step whose claim
is about a file has to own that file, because the fixtures are not read-only: the 69 MB
`sort-big.txt` is deduplicated and saved by the step that tests that, so a later step opening it by
name finds 60,000 bytes and measures a command that was never given the block it asked for.
A step that borrows the machine — a volume faked through `VERILUME_FAKE_FREE`, or a temporary path
it notes for a later frame — gives it back on every way out, and the harness takes it back too when
a step ends, because the step that ran out of patience never reaches its own way out: one that
failed while a fake disk was set left every later step opening its files onto a drive with a
thousand bytes free, and read that step's refusal as the next step's finding.

`--self-test` and `--bench-ui` run without getting in the developer's way. On macOS the process
tells the window server it may never be activated, so it has no Dock tile, no menu bar and cannot
take the keyboard from the application the user is working in, and every window it opens is drawn
at zero opacity and passes the mouse through to what is behind it. Winit would answer for an
un-bundled binary and make it a regular application again, which is why `stay_unseen` claims the
policy first (`vendor/README.md`, change 4). The window is still an ordinary
live window of its usual size, which is what the checks that count frames and resize it need —
hiding it instead would have the desktop paint it on a slow timer and make half the suite time out.
The suite checks its own manners: the step `the run itself is off the desktop` reads the process's
activation policy and every window AppKit knows for it, and goes red when either could reach the
developer, so an isolated run is proved by the same gate as the features are.
`BIGTEXT_WINDOW=1` gives the plain visible window back, and a run that takes pictures
(`--screenshot`, `--screenshots`, `--demo`) is meant to be seen and stays untouched. One self-test
runs at a time: every check works in `target/selftest`, so a second one deletes the fixtures the
first is testing with, and the report of either says nothing about the build.

The generator writes `random-lines-1g.txt`, `random-lines-10g.txt`, `single-line-2g.txt`,
`utf16le.txt`, `cp1251.txt`, `binary.bin`, `mixed-eol.txt`, `short-lines-100m.txt` and small
edge cases (empty file, no trailing newline, CR-only, BOM in the middle, NUL + invalid UTF-8,
Unicode path).

## Website

The project website ([guangzhuwu.github.io/Verilume](https://guangzhuwu.github.io/Verilume/)) lives in `docs/` and is served by
GitHub Pages from the `main` branch. It is generated in the program's eight languages
(English, Russian and Uzbek in the script, Chinese, Spanish, Portuguese, German and Turkish in
`scripts/site_<lang>.py`; a check stops the build when a text is missing in one of them) by
`python scripts/build-site.py` (needs Pillow), which also converts the screenshots in
`target/shots` to WebP and draws the logo, favicons and the social preview image. The guides
(`docs/guides/…`, step-by-step pages for common searches) have their texts in
`scripts/site_guides.py`; the IDEA keymap guide, whose tables fit neither the steps nor the tips,
keeps its article HTML per language in `scripts/site_keymap.py`:

```
target/release/verilume --screenshots target/shots testdata/random-lines-10g.txt
python scripts/build-site.py
```

The demo animation at the top of the README (`docs/img/demo.gif`) and the website
(`docs/img/demo.mp4`) is recorded by the app itself: `--demo` plays a scripted tour with
captions over a 50 GB file (the 10 GB test file copied five times), takes a frame every 66 ms
and writes them to `target/demo/frames`; `scripts/make-demo.py` (needs ffmpeg) turns them into
the GIF, the video and its poster. Set `DEMO_DATE` in `scripts/build-site.py` when you record a
new one.

```
copy /b testdata\random-lines-10g.txt+testdata\random-lines-10g.txt+testdata\random-lines-10g.txt+testdata\random-lines-10g.txt+testdata\random-lines-10g.txt testdata\random-lines-50g.txt
target/release/verilume --demo target/demo testdata/random-lines-50g.txt
python scripts/make-demo.py
```

## Releasing

[DISTRIBUTION.md](DISTRIBUTION.md) is the measured source of what each channel currently publishes;
the steps below describe preparing a release and the steps that run when each channel's
prerequisites exist.

1. Run `python3 scripts/check_public_materials.py` and read the public docs once; the scan's rules
   live in the script and `--self-test` proves they still catch planted lines.
2. Bump the version in `Cargo.toml`, `installer/verilume.iss` and `scripts/build-site.py`, add
   the release to [CHANGELOG.md](CHANGELOG.md), run `python scripts/build-site.py --no-images`
   and commit.
3. Push a tag: `git tag -a v0.1.2 -m "Verilume 0.1.2"` and `git push origin v0.1.2`.
4. CI builds every platform and publishes a GitHub release with version-free asset names
   (so `releases/latest/download/<file>` links keep working, and the in-app updater finds
   `verilume-setup-windows-x64.exe`, `verilume-windows-x64.zip` and the `.tar.gz` files by these
   names). Write the changes under a `## What's new in 0.1.2` heading in the release notes: the
   update dialog shows that section (and the whole notes when there is no such heading). Then:
   - **crates.io** (`crates-io` job) publishes the crate with
     [trusted publishing](https://crates.io/docs/trusted-publishing), so no token is stored.
     It runs when the repository variable `CRATES_IO_PUBLISH` is `true`. One-time setup: the
     first version is published by hand (`cargo login`, then `cargo publish`); then on crates.io
     → verilume → Settings → Trusted Publishing add the repository `guangzhuwu/Verilume` with the
     workflow `build.yml`. Publishing keeps only what `[package] include` names and drops the
     `[patch.crates-io]` table, so the crate is built against the published winit without the two
     macOS fixes (`build.rs` notices the missing `vendor/winit` and prints which ones); a path that
     the sources `include_bytes!` and forgets to list breaks every install from the archive, and
     the `crates-io` job builds on Linux, so it is checked by hand before the first version:
     `cargo package --allow-dirty`, then `cargo check --bins` inside the unpacked
     `target/package/verilume-*.crate`.
   - **winget** (`winget` job) opens a pull request with the new version at
     [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs) through
     [WinGet Releaser](https://github.com/vedantmgoyal9/winget-releaser). It needs the secret
     `WINGET_TOKEN` (a classic token with the `public_repo` scope) and a fork of winget-pkgs
     under the repository owner, and it only updates a package that is already in winget: the
     first version is submitted by hand as a pull request to
     [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs), because this repository
     does not mirror winget manifests. Until that submission is merged the job skips itself.
   - **AUR** (`aur` job) builds `packaging/aur/PKGBUILD` from the release in an Arch container
     and checks it. `verilume-bin` is staged, not submitted yet; after the owner submits it, the
     workflow pushes new versions only once `AUR_PUBLISH` and `AUR_SSH_PRIVATE_KEY` are set
     ([packaging/README.md → AUR](packaging/README.md#aur)).
   - **Scoop and Homebrew** are staged until the bucket and tap repositories exist and pass their
     install tests; see [packaging/README.md](packaging/README.md#scoop-and-homebrew).
