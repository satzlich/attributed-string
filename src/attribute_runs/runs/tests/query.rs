use super::{Arc, AttributeMap, AttributeRuns, NonZeroUsize, Run, SumTree, TestMap};
use crate::ByteOffset;

fn map(link: Option<usize>, font: usize) -> TestMap {
    let mut attributes = TestMap::new();
    attributes.insert("font", font);
    if let Some(link) = link {
        attributes.insert("link", link);
    }
    attributes
}

fn fixture(entries: &[(usize, TestMap)]) -> AttributeRuns<TestMap> {
    assert!(entries.windows(2).all(|pair| pair[0].1 != pair[1].1));
    let items = entries.iter().map(|(len, attributes)| Run {
        bytes: NonZeroUsize::new(*len).expect("fixture runs must be nonempty"),
        attributes: Arc::new(attributes.clone()),
    });
    AttributeRuns(SumTree::from_iter(items, ()))
}

fn example() -> Vec<(usize, TestMap)> {
    vec![
        (2, map(Some(7), 1)),
        (2, map(Some(7), 2)),
        (2, map(None, 2)),
        (2, map(None, 3)),
        (2, map(Some(9), 3)),
    ]
}

#[test]
fn attributes_at_selects_the_canonical_run_at_each_boundary() {
    let entries = example();
    let runs = fixture(&entries);
    for (index, (_, expected)) in entries.iter().enumerate() {
        let start = index * 2;
        for position in start..start + 2 {
            assert_eq!(
                runs.attributes_at(ByteOffset(position)),
                (expected, ByteOffset(start)..ByteOffset(start + 2))
            );
        }
    }
}

#[test]
fn attribute_at_extends_across_equal_values_and_missing_keys() {
    let runs = fixture(&example());
    for (position, value, range) in [
        (0, Some(7), 0..4),
        (2, Some(7), 0..4),
        (3, Some(7), 0..4),
        (4, None, 4..8),
        (6, None, 4..8),
        (8, Some(9), 8..10),
        (9, Some(9), 8..10),
    ] {
        let (actual, actual_range) = runs.attribute_at(&"link", ByteOffset(position));
        assert_eq!(actual.copied(), value);
        assert_eq!(actual_range, ByteOffset(range.start)..ByteOffset(range.end));
    }
    let (font, range) = runs.attribute_at(&"font", ByteOffset(4));
    assert_eq!(font.copied(), Some(2));
    assert_eq!(range, ByteOffset(2)..ByteOffset(6));
    assert_eq!(
        runs.attribute_at(&"missing", ByteOffset(5)),
        (None, ByteOffset(0)..ByteOffset(10))
    );
}

#[test]
fn equal_value_range_crosses_tree_nodes_in_both_directions() {
    let entries: Vec<_> = (0..40).map(|font| (1, map(Some(7), font))).collect();
    let runs = fixture(&entries);
    for position in [0, 1, 11, 12, 23, 24, 38, 39] {
        assert_eq!(
            runs.attribute_at(&"link", ByteOffset(position)),
            (Some(&7), ByteOffset(0)..ByteOffset(40))
        );
        assert_eq!(
            runs.attributes_at(ByteOffset(position)).1,
            ByteOffset(position)..ByteOffset(position + 1)
        );
    }
    let ranges: Vec<_> = runs
        .runs(ByteOffset(7)..ByteOffset(34))
        .map(|(range, _)| range)
        .collect();
    let expected: Vec<_> = (7..34)
        .map(|position| ByteOffset(position)..ByteOffset(position + 1))
        .collect();
    assert_eq!(ranges, expected);
}

#[test]
fn queries_support_maximum_byte_length() {
    let runs = AttributeRuns::new_uniform(usize::MAX, map(Some(7), 1));
    let last = ByteOffset(usize::MAX - 1);
    let end = ByteOffset(usize::MAX);
    assert_eq!(runs.attributes_at(last).1, ByteOffset(0)..end);
    assert_eq!(
        runs.attribute_at(&"link", last),
        (Some(&7), ByteOffset(0)..end)
    );
    let ranges: Vec<_> = runs.runs(last..end).map(|(range, _)| range).collect();
    assert_eq!(ranges, [last..end]);
    assert_eq!(runs.runs(end..end).count(), 0);
}

#[test]
fn run_ranges_match_clipped_canonical_runs() {
    let entries = example();
    let runs = fixture(&entries);
    for start in 0..=10 {
        for end in start..=10 {
            let actual: Vec<_> = runs
                .runs(ByteOffset(start)..ByteOffset(end))
                .map(|(range, attributes)| (range.start.0..range.end.0, attributes.clone()))
                .collect();
            let mut offset = 0;
            let expected: Vec<_> = entries
                .iter()
                .filter_map(|(len, attributes)| {
                    let run_start = offset;
                    offset += len;
                    let clipped_start = start.max(run_start);
                    let clipped_end = end.min(offset);
                    (clipped_start < clipped_end)
                        .then(|| (clipped_start..clipped_end, attributes.clone()))
                })
                .collect();
            assert_eq!(actual, expected, "range {start}..{end}");
        }
    }
}

#[test]
fn queries_reject_invalid_positions_and_ranges() {
    let empty = AttributeRuns::<TestMap>::new();
    let populated = fixture(&example());
    for (runs, len) in [(&empty, 0), (&populated, 10)] {
        assert_eq!(runs.runs(ByteOffset(len)..ByteOffset(len)).count(), 0);
        for position in [len, len + 1] {
            assert!(std::panic::catch_unwind(|| runs.attributes_at(ByteOffset(position))).is_err());
            assert!(
                std::panic::catch_unwind(|| runs.attribute_at(&"link", ByteOffset(position)))
                    .is_err()
            );
            assert!(
                std::panic::catch_unwind(|| {
                    let _ = runs.runs(ByteOffset(position + 1)..ByteOffset(position + 1));
                })
                .is_err()
            );
        }
        assert!(
            std::panic::catch_unwind(|| {
                let _ = runs.runs(ByteOffset(1)..ByteOffset(0));
            })
            .is_err()
        );
    }
}
