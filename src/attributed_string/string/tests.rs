use std::collections::BTreeMap;

use super::AttributedString;
use crate::{
    AttributeMap, BigString, ByteOffset, MutableAttributedString, Off, Property, Utf16Offset,
    attribute_runs::runs::AttributeRuns,
};

#[derive(Clone, Debug, Default, PartialEq)]
struct TestMap(BTreeMap<&'static str, usize>);

impl AttributeMap for TestMap {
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

impl Property<TestMap> for HasFont {
    const slot: usize = 0;

    fn matches(attributes: &TestMap) -> bool {
        attributes.get(&"font").is_some()
    }
}

fn map(entries: &[(&'static str, usize)]) -> TestMap {
    let mut result = TestMap::new();
    for &(key, value) in entries {
        result.insert(key, value);
    }
    result
}

fn attributed_fixture() -> AttributedString<TestMap> {
    let runs = AttributeRuns::new_uniform(6, map(&[("link", 7), ("font", 10)]))
        .set_attributes(
            ByteOffset(1)..ByteOffset(5),
            map(&[("link", 7), ("font", 20)]),
        )
        .set_attributes(ByteOffset(5)..ByteOffset(6), map(&[("font", 20)]));
    AttributedString {
        text: BigString::from_text("a😀b"),
        runs,
    }
}

fn text(value: &AttributedString<TestMap>) -> String {
    value
        .text
        .chunks()
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect()
}

#[test]
fn substring_keeps_text_and_run_byte_lengths_in_sync() {
    let value = AttributedString::<TestMap>::new("a😀b", TestMap::new());

    for (range, expected_text) in [
        (ByteOffset(0)..ByteOffset(4), "a"),
        (ByteOffset(2)..ByteOffset(6), "b"),
        (ByteOffset(2)..ByteOffset(3), ""),
    ] {
        let range = value.text.normalize_query_range(range);
        let substring = value.substring(range);
        assert_eq!(text(&substring), expected_text);
        assert_eq!(substring.text.len_bytes(), substring.runs.len_bytes());
        assert_eq!(substring.runs.len_bytes(), expected_text.len());
    }
}

#[test]
fn attributes_queries_use_byte_offsets_and_coalesce_across_canonical_runs() {
    let value = attributed_fixture();

    let (attributes, range) = value.attributes_at(ByteOffset(2));
    assert_eq!(attributes, &map(&[("link", 7), ("font", 20)]));
    assert_eq!(range, ByteOffset(1)..ByteOffset(5));

    let (link, link_range) = value.attribute_at(&"link", ByteOffset(2));
    assert_eq!(link, Some(&7));
    assert_eq!(link_range, ByteOffset(0)..ByteOffset(5));

    let position = value.text.normalize_point(Utf16Offset(2));
    let (missing, missing_range) = value.attribute_at(&"missing", position);
    assert_eq!(missing, None);
    assert_eq!(missing_range, ByteOffset(0)..ByteOffset(6));

    let runs: Vec<_> = value.runs(ByteOffset(1)..ByteOffset(6)).collect();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].0, ByteOffset(1)..ByteOffset(5));
    assert_eq!(runs[0].1, &map(&[("link", 7), ("font", 20)]));
    assert_eq!(runs[1].0, ByteOffset(5)..ByteOffset(6));
    assert_eq!(runs[1].1, &map(&[("font", 20)]));

    let runs: Vec<_> = value.runs(ByteOffset(2)..ByteOffset(6)).collect();
    assert_eq!(runs.len(), 2);
    assert_eq!(runs[0].0, ByteOffset(2)..ByteOffset(5));
    assert_eq!(runs[1].0, ByteOffset(5)..ByteOffset(6));
    assert_eq!(
        value.runs(ByteOffset(2)..ByteOffset(3)).next().unwrap().0,
        ByteOffset(2)..ByteOffset(3)
    );
}

#[test]
fn attribute_queries_reject_out_of_bounds_points_and_run_ranges() {
    let value = attributed_fixture();
    assert!(std::panic::catch_unwind(|| value.attributes_at(ByteOffset(6))).is_err());
    assert!(std::panic::catch_unwind(|| value.attribute_at(&"font", ByteOffset(6))).is_err());
    assert!(std::panic::catch_unwind(|| value.runs(ByteOffset(4)..ByteOffset(3))).is_err());
    assert!(std::panic::catch_unwind(|| value.runs(ByteOffset(0)..ByteOffset(7))).is_err());

    let empty = AttributedString::<TestMap>::new("", TestMap::new());
    assert!(empty.runs(ByteOffset(0)..ByteOffset(0)).next().is_none());
    assert!(std::panic::catch_unwind(|| empty.attributes_at(ByteOffset(0))).is_err());
}

#[test]
fn mutable_attribute_edits_use_exact_byte_ranges_and_preserve_tree_invariants() {
    let mut value = MutableAttributedString::<TestMap>::new("a😀b", TestMap::new());
    value.add_attribute(ByteOffset(2)..ByteOffset(3), "mark", 1);
    value.add_attributes(ByteOffset(0)..ByteOffset(1), &map(&[("font", 3)]));
    value.remove_attribute(ByteOffset(1)..ByteOffset(5), &"missing");
    value.set_attributes(ByteOffset(5)..ByteOffset(6), map(&[("font", 4)]));

    let snapshot = value.to_immutable();
    assert_eq!(snapshot.text.len_bytes(), snapshot.runs.len_bytes());
    assert_eq!(snapshot.attributes_at(ByteOffset(1)).0.get(&"mark"), None);
    assert_eq!(
        snapshot.attributes_at(ByteOffset(2)).0.get(&"mark"),
        Some(&1)
    );
    let runs: Vec<_> = snapshot.runs(ByteOffset(0)..ByteOffset(6)).collect();
    assert_eq!(
        runs.iter()
            .map(|(range, _)| range.clone())
            .collect::<Vec<_>>(),
        [
            ByteOffset(0)..ByteOffset(1),
            ByteOffset(1)..ByteOffset(2),
            ByteOffset(2)..ByteOffset(3),
            ByteOffset(3)..ByteOffset(5),
            ByteOffset(5)..ByteOffset(6),
        ]
    );
}

#[test]
fn text_substrings_require_character_aligned_byte_ranges() {
    let value = AttributedString::<TestMap>::new("a😀b", TestMap::new());
    assert!(
        std::panic::catch_unwind(|| { value.substring(ByteOffset(2)..ByteOffset(3)) }).is_err()
    );
}

#[test]
fn attributed_replacement_retains_the_configured_property_summaries() {
    type Configured = MutableAttributedString<TestMap, Off, Off, (HasFont,), 1>;

    let mut source = Configured::new("xy", map(&[("font", 3)]));
    source.set_attributes(ByteOffset(1)..ByteOffset(2), map(&[("link", 7)]));
    let replacement = source.to_immutable();
    let mut destination = Configured::new("a", map(&[("link", 9)]));

    destination.replace_attributed(ByteOffset(0)..ByteOffset(1), &replacement);
    let snapshot = destination.to_immutable();
    assert_eq!(snapshot.runs.property_run_count::<HasFont>(), 1);
    assert_eq!(snapshot.text.len_bytes(), snapshot.runs.len_bytes());

    let mut empty = Configured::new("", map(&[("font", 3)]));
    let empty_source = Configured::new("", TestMap::new()).to_immutable();
    empty.replace_attributed(ByteOffset(0)..ByteOffset(0), &empty_source);
    assert_eq!(empty.to_immutable().runs.property_run_count::<HasFont>(), 0);
}
