# From source to an ELF object on an RTX 5070

**The CUDA path did not beat the CPU path at any tested size.** For 16,384 generated functions the release build took 44.22 ms on the CPU and 46.24 ms with CUDA in a warm process. A first run before two frontend changes measured 44.13 ms and 44.88 ms. These timings describe this compiler and a synthetic workload on one machine. They do not measure rustc, a Cargo build or the earlier [closure trace](README.md).

## Reproduce

Use Python 3.9 or newer to check both sets of 124 saved samples and print the medians. Each command works without a GPU.

```sh
python3 scripts/bench.py --report research/rtx5070-release.csv --sizes 1 128 2048 16384
python3 scripts/bench.py --report research/rtx5070-layout.csv --sizes 1 128 2048 16384
```

To repeat the experiment, set up [CUDA](../README.md#try-cuda-emission) and choose a new output path. The script builds the release binary with the CUDA feature enabled and runs both paths of that binary. It refuses to overwrite an existing CSV.

```sh
python3 scripts/bench.py --output target/run.csv
```

The [generator](../scripts/bench.py) creates one file per size. Each function takes two i32 arguments and uses a local binding, a comparison and arithmetic. Larger inputs include calls in both directions across the file. The largest input is 1,701,539 bytes. The test machine ran WSL2 on a Ryzen 7 9800X3D with an RTX 5070, driver 616.64, CUDA 12.9.86, rustc 1.100.1 and Python 3.12.3. The CPU path uses a single compiler thread.

## Release verification

We repeated all four sizes after merging decimal separator support and diagnostic excerpts. The [release CSV](rtx5070-release.csv) uses compiler revision [cb7992a](https://github.com/maple-pwn/GPURust/commit/cb7992ae842efd7b5ea4bf6130ebaa0937293330). Times below are medians in milliseconds. Differences between runs may include machine noise. Do not attribute them to the two changes.

| Functions | New process CPU | New process CUDA | Warm CPU | Warm CUDA | CPU backend | CUDA backend |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 1.08633 | 196.70318 | 0.00793 | 0.55739 | 0.00079 | 0.55299 |
| 128 | 1.39290 | 186.17610 | 0.31217 | 0.92586 | 0.00778 | 0.62377 |
| 2,048 | 6.69743 | 212.97572 | 4.97306 | 5.60023 | 0.10389 | 0.72993 |
| 16,384 | 45.09499 | 244.99211 | 44.22230 | 46.24432 | 1.16017 | 2.35924 |

On the largest input the median frontend share of the warm CPU path was 82.60%. The median backend share was 2.59%. Eliminating backend time with all other costs fixed would yield a median speedup of 1.027×. The calculation is described below.

## First run from source to object

The remaining tables analyze the [first run](rtx5070-layout.csv) in detail. Its compiler is preserved at [1f55c9c](https://github.com/maple-pwn/GPURust/commit/1f55c9c). Both runs use the same generator and sampling protocol.

All times are medians in milliseconds. Each run must produce exactly the same ELF bytes as an untimed CPU compilation. The comparison takes place outside the timer. No run includes the final system link.

| Functions | IR rows | Text bytes | New process CPU | New process CUDA | Warm CPU | Warm CUDA |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 24 | 84 | 1.19001 | 183.32183 | 0.00817 | 0.61090 |
| 128 | 3,264 | 10,816 | 1.43506 | 184.14266 | 0.30002 | 0.89233 |
| 2,048 | 52,224 | 173,056 | 6.64086 | 190.37905 | 4.98599 | 5.68154 |
| 16,384 | 417,792 | 1,384,448 | 45.39128 | 235.35522 | 44.13227 | 44.87684 |

- **New process** measures five invocations per backend from Python, including process startup, file I/O, runtime initialization and exit. The file cache may already be warm. These values do not isolate CUDA initialization.
- **Warm** uses a [release test harness](../src/measurement.rs) in one process per size. It keeps the input string in memory, warms each path twice and records nine trials per path. Every trial parses again, lowers the program, computes layout, emits code, builds the ELF buffer and drops the intermediate data. There is no disk access inside this timer. Both experiments alternate which backend runs first.
- **Profile** runs three additional CUDA trials per size. Only these trials enable CUDA events. The [raw CSV](rtx5070-layout.csv) records times in nanoseconds, with empty fields for unmeasured intervals. The event readings were converted from floating-point milliseconds.

### Where the time goes

These are warm stage medians in milliseconds. Parsing includes lexing, collecting signatures, name resolution, checking bodies and checking the call graph. Packing lowers expressions to eight-byte rows and records function starts. The backend includes symbol construction, allocations, layout and encoding. The CUDA backend also pays for transfers, synchronization and freeing device memory. ELF assembly and cleanup contribute to wall time separately.

| Functions | Parse CPU | Parse CUDA path | Pack CPU | Pack CUDA path | Backend CPU | Backend CUDA |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 0.00589 | 0.00597 | 0.00083 | 0.00083 | 0.00075 | 0.60611 |
| 128 | 0.26091 | 0.26291 | 0.00767 | 0.01117 | 0.00796 | 0.59670 |
| 2,048 | 4.20077 | 4.24809 | 0.11101 | 0.11061 | 0.10871 | 0.70265 |
| 16,384 | 36.94037 | 36.39653 | 1.42310 | 1.34715 | 1.07174 | 2.42970 |

Both paths parse and pack on the host. For the largest input the median of the **per-trial** CPU ratios `parse_ns / wall_ns` is 83.41%. The median backend share is 2.33%. Setting only that backend interval to zero would give a median speedup of **1.024×** under fixed costs elsewhere. Compute this as the median of `wall_ns / (wall_ns - backend_ns)` over the nine warm CPU rows. The estimate applies only to this split and workload.

### Device intervals

| Functions | Upload (ms) | Widths, scan and encoding (ms) | Readback (ms) |
| ---: | ---: | ---: | ---: |
| 1 | 0.04000 | 0.04080 | 0.07747 |
| 128 | 0.03811 | 0.03328 | 0.06349 |
| 2,048 | 0.07395 | 0.03952 | 0.10090 |
| 16,384 | 0.24400 | 0.13354 | 0.34979 |

The [CUDA events](../cuda/encode.cu) bracket two uploads, the width kernel plus a CUB exclusive scan and the encoder, then two synchronous readbacks. The intervals can include gaps while the host submits work. They exclude allocation before the first mark and cleanup after the last. They come from separate profiled runs, so adding the three medians cannot reconstruct the backend wall time.

At 16,384 functions the [layout](../docs/architecture.md) sends 3,407,876 bytes to the GPU and returns 1,449,988 bytes. The device computation is a small fraction of the 2.43 ms CUDA backend. A useful next experiment is to time lexing, signature collection and individual function bodies separately, then test whether checking independent bodies in parallel can change total compile time. The current language has only one value type. These results say little about general Rust type inference.
