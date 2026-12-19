# attributed-string

An attributed string library for Rust, currently in development.

## BigString

`BigString` is persistent UTF-8 text; edits return a new value and leave
the original unchanged. Typed offsets select byte, UTF-8, UTF-16, or UTF-32
coordinates. Newline and tab tracking are independently enabled using `On`:

```rust
use attributed_string::{BigString, ByteOffset, Off, On, Point};

let text = BigString::<On, Off>::from_text("hello\n");
let edited = text.insert(ByteOffset(5), &BigString::from_text("!"));
assert_eq!(edited.newline_count(), 1);
assert_eq!(edited.point_to_offset(Point { row: 0, column: 5 }), ByteOffset(5));
assert_eq!(text.len_bytes(), 6);
assert_eq!(edited.chunks().flatten().copied().collect::<Vec<_>>(), b"hello!\n");
```

Construction accepts valid UTF-8 text only. Byte ranges inside a character
are clipped inward for substrings and outward for edits, like Zed Rope. An
empty edit range inside a character therefore replaces or deletes the entire
character. Clipped endpoints are logged at error level through `log`.
Cross-unit conversions floor interior positions to the start of
the character (including UTF-16 surrogate-pair interiors), while conversions
within the same unit retain the exact position. Ranges must be ordered and in
bounds; invalid ranges and length overflow panic.

Byte access, character-boundary checks, range iterators, and prefix/suffix
matching are available without tracking. Text range queries clip and log
interior byte endpoints inward; byte iterators preserve exact byte ranges.
With newline tracking, zero-based `Point` and `PointUtf16` conversions use
byte and UTF-16 columns respectively, and newline occurrences can be selected
by index. Lines end before U+000A, a trailing newline creates an empty final
line, and out-of-bounds points panic. Tab occurrence selection requires tab
tracking.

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
