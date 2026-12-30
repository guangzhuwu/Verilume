# Repair parity fixtures

Small dirty inputs used by `repair-engine-crate` task 1.3 and task 6.1 to compare the CLI
and workshop repair output before and after the engine moves to its own crate.

- `dirty.jsonl`: repairable JSON Lines syntax dirt (trailing commas, Python/JS literals,
  raw tab/escapes) and one unrepairable line, so problems and counts are covered too.
- `dirty.csv`: stray and unclosed CSV quotes, repaired per record while field counts stay
  honest.

The parity artifacts are generated through `verilume-cli` (`jsonl-fix` and `csv-fix` with
`--in-place --ledger --json`) and through the workshop entry points
(`repair_workshop::discover`, `preview_workshop`, `apply_workshop`). Each fixture is repaired
twice by the CLI (once for console text, once for `--json`), each with its own ledger and
repaired file, and once by the workshop flow (preview report, applied report, journal, repaired
files).

The baseline capture lives in a dated directory under `data/tmp/repair-parity-baseline-20261230/`
with a `MANIFEST.txt` recording the git head, binary and fixture digests, and the exact command
lines. Run it from the directory it was created in, using relative paths, so paths in reports
and journals stay stable.

Wall-clock `at` timestamps in journal entries are normalized before the byte comparison:
replace top-level epoch-millisecond values (`"at":<12+ digits>`) with `"at":0`; edit byte
offsets and problem offsets use short numbers and stay untouched. Everything else must be
identical.

## Test counts

Baseline at the 1.3 capture (commit `561f3d07c953625702847f6202e92630823969e8`, before the
engine move; the then gate ran the root package's `cargo test --lib` and `cargo test --bins`):
1,541 library tests and 391 binary tests passed, with 8 ignored — 1,932 passed in all.

After the move, `cargo test --workspace` (exit 0) reports:

| Package | Passed | Ignored | Where |
|---|---:|---:|---|
| `verilume` | 1,312 | 5 | 888 lib + 391 bins + 33 integration |
| `verilume-repair` | 666 | 4 | 660 lib + 1 integration + 5 doctests |
| **Workspace** | **1,978** | **9** | |

The seven-test increase over the pre-split workspace count is the two layering tests in the
application plus the five facade doctests in `verilume-repair`; no engine unit test was left
behind or dropped.
