# Generates the benchmark corpus (~25 GB with the two 10 GB files; -SkipBig for ~2.8 GB;
# -Only random-lines-50g and -Only jsonl-50g add the 50 GB files of BENCHMARKS.md one at a time).
param([string]$Out = "testdata", [switch]$SkipBig, [switch]$Force, [string]$Only = "")
Set-Location (Join-Path $PSScriptRoot "..")
$extra = @()
if ($SkipBig) { $extra += "--skip-big" }
if ($Force) { $extra += "--force" }
if ($Only) { $extra += "--only", $Only }
cargo run --release --bin gen-testfiles -- --out $Out @extra
