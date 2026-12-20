//! Immutable text and attribute snapshots.

use crate::{
    AttributeMap, BigString, NoProperties, Off, PropertySet, attribute_runs::runs::AttributeRuns,
    big_string::metrics::Counter,
};

mod coordinates;
mod property;
mod query;

#[cfg(test)]
mod tests;

/// Persistent text paired with complete attribute maps over scalar-aligned runs.
pub struct AttributedString<
    M: AttributeMap,
    L: Counter = Off,
    T: Counter = Off,
    P: PropertySet<M, N> = NoProperties,
    const N: usize = 0,
> {
    pub(super) text: BigString<L, T>,
    pub(super) runs: AttributeRuns<M, P, N>,
}

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize> Clone
    for AttributedString<M, L, T, P, N>
{
    fn clone(&self) -> Self {
        Self {
            text: self.text.clone(),
            runs: self.runs.clone(),
        }
    }
}

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    AttributedString<M, L, T, P, N>
{
    /// Creates a uniformly attributed string. Empty text has no runs.
    pub fn new(text: &str, attributes: M) -> Self {
        Self {
            text: BigString::from_text(text),
            runs: AttributeRuns::new_uniform(text.len(), attributes),
        }
    }

    /// Returns the immutable text snapshot.
    pub fn text(&self) -> &BigString<L, T> {
        &self.text
    }

    /// Returns the text length in UTF-8 bytes.
    pub fn len_bytes(&self) -> usize {
        self.text.len_bytes()
    }

    /// Returns the text length in UTF-16 code units.
    pub fn len_utf16(&self) -> usize {
        self.text.len_utf16()
    }

    /// Returns the number of Unicode scalar values.
    pub fn len_chars(&self) -> usize {
        self.text.len_chars()
    }

    /// Returns whether the text is empty.
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
}
