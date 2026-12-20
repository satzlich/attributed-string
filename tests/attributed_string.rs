use std::collections::BTreeMap;

use attributed_string::{
    AttributeMap, AttributedString, ByteOffset, On, Property, Utf8Offset, Utf16Offset, Utf32Offset,
};

#[derive(Clone, Debug, Default, PartialEq)]
struct Map(BTreeMap<&'static str, usize>);

impl AttributeMap for Map {
    type Key = &'static str;
    type Value = usize;

    fn new() -> Self {
        Self::default()
    }

    fn get(&self, key: &Self::Key) -> Option<&Self::Value> {
        self.0.get(key)
    }

    fn iter(&self) -> impl Iterator<Item = (&Self::Key, &Self::Value)> {
        self.0.iter()
    }

    fn insert(&mut self, key: Self::Key, value: Self::Value) {
        self.0.insert(key, value);
    }

    fn remove(&mut self, key: &Self::Key) {
        self.0.remove(key);
    }
}

struct HasFont;

impl Property<Map> for HasFont {
    const slot: usize = 0;

    fn matches(attributes: &Map) -> bool {
        attributes.get(&"font").is_some()
    }
}

fn text(value: &AttributedString<Map>) -> String {
    value
        .text()
        .chunks()
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect()
}

#[test]
fn immutable_attributed_string_constructs_and_slices_paired_text() {
    let mut attributes = Map::new();
    attributes.insert("font", 3);
    let value = AttributedString::<Map>::new("a😀b", attributes);

    assert_eq!(value.len_bytes(), 6);
    assert_eq!(value.len_utf16(), 4);
    assert_eq!(value.len_chars(), 3);
    assert!(!value.is_empty());
    assert_eq!(text(&value), "a😀b");
    assert_eq!(
        value.convert_offset::<_, ByteOffset>(Utf16Offset(2)),
        ByteOffset(1)
    );
    assert_eq!(
        value.convert_offset::<_, ByteOffset>(Utf32Offset(2)),
        ByteOffset(5)
    );
    assert_eq!(
        value.convert_offset::<_, ByteOffset>(Utf8Offset(2)),
        ByteOffset(2)
    );
    assert_eq!(
        value.convert_offset::<_, ByteOffset>(ByteOffset(2)),
        ByteOffset(2)
    );
    assert_eq!(
        value.convert_range::<_, Utf32Offset>(Utf8Offset(1)..Utf8Offset(5)),
        Utf32Offset(1)..Utf32Offset(2)
    );

    let emoji = value.substring(ByteOffset(1)..ByteOffset(5));
    assert_eq!(text(&emoji), "😀");
    assert_eq!(emoji.len_bytes(), 4);
    assert_eq!(emoji.len_utf16(), 2);
    assert_eq!(emoji.len_chars(), 1);

    let empty = value.substring(ByteOffset(2)..ByteOffset(3));
    assert!(empty.is_empty());
    assert_eq!(empty.len_bytes(), 0);
    assert_eq!(value.len_bytes(), 6);
}

#[test]
fn immutable_attributed_string_empty_and_invalid_ranges() {
    let empty = AttributedString::<Map>::new("", Map::new());
    assert!(empty.is_empty());
    assert_eq!(empty.len_bytes(), 0);
    assert!(empty.substring(ByteOffset(0)..ByteOffset(0)).is_empty());

    let value = AttributedString::<Map>::new("text", Map::new());
    assert!(std::panic::catch_unwind(|| value.substring(ByteOffset(3)..ByteOffset(2))).is_err());
    assert!(std::panic::catch_unwind(|| value.substring(ByteOffset(0)..ByteOffset(5))).is_err());
}

#[test]
fn immutable_attributed_string_retains_metric_and_property_configuration() {
    type Configured = AttributedString<Map, On, On, (HasFont,), 1>;

    let mut attributes = Map::new();
    attributes.insert("font", 3);
    let value = Configured::new("\n\t", attributes);
    assert_eq!(value.text().newline_count(), 1);
    assert_eq!(value.text().tab_count(), 1);

    let snapshot = value.clone();
    let empty = value.substring(ByteOffset(1)..ByteOffset(1));
    let snapshot_text: String = snapshot
        .text()
        .chunks()
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect();
    assert_eq!(snapshot_text, "\n\t");
    assert!(empty.is_empty());
    assert_eq!(empty.text().newline_count(), 0);
    assert_eq!(empty.text().tab_count(), 0);
}

#[test]
fn immutable_attributed_string_exposes_borrowed_attribute_reads() {
    let mut attributes = Map::new();
    attributes.insert("font", 3);
    let value = AttributedString::<Map>::new("a😀b", attributes);

    let (map, range) = value.attributes_at(ByteOffset(2));
    assert_eq!(map.get(&"font"), Some(&3));
    assert_eq!(range, ByteOffset(0)..ByteOffset(6));

    let (font, font_range) = value.attribute_at(&"font", Utf16Offset(2));
    assert_eq!(font, Some(&3));
    assert_eq!(font_range, ByteOffset(0)..ByteOffset(6));

    let (missing, missing_range) = value.attribute_at(&"link", ByteOffset(2));
    assert_eq!(missing, None);
    assert_eq!(missing_range, ByteOffset(0)..ByteOffset(6));

    let all_runs: Vec<_> = value.runs(ByteOffset(0)..ByteOffset(6)).collect();
    assert_eq!(all_runs.len(), 1);
    assert_eq!(all_runs[0].0, ByteOffset(0)..ByteOffset(6));
    assert_eq!(all_runs[0].1.get(&"font"), Some(&3));
    assert!(value.runs(ByteOffset(2)..ByteOffset(3)).next().is_none());

    assert!(std::panic::catch_unwind(|| value.attributes_at(ByteOffset(6))).is_err());
    assert!(std::panic::catch_unwind(|| value.attribute_at(&"font", ByteOffset(6))).is_err());
}
