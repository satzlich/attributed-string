//! Byte-positioned attribute-run queries.

use std::ops::Range;

use sum_tree::Bias;

use super::{AttributeMap, AttributeRuns};
use crate::ByteOffset;

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by attributed-string wrappers in a later step"
    )
)]
impl<M: AttributeMap> AttributeRuns<M> {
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
        assert!(range.start <= range.end, "range start exceeds range end");
        assert!(range.end.0 <= self.len_bytes(), "byte range out of bounds");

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
}
