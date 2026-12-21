# attributed-string

A persistent UTF-8 attributed-string library for Rust.

Edits return new values without modifying the original. The crate provides
`BigString` for text and `AttributedString` for text with caller-defined
attributes and optional property indexing.

## Usage

Add the crate to your project:

```sh
cargo add attributed-string
```

### BigString

`BigString` supports byte, UTF-8, UTF-16, and UTF-32 offsets. Enable newline or
tab metrics with `On`:

```rust
use attributed_string::{BigString, ByteOffset, Off, On};

let text = BigString::<On, Off>::from_text("hello\n");
let edited = text.insert(ByteOffset(5), &BigString::from_text("!"));

assert_eq!(text.len_bytes(), 6);
assert_eq!(edited.newline_count(), 1);
assert_eq!(edited.byte_offset_of_newline(0), ByteOffset(6));
```

### Attributed strings

`AttributeMap` is implemented by the application. An attributed string can
produce immutable snapshots and mutable copies:

```rust
use attributed_string::{AttributeMap, AttributedString, ByteOffset, NoProperties, Off};
use std::collections::BTreeMap;

#[derive(Clone, Default, PartialEq)]
struct Attributes(BTreeMap<String, ()>);

impl AttributeMap for Attributes {
    type Key = String;
    type Value = ();

    fn new() -> Self { Self::default() }
    fn get(&self, key: &Self::Key) -> Option<&Self::Value> { self.0.get(key) }
    fn iter(&self) -> impl Iterator<Item = (&Self::Key, &Self::Value)> { self.0.iter() }
    fn insert(&mut self, key: Self::Key, value: Self::Value) { self.0.insert(key, value); }
    fn remove(&mut self, key: &Self::Key) { self.0.remove(key); }
}

let original = AttributedString::<Attributes, Off, Off, NoProperties, 0>::new(
    "Hello", Attributes::new(),
);
let mut edited = original.to_mutable();
edited.replace_text(ByteOffset(0)..ByteOffset(5), "Hi");
let snapshot = edited.to_immutable();

assert_eq!(original.text().len_bytes(), 5);
assert_eq!(snapshot.text().len_bytes(), 2);
```

The complete API, attribute-map contract, property tracking, range semantics,
and offset normalization are documented in the Rustdoc. Generate it from this
checkout with:

```sh
./scripts/generate-doc.sh
```

The generated documentation is written to
`target/doc/attributed_string/`. Consult the source in `src/` for implementation
details.

## Development

The minimum supported Rust version is 1.90.0 (edition 2024).

```sh
cargo +1.90 check
cargo +1.90 test
```

Package and downstream-consumer checks:

```sh
python3 -m unittest discover -s scripts/tests -p 'test_*.py'
python3 scripts/check_package.py
python3 scripts/check_fresh_consumer.py
```

Run these with Rust 1.90 active. See `scripts/` for additional tooling and
`benchmarks/` for optional source-checkout benchmarks.

Licensed under Apache-2.0.
