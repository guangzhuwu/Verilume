# verilume-repair

The repair engine behind Verilume's data-repair workshop. It repairs JSON Lines and CSV files,
records a line-fix journal, and undoes a recorded round byte for byte. The crate has no GUI,
command-line or interface-toolkit dependency.

## What it does

- Previews or applies repairs to a folder, file or file set of `.jsonl` and `.csv` inputs.
- Normalizes the usual syntax dirt in JSON Lines (stray quotes, commas, comments, bare values,
  loose numbers and more) and fixes CSV records while reporting unrepaired records.
- Writes a self-contained line-fix journal before replacing each target, including quarantine
  sidecars, and confirms each write by reading the touched region back.
- Undoes journaled rounds in reverse order with digest checks, refuses drifted targets, and
  removes unchanged quarantine sidecars.

## Public API

The crate root is the whole supported surface for library callers:

- `Repair` — the one configuration type (`inputs`, `mode`, recursive/name filters, quarantine
  folder, journal path, force/backup switches, JSON Lines and CSV overrides).
- `Mode` — `Preview` reports would-be changes; `Apply` writes them.
- `repair(&Repair, &dyn Cancel)` — the folder/file-set entry point returning `WorkshopReport`.
- `undo(&Path, bool)` — the journal entry point returning `UndoReport`; pass `true` to run all
  checks without changing files or appending undo records.
- Report types: `WorkshopReport`, `Row`, `RowStatus`, `Totals`, `Counts`, `ProofStatus`,
  `Skips`, `UndoReport`, `UndoRow`, `UndoStatus`, `QuarantineReport`, `QuarantineOutcome`,
  `FixOptions`, `CsvOverrides`, plus `Cancel` and `CancelFlag` for stopping a run.

Every lower-level module is `pub(crate)` by default. Building with the `internal` feature
exposes those modules to the Verilume application; library callers should not enable it.

The rustdoc examples on `Repair`, `repair`, `undo`, `WorkshopReport` and `UndoReport` repair a
two-line file and undo it. They run as doctests:

```sh
cargo test -p verilume-repair --doc
```

## Copyable pipeline example

Add the crate as a dependency (while it is unpublished, use the repository path in this
workspace; once the owner publishes it, replace it with the crates.io version):

```toml
[dependencies]
verilume-repair = { path = "path/to/Verilume/crates/verilume-repair" }
```

```rust
use std::path::PathBuf;

use verilume_repair::{repair, undo, CancelFlag, Mode, ProofStatus, Repair};

fn main() -> Result<(), String> {
    let folder = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .ok_or_else(|| "usage: pipeline DIR".to_string())?;
    let journal = PathBuf::from("repair.journal.jsonl");

    let preview = repair(
        &Repair {
            inputs: vec![folder.clone()],
            mode: Mode::Preview,
            recursive: true,
            journal: Some(journal.clone()),
            ..Repair::default()
        },
        &CancelFlag::new(),
    )?;
    let plan = preview.totals();
    println!("would repair {} of {} records", plan.repaired, plan.records);

    let applied = repair(
        &Repair {
            inputs: vec![folder],
            mode: Mode::Apply,
            recursive: true,
            journal: Some(journal.clone()),
            ..Repair::default()
        },
        &CancelFlag::new(),
    )?;
    for row in &applied.rows {
        println!("{:?}\t{}\t{}", row.status, row.path.display(), row.reason);
        if matches!(
            row.confirmation,
            ProofStatus::Unconfirmed | ProofStatus::Drifted
        ) {
            return Err(format!("write was not confirmed: {}", row.path.display()));
        }
    }
    let totals = applied.totals();
    println!(
        "confirmed {} targets, repaired {} records",
        totals.confirmed, totals.repaired
    );

    let checked = undo(&journal, true)?;
    println!(
        "undo dry run: {} restorable, {} refused",
        checked.restored_count(),
        checked.refused_count()
    );
    Ok(())
}
```

## Boundary record

The engine boundary is computed, not hand-picked. [`BOUNDARY.md`](BOUNDARY.md) records the
transitive closure of the repair seeds and the modules deliberately left behind;
[`INVERSION.md`](INVERSION.md) records how the two non-mechanical edges (`jobs` and `repair`)
were handled. The final crate holds the 40 moved engine modules, the private `env` helper and
the public `api` facade. `jobs` became `progress`/`worker` so the engine knows cancellation and
progress contracts but not repaint; `repair` stayed behind except for `fsops::same_file`.

The import-direction guard lives in the workspace `src/layering.rs`. It reads both crates'
Rust sources, allows only the declared layer directions (`presentation` -> presentation,
command line, engine; `command_line` -> command line, engine; `engine` -> engine), and fails
naming the crate, module and import of any forbidden edge. It runs in `cargo test --lib` with
the workspace application crate. The current graph is recorded in [`LAYERING.md`](LAYERING.md);
the test prints the full JSON graph with `--nocapture` and includes it in a failure message.

## What stays in the application

The `verilume` package keeps the desktop interface (`src/app`, views, menus, self-test and
benchmark UI), the command-line and MCP dispatch (`headless`, `mcp`), the keyed record-repair
ledger and its `--revert`/`--replay` workflow (`repair`), proposal inbox, settings, update and
network features, and the optional Parquet/Arrow columnar stack. The engine crate does not
depend on any of those modules, and the layering test refuses an edge from the engine crate
back into the application.

## Formats: one source of truth

Field tables and rules for what the engine writes are **not** restated here. The authoritative
repository documentation is [`FORMATS.md`](https://github.com/guangzhuwu/Verilume/blob/main/FORMATS.md):

- Line-fix journal: [FORMATS.md — Line-fix journal](https://github.com/guangzhuwu/Verilume/blob/main/FORMATS.md#line-fix-journal)
- Reports (including workshop and undo reports):
  [FORMATS.md — Reports](https://github.com/guangzhuwu/Verilume/blob/main/FORMATS.md#reports)
- Write confirmation:
  [FORMATS.md — Write confirmation](https://github.com/guangzhuwu/Verilume/blob/main/FORMATS.md#write-confirmation)
- Input classification and byte preservation:
  [FORMATS.md — Input classification](https://github.com/guangzhuwu/Verilume/blob/main/FORMATS.md#input-classification)

The journal's undo direction is specified there; forward replay of a line-fix journal onto a
different file is outside the journal contract. The application's keyed repair ledger has its
own `--replay` workflow and remains in `verilume`.

## Dependencies

The engine declares its dependencies directly and has no path dependencies:

`foldhash`, `memmap2`, `memchr`, `regex-automata`, `regex-syntax`, `encoding_rs`, `chardetng`,
`serde_json`, `base64`, `sha2`, `zip`, `flate2`, `tar`, `ruzstd`, `lzma-rust2`, `bzip2`,
`unicode-width`, `unicode-bidi`; `libc` on Unix; `windows-sys` (Foundation, Globalization,
Storage_FileSystem) on Windows; `tempfile` for tests only.

No Parquet/Arrow/columnar dependency is present in the engine crate.

## Testing

```sh
cd crates/verilume-repair
cargo test
```

or from the workspace root:

```sh
cargo test -p verilume-repair
```

The layering test is in the application library because it inspects both crates:

```sh
cargo test -p verilume --lib layering
```

## Publishing status

Registry readiness is complete (metadata, no path dependencies, `cargo package` dry run).
Publishing `verilume-repair` to crates.io is an owner action recorded in
[`DISTRIBUTION.md`](https://github.com/guangzhuwu/Verilume/blob/main/DISTRIBUTION.md); this
change does not publish it.
