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
    fn insert(&mut self, key: Self::Key, value: Self::Value) { self.0.insert(key, value); }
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
let original = AttributedString::<Attributes, Off, Off, (Bold,), 1>::new(
    "Hi 🌍",
    attributes,
);
let mut edited = original.to_mutable();
edited.add_attribute(
    ByteOffset(3)..ByteOffset(7),
    SmolStr::new("bold"),
    Value::Bold(true),
);
let snapshot = edited.to_immutable();

assert_eq!(original.property_run_count::<Bold>(), 0);
assert_eq!(snapshot.property_run_count::<Bold>(), 1);
```
