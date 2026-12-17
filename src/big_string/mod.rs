//! Private persistent text storage with aggregate Unicode lengths.

use arrayvec::ArrayString;
use std::marker::PhantomData;
use sum_tree::{ContextLessSummary, Item, SumTree};

pub(crate) mod coordinates;
mod edit;
pub(crate) mod metrics;

use coordinates::{ByteOffset, TextOffset};
use metrics::{Counter, Off};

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
pub(crate) struct TextSummary<N: Counter = Off, T: Counter = Off> {
    /// UTF-8 byte count.
    pub(crate) bytes: usize,
    /// UTF-16 code-unit count.
    pub(crate) utf16: usize,
    /// Unicode scalar count.
    pub(crate) scalars: usize,
    /// U+000A count when enabled.
    newlines: N::Storage,
    /// U+0009 count when enabled.
    tabs: T::Storage,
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

/// An inline UTF-8 chunk indexed by byte-position bitmaps.
#[derive(Clone, Debug)]
struct Chunk<N: Counter = Off, T: Counter = Off> {
    /// Valid UTF-8, bounded by `CHUNK_BYTES`.
    text: ArrayString<CHUNK_BYTES>,
    /// Set at the first byte of each Unicode scalar.
    scalar_starts: u128,
    /// Set at each scalar start and one byte later for supplementary scalars.
    utf16_units: u128,
    /// Set at each U+000A byte when newline tracking is enabled.
    newline_bitmap: N::Bitmap,
    /// Set at each U+0009 byte when tab tracking is enabled.
    tab_bitmap: T::Bitmap,
    /// Selects the summary metrics without storing policy data.
    policy: PhantomData<(N, T)>,
}

impl<N: Counter, T: Counter> Chunk<N, T> {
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
        let newline_bitmap = N::bitmap(&text, b'\n');
        let tab_bitmap = T::bitmap(&text, b'\t');
        Self {
            text,
            scalar_starts,
            utf16_units,
            newline_bitmap,
            tab_bitmap,
            policy: PhantomData,
        }
    }
}

impl<N: Counter, T: Counter> Item for Chunk<N, T> {
    type Summary = TextSummary<N, T>;

    fn summary(&self, _: ()) -> TextSummary<N, T> {
        TextSummary {
            bytes: self.text.len(),
            utf16: self.utf16_units.count_ones() as usize,
            scalars: self.scalar_starts.count_ones() as usize,
            newlines: N::count(self.newline_bitmap),
            tabs: T::count(self.tab_bitmap),
        }
    }
}

/// A persistent UTF-8 sequence backed by a sum tree.
#[derive(Clone, Debug)]
pub(crate) struct BigString<G = Off, N: Counter = Off, T: Counter = Off>(
    SumTree<Chunk<N, T>>,
    PhantomData<G>,
);

impl<N: Counter, T: Counter> Default for BigString<Off, N, T> {
    fn default() -> Self {
        Self(SumTree::default(), PhantomData)
    }
}

impl<N: Counter, T: Counter> BigString<Off, N, T> {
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
        Self(SumTree::from_iter(chunks, ()), PhantomData)
    }

    /// Returns the root's aggregate text lengths.
    pub(crate) fn summary(&self) -> TextSummary<N, T> {
        *self.0.summary()
    }

    /// Iterates over text chunks without flattening the tree.
    pub(crate) fn chunks(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|chunk| chunk.text.as_str())
    }
}

impl<N: Counter, T: Counter> PartialEq for BigString<Off, N, T> {
    fn eq(&self, other: &Self) -> bool {
        self.summary().bytes == other.summary().bytes
            && self
                .chunks()
                .flat_map(str::bytes)
                .eq(other.chunks().flat_map(str::bytes))
    }
}

impl<N: Counter, T: Counter> Eq for BigString<Off, N, T> {}

#[cfg(test)]
mod metric_tests;
#[cfg(test)]
mod tests;
