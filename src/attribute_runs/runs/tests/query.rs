use std::{cell::Cell, marker::PhantomData, num::NonZeroUsize, sync::Arc};

use sum_tree::SumTree;

use super::{AttributeMap, AttributeRuns, NoProperties, Property, Run, TestMap, fixture};
use crate::ByteOffset;

fn map(link: Option<usize>, font: usize) -> TestMap {
    let mut attributes = TestMap::new();
    attributes.insert("font", font);
    if let Some(link) = link {
        attributes.insert("link", link);
    }
    attributes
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

struct HasLink;
impl Property<TestMap> for HasLink {
    const slot: usize = 0;

    fn matches(attributes: &TestMap) -> bool {
        attributes.get(&"link").is_some()
    }
}

struct OpenStatus;
impl Property<TestMap> for OpenStatus {
    const slot: usize = 1;

    fn matches(attributes: &TestMap) -> bool {
        attributes.get(&"status") == Some(&1)
    }
}

thread_local! {
    static MATCH_CALLS: Cell<usize> = const { Cell::new(0) };
}

struct CountingLink;
impl Property<TestMap> for CountingLink {
    const slot: usize = 0;

    fn matches(attributes: &TestMap) -> bool {
        MATCH_CALLS.with(|calls| calls.set(calls.get() + 1));
        attributes.get(&"link").is_some()
    }
}

fn property_fixture(
    entries: &[(usize, TestMap)],
) -> AttributeRuns<TestMap, (HasLink, OpenStatus), 2> {
    let items = entries.iter().map(|(len, attributes)| {
        Run::new(
            NonZeroUsize::new(*len).expect("fixture runs must be nonempty"),
            Arc::new(attributes.clone()),
        )
    });
    AttributeRuns(SumTree::from_iter(items, ()), PhantomData)
}

#[test]
fn property_queries_match_flat_canonical_runs() {
    let mut entries = example();
    for (index, (_, attributes)) in entries.iter_mut().enumerate() {
        attributes.insert("status", if index % 2 == 0 { 1 } else { 2 });
    }
    let runs = property_fixture(&entries);
    assert_eq!(runs.property_run_count::<HasLink>(), 3);
    assert_eq!(runs.property_run_count::<OpenStatus>(), 3);

    for start in 0..=10 {
        for end in start..=10 {
            let range = ByteOffset(start)..ByteOffset(end);
            let flat_link: Vec<_> = entries
                .iter()
                .scan(0, |offset, (len, attributes)| {
                    let run_start = *offset;
                    *offset += len;
                    let clipped_start = start.max(run_start);
                    let clipped_end = end.min(*offset);
                    Some((
                        clipped_start..clipped_end,
                        attributes.clone(),
                        (clipped_start < clipped_end) && HasLink::matches(attributes),
                    ))
                })
                .filter(|(_, _, matches)| *matches)
                .collect();
            assert_eq!(
                runs.property_run_count_in::<HasLink>(range.clone()),
                flat_link.len()
            );
            let actual: Vec<_> = runs
                .property_runs::<HasLink>(range)
                .map(|(range, attributes)| (range.start.0..range.end.0, attributes.clone()))
                .collect();
            let expected: Vec<_> = flat_link
                .iter()
                .map(|(range, attributes, _)| (range.start..range.end, attributes.clone()))
                .collect();
            assert_eq!(actual, expected, "range {start}..{end}");
        }
    }
}

#[test]
fn property_run_at_uses_full_canonical_ranges_and_boundaries() {
    let mut entries = example();
    for (index, (_, attributes)) in entries.iter_mut().enumerate() {
        attributes.insert("status", if index % 2 == 0 { 1 } else { 2 });
    }
    let runs = property_fixture(&entries);

    assert_eq!(
        runs.property_run_at::<HasLink>(ByteOffset(0)),
        Some((
            runs.attributes_at(ByteOffset(0)).0,
            ByteOffset(0)..ByteOffset(2),
        ))
    );
    assert_eq!(
        runs.property_run_at::<HasLink>(ByteOffset(2)),
        Some((
            runs.attributes_at(ByteOffset(2)).0,
            ByteOffset(2)..ByteOffset(4),
        ))
    );
    assert_eq!(runs.property_run_at::<HasLink>(ByteOffset(4)), None);
    assert_eq!(
        runs.property_run_at::<OpenStatus>(ByteOffset(4))
            .map(|(map, range)| { (map.get(&"status").copied(), range) }),
        Some((Some(1), ByteOffset(4)..ByteOffset(6)))
    );
    assert_eq!(
        runs.property_run_at::<OpenStatus>(ByteOffset(8))
            .map(|(map, range)| { (map.get(&"status").copied(), range) }),
        Some((Some(1), ByteOffset(8)..ByteOffset(10)))
    );
}

#[test]
fn property_queries_validate_slots_positions_and_ranges() {
    let empty: AttributeRuns<TestMap, (HasLink, OpenStatus), 2> = AttributeRuns::new();
    assert_eq!(empty.property_run_count::<HasLink>(), 0);
    assert_eq!(
        empty.property_run_count_in::<OpenStatus>(ByteOffset(0)..ByteOffset(0)),
        0
    );
    assert_eq!(
        empty
            .property_runs::<HasLink>(ByteOffset(0)..ByteOffset(0))
            .count(),
        0
    );
    assert!(std::panic::catch_unwind(|| empty.property_run_at::<HasLink>(ByteOffset(0))).is_err());
    assert!(
        std::panic::catch_unwind(|| {
            empty.property_run_count_in::<OpenStatus>(ByteOffset(1)..ByteOffset(0))
        })
        .is_err()
    );

    let runs = property_fixture(&example());
    assert!(
        std::panic::catch_unwind(|| runs.property_run_at::<OpenStatus>(ByteOffset(10))).is_err()
    );
    assert!(
        std::panic::catch_unwind(|| {
            runs.property_run_count_in::<HasLink>(ByteOffset(0)..ByteOffset(11))
        })
        .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| {
            let _ = runs.property_runs::<HasLink>(ByteOffset(11)..ByteOffset(11));
        })
        .is_err()
    );
}

#[test]
fn property_queries_use_summary_slot_counts_consistently() {
    let mut entries = example();
    entries[1].1.insert("status", 1);
    entries[3].1.insert("link", 12);
    for (index, (_, attributes)) in entries.iter_mut().enumerate() {
        attributes.insert("status", if index == 2 { 2 } else { 1 });
    }
    let runs = property_fixture(&entries);

    assert_eq!(runs.property_run_count::<HasLink>(), 4);
    assert_eq!(runs.property_run_count::<OpenStatus>(), 4);
    assert_eq!(
        runs.property_run_count_in::<HasLink>(ByteOffset(1)..ByteOffset(9)),
        4
    );
    assert_eq!(
        runs.property_run_count_in::<OpenStatus>(ByteOffset(2)..ByteOffset(8)),
        2
    );

    assert_eq!(
        runs.property_runs::<HasLink>(ByteOffset(1)..ByteOffset(9))
            .count(),
        4
    );
    assert_eq!(
        runs.property_runs::<OpenStatus>(ByteOffset(2)..ByteOffset(8))
            .count(),
        2
    );
    assert!(runs.property_run_at::<HasLink>(ByteOffset(1)).is_some());
    assert!(runs.property_run_at::<OpenStatus>(ByteOffset(7)).is_some());
}

#[test]
fn property_seeks_cross_tree_nodes_without_rechecking_matchers() {
    for divisor in [0, 1, 2, 19] {
        let entries: Vec<_> = (0..72)
            .map(|index| {
                (
                    1 + index % 3,
                    map(
                        (divisor != 0 && index % divisor == 0).then_some(index),
                        index,
                    ),
                )
            })
            .collect();
        let items = entries.iter().map(|(len, attributes)| {
            Run::new(
                NonZeroUsize::new(*len).unwrap(),
                Arc::new(attributes.clone()),
            )
        });
        let runs: AttributeRuns<TestMap, (CountingLink,), 1> =
            AttributeRuns(SumTree::from_iter(items, ()), PhantomData);
        let len = runs.len_bytes();
        MATCH_CALLS.with(|calls| calls.set(0));

        for start in 0..=len {
            for end in start..=len {
                let expected: Vec<_> = runs
                    .runs(ByteOffset(start)..ByteOffset(end))
                    .filter(|(_, attributes)| attributes.get(&"link").is_some())
                    .map(|(range, attributes)| (range, attributes.clone()))
                    .collect();
                let range = ByteOffset(start)..ByteOffset(end);
                assert_eq!(
                    runs.property_run_count_in::<CountingLink>(range.clone()),
                    expected.len()
                );
                let actual: Vec<_> = runs
                    .property_runs::<CountingLink>(range)
                    .map(|(range, attributes)| (range, attributes.clone()))
                    .collect();
                assert_eq!(actual, expected, "divisor {divisor}, range {start}..{end}");
            }
            if start < len {
                let (attributes, range) = runs.attributes_at(ByteOffset(start));
                let expected = (attributes.get(&"link").is_some()).then_some((attributes, range));
                assert_eq!(
                    runs.property_run_at::<CountingLink>(ByteOffset(start)),
                    expected
                );
            }
        }
        MATCH_CALLS.with(|calls| assert_eq!(calls.get(), 0));
    }
}

#[test]
fn property_seeks_follow_edits_and_preserve_snapshots() {
    let entries: Vec<_> = (0..48)
        .map(|index| (2, map((index % 7 == 0).then_some(index), index)))
        .collect();
    let original = property_fixture(&entries);
    let edited = original.add_attribute(ByteOffset(13)..ByteOffset(79), "link", 42);
    let sliced = edited.substring(ByteOffset(9)..ByteOffset(85));
    for runs in [&original, &edited, &sliced] {
        for start in 0..=runs.len_bytes() {
            for end in [start, (start + 1).min(runs.len_bytes()), runs.len_bytes()] {
                let range = ByteOffset(start)..ByteOffset(end);
                let expected: Vec<_> = runs
                    .runs(range.clone())
                    .filter(|(_, attributes)| attributes.get(&"link").is_some())
                    .collect();
                assert_eq!(
                    runs.property_run_count_in::<HasLink>(range.clone()),
                    expected.len()
                );
                assert_eq!(
                    runs.property_runs::<HasLink>(range).collect::<Vec<_>>(),
                    expected
                );
            }
        }
    }
    assert_eq!(original.property_run_count::<HasLink>(), 7);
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
    let runs: AttributeRuns<TestMap, NoProperties, 0> =
        AttributeRuns::new_uniform(usize::MAX, map(Some(7), 1));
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
