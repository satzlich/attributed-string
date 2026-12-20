# Attributed-string and textkit-rs comparison

This harness compares this crate's `AttributedString` and
`MutableAttributedString` with the corresponding types in a local
`textkit-rs` checkout. It exercises public Rust APIs; it does not benchmark
TextKit layout, rendering, or its UniFFI handles.

## Run

Requirements: Rust/Cargo, rustup, and Python 3. By default the runner expects
the sibling checkout at `../textkit-rs` and uses the installed stable
toolchain:

```sh
python3 benchmarks/textkit-comparison/run.py
```

Select another checkout or toolchain explicitly when needed:

```sh
python3 benchmarks/textkit-comparison/run.py \
  --textkit ~/workplace/satzlich/textkit-rs \
  --toolchain stable \
  --bytes 65536 --samples 7 --iterations 256
```

The runner builds a temporary Cargo manifest under its ignored `target/`
directory, so neither repository's manifest needs a cross-repository path
dependency. Results are written to a new directory under `results/`, including
raw samples, medians, and the two source revisions. Existing output
directories are not overwritten.

## Comparable workload

Both crates receive the same ASCII text, deterministic byte positions, and
256-byte attribute segments. Each segment carries `kind` (alternating between
0 and 1) and a unique `tag`, preventing adjacent segments from coalescing.
ASCII keeps byte coordinates and character boundaries identical. Fixture
construction is outside the timings except for the plain-string construction
case.

| Case | This repository | textkit-rs |
| --- | --- | --- |
| `construct_plain` | `AttributedString::new` with an empty map | `AttributedString::from` |
| `immutable_clone` | Clone immutable snapshot | Clone immutable snapshot |
| `mutable_from_immutable` | `to_mutable` | `MutableAttributedString::from_attributed` |
| `lookup_attributes` | `attributes_at` | `attributes_at` |
| `enumerate_runs` | `runs` | `enumerate_attributes` |
| `property_run_count` | Configured indexed property summary | Enumerate complete maps and test `kind` |
| `property_run_count_in` | Indexed count in byte range | Enumerate complete maps in byte range |
| `property_runs` | Configured property iterator | Enumerate complete maps in range and filter |
| `substring_128` | Immutable substring | Immutable substring |
| `set_attributes_16` | Replace all attributes in range | Replace all attributes in range |
| `add_attribute_16` | Add or replace one key/value | Add or replace one key/value |
| `add_remove_attribute_cycle_16` | Add then remove a key | Add then remove a key |
| `replace_text_inherit_1` | Replace one byte with text, inheriting its map | Replace with one-byte attributed snapshot carrying the same map |
| `replace_attributed_1` | Replace one byte with attributed content | Replace one byte with attributed content |

Both implementations use persistent text/run trees, even though their mutable
wrappers expose in-place edit methods. This repository's generic map uses
`SortedVectorMap<&'static str, usize>`; textkit-rs wraps
`SortedVectorMap<AttributeKey, AttributeValue>` in its specialized
`TextAttributes` type. This aligns the underlying map structure while
retaining differences in key/value types and wrappers. Attribute-map
construction and cloning required by the respective call signatures are
included in edit timings.

Property count and range queries are semantically comparable but not
algorithmically identical: this crate uses configured cached summaries;
textkit-rs's public attributed-string interface enumerates matching maps for
these predicates. The report records both repositories' exact revisions.
Results are workload- and machine-specific.
