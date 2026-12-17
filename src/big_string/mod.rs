//! Private persistent text storage with aggregate Unicode lengths.

use arrayvec::ArrayString;
use sum_tree::{ContextLessSummary, Item, SumTree};

pub(crate) mod coordinates;
mod edit;

use coordinates::{ByteOffset, TextOffset};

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
pub(crate) struct TextSummary {
    /// UTF-8 byte count.
    pub(crate) bytes: usize,
    /// UTF-16 code-unit count.
    pub(crate) utf16: usize,
    /// Unicode scalar count.
    pub(crate) scalars: usize,
}

impl ContextLessSummary for TextSummary {
    fn zero() -> Self {
        Self::default()
    }

    fn add_summary(&mut self, other: &Self) {
        // Tree operations must validate total lengths before combining summaries.
        self.bytes += other.bytes;
        self.utf16 += other.utf16;
        self.scalars += other.scalars;
    }
}

/// An inline UTF-8 chunk indexed by byte-position bitmaps.
#[derive(Clone, Debug)]
struct Chunk {
    /// Valid UTF-8, bounded by `CHUNK_BYTES`.
    text: ArrayString<CHUNK_BYTES>,
    /// Set at the first byte of each Unicode scalar.
    scalar_starts: u128,
    /// Set at each scalar start and one byte later for supplementary scalars.
    utf16_units: u128,
}

impl Chunk {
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
        }
    }
}

impl Item for Chunk {
    type Summary = TextSummary;

    fn summary(&self, _: ()) -> TextSummary {
        TextSummary {
            bytes: self.text.len(),
            utf16: self.utf16_units.count_ones() as usize,
            scalars: self.scalar_starts.count_ones() as usize,
        }
    }
}

/// A persistent UTF-8 sequence backed by a sum tree.
#[derive(Clone, Debug, Default)]
pub(crate) struct BigString(SumTree<Chunk>);

impl BigString {
    /// Builds scalar-aligned chunks and their aggregate lengths.
    pub(crate) fn from_text(mut text: &str) -> Self {
        // Every scalar and UTF-16 length is at most its UTF-8 byte length, so
        // all nonnegative subtree totals are bounded by the input slice length.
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
    pub(crate) fn summary(&self) -> TextSummary {
        *self.0.summary()
    }

    /// Iterates over text chunks without flattening the tree.
    pub(crate) fn chunks(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|chunk| chunk.text.as_str())
    }
}

impl PartialEq for BigString {
    fn eq(&self, other: &Self) -> bool {
        self.summary().bytes == other.summary().bytes
            && self
                .chunks()
                .flat_map(str::bytes)
                .eq(other.chunks().flat_map(str::bytes))
    }
}

impl Eq for BigString {}

#[cfg(test)]
mod tests;
