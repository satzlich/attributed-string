# BigString / Zed comparison

This non-published harness benchmarks the public BigString API against Zed
Rope, without copying Zed's source into this repository. It uses a small Cargo
wrapper around files in a separate Zed checkout. The wrapper pins its GPUI
dependencies and uses the committed lockfile; it is not a build of the full
Zed application. Review Zed's licensing before distributing reference-dependent
material.

## Setup and execution

Install Python 3, Git, and an appropriate Rust nightly toolchain with rustup.
The initial baseline used `rustc 1.100.0-nightly`. Prepare a separate Zed
checkout at the exact revision:

```sh
git clone https://github.com/zed-industries/zed.git /path/to/zed
git -C /path/to/zed checkout --detach 3db79f291a3d326ab8589d1aa6a81f87300154bb
```

From the attributed-string repository root, run the library's correctness
tests on its minimum supported toolchain, then run the comparison:

```sh
cargo +1.90 test --locked
python3 benchmarks/rope-comparison/run.py \
  --zed /path/to/zed \
  --output benchmarks/rope-comparison/results/baseline
```

The output directory must not already exist. The runner verifies the Zed
revision and tracked-file cleanliness, creates an ignored `reference` symlink
to that checkout, builds with the lockfile, runs the harness tests, checks
outputs against flat-text oracles, and measures all corpora. It will not
replace an existing reference symlink pointing elsewhere. Remove or change
that symlink yourself if you intentionally use another checkout at the pinned
revision.

The default is three independent runs of seven samples after warm-up, one
Rayon thread, four approximately 1 MiB corpora, and the additional small and
boundary fixtures. For a faster correctness-only check, use a *new* output
directory and pass `--check-only`. To select an installed toolchain use
`--toolchain <name>`; use `--offline` only when Cargo's dependencies are cached.
For a smoke test, `--bytes 20000 --pairs 1` is supported but does not satisfy
the three-run acceptance criterion. `CARGO_BUILD_TARGET` must be unset; the
runner uses a native target in its own ignored `target` directory.

## Outputs and interpretation

* `samples.csv` contains each raw sample, its corpus, policy, run, binary,
  case, and implementation. `summary.csv` reports the median of per-run
  medians and, for comparable On/On cases, the median of the paired ratios.
  `report.md` presents the same summary; `cases.json` records methods,
  comparison kind, and the precise reference operation.
* `metadata.json` records actual revisions, worktree status, source hashes,
  toolchain, effective profile, CPU, OS, selected environment variables,
  generator, seed, corpus hashes and sizes. Repeated-unit inputs are
  regenerated from the runner; edge fixtures are defined in the edge binary.
* The suite records Off/Off separately and tests all four metric policies.
  Equality includes shared snapshots, independently constructed and differently
  segmented equal strings, and early and late mismatches.
  Metric range counts include 16-byte and 512-byte workloads.
  Small, empty, newline-free, trailing-newline, CRLF and chunk-seam fixtures
  also receive selected construction, substring, character-iteration and edit
  timings. Invalid inputs and clipping are covered by library tests rather
  than compared to Zed.
* `direct` and `adapter` indicate different comparison methods. A blank
  reference or ratio does not mean parity: there may be no equivalent Zed
  operation, or measurements may be below one nanosecond. Interior UTF-8 and
  UTF-16 cases are timed only for BigString where semantics differ.

The default output location is ignored by Git. Save important raw results in
a durable, appropriately reviewed location; do not rely on an ephemeral
session workspace. Results are hardware- and workload-specific, and runs on a
busy machine should be repeated before acting on small differences.
