use sum_tree::ContextLessSummary;

use super::metrics::{Counter, Off};

/// Additive byte, UTF-16 code-unit, and character counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextSummary<N: Counter = Off, T: Counter = Off> {
    /// Raw byte count.
    pub(crate) bytes: usize,
    /// UTF-16 code-unit count.
    pub(crate) utf16: usize,
    /// Unicode scalar count.
    pub(crate) scalars: usize,
    /// U+000A count when enabled.
    pub(super) newlines: N::Storage,
    /// U+0009 count when enabled.
    pub(super) tabs: T::Storage,
}

impl<N: Counter, T: Counter> ContextLessSummary for TextSummary<N, T> {
    fn zero() -> Self {
        Self::default()
    }

    fn add_summary(&mut self, other: &Self) {
        // Tree operations must validate total lengths before combining summaries.
        self.bytes += other.bytes;
        self.utf16 += other.utf16;
        self.scalars += other.scalars;
        N::add(&mut self.newlines, other.newlines);
        T::add(&mut self.tabs, other.tabs);
    }
}
