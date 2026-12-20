use std::{hint::black_box, time::Instant};

use attributed_string::{
    AttributeMap, AttributedString as Current, ByteOffset,
    MutableAttributedString as CurrentMutable, Off, Property,
};
use sorted_vector_map::SortedVectorMap;
use textkit_rs::{
    AttributeKey, AttributeValue, AttributedString as TextKit,
    MutableAttributedString as TextKitMutable, TextAttributes, TextLocation, TextRange,
};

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
type CurrentString = Current<Map, Off, Off, Props, 1>;
type CurrentMutableString = CurrentMutable<Map, Off, Off, Props, 1>;

const SEGMENT_BYTES: usize = 256;
const QUERY_WIDTH: usize = 128;
const EDIT_WIDTH: usize = 16;
const REPLACEMENT: &str = "Z";

fn current_attributes(kind: usize, tag: usize) -> Map {
    let mut attrs = Map::new();
    attrs.insert("kind", kind);
    attrs.insert("tag", tag);
    attrs
}

fn textkit_attributes(
    kind: usize,
    tag: usize,
    kind_key: &AttributeKey,
    tag_key: &AttributeKey,
) -> TextAttributes {
    let mut attrs = TextAttributes::new();
    attrs.insert(kind_key.clone(), AttributeValue::Integer(kind as i64));
    attrs.insert(tag_key.clone(), AttributeValue::Integer(tag as i64));
    attrs
}

fn textkit_range(start: usize, end: usize) -> TextRange {
    TextRange::new(TextLocation::new(start), TextLocation::new(end))
}

fn text(bytes: usize) -> String {
    const UNIT: &str = "The quick brown fox jumps over the lazy dog. ";
    let mut text = UNIT.repeat(bytes / UNIT.len());
    text.push_str(&UNIT[..bytes % UNIT.len()]);
    text
}

fn current_fragmented(text: &str) -> CurrentMutableString {
    let mut value = CurrentMutableString::new(text, Map::new());
    for (tag, start) in (0..text.len()).step_by(SEGMENT_BYTES).enumerate() {
        let end = (start + SEGMENT_BYTES).min(text.len());
        value.set_attributes(
            ByteOffset(start)..ByteOffset(end),
            current_attributes(tag % 2, tag),
        );
    }
    value
}

fn textkit_fragmented(
    text: &str,
    kind_key: &AttributeKey,
    tag_key: &AttributeKey,
) -> TextKitMutable {
    let mut value = TextKitMutable::new(text.to_owned());
    for (tag, start) in (0..text.len()).step_by(SEGMENT_BYTES).enumerate() {
        let end = (start + SEGMENT_BYTES).min(text.len());
        value.set_attributes(
            textkit_range(start, end),
            &textkit_attributes(tag % 2, tag, kind_key, tag_key),
        );
    }
    value
}

fn positions(len: usize, count: usize, width: usize) -> Vec<usize> {
    (0..count)
        .map(|index| (index.wrapping_mul(7_919).wrapping_add(137)) % (len - width))
        .collect()
}

fn measure(name: &str, samples: usize, operations: usize, mut operation: impl FnMut()) {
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

fn count_textkit_kind(value: &TextKit, range: TextRange, kind_key: &AttributeKey) -> usize {
    let mut count = 0;
    value.enumerate_attributes(range, false, |attrs, _| {
        count += usize::from(attrs.get(kind_key) == Some(&AttributeValue::Integer(1)));
        true
    });
    count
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
    let query_range = ByteOffset(QUERY_WIDTH)..ByteOffset(QUERY_WIDTH * 2);
    let kind_key = AttributeKey::new("kind");
    let tag_key = AttributeKey::new("tag");
    let mark_key = AttributeKey::new("mark");
    let temporary_key = AttributeKey::new("temporary");
    let mut current = current_fragmented(&text);
    let mut textkit = textkit_fragmented(&text, &kind_key, &tag_key);
    let current_snapshot = current.to_immutable();
    let textkit_snapshot = textkit.attributed().clone();
    let current_replacement = CurrentString::new(REPLACEMENT, current_attributes(1, 999_999));
    let textkit_replacement = TextKit::from(REPLACEMENT).setting_attributes(
        textkit_range(0, REPLACEMENT.len()),
        &textkit_attributes(1, 999_999, &kind_key, &tag_key),
    );
    let textkit_inherited_replacements: Vec<_> = positions
        .iter()
        .map(|&position| {
            let attrs = textkit_snapshot
                .attributes_at(TextLocation::new(position))
                .expect("position is in bounds")
                .0;
            TextKit::from("X").setting_attributes(textkit_range(0, 1), attrs)
        })
        .collect();

    assert_eq!(
        current_snapshot.property_run_count::<HasKind>(),
        bytes / SEGMENT_BYTES / 2
    );
    assert_eq!(
        current_snapshot
            .property_runs::<HasKind>(query_range.clone())
            .count(),
        count_textkit_kind(
            &textkit_snapshot,
            textkit_range(QUERY_WIDTH, QUERY_WIDTH * 2),
            &kind_key,
        )
    );
    for &position in positions.iter().take(32) {
        assert_eq!(
            current_snapshot
                .attributes_at(ByteOffset(position))
                .0
                .get(&"kind")
                == Some(&1),
            textkit_snapshot
                .attributes_at(TextLocation::new(position))
                .expect("position is in bounds")
                .0
                .get(&kind_key)
                == Some(&AttributeValue::Integer(1))
        );
    }

    println!("case,sample,ns_per_operation");
    measure("construct_plain/current", samples, 1, || {
        black_box(CurrentString::new(black_box(&text), Map::new()));
    });
    measure("construct_plain/textkit", samples, 1, || {
        black_box(TextKit::from(black_box(text.as_str())));
    });
    measure("immutable_clone/current", samples, iterations, || {
        for _ in 0..iterations {
            black_box(black_box(&current_snapshot).clone());
        }
    });
    measure("immutable_clone/textkit", samples, iterations, || {
        for _ in 0..iterations {
            black_box(black_box(&textkit_snapshot).clone());
        }
    });
    measure(
        "mutable_from_immutable/current",
        samples,
        iterations,
        || {
            for _ in 0..iterations {
                black_box(black_box(&current_snapshot).to_mutable());
            }
        },
    );
    measure(
        "mutable_from_immutable/textkit",
        samples,
        iterations,
        || {
            for _ in 0..iterations {
                black_box(TextKitMutable::from_attributed(
                    black_box(&textkit_snapshot).clone(),
                ));
            }
        },
    );
    measure("lookup_attributes/current", samples, iterations, || {
        for &position in &positions {
            black_box(current_snapshot.attributes_at(ByteOffset(black_box(position))));
        }
    });
    measure("lookup_attributes/textkit", samples, iterations, || {
        for &position in &positions {
            black_box(textkit_snapshot.attributes_at(TextLocation::new(black_box(position))));
        }
    });
    measure("enumerate_runs/current", samples, iterations, || {
        for &position in &positions {
            black_box(
                current_snapshot
                    .runs(ByteOffset(position)..ByteOffset(position + QUERY_WIDTH))
                    .count(),
            );
        }
    });
    measure("enumerate_runs/textkit", samples, iterations, || {
        for &position in &positions {
            let mut count = 0;
            textkit_snapshot.enumerate_attributes(
                textkit_range(position, position + QUERY_WIDTH),
                false,
                |_, _| {
                    count += 1;
                    true
                },
            );
            black_box(count);
        }
    });
    measure("property_run_count/current", samples, iterations, || {
        for _ in 0..iterations {
            black_box(black_box(&current_snapshot).property_run_count::<HasKind>());
        }
    });
    measure("property_run_count/textkit", samples, iterations, || {
        for _ in 0..iterations {
            black_box(count_textkit_kind(
                black_box(&textkit_snapshot),
                textkit_range(0, bytes),
                &kind_key,
            ));
        }
    });
    measure("property_run_count_in/current", samples, iterations, || {
        for &position in &positions {
            black_box(current_snapshot.property_run_count_in::<HasKind>(
                ByteOffset(position)..ByteOffset(position + QUERY_WIDTH),
            ));
        }
    });
    measure("property_run_count_in/textkit", samples, iterations, || {
        for &position in &positions {
            black_box(count_textkit_kind(
                &textkit_snapshot,
                textkit_range(position, position + QUERY_WIDTH),
                &kind_key,
            ));
        }
    });
    measure("property_runs/current", samples, iterations, || {
        for &position in &positions {
            black_box(
                current_snapshot
                    .property_runs::<HasKind>(
                        ByteOffset(position)..ByteOffset(position + QUERY_WIDTH),
                    )
                    .count(),
            );
        }
    });
    measure("property_runs/textkit", samples, iterations, || {
        for &position in &positions {
            black_box(count_textkit_kind(
                &textkit_snapshot,
                textkit_range(position, position + QUERY_WIDTH),
                &kind_key,
            ));
        }
    });
    measure("substring_128/current", samples, iterations, || {
        for &position in &positions {
            black_box(
                current_snapshot
                    .substring(ByteOffset(position)..ByteOffset(position + QUERY_WIDTH)),
            );
        }
    });
    measure("substring_128/textkit", samples, iterations, || {
        for &position in &positions {
            black_box(textkit_snapshot.substring(textkit_range(position, position + QUERY_WIDTH)));
        }
    });

    measure("set_attributes_16/current", samples, iterations, || {
        for (index, &position) in positions.iter().enumerate() {
            current.set_attributes(
                ByteOffset(position)..ByteOffset(position + EDIT_WIDTH),
                current_attributes(index % 2, index),
            );
        }
        black_box(&current);
    });
    measure("set_attributes_16/textkit", samples, iterations, || {
        for (index, &position) in positions.iter().enumerate() {
            textkit.set_attributes(
                textkit_range(position, position + EDIT_WIDTH),
                &textkit_attributes(index % 2, index, &kind_key, &tag_key),
            );
        }
        black_box(&textkit);
    });
    let mut current = current_fragmented(&text);
    let mut textkit = textkit_fragmented(&text, &kind_key, &tag_key);
    measure("add_attribute_16/current", samples, iterations, || {
        for (index, &position) in positions.iter().enumerate() {
            current.add_attribute(
                ByteOffset(position)..ByteOffset(position + EDIT_WIDTH),
                "mark",
                index % 2,
            );
        }
        black_box(&current);
    });
    measure("add_attribute_16/textkit", samples, iterations, || {
        for (index, &position) in positions.iter().enumerate() {
            textkit.add_attribute(
                textkit_range(position, position + EDIT_WIDTH),
                mark_key.clone(),
                AttributeValue::Integer((index % 2) as i64),
            );
        }
        black_box(&textkit);
    });
    let mut current = current_fragmented(&text);
    let mut textkit = textkit_fragmented(&text, &kind_key, &tag_key);
    measure(
        "add_remove_attribute_cycle_16/current",
        samples,
        iterations,
        || {
            for &position in &positions {
                let range = ByteOffset(position)..ByteOffset(position + EDIT_WIDTH);
                current.add_attribute(range.clone(), "temporary", 1);
                current.remove_attribute(range, &"temporary");
            }
            black_box(&current);
        },
    );
    measure(
        "add_remove_attribute_cycle_16/textkit",
        samples,
        iterations,
        || {
            for &position in &positions {
                let range = textkit_range(position, position + EDIT_WIDTH);
                textkit.add_attribute(range, temporary_key.clone(), AttributeValue::Integer(1));
                textkit.remove_attribute(range, &temporary_key);
            }
            black_box(&textkit);
        },
    );
    let mut current = current_fragmented(&text);
    let mut textkit = textkit_fragmented(&text, &kind_key, &tag_key);
    measure(
        "replace_text_inherit_1/current",
        samples,
        iterations,
        || {
            for (index, &position) in positions.iter().enumerate() {
                current.replace_text(
                    ByteOffset(position)..ByteOffset(position + 1),
                    if index % 2 == 0 { "X" } else { "Y" },
                );
            }
            black_box(&current);
        },
    );
    measure(
        "replace_text_inherit_1/textkit",
        samples,
        iterations,
        || {
            for (index, &position) in positions.iter().enumerate() {
                textkit.replace(
                    textkit_range(position, position + 1),
                    textkit_inherited_replacements[index].clone(),
                );
            }
            black_box(&textkit);
        },
    );
    let mut current = current_fragmented(&text);
    let mut textkit = textkit_fragmented(&text, &kind_key, &tag_key);
    measure("replace_attributed_1/current", samples, iterations, || {
        for &position in &positions {
            current.replace_attributed(
                ByteOffset(position)..ByteOffset(position + 1),
                black_box(&current_replacement),
            );
        }
        black_box(&current);
    });
    measure("replace_attributed_1/textkit", samples, iterations, || {
        for &position in &positions {
            textkit.replace(
                textkit_range(position, position + 1),
                black_box(&textkit_replacement).clone(),
            );
        }
        black_box(&textkit);
    });
}
