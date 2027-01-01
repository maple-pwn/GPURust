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
if python3 scripts/bench.py --report "$work/incomplete.csv" > "$work/report.out" 2> "$work/report.err"; then
    echo "incomplete benchmark CSV unexpectedly succeeded" >&2
    exit 1
fi
grep -q "incomplete.csv: incomplete sample" "$work/report.err"
! grep -q "Traceback" "$work/report.err"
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
