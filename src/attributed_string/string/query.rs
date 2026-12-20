//! Basic immutable attributed-string queries.

use std::ops::Range;

use super::AttributedString;
use crate::{
    AttributeMap, PropertySet,
    big_string::{coordinates::TextOffset, metrics::Counter},
};

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    AttributedString<M, L, T, P, N>
{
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
