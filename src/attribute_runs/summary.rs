use sum_tree::{ContextLessSummary, Dimension};

use crate::ByteOffset;

/// Additive counts for a run-tree subtree. Combining summaries panics on overflow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct RunSummary {
    /// The total length of the subtree in UTF-8 bytes.
    pub(super) bytes: usize,
    /// The total number of runs in the subtree.
    pub(super) run_count: usize,
    /// Property counts, empty while no properties are tracked.
    pub(super) counts: [usize; 0],
}

impl ContextLessSummary for RunSummary {
    fn zero() -> Self {
        Self::default()
    }

    fn add_summary(&mut self, other: &Self) {
        let bytes = self
            .bytes
            .checked_add(other.bytes)
            .expect("attribute byte length overflows usize");
        let run_count = self
            .run_count
            .checked_add(other.run_count)
            .expect("attribute run count overflows usize");
        self.bytes = bytes;
        self.run_count = run_count;
    }
}

impl<'a> Dimension<'a, RunSummary> for ByteOffset {
    fn zero(_: ()) -> Self {
        Self(0)
    }

    fn add_summary(&mut self, summary: &'a RunSummary, _: ()) {
        self.0 = self
            .0
            .checked_add(summary.bytes)
            .expect("attribute byte offset overflows usize");
    }
}
