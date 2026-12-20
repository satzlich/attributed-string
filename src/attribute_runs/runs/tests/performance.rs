use std::{
    hint::black_box,
    marker::PhantomData,
    num::NonZeroUsize,
    sync::Arc,
    time::{Duration, Instant},
};

use super::{AttributeMap, AttributeRuns, NoProperties, Property, Run, SumTree, TestMap};
use crate::{ByteOffset, PropertySet};

struct Selected;

impl Property<TestMap> for Selected {
    const slot: usize = 0;

    fn matches(attributes: &TestMap) -> bool {
        attributes.get(&"selected").is_some()
    }
}

fn fixture<P: PropertySet<TestMap, N>, const N: usize>(
    size: usize,
    match_every: usize,
) -> AttributeRuns<TestMap, P, N> {
    let items = (0..size).map(|id| {
        let mut map = TestMap::new();
        map.insert("id", id);
        if match_every != 0 && id % match_every == 0 {
            map.insert("selected", 1);
        }
        Run::new(NonZeroUsize::new(4).unwrap(), Arc::new(map))
    });
    AttributeRuns(SumTree::from_iter(items, ()), PhantomData)
}

fn run_iterations(mut operation: impl FnMut(usize), iterations: usize) -> Duration {
    let start = Instant::now();
    for i in 0..iterations {
        operation(black_box(i));
    }
    start.elapsed()
}

fn measure(name: &str, size: usize, density: &str, mut operation: impl FnMut(usize)) {
    let mut iterations = 1;
    while run_iterations(&mut operation, iterations) < Duration::from_millis(20) {
        iterations *= 2;
    }
    let mut samples = [0.0; 7];
    for sample in &mut samples {
        *sample = run_iterations(&mut operation, iterations).as_nanos() as f64 / iterations as f64;
    }
    let mut sorted = samples;
    sorted.sort_by(f64::total_cmp);
    println!(
        "{size},{density},{name},{iterations},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2}",
        sorted[3],
        samples[0],
        samples[1],
        samples[2],
        samples[3],
        samples[4],
        samples[5],
        samples[6]
    );
}

#[test]
#[ignore = "manual release-mode performance measurement"]
fn attribute_runs_performance() {
    println!(
        "runs,density,operation,iterations,median_ns,sample_1,sample_2,sample_3,sample_4,sample_5,sample_6,sample_7"
    );
    for size in [256, 16_384] {
        for (density, match_every) in [("none", 0), ("sparse", 100), ("dense", 1)] {
            let runs: AttributeRuns<TestMap, (Selected,), 1> = fixture(size, match_every);
            let untracked: AttributeRuns<TestMap, NoProperties, 0> = fixture(size, match_every);
            let end = ByteOffset(size * 4);
            let count = runs
                .runs(ByteOffset(0)..end)
                .filter(|(_, attributes)| Selected::matches(attributes))
                .count();
            assert_eq!(runs.property_run_count::<Selected>(), count);
            assert_eq!(
                runs.property_run_count_in::<Selected>(ByteOffset(0)..end),
                count
            );
            assert_eq!(
                runs.property_runs::<Selected>(ByteOffset(0)..end).count(),
                count
            );
            for start in [0, size / 4, size / 2 - 1] {
                let range = ByteOffset(start * 4)..ByteOffset((start + size / 2) * 4);
                let expected: Vec<_> = runs
                    .runs(range.clone())
                    .filter(|(_, attributes)| Selected::matches(attributes))
                    .collect();
                assert_eq!(
                    runs.property_run_count_in::<Selected>(range.clone()),
                    expected.len()
                );
                assert_eq!(
                    runs.property_runs::<Selected>(range).collect::<Vec<_>>(),
                    expected
                );
            }

            measure("total_count", size, density, |_| {
                black_box(black_box(&runs).property_run_count::<Selected>());
            });
            measure("point", size, density, |i| {
                let position = ByteOffset((i % size) * 4);
                black_box(runs.property_run_at::<Selected>(black_box(position)));
            });
            measure("range_count", size, density, |i| {
                let start = (i % (size / 2)) * 4;
                black_box(runs.property_run_count_in::<Selected>(
                    ByteOffset(start)..ByteOffset(start + size * 2),
                ));
            });
            measure("range_count_scan", size, density, |i| {
                let start = (i % (size / 2)) * 4;
                black_box(
                    runs.runs(ByteOffset(start)..ByteOffset(start + size * 2))
                        .filter(|(_, attributes)| Selected::matches(attributes))
                        .count(),
                );
            });
            measure("enumerate", size, density, |_| {
                black_box(
                    runs.property_runs::<Selected>(ByteOffset(0)..black_box(end))
                        .fold(0usize, |sum, (range, _)| {
                            sum.wrapping_add(black_box(range.start.0))
                        }),
                );
            });
            measure("enumerate_scan", size, density, |_| {
                black_box(
                    runs.runs(ByteOffset(0)..black_box(end))
                        .filter(|(_, attributes)| Selected::matches(attributes))
                        .fold(0usize, |sum, (range, _)| {
                            sum.wrapping_add(black_box(range.start.0))
                        }),
                );
            });
            measure("snapshot", size, density, |_| {
                black_box(black_box(&runs).clone());
            });
            measure("substring", size, density, |i| {
                let start = (i % (size / 2)) * 4;
                black_box(runs.substring(ByteOffset(start)..ByteOffset(start + size * 2)));
            });
            let tracked_replacement = AttributeRuns::new_uniform(4, TestMap::new());
            let plain_replacement = AttributeRuns::new_uniform(4, TestMap::new());
            measure("replace_tracked", size, density, |i| {
                let start = (i % size) * 4;
                black_box(runs.replace(
                    ByteOffset(start)..ByteOffset(start + 4),
                    &tracked_replacement,
                ));
            });
            measure("replace_untracked", size, density, |i| {
                let start = (i % size) * 4;
                black_box(
                    untracked.replace(ByteOffset(start)..ByteOffset(start + 4), &plain_replacement),
                );
            });
            measure("overlay_16_runs", size, density, |i| {
                let start = (i % (size - 16)) * 4;
                black_box(runs.add_attribute(
                    ByteOffset(start)..ByteOffset(start + 64),
                    "extra",
                    1,
                ));
            });
        }
    }
}
