# GPURust

[简体中文](README.zh-CN.md) · [How it works](docs/architecture.md) · [Inspect the object](docs/object-inspection.md) · [Open tasks](https://github.com/maple-pwn/GPURust/issues)

[![License MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

GPURust compiles a small subset of Rust into **linkable x86-64 ELF object files**. The goal is to measure which parts of a compiler can profit from GPU parallelism. Choose a portable CPU encoder or use CUDA to generate x86-64 instructions on an NVIDIA GPU. The resulting program runs on a CPU and needs no CUDA runtime.

The compiler reads one source file, checks every function, resolves calls, generates machine instructions and writes the object directly. It does not invoke rustc, LLVM or an assembler on the input. Cargo builds the tool itself.

## Get a result in one minute

On Linux x86-64, install Rust 1.85 or newer with Cargo, Git and a C toolchain (GCC or Clang with a system linker). No external Rust crates are required.

```sh
git clone https://github.com/maple-pwn/GPURust.git
cd GPURust
cargo build --release --locked
target/release/gpurust examples/max.rs -o max.o
cc examples/main.c max.o -o demo
./demo
```

The program prints `42`. The C harness calls the exported function in this [Rust input](examples/max.rs).

```rust
fn max(a: i32, b: i32) -> i32 {
    if a > b { a } else { b }
}

#[unsafe(no_mangle)]
pub extern "C" fn compute() -> i32 {
    max(42, 17)
}
```

Check a file without emitting code with `target/release/gpurust --check examples/max.rs`. To inspect the result, run `readelf -s max.o` or `objdump -dr -Mintel max.o`.

To follow the offsets and signed jumps before encoding, try `target/release/gpurust --dump-plan examples/score.rs`. The [plan format](docs/plan.md) shows how to verify a relocation-free call by hand.

## Try CUDA emission

The host checks functions and lowers them to eight-byte records. CUDA computes instruction widths, scans them to assign offsets, resolves relative branches and emits machine code. The host writes ELF headers and symbols. On an RTX 5070, the largest synthetic input (16,384 functions) took **44.22 ms on CPU and 46.24 ms with CUDA** in a warm process. The CPU frontend accounted for 83% of the CPU path. See the [timings, raw samples and reproduction steps](research/pipeline.md) for startup costs and the limits of this result.

With an NVIDIA GPU and a compatible CUDA toolkit (tested with CUDA 12.9 on an RTX 5070), run the following in the repository after the CPU example. Set `CUDA_HOME` if needed. The default architecture is `native`. Override with `GPU_ARCH=sm_120` for the tested device.

```sh
export CUDA_HOME="${CUDA_HOME:-/usr/local/cuda}"
export LD_LIBRARY_PATH="$CUDA_HOME/lib64:${LD_LIBRARY_PATH:-}"
cargo test --features cuda
cargo build --release --features cuda --locked
target/release/gpurust --cuda examples/max.rs -o gpu.o
cmp max.o gpu.o
cc examples/main.c gpu.o -o gpu-demo
./gpu-demo
```

A silent `cmp` and a printed `42` mean the two files match and the linked program behaved as expected. If the CUDA target is unavailable, the command fails explicitly. Rebuild without the feature for a CPU-only compiler without a CUDA dependency.

## Supported language

| Part | Current scope |
| --- | --- |
| Functions | Private functions and explicit unmangled C exports, 0–6 named i32 arguments and one i32 result |
| Expressions | Signed decimal i32 values with underscore digit separators, +, -, *, unary negation, direct calls, parentheses and if/else with six signed comparisons |
| Bindings | Immutable `let`, optional `: i32`, shadowing, lexical blocks and branch-local scopes |
| Structure | Forward calls, nested calls, line and nested block comments, ASCII names |
| Output | One Linux x86-64 System V ELF relocatable file with local and global symbols |

Try [score.rs](examples/score.rs) in place of max.rs for a complete example with local bindings, arithmetic and calls. It links to the same C harness and also prints `42`.

Integer operations wrap modulo 2³² and comparisons use signed i32 values. Tests use `rustc -C overflow-checks=off`. We do not implement rustc's compile-time overflow lints. Expression depth is limited to 64 and each function can reserve up to 512 parameter and local slots. Recursive call graphs, mutable bindings, division, macros, traits, references, ownership and general Rust libraries are outside this prototype. Its grammar and diagnostics cover only the stated subset. Use trusted input and inspect generated code before using it in a wider program.

## Development

```sh
bash scripts/check.sh
```

This needs Python 3.9+, rustfmt, Clippy and a C toolchain. The [differential suite](tests/differential.py) compares 65 exported functions on 5,301 inputs against rustc and an independent Python reference. It covers signed limits, all six argument registers, nested calls and both sides of comparisons. Use `bash scripts/check.sh --cuda` to also compare CPU and CUDA objects byte for byte and execute both. Tests compile and run only generated fixtures and the bundled example.

The [closure experiment](research/README.md) explains why measuring task granularity matters. Replay its 7,194 queries with Python 3.9+ and no GPU.

[Contribute](CONTRIBUTING.md) · [Open tasks](https://github.com/maple-pwn/GPURust/issues) · [MIT license](LICENSE)
