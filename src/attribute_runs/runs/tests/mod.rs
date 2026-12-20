use std::{
    collections::BTreeMap, marker::PhantomData, num::NonZeroUsize, panic::AssertUnwindSafe,
    sync::Arc,
};

use sum_tree::{ContextLessSummary, SumTree};

use super::{AttributeMap, AttributeRuns, NoProperties, Property, Run};
use crate::attribute_runs::summary::RunSummary;

mod edit;
mod performance;
mod query;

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

fn map_with_id(id: usize) -> TestMap {
    let mut map = TestMap::new();
    map.insert("id", id);
    map
}

fn fixture(entries: &[(usize, TestMap)]) -> AttributeRuns<TestMap> {
    assert!(entries.windows(2).all(|pair| pair[0].1 != pair[1].1));
    let items = entries.iter().map(|(len, attributes)| {
        Run::<TestMap, NoProperties, 0>::new(
            NonZeroUsize::new(*len).expect("fixture runs must be nonempty"),
            Arc::new(attributes.clone()),
        )
    });
    AttributeRuns(SumTree::from_iter(items, ()), PhantomData)
}

#[test]
fn empty_construction_has_no_runs() {
    for runs in [
        AttributeRuns::<TestMap>::new(),
        AttributeRuns::new_uniform(0, map_with_id(1)),
    ] {
        assert!(runs.is_empty());
        assert_eq!(runs.len_bytes(), 0);
        assert_eq!(*runs.0.summary(), RunSummary::default());
        assert_eq!(runs.0.iter().count(), 0);
    }
}

#[test]
fn uniform_construction_preserves_complete_map() {
    for attributes in [TestMap::new(), map_with_id(1)] {
        let runs: AttributeRuns<TestMap, NoProperties, 0> =
            AttributeRuns::new_uniform(7, attributes.clone());
        assert!(!runs.is_empty());
        assert_eq!(runs.len_bytes(), 7);
        assert_eq!(
            *runs.0.summary(),
            RunSummary {
                bytes: 7,
                run_count: 1,
                counts: [],
            }
        );
        let mut items = runs.0.iter();
        let run = items.next().expect("uniform runs have one item");
        assert_eq!(run.bytes.get(), 7);
        assert_eq!(run.attributes.as_ref(), &attributes);
        assert!(items.next().is_none());
    }
}

#[test]
fn clone_shares_the_tree_and_its_attribute_map() {
    let runs: AttributeRuns<TestMap, NoProperties, 0> =
        AttributeRuns::new_uniform(4, map_with_id(1));
    let snapshot = runs.clone();
    let run = runs.0.iter().next().unwrap();
    let snapshot_run = snapshot.0.iter().next().unwrap();

    assert!(std::ptr::eq(run, snapshot_run));
    assert!(Arc::ptr_eq(&run.attributes, &snapshot_run.attributes));
    assert_eq!(*runs.0.summary(), *snapshot.0.summary());
}

#[test]
fn summaries_accumulate_across_tree_nodes() {
    let items = (1..=25).map(|id| {
        Run::<TestMap, NoProperties, 0>::new(
            NonZeroUsize::new(id).unwrap(),
            Arc::new(map_with_id(id)),
        )
    });
    let tree = SumTree::from_iter(items, ());
    assert_eq!(
        *tree.summary(),
        RunSummary {
            bytes: 325,
            run_count: 25,
            counts: [],
        }
    );
}

#[test]
fn summary_overflow_panics_without_partial_updates() {
    for (mut summary, other) in [
        (
            RunSummary {
                bytes: usize::MAX,
                run_count: 1,
                counts: [],
            },
            RunSummary {
                bytes: 1,
                run_count: 1,
                counts: [],
            },
        ),
        (
            RunSummary {
                bytes: 1,
                run_count: usize::MAX,
                counts: [],
            },
            RunSummary {
                bytes: 1,
                run_count: 1,
                counts: [],
            },
        ),
    ] {
        let before = summary;
        assert!(
            std::panic::catch_unwind(AssertUnwindSafe(|| summary.add_summary(&other))).is_err()
        );
        assert_eq!(summary, before);
    }
}

#[test]
fn overflowing_tree_update_leaves_original_snapshot_unchanged() {
    let runs: AttributeRuns<TestMap, NoProperties, 0> =
        AttributeRuns::new_uniform(usize::MAX, map_with_id(1));
    let snapshot = runs.clone();
    let mut attempted = snapshot.clone();

    assert!(
        std::panic::catch_unwind(AssertUnwindSafe(|| {
            attempted.0.push(
                Run::<TestMap, NoProperties, 0>::new(
                    NonZeroUsize::new(1).unwrap(),
                    Arc::new(map_with_id(2)),
                ),
                (),
            );
        }))
        .is_err()
    );
    assert_eq!(runs.len_bytes(), usize::MAX);
    assert_eq!(runs.0.summary().run_count, 1);
    assert_eq!(*runs.0.summary(), *snapshot.0.summary());
    assert_eq!(runs.0.iter().count(), 1);
    assert_eq!(snapshot.0.iter().count(), 1);
}
