# Inspect an instruction plan

Use the CPU-only compiler to trace the byte layout of a program before generating an object.

```sh
cargo build --release --locked
target/release/gpurust --dump-plan examples/max.rs
```

Look for `CMP`, then `JLE`. The source condition is `a > b`, so the false branch jumps when `a <= b`. The following `JMP` skips the else arm. The call to `max` in `compute` has a negative displacement because the callee appears earlier in the file.

Try a forward call as well. This example uses a temporary directory for the source file.

```sh
dir=$(mktemp -d)
printf '%s\n' 'fn first() -> i32 { second() }' 'fn second() -> i32 { -17 }' > "$dir/input.rs"
target/release/gpurust --dump-plan "$dir/input.rs"
```

The call targets the first row of `second`. Its displacement is `+2` because it jumps past the two-byte return sequence in `first`. In `second`, look for `op=IMM arg=-17`.

## Output contract

A successful dump prints plain text to standard output with one record per line, fields separated by single spaces and decimal integers. It writes no object, needs no GPU and does not run the program. Use this mode on its own. Combining it with `--check`, `--cuda`, `-o` or a second `--dump-plan` is an error.

```text
gpurust-plan-v1 bytes=<text length> rows=<row count>
fn <name> <local|global> offset=<start> size=<length>
row <id> offset=<start> width=<length> op=<mnemonic> arg=<operand>
```

The header appears once. Each function starts with a function record, followed by its rows in order. Row IDs start at zero and continue across functions. All offsets count bytes from the start of the text section. Widths and function sizes are in bytes. A row can represent more than one machine instruction.

| Opcode | Operand |
| --- | --- |
| FRAME | Number of bytes reserved for the stack frame |
| SAVE, POP | Zero-based System V argument register index |
| LOAD, STORE | Zero-based frame slot index |
| IMM | Signed i32 literal |
| CALL, JMP, JE, JNE, JL, JLE, JG, JGE | Destination row ID |
| PUSH, CMP, RET, ADD, SUB, MUL, NEG | Zero |

A control transfer appends `target=<byte offset> rel32=<signed displacement>` to the row. The displacement always includes its sign. Verify it by subtracting the instruction end from the target offset.

```text
rel32 = target - (offset + width)
```

The version names the record format. Optimization and instruction selection can change row counts and offsets for a given program while keeping this format.
