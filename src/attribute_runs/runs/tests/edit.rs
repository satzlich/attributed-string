use std::{
    cmp::Ordering,
    collections::BTreeMap,
    marker::PhantomData,
    num::NonZeroUsize,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering as AtomicOrdering},
    },
};

use super::{
    AttributeMap, AttributeRuns, NoProperties, Run, SumTree, TestMap, fixture, map_with_id,
};
use crate::ByteOffset;

fn base() -> Vec<(usize, TestMap)> {
    let mut with_extra = map_with_id(1);
    with_extra.insert("extra", 7);
    vec![
        (2, map_with_id(0)),
        (3, with_extra),
        (2, TestMap::new()),
        (2, map_with_id(0)),
    ]
}

fn expand(entries: &[(usize, TestMap)]) -> Vec<TestMap> {
    entries
        .iter()
        .flat_map(|(len, attributes)| std::iter::repeat_n(attributes.clone(), *len))
        .collect()
}

fn assert_matches(runs: &AttributeRuns<TestMap>, expected: &[TestMap]) {
    assert_eq!(runs.len_bytes(), expected.len());
    assert_eq!(runs.is_empty(), expected.is_empty());
    let mut expanded = Vec::new();
    let mut previous: Option<&TestMap> = None;
    let mut run_count = 0;
    for run in runs.0.iter() {
        let attributes = run.attributes.as_ref();
        assert_ne!(previous, Some(attributes), "adjacent maps must differ");
        expanded.extend(std::iter::repeat_n(attributes.clone(), run.bytes.get()));
        previous = Some(attributes);
        run_count += 1;
    }
    assert_eq!(expanded, expected);
    assert_eq!(runs.0.summary().bytes, expected.len());
    assert_eq!(runs.0.summary().run_count, run_count);
}

#[test]
fn substring_and_replace_match_a_flat_oracle() {
    let entries = base();
    let original = fixture(&entries);
    let flat = expand(&entries);
    let replacement_entries = [
        (1, map_with_id(0)),
        (2, map_with_id(3)),
        (1, map_with_id(0)),
    ];
    let replacement = fixture(&replacement_entries);
    let replacement_flat = expand(&replacement_entries);
    let empty = AttributeRuns::new();

    for start in 0..=flat.len() {
        for end in start..=flat.len() {
            let range = ByteOffset(start)..ByteOffset(end);
            assert_matches(&original.substring(range.clone()), &flat[start..end]);

            for (inserted, inserted_flat) in [
                (&replacement, replacement_flat.as_slice()),
                (&empty, &[][..]),
                (&original, flat.as_slice()),
            ] {
                let mut expected = flat.clone();
                expected.splice(start..end, inserted_flat.iter().cloned());
                assert_matches(&original.replace(range.clone(), inserted), &expected);
            }
            assert_matches(&original, &flat);
        }
    }
}

#[test]
fn attribute_edits_match_a_flat_oracle() {
    let entries = base();
    let original = fixture(&entries);
    let flat = expand(&entries);
    let mut overlay = TestMap::new();
    overlay.insert("id", 4);
    overlay.insert("added", 9);

    for start in 0..=flat.len() {
        for end in start..=flat.len() {
            let range = ByteOffset(start)..ByteOffset(end);

            let mut expected = flat.clone();
            expected[start..end].fill(map_with_id(0));
            assert_matches(
                &original.set_attributes(range.clone(), map_with_id(0)),
                &expected,
            );

            let mut expected = flat.clone();
            for map in &mut expected[start..end] {
                for (key, value) in overlay.iter() {
                    map.insert(*key, *value);
                }
            }
            assert_matches(&original.add_attributes(range.clone(), &overlay), &expected);

            let mut expected = flat.clone();
            for map in &mut expected[start..end] {
                map.insert("id", 4);
            }
            assert_matches(&original.add_attribute(range.clone(), "id", 4), &expected);

            let mut expected = flat.clone();
            for map in &mut expected[start..end] {
                map.remove(&"id");
            }
            assert_matches(&original.remove_attribute(range, &"id"), &expected);
            assert_matches(&original, &flat);
        }
    }
}

#[test]
fn unchanged_edits_share_the_original_snapshot() {
    let original = fixture(&base());
    let empty = TestMap::new();
    let unchanged = [
        original.replace(ByteOffset(3)..ByteOffset(3), &AttributeRuns::new()),
        original.set_attributes(ByteOffset(0)..ByteOffset(1), map_with_id(0)),
        original.add_attributes(ByteOffset(1)..ByteOffset(8), &empty),
        original.add_attribute(ByteOffset(0)..ByteOffset(2), "id", 0),
        original.remove_attribute(ByteOffset(0)..ByteOffset(9), &"missing"),
    ];
    let first = original.0.first().unwrap();
    for snapshot in unchanged {
        assert!(std::ptr::eq(first, snapshot.0.first().unwrap()));
    }
}

#[test]
fn slices_and_splices_share_unaffected_interior_runs() {
    let entries: Vec<_> = (0..1000).map(|id| (1, map_with_id(id))).collect();
    let original = fixture(&entries);
    let slice = original.substring(ByteOffset(20)..ByteOffset(980));
    let replacement = AttributeRuns::new_uniform(1, map_with_id(1001));
    let edited = original.replace(ByteOffset(10)..ByteOffset(11), &replacement);
    let flat = expand(&entries);
    assert_matches(&slice, &flat[20..980]);
    let mut expected = flat.clone();
    expected[10] = map_with_id(1001);
    assert_matches(&edited, &expected);
    let original_middle: &Run<TestMap> = original.0.iter().nth(500).unwrap();
    assert!(std::ptr::eq(
        original_middle,
        slice.0.iter().nth(480).unwrap()
    ));
    assert!(std::ptr::eq(
        original_middle,
        edited.0.iter().nth(500).unwrap()
    ));
}

#[test]
fn attribute_edits_share_unchanged_interior_subtrees() {
    let entries: Vec<_> = (0..1000)
        .map(|id| {
            let mut attributes = map_with_id(id);
            if id == 10 {
                attributes.insert("extra", 1);
            }
            (1, attributes)
        })
        .collect();
    let original = fixture(&entries);
    let edited = original.remove_attribute(ByteOffset(0)..ByteOffset(1000), &"extra");
    let mut expected = expand(&entries);
    expected[10].remove(&"extra");
    assert_matches(&edited, &expected);
    assert!(std::ptr::eq(
        original.0.iter().nth(500).unwrap(),
        edited.0.iter().nth(500).unwrap()
    ));
}

#[test]
fn edits_check_ranges_and_overflow_without_changing_snapshots() {
    let original = fixture(&base());
    let snapshot = original.clone();
    for range in [
        ByteOffset(2)..ByteOffset(1),
        ByteOffset(0)..ByteOffset(10),
        ByteOffset(10)..ByteOffset(10),
    ] {
        assert!(catch_unwind(|| original.substring(range.clone())).is_err());
        assert!(catch_unwind(|| original.replace(range.clone(), &snapshot)).is_err());
        assert!(catch_unwind(|| original.set_attributes(range.clone(), TestMap::new())).is_err());
        assert!(catch_unwind(|| original.add_attributes(range.clone(), &TestMap::new())).is_err());
        assert!(catch_unwind(|| original.add_attribute(range.clone(), "id", 1)).is_err());
        assert!(catch_unwind(|| original.remove_attribute(range, &"id")).is_err());
    }
    assert_matches(&original, &expand(&base()));
    assert_matches(&snapshot, &expand(&base()));

    let maximal: AttributeRuns<TestMap, NoProperties, 0> =
        AttributeRuns::new_uniform(usize::MAX, map_with_id(1));
    let maximal_snapshot = maximal.clone();
    let one: AttributeRuns<TestMap, NoProperties, 0> =
        AttributeRuns::new_uniform(1, map_with_id(1));
    assert!(
        catch_unwind(AssertUnwindSafe(|| {
            maximal.replace(ByteOffset(0)..ByteOffset(0), &one);
        }))
        .is_err()
    );
    assert_eq!(maximal.len_bytes(), usize::MAX);
    assert_eq!(maximal_snapshot.len_bytes(), usize::MAX);
    assert!(std::ptr::eq(
        maximal.0.first().unwrap(),
        maximal_snapshot.0.first().unwrap()
    ));

    let almost_maximal: AttributeRuns<TestMap, NoProperties, 0> =
        AttributeRuns::new_uniform(usize::MAX - 1, map_with_id(1));
    let merged = almost_maximal.replace(ByteOffset(0)..ByteOffset(0), &one);
    assert_eq!(merged.len_bytes(), usize::MAX);
    assert_eq!(merged.0.summary().run_count, 1);
}

#[test]
fn successive_edits_match_a_flat_oracle_and_preserve_snapshots() {
    fn next(state: &mut u64, bound: usize) -> usize {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((*state >> 32) % bound as u64) as usize
    }

    let entries = base();
    let mut runs = fixture(&entries);
    let mut flat = expand(&entries);
    let mut snapshots = Vec::new();
    let mut state = 0x7b2c_6f14_985a_d307;
    let mut operations = [0; 6];

    for step in 0..500 {
        if step % 50 == 0 {
            snapshots.push((runs.clone(), flat.clone()));
        }
        let a = next(&mut state, flat.len() + 1);
        let b = next(&mut state, flat.len() + 1);
        let start = a.min(b);
        let end = a.max(b);
        let range = ByteOffset(start)..ByteOffset(end);
        let id = next(&mut state, 5);

        let operation = next(&mut state, operations.len());
        operations[operation] += 1;
        match operation {
            0 => {
                let len = next(&mut state, 5);
                let attributes = map_with_id(id);
                let replacement = AttributeRuns::new_uniform(len, attributes.clone());
                runs = runs.replace(range, &replacement);
                flat.splice(start..end, std::iter::repeat_n(attributes, len));
            }
            1 => {
                let attributes = map_with_id(id);
                runs = runs.set_attributes(range, attributes.clone());
                flat[start..end].fill(attributes);
            }
            2 => {
                let mut overlay = TestMap::new();
                overlay.insert("extra", id);
                runs = runs.add_attributes(range, &overlay);
                for map in &mut flat[start..end] {
                    map.insert("extra", id);
                }
            }
            3 => {
                runs = runs.add_attribute(range, "id", id);
                for map in &mut flat[start..end] {
                    map.insert("id", id);
                }
            }
            4 => {
                runs = runs.remove_attribute(range, &"id");
                for map in &mut flat[start..end] {
                    map.remove(&"id");
                }
            }
            _ => {
                runs = runs.substring(range);
                flat = flat[start..end].to_vec();
            }
        }
        assert_matches(&runs, &flat);
        for (snapshot, expected) in &snapshots {
            assert_matches(snapshot, expected);
        }
    }
    assert!(operations.iter().all(|&count| count > 0), "{operations:?}");
}

#[derive(Debug)]
struct Counted {
    value: usize,
    clones: Arc<AtomicUsize>,
}

impl Clone for Counted {
    fn clone(&self) -> Self {
        self.clones.fetch_add(1, AtomicOrdering::Relaxed);
        Self {
            value: self.value,
            clones: Arc::clone(&self.clones),
        }
    }
}

impl PartialEq for Counted {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl Eq for Counted {}

impl PartialOrd for Counted {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Counted {
    fn cmp(&self, other: &Self) -> Ordering {
        self.value.cmp(&other.value)
    }
}

#[derive(Debug, Default)]
struct CountedMap(BTreeMap<Arc<Counted>, Arc<Counted>>, Arc<AtomicUsize>);

impl Clone for CountedMap {
    fn clone(&self) -> Self {
        self.1.fetch_add(1, AtomicOrdering::Relaxed);
        Self(self.0.clone(), Arc::clone(&self.1))
    }
}

impl PartialEq for CountedMap {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl AttributeMap for CountedMap {
    type Key = Counted;
    type Value = Counted;

    fn new() -> Self {
        Self::default()
    }

    fn get(&self, key: &Counted) -> Option<&Counted> {
        self.0.get(key).map(Arc::as_ref)
    }

    fn iter(&self) -> impl Iterator<Item = (&Counted, &Counted)> {
        self.0
            .iter()
            .map(|(key, value)| (key.as_ref(), value.as_ref()))
    }

    fn insert(&mut self, key: Counted, value: Counted) {
        self.0.insert(Arc::new(key), Arc::new(value));
    }

    fn remove(&mut self, key: &Counted) {
        self.0.remove(key);
    }
}

#[test]
fn add_attribute_clones_keys_and_values_only_for_additional_runs() {
    let key_clones = Arc::new(AtomicUsize::new(0));
    let value_clones = Arc::new(AtomicUsize::new(0));
    let counted = |value, clones: &Arc<AtomicUsize>| Counted {
        value,
        clones: Arc::clone(clones),
    };
    let runs: AttributeRuns<CountedMap, NoProperties, 0> = AttributeRuns(
        SumTree::from_iter(
            (0..3).map(|id| {
                let mut attributes = CountedMap::new();
                attributes.insert(counted(0, &key_clones), counted(id, &value_clones));
                Run::new(NonZeroUsize::new(2).unwrap(), Arc::new(attributes))
            }),
            (),
        ),
        PhantomData,
    );

    let edited = runs.add_attribute(
        ByteOffset(1)..ByteOffset(5),
        counted(1, &key_clones),
        counted(7, &value_clones),
    );
    assert_eq!(key_clones.load(AtomicOrdering::Relaxed), 2);
    assert_eq!(value_clones.load(AtomicOrdering::Relaxed), 2);
    assert_eq!(edited.len_bytes(), 6);

    key_clones.store(0, AtomicOrdering::Relaxed);
    value_clones.store(0, AtomicOrdering::Relaxed);
    let _ = runs.add_attribute(
        ByteOffset(0)..ByteOffset(1),
        counted(1, &key_clones),
        counted(7, &value_clones),
    );
    assert_eq!(key_clones.load(AtomicOrdering::Relaxed), 0);
    assert_eq!(value_clones.load(AtomicOrdering::Relaxed), 0);
}

#[test]
fn unchanged_maps_are_not_cloned_for_empty_overlays_or_missing_keys() {
    let clones = Arc::new(AtomicUsize::new(0));
    let counted = |value| Counted {
        value,
        clones: Arc::new(AtomicUsize::new(0)),
    };
    let runs: AttributeRuns<CountedMap, NoProperties, 0> = AttributeRuns(
        SumTree::from_iter(
            (0..3).map(|id| {
                let mut attributes = CountedMap(BTreeMap::new(), Arc::clone(&clones));
                attributes.insert(counted(0), counted(id));
                if id == 1 {
                    attributes.insert(counted(1), counted(1));
                }
                Run::new(NonZeroUsize::new(2).unwrap(), Arc::new(attributes))
            }),
            (),
        ),
        PhantomData,
    );

    let range = ByteOffset(0)..ByteOffset(6);
    let _ = runs.add_attributes(range.clone(), &CountedMap::new());
    let _ = runs.remove_attribute(range.clone(), &counted(2));
    assert_eq!(clones.load(AtomicOrdering::Relaxed), 0);

    let edited = runs.remove_attribute(range, &counted(1));
    assert_eq!(clones.load(AtomicOrdering::Relaxed), 1);
    assert_eq!(edited.len_bytes(), 6);
}
