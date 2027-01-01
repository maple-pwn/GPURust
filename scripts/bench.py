#!/usr/bin/env python3
"""Run the cold CLI and in-process release harness on identical source files."""
import argparse
import csv
import io
import os
from pathlib import Path
from statistics import median
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
FIELDS = ("functions source_bytes mode backend rep rows text_bytes wall_ns "
          "parse_ns pack_ns backend_ns upload_ns device_ns download_ns").split()


def generate(count):
    # One function per line, interleaved calls, both directions of displacement.
    lines = []
    for i in range(count):
        expr = f"x * {i % 31 + 2} - b"
        if i % 4 == 1:
            expr = f"f{i - 1}(x, b) + x"
        elif i % 4 == 2 and i + 1 < count:
            expr = f"f{i + 1}(b, x) - x"
        lines.append(f'#[unsafe(no_mangle)] pub extern "C" fn f{i}(x:i32,b:i32)->i32'
                     f'{{let y={expr};if y<0{{-y}}else{{y+b}}}}')
    return "\n".join(lines) + "\n"


def sample(count, work):
    src = work / "input.rs"
    src.write_text(generate(count), encoding="utf-8")
    exe = ROOT / "target/release/gpurust"
    output = work / "output.o"
    reference = work / "reference.o"
    subprocess.run([exe, src, "-o", reference], check=True)
    expected = reference.read_bytes()
    cold = []
    for rep in range(5):
        for name in (["cpu", "cuda"] if rep % 2 == 0 else ["cuda", "cpu"]):
            output.unlink(missing_ok=True)
            cmd = [exe, src, "-o", output] + (["--cuda"] if name == "cuda" else [])
            start = time.perf_counter_ns()
            subprocess.run(cmd, check=True)
            wall = time.perf_counter_ns() - start
            if output.read_bytes() != expected:
                raise RuntimeError(f"cold object mismatch for {count} functions")
            cold.append((name, rep, wall))

    samples = work / "warm.csv"
    samples.unlink(missing_ok=True)
    env = dict(os.environ, GP_BENCH_SRC=str(src), GP_BENCH_ELF=str(reference),
               GP_BENCH_CSV=str(samples))
    subprocess.run(["cargo", "test", "--release", "--features", "cuda", "--locked",
                    "--bin", "gpurust", "--", "--ignored", "--exact", "measurement::pipeline"],
                   env=env, check=True)
    warm = list(csv.reader(samples.read_text().splitlines()))
    if len(warm) != 21 or len({tuple(line[3:5]) for line in warm}) != 1:
        raise RuntimeError("incomplete measurement or inconsistent text layout")
    rows, size = warm[0][3:5]
    prefix = [count, src.stat().st_size]
    for name, rep, wall in cold:
        yield prefix + ["cold", name, rep, rows, size, wall] + [""] * 6
    for row in warm:
        if row[0] != "profile":
            row[-3:] = [""] * 3
        yield prefix + row


def validate(data):
    """Reject missing or duplicate runs before computing any aggregate."""
    if not data or list(data[0]) != FIELDS:
        raise ValueError("expected a non-empty pipeline CSV with the original header")
    expected = {(mode, backend, rep)
                for mode, count in (("cold", 5), ("warm", 9), ("profile", 3))
                for backend in (("cuda",) if mode == "profile" else ("cpu", "cuda"))
                for rep in range(count)}
    runs = {}
    sizes = {}
    for line, row in enumerate(data, 2):
        if None in row or None in row.values():
            raise ValueError(f"wrong field count in record {line} (functions={row['functions']})")
        n = int(row["functions"])
        if not 1 <= n <= 65536:
            raise ValueError("unexpected function count")
        key = row["mode"], row["backend"], int(row["rep"])
        seen = runs.setdefault(n, set())
        if key not in expected or key in seen:
            raise ValueError(f"unexpected or duplicate trial for {n} functions at {key}")
        seen.add(key)
        size = tuple(int(row[k]) for k in ("source_bytes", "rows", "text_bytes"))
        if min(size) <= 0 or size != sizes.setdefault(n, size):
            raise ValueError(f"inconsistent sizes for {n} functions")
        wall = int(row["wall_ns"])
        if wall <= 0:
            raise ValueError("wall time must be positive")
        if key[0] != "cold":
            stages = [int(row[k]) for k in ("parse_ns", "pack_ns", "backend_ns")]
            if min(stages) < 0 or sum(stages) > wall:
                raise ValueError("invalid host intervals")
        if key[0] == "profile" and min(int(row[k]) for k in FIELDS[-3:]) < 0:
            raise ValueError("negative CUDA interval")
    for n, seen in runs.items():
        if seen != expected:
            raise ValueError(f"incomplete sample for {n} functions")


def report(path, expected_sizes=None):
    with path.open() as f:
        data = list(csv.DictReader(f))
    validate(data)
    if expected_sizes is not None and set(expected_sizes) != {int(r["functions"]) for r in data}:
        raise ValueError("function counts do not match --sizes")
    print("Median milliseconds. CLI includes process and file I/O. Warm starts in memory.")
    print("functions rows text cold_cpu cold_cuda warm_cpu warm_cuda cpu_parse cuda_parse "
          "cpu_pack cuda_pack cpu_backend "
          "cuda_backend upload device download")
    for n in sorted({int(r["functions"]) for r in data}):
        group = [r for r in data if int(r["functions"]) == n]

        def ms(mode, backend, key):
            values = [int(r[key]) for r in group if r["mode"] == mode and r["backend"] == backend]
            return f"{median(values) / 1e6:.5f}"

        print(n, group[0]["rows"], group[0]["text_bytes"],
              *(ms(m, b, "wall_ns") for m in ("cold", "warm") for b in ("cpu", "cuda")),
              *(ms("warm", b, k) for k in ("parse_ns", "pack_ns", "backend_ns")
                for b in ("cpu", "cuda")),
              *(ms("profile", "cuda", k) for k in ("upload_ns", "device_ns", "download_ns")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--sizes", nargs="+", type=int,
                        help="function counts to run or require in a saved CSV")
    parser.add_argument("--output", type=Path, default=Path("target/pipeline.csv"))
    parser.add_argument("--report", type=Path, help="summarize a saved CSV without CUDA")
    args = parser.parse_args()
    sizes = args.sizes or [1, 128, 2048, 16384]
    if any(n <= 0 or n > 65536 for n in sizes) or len(set(sizes)) != len(sizes):
        parser.error("use distinct counts between 1 and 65536")
    if args.report:
        try:
            report(args.report, args.sizes)
        except (ValueError, OSError, csv.Error) as error:
            parser.exit(1, f"bench.py: {args.report}: {error}\n")
        return
    output = args.output.resolve()
    if output.suffix != ".csv" or output.exists():
        parser.error("choose a new .csv output path")
    os.chdir(ROOT)
    os.environ["LD_LIBRARY_PATH"] = (os.environ.get("CUDA_HOME", "/usr/local/cuda") +
                                     "/lib64:" + os.environ.get("LD_LIBRARY_PATH", ""))
    os.environ["CARGO_TARGET_DIR"] = str(ROOT / "target")
    subprocess.run(["cargo", "build", "--release", "--locked", "--features", "cuda"], check=True)
    buf = io.StringIO()
    writer = csv.writer(buf, lineterminator="\n")
    writer.writerow(FIELDS)
    with tempfile.TemporaryDirectory() as tmp:
        for n in sizes:
            writer.writerows(sample(n, Path(tmp)))
    output.parent.mkdir(exist_ok=True, parents=True)
    with output.open("x", encoding="utf-8") as f:
        f.write(buf.getvalue())
    report(output, sizes)


if __name__ == "__main__":
    main()
