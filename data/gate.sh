#!/bin/sh
# 增量战役的六道门禁运行器。构建档的磁盘开关（line-tables-only 调试信息、关增量）已按用户
# 批准写进被跟踪的 .cargo/config.toml 的 [profile.dev]，本文件不再自行 export，保证门禁与人工
# cargo 命令共用同一份构建缓存；本文件随仓库跟踪，包含第 7、8 步基准预算。
# 忙机或低盘时 `bench/run.sh` 默认拒绝，`GATE_BENCH_FORCE=1` 才透传 `--force` 用于验证门禁接线。
#
# 为什么需要它：[profile.dev] 沿用 cargo 默认的 debug = 2，依赖又跑在 opt-level = 2，不带开关
# 一轮 clippy + test 就在 target/debug 堆出 21 GB（2026-12-22 实测）；带上后整轮门禁约 2.9 GB。
#
# 用法：sh data/gate.sh [报告名后缀]
set -u
cd "$(dirname "$0")/.." || exit 2

tag=${1:-$(date +%H%M%S)}

step() {
    name=$1
    shift
    log="data/tmp/gate-$tag-$name.log"
    printf '\n=== %s ===\n' "$name"
    if "$@" >"$log" 2>&1; then
        # cargo test 每个测试二进制各打一行 total，tail 会把 lib 的那一行顶掉，
        # 只剩 doc-test 的「0 passed」看着像整轮结果；有 total 就逐行打全并加总。
        if grep -q '^test result:' "$log"; then
            awk '
                /^     Running / {
                    line = $0
                    target = line
                    sub(/^ +Running /, "", target)
                    sub(/ \(.*/, "", target)
                    if (index(line, "verilume-repair") || index(line, "verilume_repair-"))
                        crate = "verilume-repair"
                    else if (index(line, "/verilume/") || index(line, "verilume-") || index(line, "verilume_"))
                        crate = "verilume"
                    else
                        crate = "verilume"
                }
                /^   Doc-tests / {
                    crate = ($2 == "verilume_repair") ? "verilume-repair" : $2
                    target = "doctests"
                }
                /^test result:/ {
                    print crate " " target ": " $0
                    p = 0; f = 0; g = 0
                    for (i = 1; i <= NF; i++) {
                        if ($(i + 1) == "passed;") p = $i
                        if ($(i + 1) == "failed;") f = $i
                        if ($(i + 1) == "ignored;") g = $i
                    }
                    tp += p; tf += f; tg += g
                    cp[crate] += p; cf[crate] += f; cg[crate] += g
                }
                END {
                    printf "SUM passed=%d failed=%d ignored=%d\n", tp, tf, tg
                    for (c in cp)
                        printf "CRATE %s passed=%d failed=%d ignored=%d\n", c, cp[c], cf[c], cg[c]
                }
            ' "$log"
        else
            tail -2 "$log"
        fi
        printf 'PASS %s\n' "$name"
    else
        code=$?
        grep -E '^test .* \.\.\. FAILED|^error' "$log" | head -12
        tail -8 "$log"
        printf 'FAIL %s (exit %s), 见 %s\n' "$name" "$code" "$log"
        exit "$code"
    fi
}

# 水位线：可用空间低于 25 GB 就先丢掉可再生的 dev 缓存与自测目录。target/release 留着，
# 它是门禁 6 的载体（重编一次 3–4 分钟，删它等于自断退路）。
avail_kb=$(df -k . | awk 'NR==2 {print $4}')
busy=$(ps -Ao comm | grep -E '(^|/)(cargo|rustc)$' | wc -l | tr -d ' ')
printf '可用 %s KB，编译中的 cargo/rustc %s 个\n' "$avail_kb" "$busy"
if [ "$avail_kb" -lt 26214400 ] && [ "$busy" -eq 0 ]; then
    rm -rf target/debug target/selftest && echo '水位线触发：已删 target/debug 与 target/selftest'
fi

bench_skip_reason() {
    suite=$1
    if [ "$suite" = cli ]; then
        [ -x target/release/verilume-bench ] || { echo 'target/release/verilume-bench 未构建'; return; }
    else
        [ -x target/release/verilume ] || { echo 'target/release/verilume 未构建'; return; }
        [ -x target/release/verilume-bench ] || { echo 'target/release/verilume-bench 未构建'; return; }
    fi
    [ -f testdata/random-lines-1g.txt ] || { echo 'fixture testdata/random-lines-1g.txt 不存在'; return; }
    if [ "$suite" = gui ]; then
        if [ "${CI:-}" = "true" ]; then
            echo 'CI=true 表示无头机器'
        elif [ "$(uname -s)" = "Linux" ] && [ -z "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
            echo 'DISPLAY 与 WAYLAND_DISPLAY 均未设置'
        fi
    fi
}

bench_step() {
    name=$1
    suite=$2
    log="data/tmp/gate-$tag-$name.log"
    reason=$(bench_skip_reason "$suite")
    printf '\n=== %s ===\n' "$name"
    if [ -n "$reason" ]; then
        printf 'SKIP %s: %s\n' "$name" "$reason"
        return 0
    fi
    if sh bench/run.sh --suite "$suite" --runs 3 --bin-dir target/release \
        --fixture testdata/random-lines-1g.txt --out "data/tmp/gate-$tag-bench-$suite" \
        $bench_force >"$log" 2>&1; then
        grep -E '^(core|window):|^run directory:' "$log" || tail -2 "$log"
        printf 'PASS %s\n' "$name"
    else
        code=$?
        grep -E '^(core|window):|^run directory:' "$log" || tail -3 "$log"
        tail -3 "$log"
        printf 'FAIL %s (exit %s), 见 %s\n' "$name" "$code" "$log"
        [ "$bench_failed" -eq 0 ] && bench_failed=$code
    fi
}

bench_force=""
[ "${GATE_BENCH_FORCE:-0}" = 1 ] && bench_force=--force
bench_failed=0

step 1-fmt cargo fmt --check
step 2-clippy cargo clippy --workspace --all-targets -- -D warnings
step 3-testlib cargo test --workspace --lib
step 4-testbins cargo test --workspace --bins
step 5-release cargo build --release
step 6-selftest ./target/release/verilume --self-test --report "data/tmp/selftest-$tag.md"
bench_step 7-bench-cli cli
bench_step 8-bench-window gui

printf '\n=== 体积收尾 ===\n'
df -h . | tail -1
du -sh target/* 2>/dev/null | sort -rh

[ "$bench_failed" -eq 0 ] || exit "$bench_failed"
