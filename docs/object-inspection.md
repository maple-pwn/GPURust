# Inspecting the `max` object with `readelf` and `objdump`

This walkthrough uses only the CPU backend and standard Linux binutils; no GPU is needed. It inspects the bundled [`examples/max.rs`](../examples/max.rs), which defines a private `max` helper and exports `compute`.

## Build the object

From a clean checkout:

```bash
cargo build --release --locked
target/release/gpurust -o max.o examples/max.rs
```

## Inspect the symbols

```bash
readelf -sW max.o
```

In the symbol table, look for two function symbols in `.text`:

- `max` is `LOCAL`: it is only visible inside this object file.
- `compute` is `GLOBAL`: the linker and other objects can refer to it.

The exact offsets and sizes are build-dependent, so compare the binding, type, and section rather than expecting fixed numbers.

## Inspect the call

```bash
objdump -dr -Mintel max.o
```

Find the `call` instruction inside `<compute>`. Its target is shown as a displacement relative to the next instruction (`rel32`):

```text
<compute>:
  ...
  call   <next-instruction-address + displacement> <max>
```

There is no relocation entry for this call because `compute` and `max` are in the same `.text` section. The displacement is

```text
address(max) - address(next instruction after the call)
```

If the linker moves the whole `.text` section by some amount, both addresses increase by that same amount, so their difference — the displacement stored in the call — stays unchanged. That is why the call needs no relocation fixup when the section is placed.
