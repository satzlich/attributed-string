use std::collections::BTreeMap;

use super::AttributedString;
use crate::{AttributeMap, ByteOffset};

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
        let substring = value.substring(range);
        assert_eq!(text(&substring), expected_text);
        assert_eq!(substring.text.len_bytes(), substring.runs.len_bytes());
        assert_eq!(substring.runs.len_bytes(), expected_text.len());
    }
}
