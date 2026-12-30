# Non-mechanical edges: inversion plan

Task 1.2 of `repair-engine-crate`. The closure record in `BOUNDARY.md` is computed from
production `crate::` references. Two entries in that record are not a straight `git mv`:
`jobs` and `repair`. This note records what they are used for today and how they move.

## Interface types in the seeds and closure

None of the five seeds (`json_fix`, `csv_fix`, `json_fields`, `repair_workshop`,
`fix_journal`) or any of the 40 production-closure modules import an interface type. Checked
with:

```sh
grep -rnE '\b(egui|eframe|rfd|arboard|winit|epaint|emath|egui_extras)::' \
  src/{ansi,attribution,codec,column_edit,csv,csv_check,csv_expr,csv_fix,decompress,encoding,extsort,file,filter,find_files,fix_journal,fsops,index,index_cache,jobs,json,json_check,json_fields,json_fix,limits,lines,readback,rename,repair,repair_workshop,replace,replace_files,save,search,similarity,spill,sysinfo,text,textops,timestamp,witness}.rs \
  src/text/*.rs
```

The only hit is the doc comment in `src/jobs.rs:61` (`Wakes the UI (normally
egui::Context::request_repaint)`). No code in the closure references the interface.

## Edge 1 — `crate::jobs`

### What the closure uses today

`jobs` is imported by 26 closure modules. Production uses fall into four groups:

| Use | Occurrences | Current types |
| --- | --- | --- |
| Cancellation flag | `&CancelToken` parameters, `CancelToken::new()` in tests/internal calls | `Arc<AtomicBool>` with `cancel`/`is_cancelled` |
| Progress counter | `Option<&Progress>` or `&Progress` parameters, `Progress::default()`/`new` | `Arc<AtomicU64>` done/total with `set_total`, `set_done`, `add`, `done`, `total`, `fraction` |
| Worker threads | `file::install` spawns `chunk-loader`; `index` spawns `indexer`; both use `Waker`, `noop_waker`, `Throttle`, `jobs::spawn` | `Waker = Arc<dyn Fn() + Send + Sync>`, named thread + panic containment/recording |
| Formatting | `decompress`, `repair_workshop` call `human_bytes` | `"1.23 GB"` formatting |

The application's `src/jobs.rs` also owns `catch` and the process-wide `worker_panic` /
`take_worker_panic` / `worker_panics` records read by the self-test, and its `CancelToken` /
`Progress` are the values passed through `VerilumeApp::spawn_task` closures into engine calls.

### Plan

The engine owns the abstraction; the application keeps the repaint policy.

1. Add an engine module `progress` with two traits:
   - `Cancel`: `fn is_cancelled(&self) -> bool` (the engine only reads cancellation; the owner
     of the flag provides `cancel()`).
   - `Progress`: `fn set_total(&self, total: u64)`, `fn set_done(&self, done: u64)`,
     `fn add(&self, n: u64)`, `fn done(&self) -> u64`, `fn total(&self) -> u64`, and a
     defaulted `fn fraction(&self) -> f32`.
2. Supply engine-owned implementations:
   - `Noop` / `NoopProgress`: silent implementation for library callers that only want the
     result.
   - `CancelFlag` (`Arc<AtomicBool>` with `new`/`cancel`/`is_cancelled`) for callers that need
     to stop a run, including the engine's cancellation tests.
   - `Counter` (`Arc<AtomicU64>` done/total) for callers and tests that inspect progress.
3. Add an engine module `worker` with `Waker` (`Arc<dyn Fn() + Send + Sync>`), `noop_waker`,
   `Throttle`, `spawn`, `catch`, panic records and `human_bytes` — the current `jobs`
   machinery without the interface. `src/jobs.rs` in the application re-exports these items
   and adds the application's trait implementations, so `spawn_task` and the self-test keep
   the same shared panic counters and the same `jobs::` paths.
4. Change engine module imports from `crate::jobs` to the engine `progress` / `worker`
   modules. Function signatures take `&dyn Cancel` and `Option<&dyn Progress>` (or
   `&dyn Progress` where progress is required). The application's `jobs::CancelToken` and
   `jobs::Progress` implement the engine traits; the application's `Progress` carries the
   repaint `Waker` so its implementation is the waker-backed one, while the engine's
   `Noop`/`Counter` are used by library and test callers. Passing `&CancelToken` and
   `Some(&Progress)` to engine functions continues to compile through unsizing coercion.
5. Engine unit tests use `CancelFlag` and `Counter` in place of the concrete `jobs` types.
   No test is dropped.

Result: no engine file refers to `crate::jobs`, and the engine has no repaint knowledge. The
application keeps the `jobs` module name for its own tasks and tests.

## Edge 2 — `crate::repair`

### What the closure uses today

Only one function: `repair::same_file(&Path, &Path) -> bool`, referenced from
`repair_workshop` at `src/repair_workshop.rs:383` and `:1272` (through `same_path`). Both
uses compare a candidate input or journal path with an existing path to refuse repairing a
file into itself. `same_file` is six lines: compare `std::fs::canonicalize` results, falling
back to `a == b` when canonicalization fails. It needs no window state and no other part of
`repair`.

All 7,290 lines of `src/repair.rs` (the keyed record-repair engine and campaign state) stay
in the application; the line-repair window helpers are not moved.

### Plan

1. Move `same_file` into the engine as `fsops::same_file` (the engine already owns `fsops`
   for file-system primitives) with the same body.
2. Point the two `repair_workshop` call sites at `crate::fsops::same_file`. The root
   `src/repair.rs` keeps its local `same_file` for its own callers, so no application code
   changes.
3. Keep `repair` out of the engine crate; update the boundary record note to say only
   `same_file` is contributed to the engine. No line-repair window state enters the engine;
   if a later change needs another `repair` helper, it is moved as a function with its data
   passed as parameters.

## Test-only edges

- `csv` and `search` tests call `crate::robustness::rounds(n)` (`src/csv.rs:1799`,
  `src/search.rs:2197`, `:2235`, `:2479`), a fuzz multiplier reading
  `VERILUME_FUZZ_ROUNDS`/`BIGTEXT_FUZZ_ROUNDS`. The engine gets a test-only
  `test_support::rounds` with the same lookup; `robustness.rs` stays in the application.
- `limits::workspace_audit_report_carries_its_skips` (`src/limits.rs:600`) exercises the
  application's `workspace` report. It stays as an application test (moved beside
  `workspace::audit_report`), not in the engine crate.

## Library-root items

- `env_var` / `env_string`: engine needs them in production (`file.rs`, `index.rs`,
  `search.rs`, `sysinfo.rs`). They move into an engine `env` module; the root library keeps
  its own `env_var` / `env_string` wrappers for application modules, with the same
  `VERILUME_`/`BIGTEXT_` lookup.
- `test_space`: used by engine tests (`decompress`, `spill`, `index_cache`, `csv`) and
  application tests (`json_diff`, `split`, `update`). Each crate keeps its own test-only
  `test_space` mutex over the same `VERILUME_FAKE_FREE` variable; tests run in separate
  processes per crate, so the locks do not need to be shared.
