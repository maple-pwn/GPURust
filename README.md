# GPURust

Can a GPU help compile Rust for an ordinary x86-64 CPU? GPURust is an experiment in building a small, measurable compiler around that question. We track work, dependency depth, bytes moved and synchronization costs.

## Reproduce the first experiment

Run `python3 research/replay.py` with Python 3.9 or later. This replays 7,194 set queries from 100 Rust libraries without installing CUDA, fetching dependencies or running library code. See [method and limits](research/README.md).

## Roadmap

1. Build a standalone compiler for a tiny function-oriented Rust subset.
2. Compare a CPU encoder with independent CUDA instruction emission.
3. Differentially test the linked functions against rustc.
4. Explore batched semantic checks where measurements justify them.

[Contributing](CONTRIBUTING.md) · [MIT License](LICENSE)
