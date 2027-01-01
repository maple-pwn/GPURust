#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT

cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
python3 research/replay.py
cargo build --locked --release
target/release/gpurust --check examples/max.rs
target/release/gpurust examples/max.rs -o "$work/max.o"
cc examples/main.c "$work/max.o" -o "$work/demo"
"$work/demo"
