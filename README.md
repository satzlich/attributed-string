# attributed-string

A persistent UTF-8 attributed-string library for Rust.

Edits return new values without modifying the original. The crate provides
`BigString` for text and `AttributedString` for text with caller-defined
attributes and optional property indexing.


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
