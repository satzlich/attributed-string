//! Byte-positioned attribute-run queries.

use std::{cmp::Ordering, marker::PhantomData, ops::Range};

use sum_tree::{Bias, Dimension, Dimensions, SeekTarget};

use super::{AttributeMap, AttributeRuns, Property, PropertySet, RunSummary};
use crate::ByteOffset;

/// Counts matching runs preceding a cursor position for one property.
struct PropertyOffset<M, Prop>(usize, PhantomData<fn() -> (M, Prop)>);

impl<M, Prop> Clone for PropertyOffset<M, Prop> {
    fn clone(&self) -> Self {
        Self(self.0, PhantomData)
    }
}

impl<'a, M: AttributeMap, Prop: Property<M>, const N: usize> Dimension<'a, RunSummary<N>>
    for PropertyOffset<M, Prop>
{
    fn zero(_: ()) -> Self {
        Self(0, PhantomData)
    }

    fn add_summary(&mut self, summary: &'a RunSummary<N>, _: ()) {
        self.0 = self
            .0
            .checked_add(summary.counts[Prop::slot])
            .expect("property run count overflows usize");
    }
}

/// Seeks a cursor by its byte position.
struct ByteTarget(ByteOffset);
/// Seeks a cursor by its count of preceding matching runs.
struct PropertyTarget(usize);

impl<'a, M: AttributeMap, Prop: Property<M>, const N: usize>
    SeekTarget<'a, RunSummary<N>, Dimensions<PropertyOffset<M, Prop>, ByteOffset>> for ByteTarget
{
    fn cmp(&self, position: &Dimensions<PropertyOffset<M, Prop>, ByteOffset>, _: ()) -> Ordering {
        Ord::cmp(&self.0, &position.1)
    }
}

impl<'a, M: AttributeMap, Prop: Property<M>, const N: usize>
    SeekTarget<'a, RunSummary<N>, Dimensions<PropertyOffset<M, Prop>, ByteOffset>>
    for PropertyTarget
{
    fn cmp(&self, position: &Dimensions<PropertyOffset<M, Prop>, ByteOffset>, _: ()) -> Ordering {
        Ord::cmp(&self.0, &position.0.0)
    }
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by attributed-string wrappers in a later step"
    )
)]
impl<M: AttributeMap, P: PropertySet<M, N>, const N: usize> AttributeRuns<M, P, N> {
    /// Returns the map and maximal complete-map range containing `position`.
    /// Panics if the position is at or beyond the end.
    pub(crate) fn attributes_at(&self, position: ByteOffset) -> (&M, Range<ByteOffset>) {
        assert!(position.0 < self.len_bytes(), "byte offset out of bounds");
        let (start, end, run) = self.0.find::<ByteOffset, _>((), &position, Bias::Right);
        let run = run.expect("in-bounds position must belong to a run");
        (run.attributes.as_ref(), start..end)
    }

    /// Returns the value and maximal equal-value range containing `position`.
    /// Panics if the position is at or beyond the end.
    pub(crate) fn attribute_at(
        &self,
        key: &M::Key,
        position: ByteOffset,
    ) -> (Option<&M::Value>, Range<ByteOffset>)
    where
        M::Value: PartialEq,
    {
        assert!(position.0 < self.len_bytes(), "byte offset out of bounds");
        let mut cursor = self.0.cursor::<ByteOffset>(());
        cursor.seek(&position, Bias::Right);
        let run = cursor
            .item()
            .expect("in-bounds position must belong to a run");
        let value = run.attributes.get(key);
        let mut start = *cursor.start();
        let mut end = cursor.end();

        let mut previous = cursor.clone();
        previous.prev();
        while let Some(run) = previous.item() {
            if run.attributes.get(key) != value {
                break;
            }
            start = *previous.start();
            previous.prev();
        }

        cursor.next();
        while let Some(run) = cursor.item() {
            if run.attributes.get(key) != value {
                break;
            }
            end = cursor.end();
            cursor.next();
        }
        (value, start..end)
    }

    /// Iterates over canonical runs, clipping their ranges to `range`.
    /// Panics if the range is reversed or out of bounds.
    pub(crate) fn runs(
        &self,
        mut range: Range<ByteOffset>,
    ) -> impl Iterator<Item = (Range<ByteOffset>, &M)> {
        self.assert_valid_range(&range);

        let mut cursor = self.0.cursor::<ByteOffset>(());
        if range.start < range.end {
            cursor.seek(&range.start, Bias::Right);
        }

        std::iter::from_fn(move || {
            if range.start == range.end {
                return None;
            }
            let run = cursor
                .item()
                .expect("nonempty remaining range must overlap a run");
            let start = range.start;
            let end = cursor.end().min(range.end);
            range.start = end;
            if range.start < range.end {
                cursor.next();
            }
            Some((start..end, run.attributes.as_ref()))
        })
    }

    /// Returns the number of canonical runs matching a property.
    pub(crate) fn property_run_count<Prop: Property<M>>(&self) -> usize {
        const {
            assert!(Prop::slot < N, "property slot out of bounds");
        }
        self.summary().counts[Prop::slot]
    }

    /// Returns the number of canonical runs matching a property in `range`.
    /// Panics if the range is reversed or out of bounds.
    pub(crate) fn property_run_count_in<Prop: Property<M>>(
        &self,
        range: Range<ByteOffset>,
    ) -> usize {
        const {
            assert!(Prop::slot < N, "property slot out of bounds");
        }
        self.assert_valid_range(&range);
        if range.is_empty() {
            return 0;
        }
        let mut cursor = self
            .0
            .cursor::<Dimensions<PropertyOffset<M, Prop>, ByteOffset>>(());
        cursor.seek(&ByteTarget(range.start), Bias::Right);
        let before = cursor.start().0.0;
        // Left bias includes the run ending at the range end, but not the next run.
        cursor.seek_forward(&ByteTarget(range.end), Bias::Left);
        let last = cursor
            .item_summary()
            .expect("nonempty range must end in a run")
            .counts[Prop::slot];
        cursor.start().0.0 - before + last
    }

    /// Returns the matching canonical run containing `position`, if it matches.
    /// Panics if the position is at or beyond the end.
    pub(crate) fn property_run_at<Prop: Property<M>>(
        &self,
        position: ByteOffset,
    ) -> Option<(&M, Range<ByteOffset>)> {
        const {
            assert!(Prop::slot < N, "property slot out of bounds");
        }
        assert!(position.0 < self.len_bytes(), "byte offset out of bounds");
        let mut cursor = self.0.cursor::<ByteOffset>(());
        cursor.seek(&position, Bias::Right);
        let summary = cursor
            .item_summary()
            .expect("in-bounds position must belong to a run");
        let run = cursor
            .item()
            .expect("in-bounds position must belong to a run");
        (summary.counts[Prop::slot] != 0)
            .then_some((run.attributes.as_ref(), *cursor.start()..cursor.end()))
    }

    /// Iterates over canonical runs matching a property, clipped to `range`.
    /// Panics if the range is reversed or out of bounds.
    pub(crate) fn property_runs<Prop: Property<M>>(
        &self,
        range: Range<ByteOffset>,
    ) -> impl Iterator<Item = (Range<ByteOffset>, &M)> {
        const {
            assert!(Prop::slot < N, "property slot out of bounds");
        }
        self.assert_valid_range(&range);
        let mut cursor = self
            .0
            .cursor::<Dimensions<PropertyOffset<M, Prop>, ByteOffset>>(());
        if !range.is_empty() {
            cursor.seek(&ByteTarget(range.start), Bias::Right);
            if cursor
                .item_summary()
                .expect("nonempty range must start in a run")
                .counts[Prop::slot]
                == 0
            {
                let count = PropertyTarget(cursor.start().0.0);
                cursor.seek_forward(&count, Bias::Right);
            }
        }
        std::iter::from_fn(move || {
            if range.is_empty() || cursor.start().1 >= range.end {
                return None;
            }
            let run = cursor.item()?;
            let start = cursor.start().1.max(range.start);
            let end = cursor.end().1.min(range.end);
            let next = PropertyTarget(cursor.start().0.0 + 1);
            // Right bias skips any following subtrees with no additional matches.
            cursor.seek_forward(&next, Bias::Right);
            Some((start..end, run.attributes.as_ref()))
        })
    }
}
