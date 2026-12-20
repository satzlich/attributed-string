# Attributed-string and Foundation comparison

This harness compares the crate's public attributed-string wrappers with
Foundation's `NSAttributedString` and `NSMutableAttributedString`. It is a
microbenchmark, not a claim that the APIs have identical storage or ownership
models.

## Run

Requirements: macOS, Swift with Foundation, Rust/Cargo, and Python 3.
The runner defaults to this repository's pinned Rust 1.90 toolchain; use
`--toolchain <name>` to select another installed rustup toolchain.

```sh
python3 benchmarks/attributed-string-comparison/run.py
```

By default, the harness benchmarks 64 KiB of text, seven samples, and 256
operations per sample. A quick local check can reduce the workload:

```sh
python3 benchmarks/attributed-string-comparison/run.py \
  --bytes 4096 --samples 2 --iterations 16
```

The output directory is created under `benchmarks/attributed-string-comparison/results/`
and contains raw samples, medians, and toolchain/platform metadata. Existing
output directories are never overwritten.

## Workload and equivalent operations

Both implementations receive the same repeated ASCII corpus and the same
deterministic range positions. ASCII makes the selected Rust byte offsets and
Foundation UTF-16 `NSRange` offsets numerically identical; it intentionally
does not benchmark Unicode coordinate conversion. Attribute runs are divided
into 256-unit segments with alternating `kind` values and distinct `tag`
values. Query ranges are 128 units and edit ranges are 16 units.

The Rust side uses `SortedVectorMap<&'static str, usize>` for attribute maps,
matching the map implementation used by the textkit-rs comparison. Foundation
continues to use its native attribute dictionaries.

| Case | Attributed-string crate | Foundation |
| --- | --- | --- |
| `construct_uniform` | Construct uniform immutable value | `NSAttributedString(string:attributes:)` |
| `snapshot_copy` | Clone persistent immutable snapshot | Copy immutable `NSAttributedString` |
| `lookup_attributes` | Read complete map and canonical run range | `attributes(at:effectiveRange:)` |
| `property_run_at` | Tracked matcher point query | Read full attributes and test `kind` |
| `property_run_count` | Cached tracked summary | Enumerate complete attribute runs and count matching maps |
| `property_run_count_in` | Cached tracked count in range | Enumerate complete attribute runs in the range and count |
| `property_runs` | Iterate matching tracked runs | Enumerate complete attribute runs and filter by `kind` |
| `enumerate_runs` | Iterate complete-map runs | `enumerateAttributes(in:)` |
| `substring_128` | Persistent attributed substring | `attributedSubstring(from:)` |
| `set_attributes_16` | Replace maps in range | `setAttributes(_:range:)` |
| `add_attribute_16` | Add one key/value in range | `addAttribute(_:value:range:)` |
| `add_remove_attribute_cycle_16` | Add then remove an attribute | Add then remove an attribute |
| `replace_text_1` | Replace one text unit, inheriting attributes | `replaceCharacters(in:with:)` with a string |
| `replace_attributed_1` | Replace one unit with attributed content | `replaceCharacters(in:with:)` with attributed content |

Edits are performed in place on their mutable objects. Initial fixture creation
is outside the edit timings. The add/remove case reports the cost of the
two-operation cycle. Property range counts and iteration are semantically
equivalent, but Foundation enumerates runs while the Rust implementation uses
its indexed summaries; this difference is a primary subject of the comparison.
Immutable copying is also an ownership-model comparison: Rust snapshots share
persistent storage, while Foundation determines its own immutable-copy
behavior.

The harness performs basic correctness checks on run counts and query
consistency before timing. Timings are machine- and toolchain-specific; run
multiple times on an otherwise idle machine before drawing conclusions.
