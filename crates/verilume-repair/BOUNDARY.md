# Repair engine boundary record

Computed by `scripts/repair_closure.py` from the five repair seeds (`json_fix`, `csv_fix`, `json_fields`, `repair_workshop`, `fix_journal`), following `crate::` references in production code to a fixed point. Test-only references are listed separately below; they are resolved when the modules move.

Summary: **40 modules, 63536 lines** in the production closure; 62 library modules excluded.

## Final moved composition

The moved engine crate contains the 40 modules in the final closure, plus the private `env`
helper and the public `api` facade. The two non-mechanical edges were resolved as planned in
[`INVERSION.md`](INVERSION.md):

- `jobs` is replaced by `progress` (the `Cancel`/`Progress` contracts, `CancelFlag`, `Counter`
  and `NoopProgress`) and `worker` (wake/panic containment and byte formatting); no repaint
  dependency enters the crate.
- `repair` stays in the application. Only `fsops::same_file` was contributed to the engine;
  the keyed record-repair engine, its ledger undo/replay and the repair window remain in
  `verilume`.
- `env_var`/`env_string` move into the private `env` module; the application keeps its own
  wrappers for application modules.
- All module declarations are `pub(crate)` by default and `pub` only under the `internal`
  feature, which the application enables for its own use. Library callers use the root facade.

## Included modules

| Module | Lines | Pulled in by | Edge |
| --- | ---: | --- | --- |
| `ansi` | 645 | textops::strip | `src/textops.rs:412` |
| `attribution` | 178 | repair_workshop::mark | `src/repair_workshop.rs:602` |
| `codec` | 365 | repair::json_escape | `src/repair.rs:21` |
| `column_edit` | 242 | save::ColumnGen | `src/save.rs:74` |
| `csv` | 2653 | csv_fix | `src/csv_fix.rs:6` |
| `csv_check` | 296 | csv_fix::expected_fields | `src/csv_fix.rs:299` |
| `csv_expr` | 553 | csv::Expr | `src/csv.rs:1566` |
| `csv_fix` | 742 | seed | `—` |
| `decompress` | 2012 | repair_workshop | `src/repair_workshop.rs:15` |
| `encoding` | 2547 | csv_fix::Codec | `src/csv_fix.rs:7` |
| `extsort` | 1014 | save::SortSpec | `src/save.rs:78` |
| `file` | 1473 | repair_workshop | `src/repair_workshop.rs:17` |
| `filter` | 1836 | repair_workshop::line_end_at | `src/repair_workshop.rs:327` |
| `find_files` | 455 | repair_workshop::MAX_FILES | `src/repair_workshop.rs:60` |
| `fix_journal` | 2213 | seed | `—` |
| `fsops` | 713 | rename::name_ok | `src/rename.rs:232` |
| `index` | 1092 | repair_workshop::LineIndex | `src/repair_workshop.rs:19` |
| `index_cache` | 551 | index::worth | `src/index.rs:145` |
| `jobs` | 250 | json_fix | `src/json_fix.rs:146` |
| `json` | 1557 | json_fields | `src/json_fields.rs:11` |
| `json_check` | 593 | json_fix::check_line_bytes | `src/json_fix.rs:611` |
| `json_fields` | 944 | seed | `—` |
| `json_fix` | 11439 | seed | `—` |
| `limits` | 635 | json_fix::Skips | `src/json_fix.rs:147` |
| `lines` | 242 | json_fix::LineReader | `src/json_fix.rs:148` |
| `readback` | 595 | json_fix | `src/json_fix.rs:149` |
| `rename` | 1714 | textops::Case | `src/textops.rs:371` |
| `repair` | 7290 | repair_workshop::same_file | `src/repair_workshop.rs:383` |
| `repair_workshop` | 2912 | seed | `—` |
| `replace` | 2020 | csv | `src/csv.rs:17` |
| `replace_files` | 917 | repair_workshop::ours | `src/repair_workshop.rs:40` |
| `save` | 2077 | repair_workshop | `src/repair_workshop.rs:24` |
| `search` | 2648 | csv::Query | `src/csv.rs:1465` |
| `similarity` | 65 | json_fields::looks_like | `src/json_fields.rs:623` |
| `spill` | 128 | extsort | `src/extsort.rs:13` |
| `sysinfo` | 416 | decompress::os_locale | `src/decompress.rs:304` |
| `text` | 4097 | json_fix::TextBuf | `src/json_fix.rs:152` |
| `textops` | 1591 | save::Op | `src/save.rs:62` |
| `timestamp` | 1243 | filter | `src/filter.rs:15` |
| `witness` | 583 | repair_workshop | `src/repair_workshop.rs:26` |

## Library-root items referenced

These are `crate::X` references to items declared directly in `src/lib.rs`, not to modules. They move into the engine crate as internals (or are re-exported by the application for its own modules).

| Item | Used in production | Used in tests | First edge |
| --- | --- | --- | --- |
| `env_string` | yes | yes | `src/index.rs:294` |
| `env_var` | yes | yes | `src/file.rs:329` |
| `test_space` | no | yes | `src/decompress.rs:1222` |

## Test-only edges to modules outside the closure

Unit tests inside closure modules that reach a module left in the application. They do not put the target in the production boundary; the test is either given a local helper or kept as an application wiring test.

| From | To | Symbol | Edge |
| --- | --- | --- | --- |
| `csv` | `robustness` | `rounds` | `src/csv.rs:1799` |
| `limits` | `workspace` | `—` | `src/limits.rs:600` |
| `search` | `robustness` | `rounds` | `src/search.rs:2197` |

## Excluded library modules

| Module | Reason |
| --- | --- |
| `ai` | interface assistant conversation; not called by repair |
| `bench_report` | benchmark report formatting; stays with the benchmark binary |
| `bindiff` | binary comparison feature; not called by repair |
| `brackets` | editor bracket matching; interface feature |
| `case` | investigation cases (`.verilume-case`) for findings; not part of repair |
| `chat_check` | chat dataset checks; separate feature |
| `columnar` | optional parquet/arrow stack; the engine does not use columnar formats |
| `correlate` | log correlation feature; not called by repair |
| `csv_chart` | chart data for the interface; not called by repair |
| `csv_diff` | table comparison feature; not called by repair |
| `csv_join` | table join feature; not called by repair |
| `csv_pivot` | pivot table feature; not called by repair |
| `csv_rows` | CSV table row shaping for compare/join/pivot; not called by repair |
| `diff` | streaming line diff feature; not called by repair |
| `duplicates` | duplicate file finder; not called by repair |
| `extract` | match extraction feature; not called by repair |
| `fields` | structured log field extraction; not called by repair |
| `folder_diff` | folder comparison feature; not called by repair |
| `gaps` | log time-gap detection; not called by repair |
| `headless` | command-line dispatch; stays in the application |
| `histogram` | log time histogram; not called by repair |
| `json_diff` | JSON structural comparison; not called by repair |
| `json_findings` | command-line wording for JSON findings; CLI output |
| `jsonq` | field query language for logs; not called by repair |
| `keydiff` | record comparison by key; not called by repair |
| `large_alloc` | global allocator policy installed by the application library |
| `log_compare` | log comparison feature; not called by repair |
| `logformat` | web/system log format parsers; not called by repair |
| `loglevel` | log severity level parsing; not called by repair |
| `logsources` | container/service log discovery; not called by repair |
| `markdown` | Markdown block reader; interface feature |
| `mcp` | MCP tool boundary; stays in the application |
| `merge` | merge logs by time; not called by repair |
| `near_dup` | near-duplicate dataset checks; not called by repair |
| `net_proxy` | application update/download proxy; not used by repair |
| `patch` | unified diff application; not called by repair |
| `patterns` | log message template grouping; not called by repair |
| `pdf` | PDF writing for printing; interface feature |
| `pipe` | shell pipeline helper; interface feature |
| `print` | printing and page cutting; interface feature |
| `proposal` | agent patch proposals kept beside the workspace; application workflow |
| `redact` | secret redaction feature; not called by repair |
| `remote` | remote HTTP/S3 range reading; not used by repair |
| `report` | shared report shape for repair/reconcile/audit; remains in the application |
| `robustness` | test-only fuzz harness spanning application modules; not part of the library |
| `s3` | S3 object reading; not used by repair |
| `setdiff` | line set difference feature; not called by repair |
| `settings_file` | application settings file; the engine takes configuration explicitly |
| `smart_alerts` | followed-log alerts; interface feature |
| `split` | document splitting feature; not called by repair |
| `sqldump` | SQL dump reader; not called by repair |
| `sqlite` | SQLite page reader; not called by repair |
| `startup` | launch timing instrumentation; application startup |
| `stats` | file statistics feature; not called by repair |
| `table_export` | CSV table export; not called by repair |
| `template` | message template feature; not called by repair |
| `trace` | OpenTelemetry trace reader; not called by repair |
| `unified` | unified diff writer; not called by repair |
| `update` | application updater; interface/network feature |
| `watch` | followed-log alerts; interface feature |
| `workspace` | folder audit report; application feature (one limits test exercises it) |
| `xml` | XML structure reader; interface/parser feature |

## Binary-only modules (never part of the library closure)

`app`, `view`, `self_test`, `menus`, `bench_ui`, `open_docs`, `startup_notify`, `instance` and the four binaries stay in the application package.
