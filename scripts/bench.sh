#!/usr/bin/env sh
# Runs the core benchmarks of BENCHMARKS.md (no window) on the generated corpus and keeps every
# report in target/bench/<date>/ as a .txt to read. The judged set — the one the gate reads — is its
# own pass over the cached 1 GB file, done by bench/run.sh, which writes a dated run directory and
# judges the median of the repeats against bench/gate/baseline-<class>.json.
# Usage: scripts/bench.sh [DIR] [RUNS] [extra bench/run.sh options, e.g. --force]
# The window suite is the same runner with --suite gui (it opens a window off any screen; see
# BENCHMARKS.md and bench/gate/README.md).
set -e
cd "$(dirname "$0")/.."
DIR="${1:-testdata}"
RUNS="${2:-3}"
shift 2 2>/dev/null || true
cargo build --release --bins
OUT="target/bench/$(date +%Y-%m-%d)"
mkdir -p "$OUT"
run=1
while [ "$run" -le "$RUNS" ]; do
  for f in random-lines-1g.txt jsonl-1g.jsonl single-line-2g.txt short-lines-100m.txt \
    utf16le.txt cp1251.txt; do
    if [ -f "$DIR/$f" ]; then
      ./target/release/verilume-bench "$DIR/$f" > "$OUT/core-$f-run$run.txt"
    fi
  done
  # No Replace All on the multi-gigabyte files: it would write another copy of the file.
  for big in random-lines-10g.txt jsonl-10g.jsonl random-lines-50g.txt jsonl-50g.jsonl; do
    if [ -f "$DIR/$big" ]; then
      ./target/release/verilume-bench "$DIR/$big" --no-replace > "$OUT/core-$big-run$run.txt"
    fi
  done
  run=$((run + 1))
done
for r in "$OUT"/core-*.txt; do
  echo "=== $r"
  cat "$r"
done
# The judged set is its own pass over one cached file, last, because a 10 GB read evicts the 1 GB
# one and a median that mixes a cached run with an uncached one reports a nine-fold "regression".
# bench/run.sh is the one implementation of that pass: warm-up, RUNS repeats, the median, and the
# verdict against the committed baseline of this machine class. It refuses a busy machine and fails
# when the class has no baseline yet, rather than printing a note and exiting 0. BENCHMARKS.md.
exec bench/run.sh --suite cli --runs "$RUNS" --fixture "$DIR/random-lines-1g.txt" "$@"
