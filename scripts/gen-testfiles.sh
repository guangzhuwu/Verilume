#!/usr/bin/env sh
# Generates the benchmark corpus (~25 GB with the two 10 GB files; use --skip-big for ~2.8 GB;
# --only random-lines-50g and --only jsonl-50g add the 50 GB files of BENCHMARKS.md one at a time).
# Usage: scripts/gen-testfiles.sh [--out DIR] [--skip-big] [--only name,...] [--force]
set -e
cd "$(dirname "$0")/.."
cargo run --release --bin gen-testfiles -- "$@"
