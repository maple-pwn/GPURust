# From a Rust expression to ELF

The experiment starts from a testable question. Can the compiler give many independent workers enough information to write machine code without sharing a mutable cursor?

## Layout before emission

1. The lexer handles nested comments and records source offsets. A signature pass assigns function IDs before checking the bodies. The second pass resolves calls, checks arity and rejects cyclic call graphs.
2. The lowering pass walks each expression. Results go into EAX. Parameters and locals occupy four-byte stack slots. The peak live slot count sets the frame size, rounded up to 16 bytes. Slots 0–31 use a signed 8-bit displacement and larger slots use a 32-bit displacement. A new binding becomes visible after its initializer. Sibling blocks can reuse slots. The compiler pushes pending operands and previously evaluated arguments, so a nested call may overwrite any caller-saved register. An odd number of pending 8-byte values requires one padding slot at a call.
3. Each row contains two unsigned 32-bit fields, an opcode and an operand. A separate table holds one starting row per function and an end sentinel. All control transfers have fixed widths. An exclusive prefix sum of widths fixes the layout in source order. A branch operand identifies another row. Both backends independently compute the signed displacement from the end of the instruction.
4. The host writer places the bytes in one ELF64 text section. All targets lie within it. Local and exported function symbols are listed separately. The empty GNU stack note requests a non-executable stack.

For a call at byte 20 targeting byte 8, the instruction is five bytes long. Both encoders must store −17 as the relative displacement. Moving the text section preserves this difference.

## Division of work

| Stage | Default | With --cuda |
| --- | --- | --- |
| Lexing, signatures, resolution, expression checking | CPU | CPU |
| Lowering to rows | CPU | CPU |
| Widths and exclusive prefix sum | Rust on CPU | CUDA kernel and CUB scan |
| Instruction encoding and relative displacements | Rust on CPU | CUDA kernel |
| ELF headers, symbols and output | CPU | CPU |
| Final link | System linker | System linker |

The CUDA path copies rows and function start indices to device memory. A width kernel first measures each row. A CUB exclusive sum turns those widths into byte offsets. One extra zero-width row supplies the final text length. The encoder uses 128-thread blocks and writes independent slices. An overlapping subset of these threads gathers per-function byte boundaries. The host reads back those boundaries, then exactly the emitted text bytes. The full offset table stays on the device.

For R rows and F functions the upload is `8R + 4(F+1)` bytes. Readback is `text_size + 4(F+1)` bytes. The previous upload took `12R` bytes. This trades bandwidth for a device scan and one extra readback. Reserving 11 bytes per row covers the largest record without a prior sizing pass. The compiler checks the worst-case text size against the signed rel32 limit. The CUDA path never invokes the CPU layout or encoder.

## Limits and next measurements

The device currently writes only a few bytes per row. Launch and copy costs can dominate. Record cold startup, steady-state elapsed time, bytes moved, launch count and source-to-object wall time separately. Compare both paths on identical programs and report negative results. The [closure replay](../research/README.md) is an earlier measurement of scheduling granularity, separate from this object writer.

The longer-term plan is to compare local execution, warp sharing, block-level batching and global merging. Moving additional stages to the device requires demonstrable savings in work or dependency depth after accounting for synchronization and allocation costs. Generic Rust, borrow checking and incremental compilation remain open research directions.
