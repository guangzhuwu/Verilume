# Verilume — large-file editor, log viewer and auditable data workbench

**Local-first data quality, auditable repair, and large-file workbench for AI-era artifacts.**

[![build](https://github.com/guangzhuwu/Verilume/actions/workflows/build.yml/badge.svg)](https://github.com/guangzhuwu/Verilume/actions/workflows/build.yml)
[![release](https://img.shields.io/github/v/release/guangzhuwu/Verilume?sort=semver)](https://github.com/guangzhuwu/Verilume/releases/latest)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![website](https://img.shields.io/badge/website-guangzhuwu.github.io%2FVerilume-2dd4bf)](https://guangzhuwu.github.io/Verilume/)

**Language:** English · [简体中文](README.zh.md)

Verilume is a local-first desktop and command-line workbench for huge text files, logs,
datasets and AI-era artifacts. It opens, searches, **edits** and compares files from megabytes
to 50 GB without loading them into memory, making it a free, open-source alternative to
UltraEdit and EmEditor as well as a workspace for checking and repairing JSONL, CSV, Parquet,
Arrow, SQLite, SQL dumps and logs.

The **Community Edition** in this repository is free and open source under the MIT License. It is
built on [BigText](https://github.com/Erkinbek/bigtext), created by Erkin Pardayev. The streaming
large-file engine, GUI shell, command framework and much of the editor foundation come from
BigText, and Verilume would not exist without it.

**[Website](https://guangzhuwu.github.io/Verilume/) · [All features](FEATURES.md) · [Usage](USAGE.md) · [Русский](https://guangzhuwu.github.io/Verilume/ru/) · [O'zbekcha](https://guangzhuwu.github.io/Verilume/uz/) · [中文](https://guangzhuwu.github.io/Verilume/zh/) · [Español](https://guangzhuwu.github.io/Verilume/es/) · [Português](https://guangzhuwu.github.io/Verilume/pt/) · [Deutsch](https://guangzhuwu.github.io/Verilume/de/) · [Türkçe](https://guangzhuwu.github.io/Verilume/tr/)**

![Verilume opens a 50 GB log file at once, jumps to its end and its middle, searches it with a regular expression while the matches come in, and follows a growing log](docs/img/demo.gif)

## Built on BigText, with a direction of its own

Verilume stands on the shoulders of [BigText](https://github.com/Erkinbek/bigtext), created by
**Erkin Pardayev** and its contributors. We are sincerely grateful for their open-source work:
BigText is the base of this project, and Verilume would not exist without it. BigText remains its
own independent project — please visit, use and support it at
[Erkinbek/bigtext](https://github.com/Erkinbek/bigtext). Verilume is an independent fork and is not
affiliated with or endorsed by the BigText project. The original copyright notice and fork
attribution are retained in [LICENSE](LICENSE) and [NOTICE](NOTICE).

Verilume is **not a renamed copy of BigText**. It keeps the large-file editor and log viewer as
its foundation, and adds a new goal on top: a **local-first data quality, auditable repair and
large-file workbench for AI-era artifacts**.

| | |
|---|---|
| **Foundation inherited from BigText** | streaming large-file engine, memory-mapped I/O, fast literal and regex search, GUI shell, command framework, base large-file editor and viewer, and much of the existing editor feature set |
| **Direction developed for Verilume** | data-quality checks and record-level repair (`validate`, `schema`, `shapediff`, `keydiff`, `repair`, `ledger`), ledger-backed reversible and verifiable changes, drift detection, a read-only local MCP gateway for AI agents, log forensics and investigation cases, Markdown review and reporting, an optional AI assistant, and ongoing editor and log-viewer improvements |

## Why Verilume

- **The data is too big for ordinary tools.** Logs, exports, model transcripts and evaluation sets
  routinely reach gigabytes. Verilume reads only what is on screen, searches at about 4 GB/s and
  keeps a 50 GB file at about 110 MB of RAM.
- **A correction must be provable.** Repairing records is not just replacing text: every change
  should be selective by record key, leave untouched bytes untouched, record the previous value in
  a ledger, and support verify, revert, replay, merge and drift checks.
- **AI agents need a safe local boundary.** Verilume exposes its read-only inspection commands as
  an MCP server over standard input and output, with root-directory confinement and redaction.
  Files stay on the machine; agents receive compact results.

## A complete editor for huge files

Verilume is a full text editor, not a read-only viewer. If you are looking for an open-source
alternative to UltraEdit or EmEditor, it provides the editing, search, text-processing and code
features those users expect while staying fast on files far larger than RAM.

- **Real editing with safe saves.** Piece-table editing over the memory-mapped file, undo/redo,
  cut/copy/paste, duplicate/move/delete line, auto-indent, select all and zero-copy multi-line
  selections. Saves stream to a temporary file, fsync and atomically replace the original; an
  optional `.bak` backup and recovery journal protect unsaved work after a crash or power loss.
- **Fast find and replace.** Literal and regex search at about 4 GB/s, Find All, match counter,
  Replace current/all with captures (`$1`, `${name}`), escapes (`\n`, `\t`) and case markers
  (`\u`, `\l`, `\U`, `\L`), Keep case, Replace in files and Replace from a pair list. Up to
  50,000 matches are one undoable edit; larger runs stream to an atomic swap with preview and
  Cancel.
- **Powerful selection and multi-cursor editing.** Multiple cursors as in Sublime Text (`Ctrl+D`,
  `Alt+F3`, `Ctrl+Alt+↑/↓`, `Ctrl+click`), column/block selection (`Alt+drag`,
  `Shift+Alt+arrows`), Column editor for number sequences or repeated text, column ruler and
  whole-line mouse selection.
- **Bulk text operations at any size.** Sort lines (ascending, descending, numeric, natural or by
  column), remove or count duplicate lines, count words, prefix/suffix every nth line, reverse,
  renumber, trim whitespace, tabs ↔ spaces, case conversion, merge lines, and JSON pretty-print
  or minify. Above 64 MB, supported operations stream through the whole file and replace it
  atomically on disk.
- **Code-editor features.** Syntax highlighting for logs, JSON, XML/HTML, CSV/TSV, SQL, INI/TOML,
  YAML, CSS/SCSS/Less, Markdown, Dockerfiles, Makefiles and Python, JavaScript, TypeScript, Java,
  Kotlin, Swift, Dart, C#, C/C++, Go, Rust, PHP, Ruby, Lua, PowerShell and shell scripts. One
  Dark/Light, Monokai, GitHub, Solarized and custom code palettes; indent guides, bracket
  handling, toggle comment, complete word (`Ctrl+Space`), folder side bar with file operations,
  `Ctrl+P` file finder, `Ctrl+R` symbols, command palette (`Ctrl+Shift+P`), rebindable keys and
  keyboard macros (`F9` record, `F10` play).
- **Navigation and review.** Bookmarks with notes, split view (`Ctrl+\\`), streaming diff and
  apply patch, hex view, binary and folder comparison, line numbers, word wrap, external change
  detection and **File → Properties…** (encoding, line breaks, longest line, first/last timestamp,
  SHA-256). Session restore, named sessions and a security-conscious **Share safely** export.
- **Encodings, scripts and accessibility.** UTF-8, UTF-16 LE/BE, Windows-1251, Windows-1252 and
  ISO-8859-1 with LF/CRLF/CR detection and conversion; CJK/emoji cell-accurate layout, IME and
  right-to-left text; system, dark/light, high-contrast and colour-blind-safe themes; nine
  interface languages; screen-reader support.
- **Utilities inside the editor.** Copy as Markdown/HTML, clipboard history, eight registers,
  insert date/time, Base64/URL/hex/HTML-entity/JSON-string decode and encode (with JWT preview),
  run a command or external tools on the selection, Strip ANSI escapes, Markdown preview,
  CSV/TSV table view with in-place cell editing, filtering, sorting, statistics, pivot, join and
  export, plus printing to PDF/HTML/text.

## Editions

| Edition | Where | Role |
| --- | --- | --- |
| **Community** | This repository, MIT | Open core: huge-file engine, viewer/editor, CLI, dataset checks, repair and ledger workflow, redaction, read-only MCP server, log forensics, Markdown preview |
| **Pro** | Private `guangzhuwu/verilume-pro` | Quality & Repair Studio: dashboards, patch preview and replay, campaign reconciliation, report export, CI verification, MCP audit and approval workflows |
| **Team / Enterprise** | Planned | Shared rule packs, SSO and permissions, approval policies, audit export, private deployment, MCP gateway, support and custom connectors |

The Pro repository has been initialized with the inherited MIT base and separate proprietary
terms for new Pro code, but no Pro workbench modules are implemented yet. Community features
remain MIT; Pro additions are developed separately rather than taking existing Community code
out of the open repository.

## Current status

- Verilume Community Edition is currently at **0.26.0** and carries the BigText 0.26.0 feature
  set under the Verilume name.
- **No binary release has been published for Verilume yet.** Build from source as shown below.
- The main product wedge is the **AI dataset repair workflow** already available through the CLI
  and local MCP server. The richer Pro workbench and team gateway are the next development phases.

## What works today

### Data quality and auditable repair

The existing commands cover the core verify → repair → audit loop without uploading data:

- **Check structure and consistency**: `validate` finds malformed CSV/TSV rows or JSON/JSONL;
  `schema` reports where records disagree about fields; `shapediff` compares the shape of two
  corpora; `keydiff` compares JSON Lines records by key and can emit a patch.
- **Repair by record key**: `repair` applies patch files without rewriting unrelated bytes. It
  preserves key order, spacing, escapes, numbers and non-record lines, handles packed
  `.jsonl.gz`, `.zst`, `.xz` and `.bz2` files, refuses ambiguous or conflicting patches, and is
  idempotent.
- **Audit every change**: `--ledger FILE` appends the previous values before each write. From
  that ledger, `--revert` restores files, `--replay` reapplies the latest state, `ledger --merge`
  folds campaign rounds, `ledger --files` detects drift or missing files, and `--verify` checks
  whether the corrections are actually present.
- **Share safely**: `redact` and the GUI's Share safely workflow hide secrets, tokens, passwords,
  cookies and e-mail addresses, optionally including IP addresses.
- **Inspect data at scale**: CSV/TSV tables with filter, sort, pivot and join; JSON structure and
  JSON Lines queries; Parquet and Arrow footer statistics and rows; SQLite tables without linking
  SQLite; mysqldump, pg_dump and SQLite dump table extraction.

```sh
verilume-cli validate train.jsonl --as jsonl
verilume-cli schema train.jsonl --top 20
verilume-cli keydiff before.jsonl after.jsonl --key id --patch changes.patch.jsonl
verilume-cli repair train.jsonl --patches changes.patch.jsonl --in-place --ledger repair.ledger.jsonl
verilume-cli ledger repair.ledger.jsonl --files
verilume-cli repair train.jsonl --revert repair.ledger.jsonl --in-place
```

### Local MCP gateway

`verilume-cli mcp` (or `verilume --mcp`) serves read-only Verilume commands as Model Context
Protocol tools over the process's standard input and output:

- No network port is opened; the parent agent process owns the pipe and stops the server when it
  closes.
- Each read-only command is exposed as a tool whose parameters come from that command's help, so
  new commands become available without a separate tool list.
- `--root DIR` confines access to chosen folders and rejects paths or links escaping them.
- Results pass through the configured redaction and are capped at 16 KB by default.
- Commands that mutate files, spend AI credits or start another server are not exposed. Writing
  is refused unless `--allow-write` is given, and even then only to a new name.

### Log forensics

- Follow growing logs with alerts, filter by level or regex, jump to a time, plot an error
  histogram and group lines into message patterns.
- Compare two logs or two time ranges for new or gone patterns, 5xx rate and p95 latency.
- Find silences and bursts with `gaps`, summarize web access logs into top URLs, 5xx per minute
  and slowest requests, parse distributed traces, and merge logs by time.
- Collect evidence across files into an investigation case (`.bigtext-case`), check whether
  source files moved or changed, and export a Markdown incident report.
- Open local or remote Docker, Kubernetes and systemd logs, files over SSH, `https://` or `s3://`,
  and compressed archives without unpacking them by hand.

### Markdown and reports

- Markdown preview for the pane or beside the source, plus Markdown syntax highlighting.
- Copy or save search results, log comparisons, table views, investigation cases and other
  reports as Markdown for review, handoff or incident notes.

### Optional AI assistant

**Ctrl+K** opens Ask Verilume: a request becomes Verilume steps that run on your computer, such
as a level filter, regex search, field query or histogram. The model receives a short file
profile and compact step results, not the whole file. AI is off until you choose a provider,
which can be a cloud API or a local model (Ollama, LM Studio, llama.cpp); API keys stay in the
system keychain.

Every feature is described in [FEATURES.md](FEATURES.md). Known limits are listed under
[FEATURES.md — Known limitations](FEATURES.md#known-limitations).

## Quick start

Build from source with a recent Rust toolchain:

```sh
git clone https://github.com/guangzhuwu/Verilume.git
cd Verilume
cargo build --release
```

Then run the GUI (`target/release/verilume`) or the scriptable CLI:

```sh
# Inspect and repair a JSONL dataset with an auditable ledger
verilume-cli validate data.jsonl --as jsonl
verilume-cli repair data.jsonl --patches fixes.patch.jsonl --in-place --ledger repair.ledger.jsonl
verilume-cli ledger repair.ledger.jsonl --files

# Start a local read-only MCP server for an agent
verilume-cli mcp --root ./data

# Open a huge log and collect an incident case
verilume app.log
verilume-cli gaps app.log --min 30s
verilume-cli case incident.bigtext-case add app.log:120 --note "timeout began"
```

The full command line, every `verilume-cli` command and the keyboard shortcuts are in
[USAGE.md](USAGE.md). Build instructions are in [CONTRIBUTING.md](CONTRIBUTING.md#building).

## Download

Verilume has **no published binary release yet**. Build from source with `cargo build --release`;
this first community fork carries the same feature set as the BigText 0.26.0 base.

The upstream BigText releases remain available at
[Erkinbek/bigtext](https://github.com/Erkinbek/bigtext/releases/latest). When this repository
publishes its own files, they will use these names:

| Platform | Future release files |
| --- | --- |
| Windows 10 / 11 | `verilume-setup-windows-x64.exe`, `verilume-windows-x64.zip` |
| Linux x64 | `verilume-linux-x64.AppImage`, `verilume-linux-x64.deb`, `verilume-linux-x64.rpm`, `verilume-linux-x64.tar.gz` |
| macOS | `verilume-macos-arm64.app.zip`, `verilume-macos-x64.app.zip`, `verilume-macos-arm64.tar.gz`, `verilume-macos-x64.tar.gz` |

Package manager channels (Scoop, Homebrew, AUR, crates.io, winget) and the VS Code extension are
not yet published for Verilume. Until they are, install upstream BigText from its channels or
build Verilume from source.

Release files built by this repository's workflow will carry a signed build provenance:
`gh attestation verify FILE --repo guangzhuwu/Verilume`, and `verilume-sbom.cdx.json` lists the
Rust libraries inside (CycloneDX).

## Product roadmap

| Phase | Focus |
| --- | --- |
| **Phase 0 — Validation and packaging** | Package the existing schema / validate / shape / keydiff / repair / ledger / redact / MCP workflow as an "AI Dataset Repair Kit", publish demos and gather design partners |
| **Phase 1 — Pro Workbench MVP** | Quality & Repair Studio dashboard, anomaly and drift lists, patch preview, apply/undo/replay, campaign reconciliation, report export, CI `--verify`, audited MCP approvals |
| **Phase 2 — Agent layer and teams** | Read-only-first MCP gateway with patch proposals and human approval, shared rule packs, private/remote gateways, SSO, audit export |
| **Phase 3 — Vertical and enterprise** | Log/incident forensics edition, artifact review for AI-generated Markdown and reports, private deployment and enterprise governance |

## How it compares

Notepad++ and VS Code read the whole file into memory, so a 10 GB log needs at least 10 GB of
free RAM. The editors built for huge files are paid or read-only: EmEditor Professional is a
subscription (its free edition is for home and school use and has no large file controller or
filter), UltraEdit is sold as a subscription or a perpetual licence, and klogg views and searches
files without editing them. Verilume opens, searches **and edits** files of any size on Windows,
Linux and macOS, and it is free and open source. How much memory klogg, Notepad++, VS Code and
Verilume kept for a 1 GB and a 10 GB file on one PC, and how long each worked on it, is in
[BENCHMARKS.md](BENCHMARKS.md#comparing-with-other-editors).

| Editor | Price | Open source | Platforms | A 10 GB file | Editing huge files |
| --- | --- | --- | --- | --- | --- |
| **Verilume** | Free | ✅ MIT | Windows, Linux, macOS | ✅ Reads only the part on screen, about 100 MB of RAM | ✅ Streaming replace, atomic save |
| EmEditor | Paid subscription (free edition for home and school use only) | ❌ | Windows; a macOS preview since November 2026 | ✅ | ✅ |
| UltraEdit | Paid (subscription or perpetual licence) | ❌ | Windows, Linux, macOS | ✅ | ✅ |
| klogg | Free | ✅ GPL-3.0 | Windows, Linux, macOS | ✅ | ❌ Views and searches only |
| Notepad++ | Free | ✅ GPL | Windows | ⚠️ Loads the whole file into RAM; the 32-bit build refuses files over 2 GB | ⚠️ Only what fits in RAM |
| VS Code | Free | ✅ MIT (Code - OSS) | Windows, Linux, macOS | ⚠️ Loads the whole file into RAM; by default 1.147 did not show a 1 GB file (it offers "Open Anyway") | ⚠️ Only what fits in RAM |

<sub>Checked on 23 November 2026 against each project's own pages:
[EmEditor](https://www.emeditor.com/), [EmEditor Free](https://www.emeditor.com/text-editor-features/emeditor-free/),
[EmEditor prices](https://www.emeditor.com/buy/),
[EmEditor 26.4: editing in Fast View](https://www.emeditor.com/emeditor-core/emeditor-v26-4-released-edit-huge-files-in-fast-view-mode-faster-startup-and-31-smaller-files/),
[EmEditor for Mac Preview 1](https://www.emeditor.com/emeditor-mac/emeditor-for-mac-preview-1-released/),
[UltraEdit large files](https://www.ultraedit.com/support/tutorials-power-tips/ultraedit/large-file-handling/),
[UltraEdit subscription](https://www.ultraedit.com/pricing/) and [perpetual](https://www.ultraedit.com/perpetual-pricing/) prices,
[klogg](https://github.com/variar/klogg),
[Notepad++ file loading](https://github.com/notepad-plus-plus/notepad-plus-plus/blob/master/PowerEditor/src/ScintillaComponent/Buffer.cpp),
[VS Code text buffer](https://code.visualstudio.com/blogs/2018/03/23/text-buffer-reimplementation).
Something out of date? [Open an issue](https://github.com/guangzhuwu/Verilume/issues).</sub>

## Screenshots

| Regex search over 10 GB (2.5 GB/s) | Comparing two logs |
| --- | --- |
| ![Find All with a regular expression over a 10 GB log: 166 matches in 4 seconds](docs/img/search.webp) | ![Streaming diff of two log files with the differences listed below the text](docs/img/compare.webp) |
| **Hex view in the middle of a 10 GB file** | **Light theme, JSON, split view, bookmarks** |
| ![Hex view at offset 0x140000000 of a 10 GB file](docs/img/hex.webp) | ![JSON file with syntax highlighting in a split view with bookmarks](docs/img/json.webp) |

The screenshots are made by the app itself: `verilume --screenshots DIR testdata/random-lines-10g.txt`.

## Usage

```
verilume app.log:120                                     open a file at line 120
verilume --find ERROR app.log                            open it and search
journalctl -f | verilume -                               follow standard input
verilume-cli filter -i timeout app.log -o timeouts.log   save the matching lines
verilume-cli repair data.jsonl --patches p.jsonl --in-place --ledger repair.ledger.jsonl
verilume-cli mcp --root ./data                           serve read-only tools to an agent
```

The full command list is in [USAGE.md](USAGE.md).

## Measured performance

Measured on upstream BigText 0.14.0 on 24 November 2026 (evening, PC idle) on Windows 11 Pro, Intel
Core Ultra 9 285 (24 cores), 191 GB RAM, NVMe SSD, release build, with the files in the OS page
cache; each figure is the range over 3 runs. A cold disk, Linux and macOS were not measured. GUI
numbers come from upstream `bigtext --bench-ui` (frame time = CPU time of one egui frame including
our layout), core numbers from upstream `bigtext-bench`. Verilume inherits this code and has not
re-run these benchmarks under its new name yet. **[BENCHMARKS.md](BENCHMARKS.md)** has the method,
the definitions, the test file generator and how to repeat the run; the raw reports are in
[`bench/2026-11-24-windows/`](bench/2026-11-24-windows/).

### Targets

| Target | Goal | Measured | |
|---|---|---|---|
| Open → first screen of text | < 200 ms | 22.8–25.4 ms in the GUI to draw it (1 GB … 50 GB); presenting that first frame takes about 80 ms more on this PC, so it is on the monitor in about 0.1 s ([why](BENCHMARKS.md#summary)); open + detect on the worker 1.1–1.2 ms | ✅ |
| Jump to line, indexed (1 / 10 / 50 GB) | < 50 ms | frame incl. jump + layout: avg 1.09–1.14 ms, max 1.57 ms; core lookup + 50-row layout avg 0.03–0.05 ms | ✅ |
| Jump to line before indexing (estimate) | < 500 ms | frame avg 1.33–1.48 ms, max 1.93 ms (refined automatically when the index arrives) | ✅ |
| UI frame time while indexing / scrolling | < 16 ms | page-down every frame while indexing 50 GB: avg 1.07–1.08 ms, p99 1.34–1.41 ms, max 2.31 ms (600 frames); 2 GB single line: max 2.21 ms | ✅ |
| Literal search throughput | ≥ 1 GB/s | 4.88–4.99 GB/s (10 GB), 4.85–4.94 GB/s (50 GB), 4.72–4.79 GB/s (2 GB line); case-insensitive 4.14–4.62 GB/s | ✅ |
| Simple regex throughput | ≥ 200 MB/s | `id=99\d{4} ` 4.05–4.58 GB/s, `ERROR\] id=\d+ timeout` 4.03–4.58 GB/s; decoded UTF-16 / cp1251 regex 1.59–1.61 / 1.38–1.42 GB/s | ✅ |
| Replace All on 10 GB, private memory | < 300 MB | 22.2 M replacements, peak private 46.6 MB; 10 GB written in 17.1–19.2 s, the drive's own write speed at the time (see [BENCHMARKS.md](BENCHMARKS.md#summary)) | ✅ |
| Idle private memory, 50 GB file open | < 200 MB | 107–108 MB in the GUI after indexing (≈95 MB of it is the GUI/GL baseline); core process 13 MB | ✅ |
| Startup → first paint | < 300 ms | 139–157 ms (process start → end of first frame) | ✅ |

### Details

| File | Index time (throughput) | Index memory | Lines |
|---|---|---|---|
| random-lines-1g.txt | 0.22 s (4.47–4.64 GB/s) | 130 KB | 9,069,553 |
| random-lines-10g.txt | 1.90–1.91 s (5.23–5.25 GB/s) | 2.0 MB | 90,713,192 |
| random-lines-50g.txt | 9.7–9.9 s (5.06–5.17 GB/s) | 8.1 MB (0.016 % of file) | 453,592,927 |
| single-line-2g.txt | 0.40–0.41 s (4.89–4.96 GB/s) | 260 KB | 1 |
| short-lines-100m.txt | 0.10 s (4.40–4.57 GB/s) | 65 KB | 100,000,001 |
| utf16le.txt (64 MB) | 0.01–0.02 s | 8 KB | 690,320 |
| cp1251.txt (64 MB) | 0.01 s | 8 KB | 1,091,711 |

- Chunked fallback (forced, 1 GB): first screen 1.4 ms in the core, search 3.57–3.66 GB/s on one
  thread, private memory 67 MB (64 MB block cache).
- 2 GB single line: page-down frames while indexing avg 1.84–1.87 ms in two runs (0.25 ms over
  486 frames in the third), go-to 0.39–0.41 ms after indexing.
- Closing the window during a Find All or a Replace All on 10 GB exits at once and leaves the file
  unchanged, with no temporary file behind.
- Not re-measured since 0.1.0 (24 October 2026): saving an edited 1 GB file (edit at the top while
  indexing was still running) took 0.9–1.1 s for write + fsync + atomic replace + reopen, and the
  no-literal regex `[a-z]{9,} [a-z]{9,}` ran at 672 MB/s.
- Memory design note: mapping a whole 50 GB file on Windows commits ~100 MB up front (file
  size / 512), so the UI maps a small LRU cache of 288 MB views and workers stream with
  positional reads into reused buffers. That keeps memory flat, and makes indexing faster than
  first-touch page faults (2.4 vs 1.6 GB/s when measured with 0.1.0); repeated searches run at
  ~4 GB/s instead of the ~10 GB/s an already-faulted full mapping would allow.

## Documentation

- [FEATURES.md](FEATURES.md): every feature in detail, and the known limitations.
- [USAGE.md](USAGE.md): the command line, `verilume-cli` and the keyboard shortcuts.
- [CONTRIBUTING.md](CONTRIBUTING.md): building, architecture, tests, the website and releasing.
- [CHANGELOG.md](CHANGELOG.md): what changed in each release.
- [SECURITY.md](SECURITY.md): reporting a vulnerability privately.
- Guides on the website: [a CSV past Excel's 1,048,576 rows](https://guangzhuwu.github.io/Verilume/guides/open-csv-larger-than-excel/),
  [a 10 GB log file](https://guangzhuwu.github.io/Verilume/guides/open-large-log-file/),
  [one table out of a mysqldump](https://guangzhuwu.github.io/Verilume/guides/extract-table-from-mysqldump/).

## Privacy

This program will not transfer any information to other networked systems unless specifically
requested by the user or the person installing or operating it.

- **Update check**: only when you ask for it (**Help → Check for updates…**), or once a day if
  you agreed to automatic checks when Verilume first started (the Help menu changes this). The
  request goes to GitHub's API (`api.github.com`) and carries Verilume's version; nothing about
  you or your files. **Update now** downloads the new version from GitHub. GitHub's
  [privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)
  applies to these requests.
- **Remote files**: **Open remote file or URL…** connects only to the server or address you
  type, with your own `ssh` and keys for SSH.
- **AI assistant**: off, and sends nothing, until you choose a provider in **AI → AI
  settings…**. Then a request you type in **Ask Verilume** goes to that provider with a short
  profile of the open file (its kind, size, format and first lines) and the short results of the
  steps Verilume runs on your computer (counts and at most 20 lines each); the file itself is
  never sent. Before lines go to a cloud provider they pass through the same redaction as
  **Share safely** (tokens, keys, passwords, cookies, e-mail addresses and, if you choose, IP
  addresses); one question sends at most 16 KB of file text (you can change it); and Verilume
  shows what it will send before the first request to each provider. With a server on your own
  computer (Ollama, LM Studio, llama.cpp or vLLM on `localhost`) nothing leaves it. API keys
  stay in the system keychain (in portable mode, an encrypted file), never in the settings. The
  provider's own privacy policy applies to what you send it.
- Verilume collects no telemetry, usage statistics or crash reports.

## Credits and upstream

Verilume Community Edition is maintained by the Verilume contributors. It is a fork of
[BigText](https://github.com/Erkinbek/bigtext) and its foundation belongs to BigText's author
**Erkin Pardayev** and the BigText contributors. Thank you for making this work possible.

- BigText upstream: [github.com/Erkinbek/bigtext](https://github.com/Erkinbek/bigtext), by
  Erkin Pardayev
- Verilume: [github.com/guangzhuwu/Verilume](https://github.com/guangzhuwu/Verilume)
- Maintainer: [github.com/guangzhuwu](https://github.com/guangzhuwu)

Licensed under the [MIT license](LICENSE). The original BigText copyright notice is retained in
[LICENSE](LICENSE); see [NOTICE](NOTICE) for the fork attribution. The toolbar icons are
[Phosphor Icons](https://phosphoricons.com) ([MIT license](LICENSE-PHOSPHOR)).
