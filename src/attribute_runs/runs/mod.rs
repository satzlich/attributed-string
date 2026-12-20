//! Persistent attribute-run storage.

use std::{num::NonZeroUsize, ops::Range, sync::Arc};

use sum_tree::SumTree;

use super::{AttributeMap, run::Run};
use crate::ByteOffset;

mod edit;
mod query;

#[cfg(test)]
mod tests;

/// Persistent attribute runs measured in UTF-8 bytes.
/// The caller must keep these runs aligned with their paired text.
#[derive(Clone, Debug)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by attributed-string wrappers in a later step"
    )
)]
pub(crate) struct AttributeRuns<M: AttributeMap>(SumTree<Run<M>>);

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by attribute-run edits and wrappers in later steps"
    )
)]
impl<M: AttributeMap> AttributeRuns<M> {
    /// Creates an empty sequence of runs.
    pub(crate) fn new() -> Self {
        Self(SumTree::new(()))
    }

    /// Creates one run with the given byte length and attributes.
    /// A zero byte length produces an empty sequence.
    pub(crate) fn new_uniform(byte_len: usize, attributes: M) -> Self {
        match NonZeroUsize::new(byte_len) {
            Some(bytes) => Self(SumTree::from_item(
                Run {
                    bytes,
                    attributes: Arc::new(attributes),
                },
                (),
            )),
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

    /// Validates that a byte range is ordered and within this snapshot.
    fn assert_valid_range(&self, range: &Range<ByteOffset>) {
        assert!(range.start <= range.end, "range start exceeds range end");
        assert!(range.end.0 <= self.len_bytes(), "byte range out of bounds");
    }
}
