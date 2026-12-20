use sum_tree::{ContextLessSummary, Dimension};

use crate::ByteOffset;

/// Additive counts for a run-tree subtree. Combining summaries panics on overflow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RunSummary<const N: usize = 0> {
    /// The total length of the subtree in UTF-8 bytes.
    pub(super) bytes: usize,
    /// The total number of runs in the subtree.
    pub(super) run_count: usize,
    /// Property counts, empty while no properties are tracked.
    pub(super) counts: [usize; N],
}

impl<const N: usize> Default for RunSummary<N> {
    fn default() -> Self {
        Self {
            bytes: 0,
            run_count: 0,
            counts: [0; N],
        }
    }
}

impl<const N: usize> ContextLessSummary for RunSummary<N> {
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
        for (count, other_count) in self.counts.iter_mut().zip(other.counts.iter()) {
            *count = count
                .checked_add(*other_count)
                .expect("property run count overflows usize");
        }
        self.bytes = bytes;
        self.run_count = run_count;
    }
}

impl<'a, const N: usize> Dimension<'a, RunSummary<N>> for ByteOffset {
    fn zero(_: ()) -> Self {
        Self(0)
    }

    fn add_summary(&mut self, summary: &'a RunSummary<N>, _: ()) {
        self.0 = self
            .0
            .checked_add(summary.bytes)
            .expect("attribute byte offset overflows usize");
    }
}
