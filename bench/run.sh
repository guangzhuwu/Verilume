#!/bin/sh
# The benchmark gate in one command: warm up, repeat, take the median, judge it against a committed baseline.
#
#   bench/run.sh [--suite cli|gui|all] [--platform CLASS] [options]
#
#   --platform CLASS  the machine class the numbers are filed under: desktop-macos-arm64, macos-arm64,
#                     linux-x64, windows-x64, … Derived from this machine when not given. It has to name
#                     a machine this box actually is — the run document's own platform string decides,
#                     and no option overrides it, because a baseline is a promise about one class.
#   --suite NAME      cli (the core binary), gui (the window) or both (default cli)
#   --runs N          measured repeats after one warm-up (default 3; --record needs 3 or more)
#   --fixture FILE    file to measure (default testdata/random-lines-1g.txt)
#   --scenario NAME   the window scenario to judge: scroll, view, wrap, hex, edit, search:TEXT,
#                     close-search, close-replace, cycles (default scroll, the one the budgets name).
#                     cycles opens and closes the fixture a committed number of times and fails the
#                     run itself (exit 1) when the post-close footprint grows past its allowance
#   --bin-dir DIR     where verilume and verilume-bench live (default target/release)
#   --out DIR         where the run goes (default bench/DATE-CLASS-SUITE)
#   --base FILE       baseline to judge (default bench/gate/baseline-CLASS.json)
#   --base-gui FILE   window baseline (default bench/gate/baseline-gui-CLASS.json)
#   --thresholds FILE the budgets (default bench/gate/thresholds.json)
#   --record          write the median into the baseline instead of judging it
#   --report-only     measure and file the run, judge nothing where no baseline exists, and exit 0:
#                     for a machine class this project has decided not to promise numbers from
#   --no-state        also set VERILUME_NO_STATE: a first run, not a returning one
#   --with-state      also set VERILUME_BENCH_PERSIST, which lets the window suite read and write a
#                     settings file: the launch a returning person gets, including what reading a
#                     populated file costs. The file is still the run directory's own.
#   --keep-run        keep the isolated state folder instead of removing it
#   --force           measure anyway on a full volume, a loaded machine, or a kernel whose load this
#                     script cannot read; the run directory says which of the three it was
#
# The window suite is judged against its own baseline file, because the gate reads a budget only for
# a metric the baseline reports: one file holding both suites would report the other half as gone.
#
# Every run gets its own empty HOME, so a warm cache cannot flatter a number and the person's real
# settings, recent files and index caches stay untouched. Files are passed as paths relative to the
# repository, so a committed run document holds no machine directory names. The load average at the
# start is recorded: a breach measured while the machine is busy is a reason to run again, not a
# regression to chase. Exit status: 0 inside budget, 1 a breach, 2 nothing was judged (missing
# binary, baseline, fixture, display, or room).
set -eu

self=$(cd "$(dirname "$0")" && pwd)/$(basename "$0")
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"

say() { echo "$@"; }
fail() {
    echo "$@" >&2
    exit 2
}

# The two names of one machine, in one place. A baseline file is named by a class spelled with `uname`
# words (`desktop-macos-arm64`, `linux-x64`); a run document stamps the platform the way
# `std::env::consts` spells it (`macos-aarch64`), and that string is what `verilume-bench --gate` and
# `--merge` compare. This maps the first onto the second and nothing else in the runner spells either.
stamp_of() {
    c=${1#desktop-}
    os=${c%-*}
    arch=${c##*-}
    case "$arch" in
        arm64) arch=aarch64 ;;
        x64) arch=x86_64 ;;
    esac
    case "$os-$arch" in
        macos-aarch64 | macos-x86_64 | linux-x86_64 | linux-aarch64 | windows-x86_64 | windows-aarch64)
            echo "$os-$arch"
            ;;
        *) return 1 ;;
    esac
}

# The machine standing here, in both spellings: the run document's platform (`macos-aarch64`) and the
# file-name class (`desktop-macos-arm64`). File names use the `uname -m` word, platforms the Rust one.
case "$(uname -s)" in
    Darwin) this_os=macos ;;
    Linux) this_os=linux ;;
    MINGW* | MSYS* | CYGWIN*) this_os=windows ;;
    *) this_os=$(uname -s | tr 'A-Z' 'a-z') ;;
esac
case "$(uname -m)" in
    arm64 | aarch64) this_arch=aarch64 && class_arch=arm64 ;;
    x64 | x86_64) this_arch=x86_64 && class_arch=x64 ;;
    *) this_arch=$(uname -m) && class_arch=$(uname -m) ;;
esac
this_stamp="$this_os-$this_arch"
this_class="desktop-$this_os-$class_arch"

suite=cli
platform=""
runs=3
fixture=testdata/random-lines-1g.txt
scenario=scroll
bindir=target/release
out=""
base=""
base_gui=""
thresholds=bench/gate/thresholds.json
record=0
report=0
nostate=0
withstate=0
keep=0
force=0

while [ $# -gt 0 ]; do
    case "$1" in
    --suite) suite=${2:?--suite needs cli, gui or all}; shift 2 ;;
    --platform) platform=${2:?--platform needs a machine class}; shift 2 ;;
    --runs) runs=${2:?--runs needs a number}; shift 2 ;;
    --fixture) fixture=${2:?--fixture needs a path}; shift 2 ;;
    --scenario) scenario=${2:?--scenario needs a name}; shift 2 ;;
    --bin-dir) bindir=${2:?--bin-dir needs a path}; shift 2 ;;
    --out) out=${2:?--out needs a path}; shift 2 ;;
    --base) base=${2:?--base needs a path}; shift 2 ;;
    --base-gui) base_gui=${2:?--base-gui needs a path}; shift 2 ;;
    --thresholds) thresholds=${2:?--thresholds needs a path}; shift 2 ;;
    --record) record=1; shift ;;
    --report-only) report=1; shift ;;
    --no-state) nostate=1; shift ;;
    --with-state) withstate=1; shift ;;
    --keep-run) keep=1; shift ;;
    --force) force=1; shift ;;
    -h | --help)
        awk 'NR>1 && /^#/ { sub(/^# ?/, ""); print; next } NR>1 { exit }' "$self"
        exit 0
        ;;
    *) fail "unknown option: $1 (see bench/run.sh --help)" ;;
    esac
done

case "$suite" in
    cli | gui | all) ;;
    *) fail "suite must be cli, gui or all (got $suite)" ;;
esac
case "$platform" in
    *[!A-Za-z0-9._-]*) fail "--platform is one word naming a machine class, got: $platform" ;;
esac
case "$runs" in
    *[!0-9]* | "") fail "--runs is a number, got: $runs" ;;
esac
[ "$runs" -ge 1 ] || fail "--runs is at least 1"
if [ "$record" = 1 ] && [ "$report" = 1 ]; then
    fail "--record and --report-only contradict each other: one writes a promise, the other says none is made"
fi
if [ "$nostate" = 1 ] && [ "$withstate" = 1 ]; then
    fail "--no-state and --with-state contradict: one refuses the file, the other reads it"
fi
case "$scenario" in
    scroll | view | wrap | hex | edit | search:* | close-search | close-replace | cycles) ;;
    *)
        fail "--scenario is scroll, view, wrap, hex, edit, search:TEXT, close-search, close-replace or cycles (got $scenario)"
        ;;
esac

[ -n "$platform" ] || platform=$this_class
want=$(stamp_of "$platform") ||
    fail "unknown machine class: $platform — the vocabulary is [desktop-]os-arch, os in macos/linux/windows, arch in arm64/x64"
if [ "$want" != "$this_stamp" ]; then
    # No override for this one. `--force` means "the machine is busy", not "this is another machine":
    # a baseline is a promise about a class, and recording a mac's numbers into a Linux file makes the
    # next Linux run fail on numbers that were never measured on Linux.
    fail "$platform is a $want machine and this box is $this_stamp: a baseline written here would be a promise this machine cannot keep"
fi
say "machine class: $platform ($this_stamp)"

run_cli=0
run_gui=0
case "$suite" in
    cli) run_cli=1 ;;
    gui) run_gui=1 ;;
    all)
        run_cli=1
        run_gui=1
        ;;
esac

ncpu=$(sysctl -n hw.ncpu 2>/dev/null || nproc 2>/dev/null || echo 1)

# One minute of load average, read the way each kernel keeps it. macOS and the BSDs answer
# `sysctl vm.loadavg` with "{ 23.98 24.71 21.03 }"; Linux has no such key and only /proc/loadavg.
# A kernel neither reaches must not score as an idle machine, so an unreadable load is a refusal
# rather than a zero.
load_now() {
    case "$(uname -s)" in
        Linux) awk '{print $1}' /proc/loadavg 2>/dev/null || true ;;
        *) sysctl -n vm.loadavg 2>/dev/null | tr -cd '0-9. ' | awk '{print $1}' || true ;;
    esac
}
load1=$(load_now)
[ -n "$load1" ] || [ "$force" = 1 ] ||
    fail "cannot read a load average on $(uname -s): this script does not know this kernel's numbers, and an unknown machine is not a quiet one (--force to measure it anyway)"
if [ "$force" != 1 ]; then
    # The large-file suite needs the room this repository's water mark protects: a run that fills the
    # volume halfway leaves a half-written report and a replace pass that cannot finish.
    avail_kb=$(df -k . | awk 'NR==2 {print $4}')
    if [ "$avail_kb" -lt $((25 * 1024 * 1024)) ]; then
        fail "only $((avail_kb / 1024 / 1024)) GB free here; a benchmark run needs 25 GB of headroom (--force to run anyway)"
    fi
fi
if [ "$force" != 1 ] && awk -v l="$load1" -v n="$ncpu" 'BEGIN { exit !(l + 0 > n + 0) }'; then
    fail "load average $load1 on $ncpu cores: this machine is busy and its numbers are not evidence (--force to record it anyway)"
fi

[ -f "$thresholds" ] || fail "no budget file at $thresholds"
[ -f "$fixture" ] ||
    fail "no fixture at $fixture — build and run bin/gen-testfiles, or pass --fixture FILE"
if [ "$run_cli" = 1 ] && [ ! -x "$bindir/verilume-bench" ]; then
    fail "$bindir/verilume-bench is not built (cargo build --release --bins)"
fi
if [ "$run_gui" = 1 ] && [ ! -x "$bindir/verilume" ]; then
    fail "$bindir/verilume is not built (cargo build --release --bins)"
fi

# The window half needs a display. Its window is placed where no screen reaches and the process asks
# not to be activated, so a run does not move the person's mouse — but a host with no display at all
# cannot paint, and a pass it never measured must not be recorded as one.
gui_ok=1
gui_reason=""
if [ "${CI:-}" = "true" ]; then
    gui_reason="CI=true means a headless runner"
    gui_ok=0
elif [ "$(uname -s)" = "Linux" ] && [ -z "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
    gui_reason="neither DISPLAY nor WAYLAND_DISPLAY is set"
    gui_ok=0
fi
if [ "$run_gui" = 1 ] && [ "$gui_ok" != 1 ]; then
    if [ "$suite" = gui ]; then
        fail "the window suite cannot run here: $gui_reason"
    fi
    say "skip: the window suite cannot run here ($gui_reason); judging the core suite only"
    run_gui=0
fi

ran=$suite
if [ "$run_cli" = 1 ] && [ "$run_gui" = 0 ]; then ran=cli; fi
if [ "$run_cli" = 0 ] && [ "$run_gui" = 1 ]; then ran=gui; fi

date=$(date +%Y-%m-%d)
[ -n "$out" ] || out="bench/$date-$platform-$ran"
[ -n "$base" ] || base="bench/gate/baseline-$platform.json"
[ -n "$base_gui" ] || base_gui="bench/gate/baseline-gui-$platform.json"

if [ "$record" = 1 ] && [ "$runs" -lt 3 ]; then
    fail "recording a baseline needs at least 3 runs (--runs 3 or more); a median of two is not a baseline"
fi
if [ "$record" = 0 ]; then
    [ "$run_cli" = 0 ] || [ -f "$base" ] || [ "$report" = 1 ] ||
        fail "no committed baseline at $base — make one with: bench/run.sh --record"
    [ "$run_gui" = 0 ] || [ -f "$base_gui" ] || [ "$report" = 1 ] ||
        fail "no committed window baseline at $base_gui — make one with: bench/run.sh --suite gui --record"
fi

mkdir -p "$out"
state="$out/state"
rm -rf "$state" "$out/warm"
mkdir -p "$state/Home" "$state/Config" "$state/Data" "$state/Cache" "$out/warm"
export HOME="$state/Home"
export XDG_CONFIG_HOME="$state/Config"
export XDG_CACHE_HOME="$state/Cache"
export APPDATA="$state/Data"
if [ "$nostate" = 1 ]; then
    export VERILUME_NO_STATE=1
fi
# Which launch the numbers came from, so the run document says so: an empty folder that was never
# written, one the application refuses outright, or one a warm-up run of this very directory filled.
state_word=isolated-home
if [ "$nostate" = 1 ]; then
    state_word=VERILUME_NO_STATE
fi
if [ "$withstate" = 1 ]; then
    state_word=isolated-home+settings
    export VERILUME_BENCH_PERSIST=1
fi

# One warm-up run before the measured ones: the first start pays for a cold page cache and a cold
# binary, and the number a person sees on their own machine is not that one. The replace pass is
# skipped in the warm-up so the measured runs are the only ones writing a second copy of the file.
if [ "$run_cli" = 1 ]; then
    "$bindir/verilume-bench" "$fixture" --no-replace >"$out/warm/cli.txt" 2>&1
fi
cycle_breach=""
if [ "$run_gui" = 1 ]; then
    rc=0
    "$bindir/verilume" --bench-ui "$fixture" --scenario "$scenario" \
        --report "$out/warm/gui.txt" --bench-json "$out/warm/gui.json" >"$out/warm/gui.log" 2>&1 ||
        rc=$?
    if [ "$rc" != 0 ]; then
        # A scenario that judges itself (cycles) exits 1 on a breach and says so in its report:
        # that verdict is kept as a breach, not filed as a run that could not be judged.
        if [ "$rc" = 1 ]; then
            cycle_breach=$(sed -n 's/^cycle verdict: FAIL/cycle verdict: FAIL/p' \
                "$out/warm/gui.txt" 2>/dev/null | tail -1)
        fi
        if [ -n "$cycle_breach" ]; then
            cp "$out/warm/gui.txt" "$out/gui-warmup.txt"
            cp "$out/warm/gui.log" "$out/gui-warmup.log"
        else
            rm -rf "$state"
            fail "window warm-up did not finish; its text is in $out/warm/gui.txt"
        fi
    fi
fi

cli_jsons=""
gui_jsons=""
i=1
while [ -z "$cycle_breach" ] && [ "$i" -le "$runs" ]; do
    if [ "$run_cli" = 1 ]; then
        if ! "$bindir/verilume-bench" "$fixture" --json "$out/cli-run$i.json" \
            >"$out/cli-run$i.txt" 2>&1; then
            rm -rf "$state" "$out/warm"
            fail "core run $i did not finish; its text is in $out/cli-run$i.txt"
        fi
        cli_jsons="$cli_jsons $out/cli-run$i.json"
    fi
    if [ "$run_gui" = 1 ]; then
        rc=0
        "$bindir/verilume" --bench-ui "$fixture" --scenario "$scenario" \
            --report "$out/gui-run$i.txt" --bench-json "$out/gui-run$i.json" \
            >"$out/gui-run$i.log" 2>&1 || rc=$?
        if [ "$rc" != 0 ]; then
            rm -rf "$state" "$out/warm"
            # A scenario that judges itself (cycles) exits 1 on a breach and says so in its
            # report: that is a verdict against a committed allowance, so the run keeps exit 1
            # instead of being filed as "could not be judged".
            if [ "$rc" = 1 ]; then
                cycle_breach=$(sed -n 's/^cycle verdict: FAIL/cycle verdict: FAIL/p' \
                    "$out/gui-run$i.txt" 2>/dev/null | tail -1)
            fi
            [ -z "$cycle_breach" ] ||
                break
            fail "window run $i did not finish; its text is in $out/gui-run$i.txt"
        fi
        gui_jsons="$gui_jsons $out/gui-run$i.json"
    fi
    i=$((i + 1))
done

# The metric names one run document reports, one per line, in order. The window suite samples frames
# that only exist while the index job is still running, so a busy machine reports goto_before_* and
# scroll_indexing_* and a quiet one does not.
keyset() {
    awk '
        /"metrics": *\{/ { inmetrics = 1; next }
        inmetrics && /\}/ { exit }
        inmetrics { if (match($0, /"[A-Za-z0-9_]+":/)) print substr($0, RSTART + 1, RLENGTH - 3) }
    ' "$1" | sort
}

# A baseline is a promise about every number it names: the gate fails a later run that stops reporting
# one. Recording a baseline from runs that did not agree on their own metric set would promise a
# number this machine only produces when it is busy, so the set must match across the repeats.
same_keyset() {
    union=$(for f in "$@"; do keyset "$f"; done | sort -u | wc -l | tr -d ' ')
    each=$(keyset "$1" | wc -l | tr -d ' ')
    [ "$union" = "$each" ]
}

status=0
cli_note="not-run"
gui_note="not-run"

# A run the scenario itself failed (cycles) has its verdict already: nothing to merge or judge,
# and exit 1 is the breach exit status the contract promises.
if [ -n "$cycle_breach" ]; then
    status=1
    gui_note=$cycle_breach
    run_cli=0
    run_gui=0
    record=0
fi

if [ "$run_cli" = 1 ] && ! same_keyset $cli_jsons; then
    say "warn: the core repeats did not report the same metrics; the median would judge a set that moved"
fi
if [ "$run_gui" = 1 ] && ! same_keyset $gui_jsons; then
    say "warn: the window repeats did not report the same metrics (the index job finished mid-scenario)"
    if [ "$record" = 1 ]; then
        rm -rf "$state" "$out/warm"
        fail "a baseline must be a stable promise: record it on a quieter machine.
       The documents stay in $out for comparison."
    fi
fi

# The median is written whether the run is judged or recorded. It is the document a reader compares
# with the baseline, and a gate that keeps only its per-repeat files leaves the judged number nowhere.
if [ "$run_cli" = 1 ]; then
    "$bindir/verilume-bench" --merge "$out/median-cli.json" $cli_jsons >/dev/null ||
        fail "could not merge the $runs core runs into $out/median-cli.json"
fi
if [ "$run_gui" = 1 ]; then
    "$bindir/verilume-bench" --merge "$out/median-gui.json" $gui_jsons >/dev/null ||
        fail "could not merge the $runs window runs into $out/median-gui.json"
fi

if [ "$record" = 1 ]; then
    written=""
    if [ "$run_cli" = 1 ]; then
        # One command owns the record: --merge prints what the median does to the baseline it replaces
        # and refuses a target that names another machine or another file, which a copy would overwrite
        # without a word. A new class has no history to move against, so it prints no delta.
        [ -f "$base" ] || say "core baseline: $base is a new class, so there is nothing to move against"
        if ! "$bindir/verilume-bench" --merge "$base" $cli_jsons; then
            rm -rf "$state" "$out/warm"
            fail "could not record the core median into $base"
        fi
        written="$base"
        cli_note="recorded the median"
    fi
    if [ "$run_gui" = 1 ]; then
        [ -f "$base_gui" ] ||
            say "window baseline: $base_gui is a new class, so there is nothing to move against"
        if ! "$bindir/verilume-bench" --merge "$base_gui" $gui_jsons; then
            rm -rf "$state" "$out/warm"
            fail "could not record the window median into $base_gui"
        fi
        written="$written $base_gui"
        gui_note="recorded the median"
    fi
    say "review the diff before committing it: a baseline is a promise, not a receipt ($written)"
else
    if [ "$run_cli" = 1 ]; then
        if [ "$report" = 1 ] && [ ! -f "$base" ]; then
            say "core suite: no committed baseline at $base, so $platform makes no promise yet"
            cli_note="reported, not judged (no $platform baseline)"
        else
            say "core suite against $base"
            "$bindir/verilume-bench" --gate "$base" "$thresholds" $cli_jsons \
                >"$out/gate-cli.txt" 2>&1 || status=$?
            cli_note=$(sed -n '$p' "$out/gate-cli.txt")
        fi
    fi
    if [ "$run_gui" = 1 ]; then
        if [ "$report" = 1 ] && [ ! -f "$base_gui" ]; then
            say "window suite: no committed baseline at $base_gui, so $platform makes no promise yet"
            gui_note="reported, not judged (no $platform window baseline)"
        else
            say "window suite against $base_gui"
            "$bindir/verilume-bench" --gate "$base_gui" "$thresholds" $gui_jsons \
                >"$out/gate-gui.txt" 2>&1 || status=$?
            gui_note=$(sed -n '$p' "$out/gate-gui.txt")
        fi
    fi
    # A gate that could only measure one half is not a completed gate, even when the half it measured
    # held: the promise covers both suites, and a silent half reads as a pass.
    if [ "$status" = 0 ] && [ "$run_gui" = 0 ] && [ "$suite" = all ]; then
        status=2
    fi
fi

case "$status" in
    0) [ "$record" = 1 ] && word=recorded ||
           { [ "$report" = 1 ] && word=reported-only || word=within-budget; } ;;
    1) word=breach ;;
    *) word=not-judged ;;
esac
say "core: $cli_note"
say "window: $gui_note"

doc="$out/cli-run1.json"
[ -f "$doc" ] || doc="$out/gui-run1.json"
version=$(sed -n 's/.*"version": "\(.*\)".*/\1/p' "$doc" 2>/dev/null | sed -n '1p')
[ -n "$version" ] || version=unknown
osname=$(uname -sr 2>/dev/null || echo unknown)
cpuname=$( { sysctl -n machdep.cpu.brand_string 2>/dev/null ||
    awk -F: '/model name/ {gsub(/^ /, "", $2); print $2; exit}' /proc/cpuinfo; } 2>/dev/null ||
    echo unknown)
ramgb=$( { expr "$(sysctl -n hw.memsize 2>/dev/null)" / 1073741824 2>/dev/null ||
    awk '/MemTotal/ {printf "%d", $2 / 1048576}' /proc/meminfo; } 2>/dev/null || echo 0)
clean=$(echo "$cpuname" | tr -d '"\\')
# A second load reading, after the runs, because the one that matters is whether anything else was
# working while the numbers were taken.
load_end=$(load_now)
# An unreadable load stays empty here and is written as null below, never as an idle 0.
{
    echo "{"
    echo "  \"date\": \"$date\","
    echo "  \"platform\": \"$platform\","
    echo "  \"platform_stamp\": \"$this_stamp\","
    echo "  \"os\": \"$osname\","
    echo "  \"cpu\": \"$clean\","
    echo "  \"cores\": $ncpu,"
    echo "  \"ram_gb\": $ramgb,"
    echo "  \"load_at_start\": ${load1:-null},"
    echo "  \"load_at_end\": ${load_end:-null},"
    echo "  \"binary\": \"$(echo "$version" | tr -d '"\\')\","
    echo "  \"fixture\": \"$fixture\","
    echo "  \"fixture_bytes\": $(wc -c <"$fixture" | tr -d ' '),"
    echo "  \"suite\": \"$suite\","
    echo "  \"suite_measured\": \"$ran\","
    echo "  \"window_skip_reason\": $([ -n "$gui_reason" ] && [ "$run_gui" = 0 ] && echo "\"$gui_reason\"" || echo "null"),"
    echo "  \"scenario\": $([ "$run_gui" = 1 ] && echo "\"$scenario\"" || echo "null"),"
    echo "  \"state\": \"$state_word\","
    echo "  \"runs\": $runs,"
    echo "  \"mode\": \"$([ "$record" = 1 ] && echo record ||
        { [ "$report" = 1 ] && echo report-only || echo judge; })\","
    # Which preconditions this run stepped over, so a reader of the artifact can tell a quiet machine
    # from one that was told to be treated as quiet.
    echo "  \"forced\": $([ "$force" = 1 ] && echo true || echo false),"
    echo "  \"core\": \"$(echo "$cli_note" | tr -d '"\\')\","
    echo "  \"window\": \"$(echo "$gui_note" | tr -d '"\\')\","
    echo "  \"exit\": $status,"
    echo "  \"verdict\": \"$word\""
    echo "}"
} >"$out/machine.json"

rm -rf "$out/warm"
[ "$keep" = 1 ] || rm -rf "$state"
say "run directory: $out ($word, exit $status)"
exit "$status"
