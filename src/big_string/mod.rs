//! Private persistent text storage with aggregate Unicode lengths.

use arrayvec::ArrayString;
use std::marker::PhantomData;
use sum_tree::{ContextLessSummary, Item, SumTree};

pub(crate) mod coordinates;
mod edit;
pub(crate) mod metrics;

use coordinates::{ByteOffset, TextOffset};
use metrics::{AvailablePolicy, Basic, MetricPolicy, Toggle};

/// Maximum UTF-8 byte length of a chunk.
const CHUNK_BYTES: usize = 128;
/// Seam chunks below this size are candidates for compaction.
const MIN_CHUNK_BYTES: usize = CHUNK_BYTES / 2;

/// A coordinate, range, or resulting-length error from a text operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextError {
    /// The range start follows its end.
    InvalidRange,
    /// An offset lies beyond the text.
    OutOfBounds,
    /// An offset lies within a UTF-8 scalar.
    NotScalarBoundary,
    /// The resulting byte length cannot fit in a `usize`.
    LengthOverflow,
}

/// Additive UTF-8 byte, UTF-16 code-unit, and scalar counts for a subtree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextSummary<P: MetricPolicy = Basic> {
    /// UTF-8 byte count.
    pub(crate) bytes: usize,
    /// UTF-16 code-unit count.
    pub(crate) utf16: usize,
    /// Unicode scalar count.
    pub(crate) scalars: usize,
    /// U+000A count when enabled.
    newlines: <P::Newlines as Toggle>::Count,
    /// U+0009 count when enabled.
    tabs: <P::Tabs as Toggle>::Count,
}

impl<P: MetricPolicy> ContextLessSummary for TextSummary<P> {
    fn zero() -> Self {
        Self::default()
    }

    fn add_summary(&mut self, other: &Self) {
        // Tree operations must validate total lengths before combining summaries.
        self.bytes += other.bytes;
        self.utf16 += other.utf16;
        self.scalars += other.scalars;
        P::Newlines::add(&mut self.newlines, other.newlines);
        P::Tabs::add(&mut self.tabs, other.tabs);
    }
}

/// An inline UTF-8 chunk indexed by byte-position bitmaps.
#[derive(Clone, Debug)]
struct Chunk<P: MetricPolicy = Basic> {
    /// Valid UTF-8, bounded by `CHUNK_BYTES`.
    text: ArrayString<CHUNK_BYTES>,
    /// Set at the first byte of each Unicode scalar.
    scalar_starts: u128,
    /// Set at each scalar start and one byte later for supplementary scalars.
    utf16_units: u128,
    /// Selects the summary metrics without storing policy data.
    policy: PhantomData<P>,
}

impl<P: MetricPolicy> Chunk<P> {
    /// Builds a chunk and indexes scalar starts and UTF-16 code units by byte position.
    fn new(text: &str) -> Self {
        let text = ArrayString::try_from(text).expect("chunk exceeds byte capacity");
        let mut scalar_starts = 0u128;
        let mut utf16_units = 0u128;
        for (byte, scalar) in text.char_indices() {
            scalar_starts |= 1u128 << byte;
            utf16_units |= 1u128 << byte;
            if scalar.len_utf16() == 2 {
                utf16_units |= 1u128 << (byte + 1);
            }
        }
        Self {
            text,
            scalar_starts,
            utf16_units,
            policy: PhantomData,
        }
    }
}

impl<P: MetricPolicy> Item for Chunk<P> {
    type Summary = TextSummary<P>;

    fn summary(&self, _: ()) -> TextSummary<P> {
        TextSummary {
            bytes: self.text.len(),
            utf16: self.utf16_units.count_ones() as usize,
            scalars: self.scalar_starts.count_ones() as usize,
            newlines: P::Newlines::count(&self.text, b'\n'),
            tabs: P::Tabs::count(&self.text, b'\t'),
        }
    }
}

/// A persistent UTF-8 sequence backed by a sum tree.
#[derive(Clone, Debug)]
pub(crate) struct BigString<P: MetricPolicy = Basic>(SumTree<Chunk<P>>);

impl<P: AvailablePolicy> Default for BigString<P> {
    fn default() -> Self {
        Self(SumTree::default())
    }
}

impl<P: AvailablePolicy> BigString<P> {
    /// Builds scalar-aligned chunks and their aggregate lengths.
    pub(crate) fn from_text(mut text: &str) -> Self {
        // Every tracked count is at most the UTF-8 byte length, so all
        // nonnegative subtree totals are bounded by the input slice length.
        let chunks = std::iter::from_fn(|| {
            if text.is_empty() {
                return None;
            }
            let mut end = text.len().min(CHUNK_BYTES);
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            let (chunk, rest) = text.split_at(end);
            text = rest;
            Some(Chunk::new(chunk))
        });
        Self(SumTree::from_iter(chunks, ()))
    }

    /// Returns the root's aggregate text lengths.
    pub(crate) fn summary(&self) -> TextSummary<P> {
        *self.0.summary()
    }

    /// Iterates over text chunks without flattening the tree.
    pub(crate) fn chunks(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|chunk| chunk.text.as_str())
    }
}

impl<P: AvailablePolicy> PartialEq for BigString<P> {
    fn eq(&self, other: &Self) -> bool {
        self.summary().bytes == other.summary().bytes
            && self
                .chunks()
                .flat_map(str::bytes)
                .eq(other.chunks().flat_map(str::bytes))
    }
}

impl<P: AvailablePolicy> Eq for BigString<P> {}

#[cfg(test)]
mod metric_tests;
#[cfg(test)]
mod tests;
