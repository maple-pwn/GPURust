# Contributing

A good first contribution can be a tiny Rust input that reveals incorrect behavior, a diagnostic improvement or a reproducible measurement. Look for [open tasks](https://github.com/maple-pwn/GPURust/issues) with acceptance criteria. A GPU is optional for frontend, documentation and correctness work.

1. Reproduce on the current main branch. For a new language feature, agree on the grammar and observable semantics in an issue first.
2. Create a branch in your fork. Keep unrelated changes separate. Include a test that fails on the old behavior and passes on the new one.
3. Run the checks listed in the README. State the commands you ran, your OS, toolchain and any untested hardware.
4. Open a pull request explaining what changes for a user and why. Link its issue when applicable. Keep test data small, redistributable and free of private paths or credentials.

For speed claims, give the dataset, machine, warmup, sample counts and a CPU baseline. Include transfer and startup costs alongside any kernel-only timing. A negative result with a reproducible method is welcome.

Only submit work you can license under MIT. Identify any reused material and significant AI assistance in the pull request. Verify generated code before submitting.
