//! Private persistent byte storage with lossy UTF-8 aggregate lengths.

use arrayvec::ArrayVec;
use std::marker::PhantomData;
use sum_tree::{ContextLessSummary, Item, SumTree};

pub(crate) mod coordinates;
mod edit;
pub(crate) mod metrics;

use coordinates::{ByteOffset, TextOffset};
use metrics::{Counter, Off};

/// Maximum byte length of a chunk.
const CHUNK_BYTES: usize = 128;
/// Seam chunks below this size are candidates for compaction.
const MIN_CHUNK_BYTES: usize = CHUNK_BYTES / 2;

/// Additive byte, lossy UTF-16 code-unit, and lossy character counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextSummary<N: Counter = Off, T: Counter = Off> {
    /// Raw byte count.
    pub(crate) bytes: usize,
    /// UTF-16 code-unit count.
    pub(crate) utf16: usize,
    /// Decoded scalar and replacement-character count.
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

/// An inline byte chunk indexed by byte-position bitmaps.
#[derive(Clone, Debug)]
struct Chunk<N: Counter = Off, T: Counter = Off> {
    /// Raw bytes, bounded by `CHUNK_BYTES`.
    text: ArrayVec<u8, CHUNK_BYTES>,
    /// Set at the first byte of each lossy UTF-8 character.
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
    /// Builds a chunk and indexes lossy UTF-8 characters and UTF-16 code units.
    fn new(bytes: &[u8]) -> Self {
        let text = ArrayVec::try_from(bytes).expect("chunk exceeds byte capacity");
        let mut scalar_starts = 0u128;
        let mut utf16_units = 0u128;
        for (byte, _, utf16_len) in decoding_units(&text) {
            scalar_starts |= 1u128 << byte;
            utf16_units |= 1u128 << byte;
            if utf16_len == 2 {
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

/// Byte ranges and UTF-16 lengths of characters in Rust's lossy UTF-8 decoding.
fn decoding_units(mut bytes: &[u8]) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
    let mut offset = 0;
    std::iter::from_fn(move || {
        if bytes.is_empty() {
            return None;
        }
        let probe = &bytes[..bytes.len().min(4)];
        let (len, utf16_len) = match std::str::from_utf8(probe) {
            Ok(valid) => {
                let ch = valid.chars().next().unwrap();
                (ch.len_utf8(), ch.len_utf16())
            }
            Err(error) if error.valid_up_to() > 0 => {
                let valid = std::str::from_utf8(&probe[..error.valid_up_to()]).unwrap();
                let ch = valid.chars().next().unwrap();
                (ch.len_utf8(), ch.len_utf16())
            }
            Err(error) => (error.error_len().unwrap_or(bytes.len()), 1),
        };
        let start = offset;
        offset += len;
        bytes = &bytes[len..];
        Some((start, offset, utf16_len))
    })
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

/// A persistent byte sequence with lossy UTF-8 metrics, backed by a sum tree.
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
    pub(crate) fn from_text(text: &str) -> Self {
        Self::from_bytes(text.as_bytes())
    }

    /// Builds chunks without splitting a lossy UTF-8 decoding unit.
    pub(crate) fn from_bytes(mut bytes: &[u8]) -> Self {
        let chunks = std::iter::from_fn(|| {
            if bytes.is_empty() {
                return None;
            }
            let end = decoding_units(bytes)
                .take_while(|&(_, end, _)| end <= CHUNK_BYTES)
                .last()
                .unwrap()
                .1;
            let (chunk, rest) = bytes.split_at(end);
            bytes = rest;
            Some(Chunk::new(chunk))
        });
        Self(SumTree::from_iter(chunks, ()), PhantomData)
    }

    /// Returns the root's aggregate text lengths.
    pub(crate) fn summary(&self) -> TextSummary<N, T> {
        *self.0.summary()
    }

    /// Iterates over raw byte chunks without flattening the tree.
    pub(crate) fn chunks(&self) -> impl Iterator<Item = &[u8]> {
        self.0.iter().map(|chunk| chunk.text.as_slice())
    }
}

impl<N: Counter, T: Counter> PartialEq for BigString<Off, N, T> {
    fn eq(&self, other: &Self) -> bool {
        self.summary().bytes == other.summary().bytes
            && self.chunks().flatten().eq(other.chunks().flatten())
    }
}

impl<N: Counter, T: Counter> Eq for BigString<Off, N, T> {}

#[cfg(test)]
mod metric_tests;
#[cfg(test)]
mod tests;
