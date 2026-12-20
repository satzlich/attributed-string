use std::{collections::BTreeMap, fmt::Debug, sync::Arc};

use attributed_string::AttributeMap;

#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Key(&'static str);

#[derive(Debug, PartialEq, Eq)]
struct Value(i32);

#[derive(Clone, Debug, Default, PartialEq)]
struct TestMap(BTreeMap<Arc<Key>, Arc<Value>>);

impl AttributeMap for TestMap {
    type Key = Key;
    type Value = Value;

    fn new() -> Self {
        Self::default()
    }

    fn get(&self, key: &Key) -> Option<&Value> {
        self.0.get(key).map(Arc::as_ref)
    }

    fn iter(&self) -> impl Iterator<Item = (&Key, &Value)> {
        self.0
            .iter()
            .map(|(key, value)| (key.as_ref(), value.as_ref()))
    }

    fn insert(&mut self, key: Key, value: Value) {
        self.0.insert(Arc::new(key), Arc::new(value));
    }

    fn remove(&mut self, key: &Key) {
        self.0.remove(key);
    }
}

fn check_map_contract<M: AttributeMap<Key = Key, Value = Value> + Debug>() {
    let mut map = M::new();
    assert_eq!(map.iter().count(), 0);
    assert_eq!(map.get(&Key("missing")), None);

    map.insert(Key("color"), Value(1));
    map.insert(Key("weight"), Value(2));
    let snapshot = map.clone();

    let mut reversed = M::new();
    reversed.insert(Key("weight"), Value(2));
    reversed.insert(Key("color"), Value(1));
    assert_eq!(snapshot, reversed);

    let mut entries: Vec<_> = snapshot
        .iter()
        .map(|(key, value)| (key.0, value.0))
        .collect();
    entries.sort_unstable();
    assert_eq!(entries, [("color", 1), ("weight", 2)]);

    map.insert(Key("color"), Value(3));
    map.remove(&Key("weight"));
    map.remove(&Key("missing"));
    assert_eq!(map.get(&Key("color")), Some(&Value(3)));
    assert_eq!(map.get(&Key("weight")), None);
    assert_eq!(snapshot.get(&Key("color")), Some(&Value(1)));
    assert_eq!(snapshot.get(&Key("weight")), Some(&Value(2)));
    assert_eq!(snapshot, reversed);
}

#[test]
fn custom_map_supports_generic_operations_and_isolated_snapshots() {
    check_map_contract::<TestMap>();
}
