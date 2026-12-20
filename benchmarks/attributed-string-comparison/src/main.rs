use std::{hint::black_box, time::Instant};

use attributed_string::{
    AttributeMap, AttributedString, ByteOffset, MutableAttributedString, Off, Property,
};
use sorted_vector_map::SortedVectorMap;

#[derive(Clone, PartialEq)]
struct Map(SortedVectorMap<&'static str, usize>);

impl AttributeMap for Map {
    type Key = &'static str;
    type Value = usize;

    fn new() -> Self {
        Self(SortedVectorMap::new())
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

struct HasKind;

impl Property<Map> for HasKind {
    const slot: usize = 0;

    fn matches(attributes: &Map) -> bool {
        attributes.get(&"kind") == Some(&1)
    }
}

type Props = (HasKind,);
type Shared = AttributedString<Map, Off, Off, Props, 1>;
type Mutable = MutableAttributedString<Map, Off, Off, Props, 1>;

const SEGMENT_BYTES: usize = 256;
const QUERY_WIDTH: usize = 128;
const EDIT_WIDTH: usize = 16;
const REPLACEMENT: &str = "Z";

fn attributes(kind: usize, tag: usize) -> Map {
    let mut map = Map::new();
    map.insert("kind", kind);
    map.insert("tag", tag);
    map
}

fn text(bytes: usize) -> String {
    const UNIT: &str = "The quick brown fox jumps over the lazy dog. ";
    let mut text = UNIT.repeat(bytes / UNIT.len());
    text.push_str(&UNIT[..bytes % UNIT.len()]);
    text
}

fn fragmented(text: &str) -> Mutable {
    let mut value = Mutable::new(text, Map::new());
    for (tag, start) in (0..text.len()).step_by(SEGMENT_BYTES).enumerate() {
        let end = (start + SEGMENT_BYTES).min(text.len());
        value.set_attributes(ByteOffset(start)..ByteOffset(end), attributes(tag % 2, tag));
    }
    value
}

fn positions(len: usize, count: usize, width: usize) -> Vec<usize> {
    (0..count)
        .map(|index| (index.wrapping_mul(7_919).wrapping_add(137)) % (len - width))
        .collect()
}

fn time(name: &str, samples: usize, operations: usize, mut operation: impl FnMut()) {
    operation();
    for sample in 0..samples {
        let start = Instant::now();
        operation();
        let ns = start.elapsed().as_secs_f64() * 1_000_000_000.0 / operations as f64;
        println!("{name},{sample},{ns:.3}");
    }
}

fn parse_arg(args: &[String], name: &str, default: usize) -> usize {
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| {
            pair[1]
                .parse()
                .expect("benchmark arguments must be integers")
        })
        .unwrap_or(default)
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let bytes = parse_arg(&args, "--bytes", 65_536);
    let samples = parse_arg(&args, "--samples", 7);
    let iterations = parse_arg(&args, "--iterations", 256);
    assert!(bytes >= 1_024 && bytes.is_multiple_of(SEGMENT_BYTES));
    assert!(samples > 0 && iterations > 0);

    let text = text(bytes);
    let positions = positions(text.len(), iterations, QUERY_WIDTH);
    let mut value = fragmented(&text);
    let snapshot = value.to_immutable();
    let immutable_attributes = attributes(1, 0);
    let replacement = Shared::new(REPLACEMENT, attributes(1, usize::MAX));
    let query_range = ByteOffset(QUERY_WIDTH)..ByteOffset(QUERY_WIDTH * 2);

    assert_eq!(
        snapshot.property_run_count::<HasKind>(),
        bytes / SEGMENT_BYTES / 2
    );
    assert_eq!(
        snapshot
            .property_runs::<HasKind>(query_range.clone())
            .count(),
        0
    );
    for &position in positions.iter().take(32) {
        assert!(position + QUERY_WIDTH <= text.len());
        assert_eq!(
            snapshot
                .property_run_at::<HasKind>(ByteOffset(position))
                .is_some(),
            snapshot.attributes_at(ByteOffset(position)).0.get(&"kind") == Some(&1)
        );
    }

    println!("case,sample,ns_per_operation");
    time("construct_uniform/rust", samples, 1, || {
        black_box(Shared::new(black_box(&text), immutable_attributes.clone()));
    });
    time("snapshot_copy/rust", samples, iterations, || {
        for _ in 0..iterations {
            black_box(black_box(&snapshot).clone());
        }
    });
    time("lookup_attributes/rust", samples, iterations, || {
        for &position in &positions {
            black_box(snapshot.attributes_at(ByteOffset(black_box(position))));
        }
    });
    time("property_run_at/rust", samples, iterations, || {
        for &position in &positions {
            black_box(snapshot.property_run_at::<HasKind>(ByteOffset(black_box(position))));
        }
    });
    time("property_run_count/rust", samples, iterations, || {
        for _ in 0..iterations {
            black_box(black_box(&snapshot).property_run_count::<HasKind>());
        }
    });
    time("property_run_count_in/rust", samples, iterations, || {
        for &position in &positions {
            let range = ByteOffset(position)..ByteOffset(position + QUERY_WIDTH);
            black_box(snapshot.property_run_count_in::<HasKind>(black_box(range)));
        }
    });
    time("property_runs/rust", samples, iterations, || {
        for &position in &positions {
            let range = ByteOffset(position)..ByteOffset(position + QUERY_WIDTH);
            black_box(snapshot.property_runs::<HasKind>(black_box(range)).count());
        }
    });
    time("enumerate_runs/rust", samples, iterations, || {
        for &position in &positions {
            let range = ByteOffset(position)..ByteOffset(position + QUERY_WIDTH);
            black_box(snapshot.runs(black_box(range)).count());
        }
    });
    time("substring_128/rust", samples, iterations, || {
        for &position in &positions {
            let range = ByteOffset(position)..ByteOffset(position + QUERY_WIDTH);
            black_box(snapshot.substring(black_box(range)));
        }
    });

    time("set_attributes_16/rust", samples, iterations, || {
        for (index, &position) in positions.iter().enumerate() {
            value.set_attributes(
                ByteOffset(position)..ByteOffset(position + EDIT_WIDTH),
                attributes(index % 2, index),
            );
        }
        black_box(&value);
    });
    let mut value = fragmented(&text);
    time("add_attribute_16/rust", samples, iterations, || {
        for (index, &position) in positions.iter().enumerate() {
            value.add_attribute(
                ByteOffset(position)..ByteOffset(position + EDIT_WIDTH),
                "mark",
                index % 2,
            );
        }
        black_box(&value);
    });
    let mut value = fragmented(&text);
    time(
        "add_remove_attribute_cycle_16/rust",
        samples,
        iterations,
        || {
            for &position in &positions {
                let range = ByteOffset(position)..ByteOffset(position + EDIT_WIDTH);
                value.add_attribute(range.clone(), "temporary", 1);
                value.remove_attribute(range, &"temporary");
            }
            black_box(&value);
        },
    );
    let mut value = fragmented(&text);
    time("replace_text_1/rust", samples, iterations, || {
        for (index, &position) in positions.iter().enumerate() {
            let text = if index % 2 == 0 { "X" } else { "Y" };
            value.replace_text(
                ByteOffset(position)..ByteOffset(position + 1),
                black_box(text),
            );
        }
        black_box(&value);
    });
    let mut value = fragmented(&text);
    time("replace_attributed_1/rust", samples, iterations, || {
        for &position in &positions {
            value.replace_attributed(
                ByteOffset(position)..ByteOffset(position + 1),
                black_box(&replacement),
            );
        }
        black_box(&value);
    });
}
