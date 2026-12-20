//! Persistent attribute-run storage.

use std::{marker::PhantomData, num::NonZeroUsize, ops::Range, sync::Arc};

use sum_tree::SumTree;

use super::{AttributeMap, NoProperties, Property, PropertySet, run::Run, summary::RunSummary};
use crate::ByteOffset;

mod edit;
mod query;

#[cfg(test)]
mod tests;

/// Persistent attribute runs measured in UTF-8 bytes.
/// The caller must keep these runs aligned with their paired text.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by attributed-string wrappers in a later step"
    )
)]
pub(crate) struct AttributeRuns<
    M: AttributeMap,
    P: PropertySet<M, N> = NoProperties,
    const N: usize = 0,
>(SumTree<Run<M, P, N>>, PhantomData<P>);

impl<M: AttributeMap, P: PropertySet<M, N>, const N: usize> Clone for AttributeRuns<M, P, N> {
    fn clone(&self) -> Self {
        Self(self.0.clone(), PhantomData)
    }
}

impl<M: AttributeMap, P: PropertySet<M, N>, const N: usize> std::fmt::Debug
    for AttributeRuns<M, P, N>
where
    M: std::fmt::Debug,
{
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("AttributeRuns")
            .field(&self.0)
            .finish()
    }
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by attribute-run edits and wrappers in later steps"
    )
)]
impl<M: AttributeMap, P: PropertySet<M, N>, const N: usize> AttributeRuns<M, P, N> {
    /// Creates an empty sequence of runs.
    pub(crate) fn new() -> Self {
        Self(SumTree::new(()), PhantomData)
    }

    /// Creates one run with the given byte length and attributes.
    /// A zero byte length produces an empty sequence.
    pub(crate) fn new_uniform(byte_len: usize, attributes: M) -> Self {
        match NonZeroUsize::new(byte_len) {
            Some(bytes) => Self(
                SumTree::from_item(Run::new(bytes, Arc::new(attributes)), ()),
                PhantomData,
            ),
            None => Self::new(),
        }
    }

    /// Returns the total length of the runs in UTF-8 bytes.
    pub(crate) fn len_bytes(&self) -> usize {
        self.0.summary().bytes
    }

    /// Returns whether the sequence has no runs.
    pub(crate) fn is_empty(&self) -> bool {
        self.len_bytes() == 0
    }

    /// Returns the aggregate byte, run, and property counts for this snapshot.
    pub(crate) fn summary(&self) -> &RunSummary<N> {
        self.0.summary()
    }

    /// Validates that a byte range is ordered and within this snapshot.
    fn assert_valid_range(&self, range: &Range<ByteOffset>) {
        assert!(range.start <= range.end, "range start exceeds range end");
        assert!(range.end.0 <= self.len_bytes(), "byte range out of bounds");
    }
}
