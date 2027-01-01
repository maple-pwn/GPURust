#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3 research/replay.py
for run in layout release; do
    python3 scripts/bench.py --report "research/rtx5070-$run.csv" --sizes 1 128 2048 16384
done
head -n 3 research/rtx5070-release.csv > "$work/incomplete.csv"
head -n 1 research/rtx5070-release.csv > "$work/short.csv"
echo "1,2" >> "$work/short.csv"
printf 'wrong,header\n1,2\n' > "$work/header.csv"
for sample in incomplete short header; do
    if python3 scripts/bench.py --report "$work/$sample.csv" > "$work/report.out" 2> "$work/report.err"; then
        echo "$sample benchmark CSV unexpectedly succeeded" >&2
        exit 1
    fi
    test "$(wc -l < "$work/report.err")" -eq 1
    grep -Fq "$sample.csv: " "$work/report.err"
    case "$sample" in
        incomplete) grep -Fq "incomplete sample for 1 functions" "$work/report.err" ;;
        short) grep -Fq "wrong field count" "$work/report.err" ;;
        header) grep -Fq "original header" "$work/report.err" ;;
    esac
done
cargo build --locked --release
target/release/gpurust --check examples/max.rs
target/release/gpurust examples/max.rs -o "$work/max.o"
cc examples/main.c "$work/max.o" -o "$work/demo"
"$work/demo"
python3 tests/differential.py
if [[ "${1:-}" == "--cuda" ]]; then
    export CUDA_HOME="${CUDA_HOME:-/usr/local/cuda}"
    export LD_LIBRARY_PATH="$CUDA_HOME/lib64:${LD_LIBRARY_PATH:-}"
    cargo clippy --features cuda --locked --all-targets -- -D warnings
    cargo test --features cuda --locked
    cargo build --release --features cuda --locked
    python3 tests/differential.py --cuda
fi
