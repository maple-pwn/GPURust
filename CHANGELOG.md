# Changelog

## 0.2.0

- Compile immutable `let` bindings, optional `: i32` annotations, shadowing, nested blocks and signed integer expressions using `+`, `-`, `*` and unary negation. Arithmetic wraps at 32 bits. Try [score.rs](examples/score.rs).
- Accept decimal digit separators such as `1_000` and show a source excerpt with a caret in parser diagnostics.
- Inspect instruction widths, targets and signed displacements with [`--dump-plan`](docs/plan.md). This mode requires no GPU.
- Compute widths, byte offsets and branch displacements on the GPU when using `--cuda`. The host still parses, checks and lowers the input, then builds the ELF object.
- Reject an unparenthesized block or `if` followed by arithmetic where Rust would treat the leading expression as a statement.
- Compare 65 exported functions over 5,301 inputs against rustc and a separate Python implementation. Check that the CPU and GPU emit identical objects.
- Add a [source-to-object benchmark](research/pipeline.md) and raw timings. The CUDA backend did not improve end-to-end compilation time on the four synthetic inputs tested on an RTX 5070.

## 0.1.0

Initial standalone compiler for a small Rust subset, with an x86-64 ELF writer, optional CUDA instruction encoding and a replay of the closure-capture experiment.
