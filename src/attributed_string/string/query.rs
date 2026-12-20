//! Basic immutable attributed-string queries.

use std::ops::Range;

use super::AttributedString;
use crate::{
    AttributeMap, ByteOffset, PropertySet,
    big_string::{coordinates::TextOffset, metrics::Counter},
};

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    AttributedString<M, L, T, P, N>
{
    /// Returns the complete map and maximal range containing `position`.
    /// Panics if the position is at or beyond the end.
    pub fn attributes_at<O: TextOffset>(&self, position: O) -> (&M, Range<ByteOffset>) {
        self.runs.attributes_at(self.text.normalize_point(position))
    }

    /// Returns the value and maximal equal-value range containing `position`.
    /// Panics if the position is at or beyond the end.
    pub fn attribute_at<'a, O: TextOffset>(
        &'a self,
        key: &M::Key,
        position: O,
    ) -> (Option<&'a M::Value>, Range<ByteOffset>)
    where
        M::Value: PartialEq,
    {
        self.runs
            .attribute_at(key, self.text.normalize_point(position))
    }

    /// Iterates over canonical complete-map runs, clipped to the normalized range.
    /// Panics if the range is reversed or out of bounds.
    pub fn runs<O: TextOffset>(
        &self,
        range: Range<O>,
    ) -> impl Iterator<Item = (Range<ByteOffset>, &M)> + '_ {
        self.runs.runs(self.text.normalize_query_range(range))
    }

    /// Returns a persistent substring with coordinates rebased to zero.
    /// Panics if the range is reversed or out of bounds.
    pub fn substring<O: TextOffset>(&self, range: Range<O>) -> Self {
        let range = self.text.normalize_query_range(range);
        Self {
            text: self.text.substring(range.clone()),
            runs: self.runs.substring(range),
        }
    }
}
