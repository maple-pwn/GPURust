#!/usr/bin/env python3
"""Check GPURust against rustc and a separate Python oracle on Linux x86-64.

Run from the repository root after a release build.

    python3 tests/differential.py
    python3 tests/differential.py --compiler target/debug/gpurust --cuda

Requires Python 3, a C linker driver (cc) and rustc with edition 2024 support.
Only generated, deterministic source is compiled and executed.
"""

import argparse
import ctypes
import itertools
import operator
from pathlib import Path
import random
import subprocess
import tempfile


SEED = 0x475055
MIN = -(2**31)
MAX = 2**31 - 1
EDGES = (MIN, MIN + 1, -1, 0, 1, MAX - 1, MAX)
RELATIONS = {
    "eq": ("==", operator.eq),
    "ne": ("!=", operator.ne),
    "lt": ("<", operator.lt),
    "le": ("<=", operator.le),
    "gt": (">", operator.gt),
    "ge": (">=", operator.ge),
}


def cases():
    """Yield the symbol, arity, Rust expression and independent reference."""
    yield "gp_zero", 0, "higher(42, 17)", lambda: 42
    yield "gp_min", 0, str(MIN), lambda: MIN
    yield "gp_max", 0, str(MAX), lambda: MAX
    for name, (op, compare) in RELATIONS.items():
        # Distinct results detect an inverted branch even on equal operands.
        expr = f"if p0 {op} p1 {{ -73 }} else {{ 42 }}"
        yield f"gp_{name}", 2, expr, lambda x, y, cmp=compare: -73 if cmp(x, y) else 42

    # Return every parameter in every supported register configuration.
    for arity in range(1, 7):
        for index in range(arity):
            yield (f"gp_arg{arity}_{index}", arity, f"p{index}",
                   lambda *values, i=index: values[i])

    # The earlier arguments must survive the calls evaluating later ones.
    yield (
        "gp_nested",
        6,
        "select_pair(higher(p1, p0), lower(p2, p3), p5, p4, "
        "lower(p0, p5), higher(p1, p4))",
        lambda a, b, c, d, e, f: (
            max(f, e) if max(a, b) < min(c, d) else min(min(a, f), max(b, e))
        ),
    )
    yield (
        "gp_branch",
        4,
        "if higher(p0, p1) >= lower(p2, p3) { "
        "if p0 == p3 { p2 } else { p1 } "
        "} else { higher(p3, p0) }",
        lambda a, b, c, d: (c if a == d else b) if max(a, b) >= min(c, d) else max(d, a),
    )


def source(suite):
    exports = []
    for name, arity, body, _ in suite:
        params = ", ".join(f"p{i}: i32" for i in range(arity))
        exports.append(
            f'#[unsafe(no_mangle)]\npub extern "C" fn {name}({params}) -> i32 {{ {body} }}'
        )
    # All private definitions follow their callers to exercise forward references.
    helpers = """
fn select_pair(a: i32, b: i32, c: i32, d: i32, e: i32, f: i32) -> i32 {
    if a < b { higher(c, d) } else { lower(e, f) }
}
fn higher(a: i32, b: i32) -> i32 { if a > b { a } else { b } }
fn lower(a: i32, b: i32) -> i32 { if a < b { a } else { b } }
"""
    return "\n".join(exports) + "\n" + helpers


def vectors(arity):
    if arity == 0:
        yield ()
        return
    if arity <= 2:
        yield from itertools.product(EDGES, repeat=arity)
    else:
        for start in range(len(EDGES)):
            yield tuple(EDGES[(start + i) % len(EDGES)] for i in range(arity))
        for value in EDGES:
            yield (value,) * arity
    rng = random.Random(SEED + arity)
    for _ in range(64):
        yield tuple(rng.randint(MIN, MAX) for _ in range(arity))


def load(obj):
    library = obj.with_suffix(".so")
    subprocess.run(["cc", "-shared", "-Wl,-z,defs", obj, "-o", library], check=True)
    return ctypes.CDLL(str(library))


def check(suite, libraries):
    total = 0
    for name, arity, _, oracle in suite:
        functions = {}
        for backend, lib in libraries.items():
            fn = getattr(lib, name)
            fn.argtypes = [ctypes.c_int32] * arity
            fn.restype = ctypes.c_int32
            functions[backend] = fn
        for values in vectors(arity):
            expected = oracle(*values)
            actual = {key: fn(*values) for key, fn in functions.items()}
            if any(result != expected for result in actual.values()):
                raise AssertionError(f"{name}{values} expected {expected}, got {actual}")
            total += 1
    return total


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--compiler", type=Path, default=Path("target/release/gpurust"))
    parser.add_argument("--cuda", action="store_true", help="also verify the CUDA object")
    args = parser.parse_args()
    suite = list(cases())
    with tempfile.TemporaryDirectory(prefix="gpurust-test-") as tmp:
        work = Path(tmp)
        src = work / "differential.rs"
        src.write_text(source(suite), encoding="utf-8")
        reference = work / "reference.o"
        cpu = work / "cpu.o"
        subprocess.run([
            "rustc", "--edition=2024", "--crate-type=lib", "--emit=obj",
            "-A", "unused-variables", "-C", "panic=abort", "-C", "relocation-model=pic", src, "-o", reference,
        ], check=True)
        compiler = args.compiler.resolve()
        subprocess.run([compiler, src, "-o", cpu], check=True)
        libraries = {"rustc": load(reference), "CPU": load(cpu)}
        if args.cuda:
            cuda = work / "cuda.o"
            subprocess.run([compiler, src, "-o", cuda, "--cuda"], check=True)
            if cpu.read_bytes() != cuda.read_bytes():
                raise AssertionError("CPU and CUDA object files differ")
            libraries["CUDA"] = load(cuda)
        total = check(suite, libraries)
        print(f"PASS {len(suite)} exports, {total} cases, Python + {', '.join(libraries)}")


if __name__ == "__main__":
    main()
