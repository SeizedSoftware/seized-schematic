#!/usr/bin/env bash
# Fuzzes the readers of outside files (ADR-0312): tools/fuzz.sh [seconds per target] [target...]
#
# libFuzzer's instrumentation needs unstable compiler flags. RUSTC_BOOTSTRAP lets the pinned
# compiler take them, so fuzzing uses the program's own toolchain and no nightly one.
#
# No AddressSanitizer: the readers are safe Rust, so what is looked for is panics, hangs and
# memory use. With it, compiling seized-core alone took 10 GB of memory.
set -euo pipefail
cd "$(dirname "$0")/../fuzz"
export RUSTC_BOOTSTRAP=1
build=(--sanitizer none --codegen-units 16)
seconds=${1:-60}
shift || true
targets=("$@")
if [ ${#targets[@]} -eq 0 ]; then
    mapfile -t targets < <(cargo fuzz list)
fi
cargo fuzz build "${build[@]}"
failed=()
for t in "${targets[@]}"; do
    echo "== $t"
    mkdir -p "corpus/$t"
    # What is found goes into corpus/, which is not versioned; seeds/ is.
    cargo fuzz run "${build[@]}" "$t" "corpus/$t" "seeds/$t" -- \
        -max_total_time="$seconds" -timeout=10 -rss_limit_mb=2048 -print_final_stats=1 \
        || failed+=("$t")
done
if [ ${#failed[@]} -gt 0 ]; then
    echo "Failing: ${failed[*]}. The inputs are in fuzz/artifacts/." >&2
    exit 1
fi
