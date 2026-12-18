# attributed-string

An attributed string library for Rust, currently in development.

## BigString

`BigString` is a persistent byte sequence; edits return a new value and leave
the original unchanged. Typed offsets select byte, UTF-8, UTF-16, or UTF-32
coordinates. Newline and tab tracking are independently enabled using `On`:

```rust
use attributed_string::{BigString, ByteOffset, Off, On};

let text = BigString::<On, Off>::from_text("hello\n");
let edited = text.insert(ByteOffset(5), &BigString::from_text("!"));
assert_eq!(edited.newline_count(), 1);
assert_eq!(text.len_bytes(), 6);
assert_eq!(edited.chunks().flatten().copied().collect::<Vec<_>>(), b"hello!\n");
```

Byte edits may split UTF-8 sequences. Unicode lengths and conversions use
Rust's lossy UTF-8 decoding; joining fragments can restore a valid character.
Cross-unit conversions floor interior positions to the start of the decoded
character (including UTF-16 surrogate-pair interiors), while conversions
within the same unit retain the exact position. Ranges must be ordered and
in bounds; invalid ranges and length overflow panic.

Grapheme boundary queries require valid UTF-8 and an in-bounds UTF-8 character
boundary; these preconditions are not fully checked. They use extended
grapheme clusters from `unicode-segmentation` 1.13.3.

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
set is checked with Rust 1.90.
Its 128-byte inline chunks and Unicode bitmaps follow the reference's storage
design; the implementation is independent.

The current `gpui_sum_tree` cursor and iterator have a fixed 16-level stack.
Extremely deep trees created by repeated self-concatenation can exceed it and
panic during traversal; a logical length of 2^63 bytes reproduced this, but
is not necessarily the smallest affected size.
