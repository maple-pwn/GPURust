# Predicting changes in closure captures

Can we find a potentially stale capture *before* checking types in a function body? Our experimental rustc driver collected resolved HIR bindings after expansion. Each closure contributed three small set intersections between its outer bindings and

- bindings used by nested closures (N)
- locals initialized directly by closure literals (D)
- local bindings in call operands, filtered to avoid simple parameter cases (C).

The union marks candidates for repair. Consider a closure passed as an argument to `and_then`. Looking for direct calls alone would miss it. Conversely, a value passing through `Some(f)` and `slot.take().map(|run| run())` defeated all three rules in a synthetic test. A typed fallback remains necessary.

## Replay

Run `python3 research/replay.py`. The tab-separated columns in `inputs.tsv` are crate version, HIR owner, local node, query (0/1/2), recorded Boolean answer, two lengths, then the concatenated binding IDs. The file contains derived measurements without library source or machine paths.

```text
closures=2398 queries=7194 nonempty=161
max_pair_checks=370 flagged=50
```

The trace covers a convenience sample of 100 cached libraries that could be compiled separately with selected features. Only 80 contributed rows. Among the 50 flags we observed 45 changes in recorded capture events and five false positives. The final held-out set of 25 libraries had just six changes. The replay checks the intersections. Validating the typed oracle requires the separate research driver.

## What changed our design

On a Ryzen 7 9800X3D and RTX 5070 under WSL2, a single combined batch took 6.24 µs on one CPU thread, 8.50 µs with data resident on the GPU and 64.35 µs with transfers. These are medians of five process medians, each with 41 timed samples after five warmups. Resident timing averaged 40 launches per sample. The initial driver used rustc 1.100.1 and CUDA 12.9.

More than 97% of these queries have an empty side. Shipping each one separately is costly. The standalone compiler explores a different workload with contiguous output buffers and regular offsets. These earlier experiments do not establish an end-to-end speedup.
