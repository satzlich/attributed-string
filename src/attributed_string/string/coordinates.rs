//! Coordinate conversions for immutable attributed strings.

use std::ops::Range;

use super::AttributedString;
use crate::{
    AttributeMap, PropertySet,
    big_string::{coordinates::TextOffset, metrics::Counter},
};

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    AttributedString<M, L, T, P, N>
{
    /// Converts an in-bounds offset, flooring scalar-interior cross-unit positions.
    pub fn convert_offset<S: TextOffset, D: TextOffset>(&self, offset: S) -> D {
        self.text.convert_offset(offset)
    }

    /// Converts both endpoints of an ordered, in-bounds range.
    pub fn convert_range<S: TextOffset, D: TextOffset>(&self, range: Range<S>) -> Range<D> {
        self.text.convert_range(range)
    }
}
