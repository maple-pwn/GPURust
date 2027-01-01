# GPURust

[![License MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

GPURust compiles a small subset of Rust into **linkable x86-64 ELF object files**. The goal is to measure which parts of a compiler can profit from GPU parallelism. The first implementation is a standalone CPU reference with a flat instruction layout.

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

## Supported language

| Part | Current scope |
| --- | --- |
| Functions | Private functions and explicit unmangled C exports, 0–6 named i32 arguments and one i32 result |
| Expressions | Decimal i32 literals, parameters, direct calls, parentheses and if/else with six signed comparisons |
| Structure | Forward calls, nested calls, line and nested block comments, ASCII names |
| Output | One Linux x86-64 System V ELF relocatable file with local and global symbols |

Expressions have a nesting limit of 64. Recursive call graphs, arithmetic, local declarations, macros, traits, references, ownership and general Rust libraries are outside this prototype. Its grammar and diagnostics cover only the stated subset. Use trusted input and inspect generated code before using it in a wider program.

## Development

```sh
bash scripts/check.sh
```

The [closure experiment](research/README.md) explains why measuring task granularity matters. Replay its 7,194 queries with Python 3.9+ and no GPU.

[Contribute](CONTRIBUTING.md) · [Open tasks](https://github.com/maple-pwn/GPURust/issues) · [MIT license](LICENSE)
