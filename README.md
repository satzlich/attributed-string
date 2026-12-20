# attributed-string

An attributed string library for Rust, currently in development. Releases within
0.1.x maintain backward compatibility; breaking changes require a new minor
version.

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

The underlying metric and offset bounds are crate-private and cannot be named
in downstream generic code; use the provided policy and offset types.

Construction accepts valid UTF-8 text only. Text slicing and edit ranges use
`ByteOffset` and are not silently clipped. Slicing and text replacement require
character-aligned endpoints and panic otherwise. Use
`normalize_query_range`, `normalize_edit_range`, or `normalize_point` on a
`BigString` to convert typed offsets and explicitly clip to character
boundaries. Query ranges clip inward, edit ranges clip outward, and points
floor to the containing character's start; clipped byte endpoints are logged
at error level through `log`.

Range normalization first converts offsets to bytes. In particular, a UTF-16
offset inside a surrogate pair is floored during conversion before clipping.
Point normalization requires a position before the end of the text.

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

Attributed strings use a caller-provided `AttributeMap`; no standard-map
implementation is included. Maps must have stable contents and logical
equality independent of iteration order, and edits must preserve snapshots.
This example uses an enum for different attribute values, defines a tracked
property, then edits a mutable copy while retaining the original snapshot.
To run it, add `smol_str = "0.3.7"` and `sorted_vector_map = "0.2.1"` to your
dependencies:

```rust
use attributed_string::{AttributeMap, AttributedString, ByteOffset, Off, Property};
use smol_str::SmolStr;
use sorted_vector_map::SortedVectorMap;

#[derive(Clone, Debug, PartialEq)]
enum Value {
    FontSize(usize),
    Bold(bool),
}

#[derive(Clone, Default, PartialEq)]
struct Attributes(SortedVectorMap<SmolStr, Value>);

impl AttributeMap for Attributes {
    type Key = SmolStr;
    type Value = Value;

    fn new() -> Self { Self::default() }
    fn get(&self, key: &Self::Key) -> Option<&Self::Value> { self.0.get(key) }
    fn iter(&self) -> impl Iterator<Item = (&Self::Key, &Self::Value)> { self.0.iter() }
    fn insert(&mut self, key: Self::Key, value: Self::Value) {
        self.0.insert(key, value);
    }
    fn remove(&mut self, key: &Self::Key) { self.0.remove(key); }
}

struct Bold;
impl Property<Attributes> for Bold {
    const slot: usize = 0;
    fn matches(attributes: &Attributes) -> bool {
        attributes.get(&SmolStr::new("bold")) == Some(&Value::Bold(true))
    }
}

let mut attributes = Attributes::new();
attributes.insert(SmolStr::new("font"), Value::FontSize(12));
let original = AttributedString::<Attributes, Off, Off, (Bold,), 1>::new("Hi 🌍", attributes);
let mut edited = original.to_mutable();
let bold = SmolStr::new("bold");
edited.add_attribute(ByteOffset(3)..ByteOffset(7), bold.clone(), Value::Bold(true));
let snapshot = edited.to_immutable();

assert_eq!(original.property_run_count::<Bold>(), 0);
assert_eq!(snapshot.property_run_count::<Bold>(), 1);
assert_eq!(snapshot.attribute_at(&bold, ByteOffset(3)).0, Some(&Value::Bold(true)));
edited.replace_text(ByteOffset(0)..ByteOffset(2), "Hello");
assert_eq!(snapshot.text().string_in_range(ByteOffset(0)..ByteOffset(7)), "Hi 🌍");
assert_eq!(edited.text().string_in_range(ByteOffset(0)..ByteOffset(10)), "Hello 🌍");
```

By default, newline and tab tracking are `Off` and no properties are tracked.
The example selects one property using `(Bold,)` and a count of `1`. Built-in
property tuples support one to three matchers; each must use a distinct slot
within the configured count. Query only matchers in the configured property
set: the API checks slot bounds, but does not check membership or slot
uniqueness. Incorrect configuration can return incorrect property results.
Property counts measure matching complete-map runs, not necessarily maximal
adjacent regions with the same property value.

Immutable and mutable attributed-string queries and edits accept
`ByteOffset`/`Range<ByteOffset>` directly. Point queries and attribute-run
operations use exact byte coordinates. Substrings and text replacements
require character-aligned ranges; call the `BigString` normalization helpers
through `value.text()` when input coordinates may need conversion or clipping.

`is_grapheme_boundary`, `grapheme_boundary_before`, and
`grapheme_boundary_after` require an in-bounds UTF-8 character boundary; this
precondition is not fully checked. Use the character or grapheme boundary
helpers to normalize uncertain byte offsets:

```rust
use attributed_string::{BigString, ByteOffset, Off};

let text = BigString::<Off, Off>::from_text("a\u{0301}😀b");
let offset = ByteOffset(2);
assert!(!text.is_char_boundary(offset));
let boundary = text.floor_char_boundary(offset);
assert_eq!(boundary, ByteOffset(1));
assert!(!text.is_grapheme_boundary(boundary.0));
assert_eq!(text.floor_grapheme_boundary(offset), ByteOffset(0));
assert_eq!(text.ceil_grapheme_boundary(offset), ByteOffset(3));
```

`is_char_boundary`, `floor_char_boundary`, and `ceil_char_boundary` accept the
end position and panic beyond it. These methods find character boundaries, not
necessarily grapheme boundaries. `floor_grapheme_boundary` and
`ceil_grapheme_boundary` also accept any in-bounds byte offset and the end
position, and panic beyond it.

Grapheme queries use extended grapheme clusters from `unicode-segmentation`
1.13.3 or a compatible 1.x release. Results can change when the resolved
dependency's Unicode data changes.

## Development

The minimum supported Rust version is 1.90.0 (edition 2024). Run:

```sh
cargo +1.90 check
cargo +1.90 test
```

From a source checkout, check the package inventory and a fresh downstream
consumer with:

```sh
python3 -m unittest discover -s scripts/tests -p 'test_*.py'
python3 scripts/check_package.py
python3 scripts/check_fresh_consumer.py
```

Run these with Rust 1.90 active to check the minimum supported version. The
consumer resolves dependencies independently; it does not use this repository's
lockfile. The inventory check permits tracked Rust source and test files plus
the required package metadata; additional package assets need explicit review.

The source checkout also contains an optional Zed Rope comparison under
`benchmarks/`; benchmarks are not included in the published crate.

To measure internal `AttributeRuns` operations separately, run:

```sh
cargo +1.90 test --release attribute_runs_performance -- --ignored --nocapture
```

The output reports seven samples and their median in nanoseconds per operation
for fragmented runs with no, sparse, and dense property matches. The fixture
uses small `BTreeMap` attribute maps; results are workload- and machine-specific.

Generate public documentation with `./scripts/generate-doc.sh`, or include
private items with `cargo doc --no-deps --document-private-items`. The output
is in `target/doc/attributed_string/`.

The crate is licensed under Apache-2.0. The BigString design was informed by
studying a private attributed-string implementation; no source from it was
copied or adapted. Its 128-byte inline chunks and Unicode bitmaps follow that
implementation's storage design.

The internal text tree uses `gpui_sum_tree` 0.3.0 (Apache-2.0). Its
published manifest does not declare an MSRV; this crate's locked dependency
set is checked with Rust 1.90.

The current `gpui_sum_tree` cursor and iterator have a fixed 16-level stack.
Extremely deep trees created by repeated self-concatenation can exceed it and
panic during traversal; a logical length of 2^63 bytes reproduced this, but
is not necessarily the smallest affected size.
