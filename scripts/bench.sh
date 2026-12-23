#!/usr/bin/env sh
# Runs the core benchmarks of BENCHMARKS.md (no window) on the generated corpus and keeps every
# report in target/bench/<date>/ as a .txt to read. The judged set — the one the gate reads — is a
# separate pass over the cached 1 GB file, written as gate-run<N>.json and merged to gate-median.json.
# Usage: scripts/bench.sh [DIR] [RUNS]
# The GUI benchmark is separate: target/release/verilume --bench-ui FILE --report OUT --bench-json R
# (it opens a window; see BENCHMARKS.md).
set -e
cd "$(dirname "$0")/.."
DIR="${1:-testdata}"
RUNS="${2:-3}"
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
# Warm up with a run nobody judges, then RUNS consecutive ones, with nothing else compiling: a worst
# frame is the number a busy machine moves on its own. BENCHMARKS.md, "The benchmark gate".
JUDGED="$DIR/random-lines-1g.txt"
if [ -f "$JUDGED" ]; then
  ./target/release/verilume-bench "$JUDGED" --no-replace > "$OUT/gate-warmup.txt"
  run=1
  while [ "$run" -le "$RUNS" ]; do
    ./target/release/verilume-bench "$JUDGED" --json "$OUT/gate-run$run.json" \
      > "$OUT/gate-run$run.txt"
    run=$((run + 1))
  done
  ./target/release/verilume-bench --merge "$OUT/gate-median.json" "$OUT"/gate-run*.json
  case "$(uname -sm)" in
    "Darwin arm64") CLASS=desktop-macos-arm64 ;;
    "Darwin x86_64") CLASS=desktop-macos-x64 ;;
    *) CLASS=desktop-linux-x64 ;;
  esac
  BASE="bench/gate/baseline-$CLASS.json"
  if [ -f "$BASE" ]; then
    ./target/release/verilume-bench --gate "$BASE" bench/gate/thresholds.json "$OUT"/gate-run*.json
  else
    echo "no $BASE: commit $OUT/gate-median.json there to gate $CLASS runs"
  fi
fi
