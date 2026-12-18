# attributed-string

An attributed string library for Rust, currently in development.

## Development

The initial baseline uses Rust 1.90.0 (edition 2024). Run:

```sh
cargo +1.90 check
cargo +1.90 test
```

Generate documentation for this crate, including private items, with
`./scripts/generate-doc.sh`. The output is in `target/doc/attributed_string/`.

The crate is licensed under Apache-2.0. The BigString design references
`textkit-rs` revision `b7831616de52a0f56eccdde4146173c211f73b4d` for
behavioral study; its implementation has not been copied. Source rights and
any required attribution must be resolved before adapting code from it.
The internal text tree uses `gpui_sum_tree` 0.3.0 (Apache-2.0). Its
published manifest does not declare an MSRV; this crate's locked dependency
set is checked with Rust 1.90. Unicode segmentation is not selected yet.
Its 128-byte inline chunks and Unicode bitmaps follow the reference's storage
design; the implementation is independent.

The private text tree can independently track U+000A and U+0009 counts and
per-chunk bitmaps through static markers. Grapheme tracking and the public
API are not yet implemented.

BigString preserves arbitrary bytes, including incomplete UTF-8 produced by
byte edits. Unicode lengths and conversions use Rust's lossy UTF-8 decoding;
joining fragments can restore a valid character. Byte ranges may split
characters. Cross-unit conversions floor interior positions to the start of
the decoded character (including UTF-16 surrogate-pair interiors), while
conversions within the same unit retain the exact position. Callers must
provide ordered, in-bounds ranges; debug builds assert those preconditions.
Length overflow always panics.

The current `gpui_sum_tree` cursor and iterator have a fixed 16-level stack.
Extremely deep trees created by repeated self-concatenation can exceed it and
panic during traversal; a logical length of 2^63 bytes reproduced this, but
is not necessarily the smallest affected size.
