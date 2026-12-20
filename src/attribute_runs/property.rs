//! Compile-time property matchers and property sets.

use super::AttributeMap;

/// A predicate for one property of an attribute map.
///
/// Implementations use a fixed compile-time slot and receive the complete map.
/// Equal maps must produce the same result for every matcher.
/// Query only matchers in the configured property set: slot bounds are checked,
/// but membership is not.
#[allow(non_upper_case_globals)]
pub trait Property<M: AttributeMap> {
    /// The slot used for this property's run count.
    const slot: usize;

    /// Returns whether the complete map matches this property.
    fn matches(attributes: &M) -> bool;
}

/// A fixed set of properties that can summarize attribute maps.
///
/// Implementations write each property's result to its compile-time slot.
/// Each property must use a distinct slot within `N`; slot uniqueness is not
/// checked.
pub trait PropertySet<M: AttributeMap, const N: usize> {
    /// Builds the run counts for `attributes`.
    fn counts(attributes: &M) -> [usize; N];
}

/// A property set with no tracked properties.
pub struct NoProperties;

impl<M: AttributeMap> PropertySet<M, 0> for NoProperties {
    fn counts(_: &M) -> [usize; 0] {
        []
    }
}

impl<M: AttributeMap, A: Property<M>> PropertySet<M, 1> for (A,) {
    fn counts(attributes: &M) -> [usize; 1] {
        const {
            assert!(A::slot < 1, "property slot out of bounds");
        }
        let mut counts = [0; 1];
        counts[A::slot] = usize::from(A::matches(attributes));
        counts
    }
}

impl<M: AttributeMap, A: Property<M>, B: Property<M>> PropertySet<M, 2> for (A, B) {
    fn counts(attributes: &M) -> [usize; 2] {
        const {
            assert!(A::slot < 2, "property slot out of bounds");
        }
        const {
            assert!(B::slot < 2, "property slot out of bounds");
        }
        let mut counts = [0; 2];
        counts[A::slot] = usize::from(A::matches(attributes));
        counts[B::slot] = usize::from(B::matches(attributes));
        counts
    }
}

impl<M: AttributeMap, A: Property<M>, B: Property<M>, C: Property<M>> PropertySet<M, 3>
    for (A, B, C)
{
    fn counts(attributes: &M) -> [usize; 3] {
        const {
            assert!(A::slot < 3, "property slot out of bounds");
        }
        const {
            assert!(B::slot < 3, "property slot out of bounds");
        }
        const {
            assert!(C::slot < 3, "property slot out of bounds");
        }
        let mut counts = [0; 3];
        counts[A::slot] = usize::from(A::matches(attributes));
        counts[B::slot] = usize::from(B::matches(attributes));
        counts[C::slot] = usize::from(C::matches(attributes));
        counts
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{NoProperties, Property, PropertySet};
    use crate::AttributeMap;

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

    struct OpenStatus;
    impl Property<TestMap> for OpenStatus {
        const slot: usize = 0;

        fn matches(attributes: &TestMap) -> bool {
            attributes.get(&"status") == Some(&1)
        }
    }

    struct HasLink;
    impl Property<TestMap> for HasLink {
        const slot: usize = 1;

        fn matches(attributes: &TestMap) -> bool {
            attributes.get(&"link").is_some()
        }
    }

    struct BoldFont;
    impl Property<TestMap> for BoldFont {
        const slot: usize = 2;

        fn matches(attributes: &TestMap) -> bool {
            attributes.get(&"font") == Some(&700)
        }
    }

    fn map(entries: &[(&'static str, usize)]) -> TestMap {
        let mut result = TestMap::new();
        for &(key, value) in entries {
            result.insert(key, value);
        }
        result
    }

    #[test]
    fn no_properties_has_no_counts() {
        assert_eq!(
            <NoProperties as PropertySet<TestMap, 0>>::counts(&map(&[])),
            []
        );
    }

    #[test]
    fn one_property_writes_its_compile_time_slot() {
        assert_eq!(
            <(OpenStatus,) as PropertySet<TestMap, 1>>::counts(&map(&[("status", 1)])),
            [1]
        );
        assert_eq!(
            <(OpenStatus,) as PropertySet<TestMap, 1>>::counts(&map(&[("status", 2)])),
            [0]
        );
    }

    #[test]
    fn two_properties_fill_distinct_slots() {
        assert_eq!(
            <(OpenStatus, HasLink) as PropertySet<TestMap, 2>>::counts(&map(&[
                ("status", 1),
                ("link", 7),
            ])),
            [1, 1]
        );
        assert_eq!(
            <(OpenStatus, HasLink) as PropertySet<TestMap, 2>>::counts(&map(&[("status", 2)])),
            [0, 0]
        );
    }

    #[test]
    fn three_properties_support_key_value_and_map_properties() {
        assert_eq!(
            <(OpenStatus, HasLink, BoldFont) as PropertySet<TestMap, 3>>::counts(&map(&[
                ("status", 1),
                ("link", 9),
                ("font", 700),
            ])),
            [1, 1, 1]
        );
        assert_eq!(
            <(OpenStatus, HasLink, BoldFont) as PropertySet<TestMap, 3>>::counts(&map(&[
                ("status", 2),
                ("font", 400),
            ])),
            [0, 0, 0]
        );
    }

    #[test]
    fn logically_equal_maps_match_the_same_properties() {
        let forward = map(&[("status", 1), ("link", 7)]);
        let reverse = map(&[("link", 7), ("status", 1)]);
        assert_eq!(forward, reverse);
        assert_eq!(
            <(OpenStatus, HasLink) as PropertySet<TestMap, 2>>::counts(&forward),
            <(OpenStatus, HasLink) as PropertySet<TestMap, 2>>::counts(&reverse)
        );
    }

    #[test]
    fn uniform_runs_build_property_summaries() {
        use crate::attribute_runs::runs::AttributeRuns;

        let matching: AttributeRuns<TestMap, (OpenStatus,), 1> =
            AttributeRuns::new_uniform(4, map(&[("status", 1)]));
        assert_eq!(matching.summary().bytes, 4);
        assert_eq!(matching.summary().run_count, 1);
        assert_eq!(matching.summary().counts, [1]);

        let mixed: AttributeRuns<TestMap, (OpenStatus, HasLink), 2> =
            AttributeRuns::new_uniform(3, map(&[("status", 2), ("link", 7)]));
        assert_eq!(mixed.summary().counts, [0, 1]);
    }

    #[test]
    fn property_summary_counts_add_componentwise_and_check_overflow() {
        use crate::attribute_runs::summary::RunSummary;
        use sum_tree::ContextLessSummary;

        let mut left = RunSummary {
            bytes: 2,
            run_count: 2,
            counts: [1, 2],
        };
        left.add_summary(&RunSummary {
            bytes: 3,
            run_count: 1,
            counts: [2, 1],
        });
        assert_eq!(left.bytes, 5);
        assert_eq!(left.run_count, 3);
        assert_eq!(left.counts, [3, 3]);

        let mut overflow = RunSummary {
            bytes: 0,
            run_count: 0,
            counts: [usize::MAX, 0],
        };
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                overflow.add_summary(&RunSummary {
                    bytes: 0,
                    run_count: 0,
                    counts: [1, 0],
                });
            }))
            .is_err()
        );
    }

    #[test]
    fn property_summaries_recompute_after_split_merge_and_replace() {
        use crate::ByteOffset;
        use crate::attribute_runs::runs::AttributeRuns;

        let original: AttributeRuns<TestMap, (OpenStatus,), 1> =
            AttributeRuns::new_uniform(4, map(&[("status", 1)]));
        let matching: AttributeRuns<TestMap, (OpenStatus,), 1> =
            AttributeRuns::new_uniform(2, map(&[("status", 1)]));
        let merged = original.replace(ByteOffset(0)..ByteOffset(0), &matching);
        assert_eq!(merged.summary().bytes, 6);
        assert_eq!(merged.summary().run_count, 1);
        assert_eq!(merged.summary().counts, [1]);

        let split = original.replace(
            ByteOffset(2)..ByteOffset(2),
            &AttributeRuns::new_uniform(2, map(&[("status", 2)])),
        );
        assert_eq!(split.summary().bytes, 6);
        assert_eq!(split.summary().run_count, 3);
        assert_eq!(split.summary().counts, [2]);
    }
}
