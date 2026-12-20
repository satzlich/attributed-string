//! Basic immutable attributed-string queries.

use std::ops::Range;

use super::AttributedString;
use crate::{AttributeMap, ByteOffset, PropertySet, big_string::metrics::Counter};

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    AttributedString<M, L, T, P, N>
{
    /// Returns the complete map and maximal range containing the byte `position`.
    /// Does not normalize the byte position; use [`crate::BigString::normalize_point`] when needed.
    /// Panics if the position is at or beyond the end.
    pub fn attributes_at(&self, position: ByteOffset) -> (&M, Range<ByteOffset>) {
        self.runs.attributes_at(position)
    }

    /// Returns the value and maximal equal-value range containing the byte `position`.
    /// Does not normalize the byte position; use [`crate::BigString::normalize_point`] when needed.
    /// Panics if the position is at or beyond the end.
    pub fn attribute_at<'a>(
        &'a self,
        key: &M::Key,
        position: ByteOffset,
    ) -> (Option<&'a M::Value>, Range<ByteOffset>)
    where
        M::Value: PartialEq,
    {
        self.runs.attribute_at(key, position)
    }

    /// Iterates over canonical complete-map runs overlapping the exact byte range.
    /// Does not normalize the range; use [`crate::BigString::normalize_query_range`] when needed.
    /// Panics if the range is reversed or out of bounds.
    pub fn runs(
        &self,
        range: Range<ByteOffset>,
    ) -> impl Iterator<Item = (Range<ByteOffset>, &M)> + '_ {
        self.runs.runs(range)
    }

    /// Returns a persistent substring with coordinates rebased to zero.
    /// Panics if the range is reversed, out of bounds, or not character-aligned.
    pub fn substring(&self, range: Range<ByteOffset>) -> Self {
        Self {
            text: self.text.substring(range.clone()),
            runs: self.runs.substring(range),
        }
    }
}
