# Verilume — an easy-to-use editor for huge files and massive small-file collections, with auditable data repair

**A fast, easy-to-use editor for huge files and massive collections of small files, built on BigText — with
auditable data repair, log forensics and a bounded MCP gateway for AI agents.**

[![build](https://github.com/guangzhuwu/Verilume/actions/workflows/build.yml/badge.svg)](https://github.com/guangzhuwu/Verilume/actions/workflows/build.yml)
[![release](https://img.shields.io/github/v/release/guangzhuwu/Verilume?sort=semver)](https://github.com/guangzhuwu/Verilume/releases/latest)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![website](https://img.shields.io/badge/website-guangzhuwu.github.io%2FVerilume-2dd4bf)](https://guangzhuwu.github.io/Verilume/)

**Language:** English · [简体中文](README.zh.md)

Verilume is a native Rust desktop application and scriptable CLI for local files from a few kilobytes to
50 GB, and for folders holding hundreds of thousands of small files. It is an easy-to-use editor for both:
small files open instantly, multi-gigabyte files stay responsive without loading into RAM, and the ordinary
editing, search, formatting and code tools are all there. On top of that foundation it adds Verilume's own
workbench for AI-era data: dataset quality checks, record-keyed repair, an append-only audit ledger,
structured-data and log investigation, Markdown reporting, and a bounded local MCP gateway for AI agents.
Everything runs on your machine; no upload is required.

> **A complete editor for huge files and massive small-file collections, with an evidence-backed data
> workbench.**

Verilume is an independent fork built on the large-file foundation of
[BigText](https://github.com/Erkinbek/bigtext) by Erkin Pardayev and contributors. The **Community
Edition** in this repository is MIT-licensed open source. See
[Heritage and thanks](#heritage-and-thanks) for the exact boundary between the inherited foundation and
Verilume's own direction.

**[Website](https://guangzhuwu.github.io/Verilume/) · [All features](FEATURES.md) · [Usage](USAGE.md) ·
[Русский](https://guangzhuwu.github.io/Verilume/ru/) · [O'zbekcha](https://guangzhuwu.github.io/Verilume/uz/) ·
[中文](https://guangzhuwu.github.io/Verilume/zh/) · [Español](https://guangzhuwu.github.io/Verilume/es/) ·
[Português](https://guangzhuwu.github.io/Verilume/pt/) · [Deutsch](https://guangzhuwu.github.io/Verilume/de/) ·
[Türkçe](https://guangzhuwu.github.io/Verilume/tr/)**

![Verilume opens a 50 GB log file at once, jumps to its end and its middle, searches it with a regular
expression while the matches come in, and follows a growing log](docs/img/demo.gif)

## Contents

- [Why Verilume exists](#why-verilume-exists)
- [Product model: two layers, one engine](#product-model-two-layers-one-engine)
- [Who it is for](#who-it-is-for)
- [The editor foundation](#the-editor-foundation)
- [Massive small-file collections (Workspace / Corpus)](#massive-small-file-collections-workspace--corpus)
- [The Verilume workbench](#the-verilume-workbench)
- [Auditable repair in five steps](#auditable-repair-in-five-steps)
- [Product plan, editions and release status](#product-plan-editions-and-release-status)
- [Build and run from source](#build-and-run-from-source)
- [Performance context](#performance-context)
- [Inside the app](#inside-the-app)
- [Data handling and privacy](#data-handling-and-privacy)
- [Frequently asked questions](#frequently-asked-questions)
- [Heritage and thanks](#heritage-and-thanks)
- [Explore further](#explore-further)

## Why Verilume exists

AI-era work has created a new class of local artifacts: multi-gigabyte logs, training and evaluation
JSONL corpora, model transcripts, Parquet and CSV exports, SQLite databases, SQL dumps, Markdown specs
and incident reports. They are often too large to upload, too private to send to a cloud service, and
too irregular for one-off scripts. Existing tools split the job into disconnected lanes:

| What people need to do | Why current tools fall short |
| --- | --- |
| Open and edit files from a few KB to 50 GB | Desktop editors often choke on multi-gigabyte files or load them into RAM; viewers cannot edit; cloud tools require an upload |
| Clean and repair datasets with proof | Ad-hoc scripts are hard to repeat and audit; cloud data-quality platforms start from a warehouse, not local files; most local tools check one format and have no reversible ledger |
| Investigate logs locally | `tail`/`grep` and terminal viewers are limited; cloud log platforms are expensive and data leaves the machine; backup or archival files are awkward to inspect |
| Let AI agents read local data safely | Handing an agent a filesystem or raw file access is broad and risky; generic MCP servers rarely combine huge-file analysis, confinement, redaction and read-only defaults |
| Work comfortably on ordinary files too | Some focused data tools are not real editors; some editors are heavy for small files; useful utilities are scattered across separate apps |
| Index, search and repair folders with many small files | Generic editors open one file; shell loops are slow and inconsistent; scripts need their own manifest, parallel search and batch audit workflow |

Verilume closes those gaps in one native install. Its foundation is an easy-to-use editor for huge files
and massive small-file collections. On that foundation it builds a local data workbench where findings are
explainable, repairs are reversible and evidence can be shared or handed to an agent with explicit
boundaries.

## Product model: two layers, one engine

| Layer | Product promise | Main capabilities | Surfaces |
| --- | --- | --- | --- |
| **1. Editor foundation** | An easier, faster, more complete editor for huge files, everyday files and massive small-file collections | 1–50 GB editing and viewing, 4 GB/s search, regex and bulk editing, safe atomic saves, Markdown preview, tables, diff, hex, macros, formatted and accessible workspace; Workspace / Corpus manifest, parallel corpus search and stats | `verilume` GUI, `verilume-cli` |
| **2. Verilume workbench** | Evidence-backed local data quality, investigation and agent access | Dataset checks, record-keyed repair, append-only ledger, drift detection, log forensics and cases, Markdown reports, redaction, optional AI and bounded MCP | `verilume` GUI, `verilume-cli`, `verilume-cli mcp`, optional AI |

**Core loop:** Open or index → edit, search or query → check → compare → repair by key → audit in a ledger
→ verify, revert or replay → share or serve to an agent.

Four principles shape the product:

- **Local first, no telemetry.** Files are processed in place. Network access happens only for update
  checks you request, remote files you open, or an AI provider you explicitly configure.
- **Provable changes, not blind replacements.** Repair targets records by key, preserves untouched bytes
  and records previous values in an append-only ledger that supports verify, revert, replay and drift
  checks.
- **Streaming scale underneath.** A sparse line index, memory-mapped or chunked reads and atomic saves
  let opening, searching, editing and repairing huge files stay within stable memory bounds.
- **Human control over AI.** Optional AI turns a request into local Verilume steps and sends only compact
  profiles and short results. MCP is a local stdio process with root confinement, redaction, result caps
  and writes hidden by default.

## Who it is for

| Audience | Main job | What Verilume gives you |
| --- | --- | --- |
| **Everyday editor users** | Edit text, Markdown, JSON, CSV and code files comfortably | Instant small-file opening with multi-cursor, regex replace, syntax highlighting, Markdown preview, diff, hex view, macros, workspaces and nine interface languages |
| **UltraEdit and EmEditor users** | Open, search and edit files far larger than RAM every day | A free, MIT-licensed huge-file editor with 4 GB/s search, column mode, sorting, streaming replace, atomic saves and crash recovery |
| **Teams with massive small-file collections** | Index, search, compare and batch-edit folders of 100k–1M small files | Persistent JSON Lines manifest, bounded parallel search, workspace stats, folder diff, duplicate detection, batch rename and replace |
| **AI data and evaluation teams** | Validate and repair JSONL training or evaluation corpora | Schema and shape checks, keyed diff and patch, selective repair that preserves unrelated bytes, and a repeatable audit ledger |
| **Data services and annotation teams** | Audit deliverables before handoff and preserve batch provenance | File-scale inspection, batch-aware repair campaigns, redaction and reviewable Markdown evidence |
| **Data engineers and analysts** | Open CSV, Parquet, Arrow, SQLite and SQL dumps without a warehouse | Local table views with edit, filter, sort, stats, pivot, join and export; no upload or database restore |
| **SRE, support and incident response** | Investigate multi-GB logs and share findings safely | Time jumps, gaps and bursts, message patterns, time-range comparison, trace analysis, `.bigtext-case` evidence packs and Markdown incident reports |
| **AI and agent users** | Give agents a safe view of large local data | Local read-only MCP over stdio, root confinement, redaction, result limits, no whole-file dumping and no write tools by default |

## The editor foundation

Verilume is a full text editor — not a read-only viewer, and not a narrow repair utility. Small files
open instantly with the same complete toolset; files from 1–50 GB stay responsive.

### Scale, editing and safe saves

- **No whole-file load.** A memory-mapped window cache, sparse line index, piece-table editing and
  chunked fallback keep memory roughly constant on huge files: about 108 MB with a 50 GB file open.
- **Real editing.** Undo/redo, cut/copy/paste, duplicate/move/delete lines, auto-indent and zero-copy
  multi-line selections work on ordinary files and huge logs alike.
- **Atomic saves and recovery.** Saves stream to a temporary file, run `fsync` and atomically replace the
  original. Optional `.bak` backups and a recovery journal protect unsaved work after a crash or power
  loss.
- **Fast navigation.** Jump to a line in a 50 GB file in under 2 ms, switch between tabs, restore named
  sessions, or use split view and bookmarks with notes.

### Search, selection and bulk operations

- **Search at speed.** Literal and regex search at about 4–5 GB/s, Find All, match counter and streaming
  results while matches arrive.
- **Powerful replace.** Replace current/all with captures (`$1`, `${name}`), escapes (`\n`, `\t`) and
  case markers (`\u`, `\l`, `\U`, `\L`), Keep case, Replace in files and Replace from a pair list.
  Up to 50,000 matches are one undoable edit; larger runs stream to an atomic swap with preview and
  Cancel.
- **Multi-cursor and columns.** `Ctrl+D`, `Alt+F3`, `Ctrl+Alt+↑/↓`, `Ctrl+click`, column/block
  selection (`Alt+drag`, `Shift+Alt+arrows`) and a Column editor for number sequences or repeated text.
- **Bulk text utilities.** Line sorting (ascending, descending, numeric, natural or by column), duplicate
  removal/counting, word count, prefix/suffix, reverse, renumber, trim, tabs ↔ spaces, case conversion,
  merge lines and JSON pretty-print/minify work at any file size.

### Code, Markdown, tables, diff and hex

- **Syntax and code work.** Highlighting for logs, JSON, XML/HTML, CSV/TSV, SQL, INI/TOML, YAML,
  CSS/SCSS/Less, Markdown, Dockerfiles, Makefiles and Python, JavaScript, TypeScript, Java, Kotlin,
  Swift, Dart, C#, C/C++, Go, Rust, PHP, Ruby, Lua, PowerShell and shell; indent guides, bracket handling,
  toggle comment, complete word, file finder, symbols, command palette and rebindable keys.
- **Markdown.** Preview Markdown in a pane or beside the source, highlight Markdown syntax, and copy or
  save review output as Markdown.
- **Tables.** Open CSV/TSV files as tables with in-place cell editing, filtering, sorting, statistics,
  pivot, join and export; extract tables from `mysqldump`, `pg_dump` and SQLite dumps without restoring a
  database.
- **Diff, hex and comparisons.** Streaming diff and patch application, hex view, binary and folder
  comparison, line numbers, word wrap, external-change detection and **File → Properties…** (encoding,
  line breaks, longest line, first/last timestamp, SHA-256).

### Formats, workspace and accessibility

- **Encodings and line endings.** UTF-8, UTF-16 LE/BE, Windows-1251, Windows-1252 and ISO-8859-1 with
  LF/CRLF/CR detection and conversion.
- **International text and themes.** CJK/emoji cell-accurate layout, IME and right-to-left text; system,
  dark/light, high-contrast and colour-blind-safe themes; nine interface languages and screen-reader
  support.
- **Workspace and utilities.** Folder sidebar with file operations, keyboard macros (`F9` record, `F10`
  play), clipboard history, eight registers, insert date/time, Base64/URL/hex/HTML-entity/JSON-string
  decode and encode with JWT preview, Strip ANSI escapes, run commands or external tools on a selection,
  printing to PDF/HTML/text, and **Share safely**.

For the complete shortcut and feature inventory, see [FEATURES.md](FEATURES.md) and
[USAGE.md](USAGE.md).

## Massive small-file collections (Workspace / Corpus)

Verilume treats a folder of 100,000–1,000,000 small files as a first-class workspace, not just one open
buffer. Workspace / Corpus mode is CLI-first today, and it shares the editor's local, atomic and
scriptable principles.

- **Persistent manifest:** `verilume-cli workspace index DIR --out corpus.workspace.jsonl` walks the
  folder in deterministic order and records each file's relative path, size and modification time. Hidden
  folders are skipped unless `--hidden`; `--names` and `--except` filter the walk; the cap is 1,000,000
  files by default (`--max` changes it). The manifest is written atomically, and `.bigtext.tmp` files and
  the destination manifest are never indexed.
- **Bounded parallel search:** `verilume-cli workspace search corpus.workspace.jsonl PATTERN --jobs 8
  --limit 1000` searches the manifest's files with a fixed worker pool and prints results in manifest
  order as `file:line:text` or JSON records. Missing, binary, unreadable, over-limit and changed-since-index
  files are reported on stderr. Exit code `0` means a match, `1` no match, `2` an error.
- **Corpus statistics:** `verilume-cli workspace stats corpus.workspace.jsonl` reports file count, total
  bytes and the extension breakdown; add `--json` for scripts.
- **Batch operations across many files:** The existing multi-file tools work on the same folders:
  `grep -r`, `replace -r`, `diff-dir`, `dupes`, `rename -r`, plus root-confined folder tools over MCP.
- **Current boundary:** The manifest, parallel search and stats commands are the shipped CLI MVP of
  Workspace / Corpus mode. A unified GUI workspace view and a batch audit workflow over the same manifest
  are roadmap work; the GUI continues to edit single files and the folder sidebar as before.

## The Verilume workbench

Verilume's own capabilities are organized around four workflows: repair datasets, inspect structured
data, investigate logs, and give agents a bounded view. Markdown review and safe sharing connect them.

### Dataset quality and auditable repair

- **Formats:** JSONL and JSON, CSV/TSV, Parquet, Arrow, SQLite, SQL dumps, logs, and packed `.jsonl.gz`,
  `.zst`, `.xz` and `.bz2` files.
- **Check:** `validate`, `schema`, `shapediff` and `keydiff` find malformed records, field coverage and
  type drift, structural changes between corpora, and keyed differences between versions.
- **Repair:** `repair` applies record-keyed patches without rewriting unrelated bytes. It preserves key
  order, spacing, escapes and non-record lines, refuses ambiguous or conflicting patches, is idempotent,
  and supports dry runs, verification, revert, replay and batch campaigns.
- **Audit:** Every write stores previous values in an append-only ledger. `ledger --files` detects drift
  or missing files; `ledger --merge` folds campaign rounds; verify/revert/replay flows let you prove,
  undo or reproduce changes. The same repair and reconcile engine is available in the GUI repair window
  and CLI.
- **Redact:** `redact` and **Share safely** hide tokens, passwords, cookies, API keys and e-mail
  addresses before data leaves the machine, with a preview of exactly what will be shared.

### Structured data at file scale

Work with structured files directly without importing them into a database or uploading them: JSON
structure and JSON Lines queries, CSV/TSV table views, Parquet and Arrow footer statistics and rows,
SQLite tables without linking SQLite, and table extraction from SQL dumps. Inspect fields, filter,
sort, pivot and join — all locally and on files that do not fit comfortably in memory.

### Log forensics and investigation cases

Follow growing logs, jump by timestamp, filter by level or regex, plot error histograms, detect silences
and bursts (`gaps`), group messages into patterns, compare two time ranges, summarize web access logs,
parse traces, merge logs by time, and assemble evidence with notes and excerpts into a `.bigtext-case`.
Export the case as a Markdown incident report. Files accessed over SSH, `https://`, `s3://`, compressed
archives, containers, Kubernetes and systemd remain local workflows until you choose to share redacted
findings.

### Markdown review, reports and safe sharing

Preview Markdown beside its source, highlight syntax, and convert search results, log comparisons,
table views and investigation cases into Markdown for review and handoff. Redaction is built in so a
report or log excerpt can be shared without leaking secrets.

### Optional AI and bounded MCP gateway

- **Ask Verilume (`Ctrl+K`)** turns a request into local Verilume steps such as level filtering, regex
  search, field queries and histograms. The model receives a short file profile and compact step
  results, never the whole file. AI stays off until you choose a cloud API or a local model (Ollama,
  LM Studio, llama.cpp); API keys stay in the system keychain.
- **MCP gateway:** `verilume-cli mcp --root ./data` exposes read-only inspection tools over local stdio
  with root-directory confinement, redaction, result size caps and no write tools unless explicitly
  allowed to a new file.

## Auditable repair in five steps

```sh
# 1. Check structure and see where records disagree
verilume-cli validate train.jsonl --as jsonl
verilume-cli schema train.jsonl --top 20

# 2. Compare two corpora by record key and emit a patch
verilume-cli keydiff before.jsonl after.jsonl --key id --patch changes.patch.jsonl

# 3. Apply the patch without rewriting unrelated bytes; record old values
verilume-cli repair train.jsonl --patches changes.patch.jsonl \
  --in-place --ledger repair.ledger.jsonl

# 4. Check for drift or missing files, then verify the corrections
verilume-cli ledger repair.ledger.jsonl --files
verilume-cli repair train.jsonl --verify repair.ledger.jsonl

# 5. Revert or replay when the audit trail demands it
verilume-cli repair train.jsonl --revert repair.ledger.jsonl --in-place
```

`shapediff` compares the shape of two corpora before patching. `repair` also handles packed compressed
JSONL files, supports multiple `--patches` in one campaign and `--all-files` / multi-ledger revert for
campaign-wide undo, and returns exit codes that CI can gate on. For GUI work, the repair window and
campaign reconciliation view use the same engine.

## Product plan, editions and release status

### Editions

| Edition | Where | Role |
| --- | --- | --- |
| **Community** | This repository, MIT | Open core: huge-file engine, editor/viewer, CLI, dataset checks, repair and ledger workflow, redaction, read-only MCP server, log forensics and Markdown preview |
| **Pro** | Private `guangzhuwu/verilume-pro` | Quality & Repair Studio: dashboards, patch preview and replay, campaign reconciliation, report export, CI verification, MCP audit and approval workflows |
| **Team / Enterprise** | Planned | Shared rule packs, SSO and permissions, approval policies, audit export, private deployment, remote MCP gateway, support and custom connectors |

The Pro repository is initialized with the inherited MIT base and separate proprietary terms for new Pro
code; no Pro workbench modules are implemented yet. Community additions remain MIT, and Pro work is
developed separately rather than removing existing Community code from the open repository.

### Roadmap

| Phase | Focus |
| --- | --- |
| **Phase 0 — Validation and packaging** | Package the `schema` / `validate` / `shape` / `keydiff` / `repair` / `ledger` / `redact` / MCP workflow as an "AI Dataset Repair Kit", along with the Workspace / Corpus CLI, publish demos and gather design partners |
| **Phase 1 — Pro Workbench MVP** | Quality & Repair Studio dashboard, anomaly and drift lists, patch preview, apply/undo/replay, campaign reconciliation, report export, CI `--verify`, audited MCP approvals, and a unified GUI workspace view with batch audit over the Workspace / Corpus manifest |
| **Phase 2 — Agent layer and teams** | Read-only-first MCP gateway with patch proposals and human approval, shared rule packs, private/remote gateways, SSO and audit export |
| **Phase 3 — Vertical and enterprise** | Log/incident forensics edition, artifact review for AI-generated Markdown and reports, private deployment and enterprise governance |

The long-term product direction is a **local-first data quality and auditable repair workbench for AI-era
artifacts**, with the editor as the daily driver, Workspace / Corpus for massive small-file collections,
and MCP as the agent trust layer. Log forensics is the second vertical; Markdown review and reporting
remain part of the workflow rather than a separate writing-tool bet.

### Release status

Verilume Community Edition is at **0.26.0** source level and carries the BigText 0.26.0 base.
**No Verilume binary release has been published yet.** Upstream BigText releases remain available at
[Erkinbek/bigtext releases](https://github.com/Erkinbek/bigtext/releases/latest). Future Verilume files
will use these names; package-manager channels (Scoop, Homebrew, AUR, crates.io, winget) and the VS Code
extension are not published yet:

| Platform | Planned release files |
| --- | --- |
| Windows 10 / 11 | `verilume-setup-windows-x64.exe`, `verilume-windows-x64.zip` |
| Linux x64 | `verilume-linux-x64.AppImage`, `verilume-linux-x64.deb`, `verilume-linux-x64.rpm`, `verilume-linux-x64.tar.gz` |
| macOS | `verilume-macos-arm64.app.zip`, `verilume-macos-x64.app.zip`, `verilume-macos-arm64.tar.gz`, `verilume-macos-x64.tar.gz` |

Release files built by this repository's workflow will carry signed build provenance
(`gh attestation verify FILE --repo guangzhuwu/Verilume`), and `verilume-sbom.cdx.json` lists the Rust
libraries inside (CycloneDX).

## Build and run from source

Install a recent Rust toolchain, then:

```sh
git clone https://github.com/guangzhuwu/Verilume.git
cd Verilume
cargo build --release
```

Run the GUI with `target/release/verilume`. The scriptable CLI is `verilume-cli` (or the same binary with
the `--cli` entry point, as described in [USAGE.md](USAGE.md)).

```sh
# Inspect and repair a JSONL dataset with an auditable ledger
verilume-cli validate data.jsonl --as jsonl
verilume-cli repair data.jsonl --patches fixes.patch.jsonl \
  --in-place --ledger repair.ledger.jsonl
verilume-cli ledger repair.ledger.jsonl --files

# Start a local read-only MCP server for an agent
verilume-cli mcp --root ./data

# Open a huge log, find gaps and collect an incident case
verilume app.log
verilume-cli gaps app.log --min 30s
verilume-cli case incident.bigtext-case add app.log:120 --note "timeout began"

# Index a folder of small files, search it in parallel and summarize it
verilume-cli workspace index ./corpus --out corpus.workspace.jsonl
verilume-cli workspace search corpus.workspace.jsonl "error" -i --jobs 8
verilume-cli workspace stats corpus.workspace.jsonl --json
```

More commands, shortcuts and scripting examples are in [USAGE.md](USAGE.md); build instructions and
architecture notes are in [CONTRIBUTING.md](CONTRIBUTING.md#building).

## Performance context

Verilume inherits BigText's streaming engine, so the inherited measurements give a useful expectation
while Verilume-specific benchmarks are being prepared. On Windows 11 with 1–50 GB test files in the OS
cache, the BigText base measured:

| Task | Result |
| --- | --- |
| Open → first screen of text (1–50 GB) | drawn in 22–26 ms, on screen in about 0.1 s |
| Jump to a line in a 50 GB file | under 2 ms |
| Build the line index | 4.4–5.3 GB/s (50 GB in about 10 s) |
| Plain-text search | 4.4–5.0 GB/s |
| Regex search | 4.0–4.6 GB/s with a literal part |
| Replace All in a 10 GB file | 47–63 MB peak memory; time set by the drive |
| Memory with a 50 GB file open | 108 MB |
| Start → first frame | 139–157 ms |

These figures were measured on BigText 0.14.0 and have not been re-run as Verilume benchmarks yet. The
method, targets, raw reports and comparisons with klogg, Notepad++, VS Code and others are in
[BENCHMARKS.md](BENCHMARKS.md).

## Inside the app

| Regex search over 10 GB (2.5 GB/s) | Comparing two logs |
| --- | --- |
| ![Find All with a regular expression over a 10 GB log: 166 matches in 4 seconds](docs/img/search.webp) | ![Streaming diff of two log files with the differences listed below the text](docs/img/compare.webp) |
| **Hex view in the middle of a 10 GB file** | **Light theme, JSON, split view, bookmarks** |
| ![Hex view at offset 0x140000000 of a 10 GB file](docs/img/hex.webp) | ![JSON file with syntax highlighting in a split view with bookmarks](docs/img/json.webp) |

The screenshots are made by the app itself:
`verilume --screenshots DIR testdata/random-lines-10g.txt`.

## Data handling and privacy

Verilume does not transfer information to other networked systems unless you request it.

- **Update check:** only when you choose **Help → Check for updates…**, or once a day if you allowed
  automatic checks at first start. The request goes to GitHub's API and carries Verilume's version;
  nothing about you or your files. **Update now** downloads from GitHub.
- **Remote files:** **Open remote file or URL…** connects only to the server or address you enter, with
  your own `ssh` keys for SSH.
- **AI assistant:** off and silent until you choose a provider in **AI → AI settings…**. Requests then go
  to that provider with a short file profile and compact step results, never the whole file; cloud-bound
  lines pass through **Share safely** redaction, one question sends at most 16 KB of file text by
  default, and Verilume shows what it will send before the first request to each provider. Local models
  on `localhost` keep everything on your machine. API keys stay in the system keychain (or an encrypted
  file in portable mode), not in settings.
- **MCP server:** local stdio only, root-directory confinement, redaction, result caps and no write tools
  by default.
- Verilume collects no telemetry, usage statistics or crash reports.

## Frequently asked questions

**Is Verilume just BigText with a new name?** No. Verilume is an independent fork with its own goal: an
easy-to-use editor for huge files and massive small-file collections, plus auditable data repair and local
quality work for AI-era artifacts. It keeps BigText's large-file engine and editor foundation, improves the
editor for huge and everyday files, adds Workspace / Corpus mode for folders with many small files,
record-keyed repair, ledgers, drift checks, an MCP gateway, log forensics, Markdown review and a product
roadmap of its own.

**What is BigText's role, and who should be thanked?** BigText, created by **Erkin Pardayev** and its
contributors, is the foundation of this project: its streaming engine, GUI shell, command framework and
much of the editor base come from it. We thank them sincerely; BigText remains an independent project at
[Erkinbek/bigtext](https://github.com/Erkinbek/bigtext), and Verilume is not affiliated with or endorsed
by it. See [Heritage and thanks](#heritage-and-thanks).

**How does Verilume handle folders with many small files?** Workspace / Corpus mode builds a persistent
JSON Lines manifest with `workspace index`, searches the manifest's files in parallel with `workspace
search`, and reports file count, bytes and extension breakdown with `workspace stats`; existing batch tools
cover folder diff, duplicate detection, batch replace and batch rename. The manifest, search and stats
commands are available in the CLI today; a unified GUI workspace view is on the roadmap.

**What is free, and what is Pro?** The Community Edition in this repository is free and open source
under the MIT License. Pro is a separate private product for studio workflows, teams and governance; it
does not close or remove Community code.

**How is a repair auditable?** A patch targets records by key and leaves unrelated bytes alone. The
ledger records previous values before each write; you can verify that corrections are present, revert
them, replay them, merge campaign rounds and detect later file drift. The full flow is shown in
[Auditable repair in five steps](#auditable-repair-in-five-steps).

**Does Verilume send my data anywhere?** No by default. There is no telemetry. Remote file access
connects only to the server or URL you enter. The AI assistant stays off until you choose a provider,
sends a compact file profile and short step results rather than the whole file, and passes cloud-bound
text through the same redaction as **Share safely**. The MCP server is a local stdio process with root
confinement and redaction. Details are in [Data handling and privacy](#data-handling-and-privacy).

**Is it a practical UltraEdit or EmEditor alternative?** Yes. It opens, searches, edits and saves
multi-gigabyte files without loading them into RAM, includes multi-cursor, column editing, regex Replace
All, sorting, syntax highlighting, diff, hex view, macros and utilities, and is free and open source. It
intentionally has no plug-in marketplace; the focus is huge files, data repair and local investigation.

**Are there installers yet?** Not yet. Build from source above for now; release builds are the next
packaging step. BigText's official downloads remain available upstream at
[Erkinbek/bigtext releases](https://github.com/Erkinbek/bigtext/releases/latest).

## Heritage and thanks

Verilume stands on the shoulders of [BigText](https://github.com/Erkinbek/bigtext), created by
**Erkin Pardayev** and its contributors. We are sincerely grateful for their open-source work: BigText is
the foundation of this project, and Verilume would not exist without it. BigText remains its own
independent project — please visit, use and support it at
[Erkinbek/bigtext](https://github.com/Erkinbek/bigtext). Verilume is an independent fork and is not
affiliated with or endorsed by the BigText project. The original copyright notice and fork attribution
are retained in [LICENSE](LICENSE) and [NOTICE](NOTICE).

| | |
| --- | --- |
| **Foundation inherited from BigText** | streaming large-file engine, memory-mapped I/O, fast literal and regex search, GUI shell, command framework, base large-file editor and viewer, and much of the existing editor feature set |
| **Direction developed for Verilume** | an easy-to-use editor for huge files and massive small-file collections (Workspace / Corpus manifest, parallel search and stats), data-quality checks and record-level repair (`validate`, `schema`, `shapediff`, `keydiff`, `repair`, `ledger`), ledger-backed reversible and verifiable changes, drift detection, a read-only local MCP gateway for AI agents, log forensics and investigation cases, Markdown review and reporting, an optional AI assistant, and ongoing editor and log-viewer improvements |

Verilume Community Edition is maintained by the Verilume contributors:

- BigText upstream: [github.com/Erkinbek/bigtext](https://github.com/Erkinbek/bigtext), by Erkin
  Pardayev
- Verilume: [github.com/guangzhuwu/Verilume](https://github.com/guangzhuwu/Verilume)
- Maintainer: [github.com/guangzhuwu](https://github.com/guangzhuwu)

Licensed under the [MIT license](LICENSE). The original BigText copyright notice is retained in
[LICENSE](LICENSE); see [NOTICE](NOTICE) for fork attribution. The toolbar icons are
[Phosphor Icons](https://phosphoricons.com) ([MIT license](LICENSE-PHOSPHOR)).

## Explore further

- [FEATURES.md](FEATURES.md): every feature in detail, and the known limitations.
- [USAGE.md](USAGE.md): the command line, `verilume-cli` and keyboard shortcuts.
- [BENCHMARKS.md](BENCHMARKS.md): how performance is measured and how to repeat it.
- [CONTRIBUTING.md](CONTRIBUTING.md): building, architecture, tests, the website and releasing.
- [CHANGELOG.md](CHANGELOG.md): what changed in each release.
- [SECURITY.md](SECURITY.md): reporting a vulnerability privately.
- Website guides: [a CSV past Excel's 1,048,576 rows](https://guangzhuwu.github.io/Verilume/guides/open-csv-larger-than-excel/),
  [a 10 GB log file](https://guangzhuwu.github.io/Verilume/guides/open-large-log-file/),
  [one table out of a mysqldump](https://guangzhuwu.github.io/Verilume/guides/extract-table-from-mysqldump/).
