use std::collections::BTreeMap;

use attributed_string::{
    AttributeMap, AttributedString, ByteOffset, MutableAttributedString, On, Property, Utf8Offset,
    Utf16Offset, Utf32Offset,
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

fn map(entries: &[(&'static str, usize)]) -> Map {
    let mut result = Map::new();
    for &(key, value) in entries {
        result.insert(key, value);
    }
    result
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

    let query_range = value
        .text()
        .normalize_query_range(ByteOffset(2)..ByteOffset(3));
    let empty = value.substring(query_range);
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

    let mut mutable = value.to_mutable();
    mutable.add_attribute(ByteOffset(0)..ByteOffset(1), "size", 12);
    let converted = mutable.to_immutable();
    assert_eq!(converted.text().newline_count(), 1);
    assert_eq!(converted.text().tab_count(), 1);

    let mut metrics =
        MutableAttributedString::<Map, On, On, (HasFont,), 1>::new("x", map(&[("font", 3)]));
    let before_edit = metrics.to_immutable();
    metrics.replace_text(ByteOffset(1)..ByteOffset(1), "\n\t");
    assert_eq!(metrics.text().newline_count(), 1);
    assert_eq!(metrics.text().tab_count(), 1);
    assert_eq!(before_edit.text().newline_count(), 0);
    assert_eq!(before_edit.text().tab_count(), 0);
}

#[test]
fn immutable_attributed_string_exposes_borrowed_attribute_reads() {
    let mut attributes = Map::new();
    attributes.insert("font", 3);
    let value = AttributedString::<Map>::new("a😀b", attributes);

    let (map, range) = value.attributes_at(ByteOffset(2));
    assert_eq!(map.get(&"font"), Some(&3));
    assert_eq!(range, ByteOffset(0)..ByteOffset(6));

    let position = value.text().normalize_point(Utf16Offset(2));
    let (font, font_range) = value.attribute_at(&"font", position);
    assert_eq!(font, Some(&3));
    assert_eq!(font_range, ByteOffset(0)..ByteOffset(6));

    let (missing, missing_range) = value.attribute_at(&"link", ByteOffset(2));
    assert_eq!(missing, None);
    assert_eq!(missing_range, ByteOffset(0)..ByteOffset(6));

    let all_runs: Vec<_> = value.runs(ByteOffset(0)..ByteOffset(6)).collect();
    assert_eq!(all_runs.len(), 1);
    assert_eq!(all_runs[0].0, ByteOffset(0)..ByteOffset(6));
    assert_eq!(all_runs[0].1.get(&"font"), Some(&3));
    assert_eq!(
        value.runs(ByteOffset(2)..ByteOffset(3)).next().unwrap().0,
        ByteOffset(2)..ByteOffset(3)
    );

    assert!(std::panic::catch_unwind(|| value.attributes_at(ByteOffset(6))).is_err());
    assert!(std::panic::catch_unwind(|| value.attribute_at(&"font", ByteOffset(6))).is_err());
}

#[test]
fn property_queries_forward_to_tracked_runs() {
    type Configured = AttributedString<Map, On, On, (HasFont,), 1>;

    let mut value = MutableAttributedString::<Map, On, On, (HasFont,), 1>::new("a😀b", Map::new());
    value.set_attributes(ByteOffset(1)..ByteOffset(5), map(&[("font", 10)]));
    value.set_attributes(ByteOffset(5)..ByteOffset(6), map(&[("font", 1)]));

    let snapshot: Configured = value.to_immutable();
    assert_eq!(value.property_run_count::<HasFont>(), 2);
    assert_eq!(
        value.property_run_count_in::<HasFont>(ByteOffset(5)..ByteOffset(6)),
        1
    );
    assert_eq!(
        value.property_run_at::<HasFont>(ByteOffset(5)),
        Some((&map(&[("font", 1)]), ByteOffset(5)..ByteOffset(6)))
    );
    assert_eq!(
        value
            .property_runs::<HasFont>(ByteOffset(0)..ByteOffset(6))
            .map(|(range, _)| range)
            .collect::<Vec<_>>(),
        [ByteOffset(1)..ByteOffset(5), ByteOffset(5)..ByteOffset(6)]
    );
    assert_eq!(snapshot.property_run_count::<HasFont>(), 2);
    assert_eq!(
        snapshot.property_run_count_in::<HasFont>(ByteOffset(1)..ByteOffset(5)),
        1
    );
    assert_eq!(
        snapshot
            .property_runs::<HasFont>(ByteOffset(1)..ByteOffset(5))
            .map(|(range, _)| range)
            .collect::<Vec<_>>(),
        [ByteOffset(1)..ByteOffset(5)]
    );
    assert_eq!(
        snapshot.property_run_at::<HasFont>(ByteOffset(2)),
        Some((&map(&[("font", 10)]), ByteOffset(1)..ByteOffset(5)))
    );
    assert!(snapshot.property_run_at::<HasFont>(ByteOffset(0)).is_none());

    let range = snapshot
        .text()
        .normalize_query_range(Utf16Offset(1)..Utf16Offset(3));
    let emoji = snapshot.substring(range);
    assert_eq!(emoji.property_run_count::<HasFont>(), 1);
    assert_eq!(
        emoji
            .property_runs::<HasFont>(ByteOffset(0)..ByteOffset(4))
            .map(|(range, _)| range)
            .collect::<Vec<_>>(),
        [ByteOffset(0)..ByteOffset(4)]
    );

    value.set_attributes(ByteOffset(1)..ByteOffset(5), map(&[("font", 1)]));
    assert_eq!(value.property_run_count::<HasFont>(), 1);
    assert_eq!(snapshot.property_run_count::<HasFont>(), 2);
}

#[test]
fn mutable_attributed_string_forwards_reads_and_preserves_snapshots() {
    let source = AttributedString::<Map>::new("a😀b", map(&[("font", 1)]));
    let mut edited = source.to_mutable();
    let initial = edited.to_immutable();

    assert_eq!(edited.text().len_bytes(), 6);
    assert_eq!(edited.len_utf16(), 4);
    assert_eq!(edited.len_chars(), 3);
    assert_eq!(
        edited.convert_offset::<_, ByteOffset>(Utf16Offset(2)),
        ByteOffset(1)
    );
    assert_eq!(
        edited.convert_range::<_, Utf32Offset>(Utf8Offset(1)..Utf8Offset(5)),
        Utf32Offset(1)..Utf32Offset(2)
    );
    assert_eq!(text(&edited.substring(ByteOffset(1)..ByteOffset(5))), "😀");
    let (attributes, range) = edited.attributes_at(ByteOffset(2));
    assert_eq!(attributes.get(&"font"), Some(&1));
    assert_eq!(range, ByteOffset(0)..ByteOffset(6));
    assert_eq!(
        edited
            .runs(ByteOffset(0)..ByteOffset(6))
            .map(|(range, _)| range)
            .collect::<Vec<_>>(),
        [ByteOffset(0)..ByteOffset(6)]
    );

    edited.add_attributes(ByteOffset(2)..ByteOffset(3), &map(&[("link", 7)]));
    let with_link = edited.to_immutable();
    edited.add_attribute(ByteOffset(1)..ByteOffset(5), "font", 9);
    let (link, link_range) = edited.attribute_at(&"link", ByteOffset(2));
    assert_eq!(link, Some(&7));
    assert_eq!(link_range, ByteOffset(2)..ByteOffset(3));

    edited.remove_attribute(ByteOffset(1)..ByteOffset(5), &"link");
    let (removed, _) = edited.attribute_at(&"link", ByteOffset(2));
    assert_eq!(removed, None);
    assert_eq!(with_link.attribute_at(&"link", ByteOffset(2)).0, Some(&7));

    edited.set_attributes(ByteOffset(5)..ByteOffset(6), map(&[("font", 3)]));
    let (last_map, last_range) = edited.attributes_at(ByteOffset(5));
    assert_eq!(last_map.get(&"font"), Some(&3));
    assert_eq!(last_range, ByteOffset(5)..ByteOffset(6));

    edited.set_attributes(ByteOffset(1)..ByteOffset(5), Map::new());
    let (cleared, cleared_range) = edited.attributes_at(ByteOffset(2));
    assert_eq!(cleared.get(&"font"), None);
    assert_eq!(cleared_range, ByteOffset(1)..ByteOffset(5));

    assert_eq!(text(&source), "a😀b");
    assert_eq!(source.attributes_at(ByteOffset(2)).0.get(&"font"), Some(&1));
    assert_eq!(
        initial.attributes_at(ByteOffset(2)).0.get(&"font"),
        Some(&1)
    );
    assert_eq!(text(&edited.to_immutable()), "a😀b");
}

#[test]
fn mutable_attribute_edits_use_exact_byte_ranges_and_reject_invalid_ranges() {
    let empty = MutableAttributedString::<Map>::new("", Map::new());
    assert!(empty.is_empty());
    assert!(empty.runs(ByteOffset(0)..ByteOffset(0)).next().is_none());

    let mut edited = MutableAttributedString::<Map>::new("a😀b", Map::new());
    edited.add_attribute(ByteOffset(2)..ByteOffset(3), "marked", 1);
    edited.set_attributes(ByteOffset(1)..ByteOffset(1), map(&[("font", 3)]));

    assert_eq!(
        edited.attributes_at(ByteOffset(1)).1,
        ByteOffset(0)..ByteOffset(2)
    );
    assert_eq!(
        edited.attributes_at(ByteOffset(2)).0.get(&"marked"),
        Some(&1)
    );
    assert_eq!(
        edited.attributes_at(ByteOffset(5)).1,
        ByteOffset(3)..ByteOffset(6)
    );

    let before_failure = edited.to_immutable();
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            edited.set_attributes(ByteOffset(0)..ByteOffset(7), Map::new())
        }))
        .is_err()
    );
    assert_eq!(
        edited
            .to_immutable()
            .runs(ByteOffset(0)..ByteOffset(6))
            .count(),
        before_failure.runs(ByteOffset(0)..ByteOffset(6)).count()
    );
    assert_eq!(
        edited.attributes_at(ByteOffset(2)).0.get(&"marked"),
        Some(&1)
    );

    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            edited.replace_text(ByteOffset(0)..ByteOffset(7), "replacement")
        }))
        .is_err()
    );
    assert_eq!(text(&edited.to_immutable()), "a😀b");
}

#[test]
fn replace_text_inherits_effective_range_attributes_and_keeps_old_snapshots() {
    let mut edited = MutableAttributedString::<Map>::new("ab😀cd", Map::new());
    edited.set_attributes(ByteOffset(0)..ByteOffset(2), map(&[("color", 1)]));
    edited.set_attributes(ByteOffset(2)..ByteOffset(6), map(&[("color", 2)]));
    edited.set_attributes(ByteOffset(6)..ByteOffset(8), map(&[("color", 3)]));
    let original = edited.to_immutable();

    let range = edited
        .text()
        .normalize_edit_range(ByteOffset(3)..ByteOffset(4));
    edited.replace_text(range, "X");
    let replaced = edited.to_immutable();
    assert_eq!(text(&replaced), "abXcd");
    assert_eq!(
        replaced.attributes_at(ByteOffset(2)).0.get(&"color"),
        Some(&2)
    );
    assert_eq!(
        replaced.attributes_at(ByteOffset(2)).1,
        ByteOffset(2)..ByteOffset(3)
    );
    assert_eq!(text(&original), "ab😀cd");

    let range = edited
        .text()
        .normalize_edit_range(ByteOffset(1)..ByteOffset(4));
    edited.replace_text(range, "Q");
    assert_eq!(text(&edited.to_immutable()), "aQd");
    assert_eq!(
        edited.attributes_at(ByteOffset(1)).0.get(&"color"),
        Some(&1)
    );
    assert_eq!(
        edited.attributes_at(ByteOffset(2)).0.get(&"color"),
        Some(&3)
    );
    assert_eq!(text(&replaced), "abXcd");
}

#[test]
fn replace_text_insertion_inherits_the_adjacent_map() {
    let mut source = MutableAttributedString::<Map>::new("ab", Map::new());
    source.set_attributes(ByteOffset(0)..ByteOffset(1), map(&[("color", 1)]));
    source.set_attributes(ByteOffset(1)..ByteOffset(2), map(&[("color", 2)]));
    let source = source.to_immutable();

    let mut empty_replacement = source.to_mutable();
    empty_replacement.replace_text(ByteOffset(1)..ByteOffset(1), "");
    assert_eq!(text(&empty_replacement.to_immutable()), "ab");

    let mut at_start = source.to_mutable();
    at_start.replace_text(ByteOffset(0)..ByteOffset(0), "^");
    assert_eq!(text(&at_start.to_immutable()), "^ab");
    assert_eq!(
        at_start.attributes_at(ByteOffset(0)).0.get(&"color"),
        Some(&1)
    );

    let mut between_runs = source.to_mutable();
    between_runs.replace_text(ByteOffset(1)..ByteOffset(1), "!");
    assert_eq!(text(&between_runs.to_immutable()), "a!b");
    assert_eq!(
        between_runs.attributes_at(ByteOffset(1)).0.get(&"color"),
        Some(&1)
    );
    assert_eq!(
        between_runs.attributes_at(ByteOffset(2)).0.get(&"color"),
        Some(&2)
    );

    let mut at_end = source.to_mutable();
    at_end.replace_text(ByteOffset(2)..ByteOffset(2), "$");
    assert_eq!(text(&at_end.to_immutable()), "ab$");
    assert_eq!(
        at_end.attributes_at(ByteOffset(2)).0.get(&"color"),
        Some(&2)
    );

    let mut empty = MutableAttributedString::<Map>::new("", Map::new());
    empty.replace_text(ByteOffset(0)..ByteOffset(0), "new");
    assert_eq!(text(&empty.to_immutable()), "new");
    assert!(empty.attributes_at(ByteOffset(0)).0.iter().next().is_none());
}

#[test]
fn replace_text_uses_explicit_utf16_normalization_and_coalesces_seams() {
    let mut source = MutableAttributedString::<Map>::new("a😀b", Map::new());
    source.set_attributes(ByteOffset(0)..ByteOffset(1), map(&[("color", 1)]));
    source.set_attributes(ByteOffset(1)..ByteOffset(5), map(&[("color", 2)]));
    source.set_attributes(ByteOffset(5)..ByteOffset(6), map(&[("color", 3)]));

    let range = source
        .text()
        .normalize_edit_range(Utf16Offset(2)..Utf16Offset(2));
    source.replace_text(range, "!");
    assert_eq!(text(&source.to_immutable()), "a!😀b");
    assert_eq!(
        source.attributes_at(ByteOffset(1)).0.get(&"color"),
        Some(&1)
    );
    assert_eq!(
        source.attributes_at(ByteOffset(2)).0.get(&"color"),
        Some(&2)
    );

    let mut seam = MutableAttributedString::<Map>::new("abc", Map::new());
    seam.set_attributes(ByteOffset(0)..ByteOffset(1), map(&[("color", 1)]));
    seam.set_attributes(ByteOffset(1)..ByteOffset(2), map(&[("color", 2)]));
    seam.set_attributes(ByteOffset(2)..ByteOffset(3), map(&[("color", 1)]));
    seam.replace_text(ByteOffset(1)..ByteOffset(2), "");
    let snapshot = seam.to_immutable();
    assert_eq!(text(&snapshot), "ac");
    assert_eq!(
        snapshot
            .runs(ByteOffset(0)..ByteOffset(2))
            .map(|(range, _)| range)
            .collect::<Vec<_>>(),
        [ByteOffset(0)..ByteOffset(2)]
    );

    seam.replace_text(ByteOffset(0)..ByteOffset(2), "");
    assert!(seam.is_empty());
    assert!(seam.runs(ByteOffset(0)..ByteOffset(0)).next().is_none());
}

#[test]
fn attributed_replacement_splices_maps_and_preserves_snapshots() {
    let mut source = MutableAttributedString::<Map>::new("xy", map(&[("font", 1)]));
    source.set_attributes(ByteOffset(1)..ByteOffset(2), map(&[("link", 7)]));
    let replacement = source.to_immutable();

    let mut destination = MutableAttributedString::<Map>::new("abcd", map(&[("destination", 9)]));
    let original = destination.to_immutable();
    destination.replace_attributed(ByteOffset(1)..ByteOffset(3), &replacement);

    let result = destination.to_immutable();
    assert_eq!(text(&result), "axyd");
    assert_eq!(result.attributes_at(ByteOffset(1)).0.get(&"font"), Some(&1));
    assert_eq!(result.attributes_at(ByteOffset(2)).0.get(&"link"), Some(&7));
    assert_eq!(
        result.attributes_at(ByteOffset(0)).0.get(&"destination"),
        Some(&9)
    );
    assert_eq!(
        result.attributes_at(ByteOffset(3)).0.get(&"destination"),
        Some(&9)
    );
    assert_eq!(text(&original), "abcd");
    assert_eq!(text(&replacement), "xy");

    let captured = destination.to_immutable();
    destination.replace_attributed(ByteOffset(0)..ByteOffset(1), &captured);
    assert_eq!(text(&destination.to_immutable()), "axydxyd");

    let empty = AttributedString::<Map>::new("", Map::new());
    destination.replace_attributed(ByteOffset(0)..ByteOffset(7), &empty);
    assert!(destination.is_empty());
}

#[test]
fn attributed_replacement_uses_explicit_normalization_and_coalesces_both_seams() {
    let shared_map = map(&[("font", 3)]);
    let mut seam = MutableAttributedString::<Map>::new("abcd", shared_map.clone());
    let insertion = AttributedString::<Map>::new("XY", shared_map.clone());
    seam.replace_attributed(ByteOffset(1)..ByteOffset(3), &insertion);

    let snapshot = seam.to_immutable();
    assert_eq!(text(&snapshot), "aXYd");
    let runs: Vec<_> = snapshot.runs(ByteOffset(0)..ByteOffset(4)).collect();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].0, ByteOffset(0)..ByteOffset(4));

    let mut clipped = MutableAttributedString::<Map>::new("a😀b", Map::new());
    let replacement = AttributedString::<Map>::new("X", map(&[("font", 9)]));
    let range = clipped
        .text()
        .normalize_edit_range(ByteOffset(2)..ByteOffset(3));
    clipped.replace_attributed(range, &replacement);
    assert_eq!(text(&clipped.to_immutable()), "aXb");
    assert_eq!(
        clipped.attributes_at(ByteOffset(1)).0.get(&"font"),
        Some(&9)
    );

    let before_failure = clipped.to_immutable();
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            clipped.replace_attributed(ByteOffset(0)..ByteOffset(5), &replacement)
        }))
        .is_err()
    );
    assert_eq!(text(&clipped.to_immutable()), text(&before_failure));
}
