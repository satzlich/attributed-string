//! Read forwarding for mutable attributed strings.

use std::ops::Range;

use super::super::string::AttributedString;
use super::MutableAttributedString;
use crate::{
    AttributeMap, BigString, ByteOffset, PropertySet,
    big_string::{coordinates::TextOffset, metrics::Counter},
};

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    MutableAttributedString<M, L, T, P, N>
{
    /// Returns the immutable text snapshot.
    pub fn text(&self) -> &BigString<L, T> {
        self.current.text()
    }

    /// Returns the text length in UTF-8 bytes.
    pub fn len_bytes(&self) -> usize {
        self.current.len_bytes()
    }

    /// Returns the text length in UTF-16 code units.
    pub fn len_utf16(&self) -> usize {
        self.current.len_utf16()
    }

    /// Returns the number of Unicode scalar values.
    pub fn len_chars(&self) -> usize {
        self.current.len_chars()
    }

    /// Returns whether the text is empty.
    pub fn is_empty(&self) -> bool {
        self.current.is_empty()
    }

    /// Converts an in-bounds offset, flooring scalar-interior cross-unit positions.
    pub fn convert_offset<S: TextOffset, D: TextOffset>(&self, offset: S) -> D {
        self.current.convert_offset(offset)
    }

    /// Converts both endpoints of an ordered, in-bounds range.
    pub fn convert_range<S: TextOffset, D: TextOffset>(&self, range: Range<S>) -> Range<D> {
        self.current.convert_range(range)
    }

    /// Returns a persistent substring with coordinates rebased to zero.
    /// Panics if the range is reversed, out of bounds, or not character-aligned.
    pub fn substring(&self, range: Range<ByteOffset>) -> AttributedString<M, L, T, P, N> {
        self.current.substring(range)
    }

    /// Returns the complete map and maximal range containing the byte `position`.
    /// Does not normalize the byte position; use [`crate::BigString::normalize_point`] when needed.
    /// Panics if the position is at or beyond the end.
    pub fn attributes_at(&self, position: ByteOffset) -> (&M, Range<ByteOffset>) {
        self.current.attributes_at(position)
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
        self.current.attribute_at(key, position)
    }

    /// Iterates over canonical complete-map runs overlapping the exact byte range.
    /// Does not normalize the range; use [`crate::BigString::normalize_query_range`] when needed.
    /// Panics if the range is reversed or out of bounds.
    pub fn runs(
        &self,
        range: Range<ByteOffset>,
    ) -> impl Iterator<Item = (Range<ByteOffset>, &M)> + '_ {
        self.current.runs(range)
    }
}
