# attributed-string

An attributed string library for Rust, currently in development.

## BigString

`BigString` is persistent UTF-8 text; edits return a new value and leave
the original unchanged. Typed offsets select byte, UTF-8, UTF-16, or UTF-32
coordinates. Newline and tab tracking are independently enabled using `On`:

```rust
use attributed_string::{BigString, ByteOffset, Off, On};

let text = BigString::<On, Off>::from_text("hello\n");
let edited = text.insert(ByteOffset(5), &BigString::from_text("!"));
assert_eq!(edited.newline_count(), 1);
assert_eq!(edited.byte_offset_of_newline(0), ByteOffset(6));
assert_eq!(text.len_bytes(), 6);
assert_eq!(edited.chunks().flatten().copied().collect::<Vec<_>>(), b"hello!\n");
```

Construction accepts valid UTF-8 text only. Range-taking text APIs use
`ByteOffset`; they do not silently clip ranges. Slicing and text replacement
require character-aligned endpoints and panic otherwise. Use
`normalize_query_range`, `normalize_edit_range`, or `normalize_point` on a
`BigString` to convert typed offsets and explicitly clip to character
boundaries. Query ranges clip inward, edit ranges clip outward, and points
floor to the containing character's start; clipped byte endpoints are logged
at error level through `log`.

Byte and attribute-map queries/edits use exact byte offsets. Attribute ranges
may therefore split a UTF-8 character; use `normalize_edit_range` when
character-aligned attribute ranges are desired. Cross-unit conversions floor
interior positions to the character start (including UTF-16 surrogate-pair
interiors), while same-unit conversions retain the exact position. Ranges
must be ordered and in bounds; invalid ranges and length overflow panic.

Byte access, character-boundary checks, range iterators, and prefix/suffix
matching are available without tracking. Text range iterators require
character-aligned byte ranges; byte iterators preserve exact byte ranges.
With newline tracking, newline occurrences can be selected by index. Lines
end before U+000A, and a trailing newline creates an empty final line. Tab
occurrence selection requires tab tracking.

Newline and tab query methods remain available only when their corresponding
policy is `On`.

## Attributed strings

Immutable and mutable attributed-string queries and edits accept
`ByteOffset`/`Range<ByteOffset>` directly. Point queries and attribute-run
operations use exact byte coordinates. Substrings and text replacements
require character-aligned ranges; call the `BigString` normalization helpers
through `value.text()` when input coordinates may need conversion or clipping.

Grapheme boundary queries require an in-bounds UTF-8 character boundary;
this precondition is not fully checked. They use extended
grapheme clusters from `unicode-segmentation` 1.13.3.

## Development

The initial baseline uses Rust 1.90.0 (edition 2024). Run:

```sh
cargo +1.90 check
cargo +1.90 test
```

For the optional Zed Rope comparison, see the
[benchmark harness](benchmarks/rope-comparison/README.md).

To measure internal `AttributeRuns` operations separately, run:

```sh
cargo +1.90 test --release attribute_runs_performance -- --ignored --nocapture
```

The output reports seven samples and their median in nanoseconds per operation
for fragmented runs with no, sparse, and dense property matches. The fixture
uses small `BTreeMap` attribute maps; results are workload- and machine-specific.

Generate documentation for this crate, including private items, with
`./scripts/generate-doc.sh`. The output is in `target/doc/attributed_string/`.

The crate is licensed under Apache-2.0. The BigString design references
`textkit-rs` revision `b7831616de52a0f56eccdde4146173c211f73b4d` for
behavioral study; its implementation has not been copied. Source rights and
any required attribution must be resolved before adapting code from it.
The internal text tree uses `gpui_sum_tree` 0.3.0 (Apache-2.0). Its
published manifest does not declare an MSRV; this crate's locked dependency
set is checked with Rust 1.90.
Its 128-byte inline chunks and Unicode bitmaps follow the reference's storage
design; the implementation is independent.

The current `gpui_sum_tree` cursor and iterator have a fixed 16-level stack.
Extremely deep trees created by repeated self-concatenation can exceed it and
panic during traversal; a logical length of 2^63 bytes reproduced this, but
is not necessarily the smallest affected size.
