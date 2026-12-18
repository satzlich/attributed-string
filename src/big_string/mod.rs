//! Persistent byte storage with lossy UTF-8 aggregate lengths.

use arrayvec::ArrayVec;
use std::marker::PhantomData;
use sum_tree::{Bias, ContextLessSummary, Item, SumTree};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

pub(crate) mod coordinates;
mod edit;
pub(crate) mod metrics;

use coordinates::{ByteOffset, TextOffset};
use edit::BytePosition;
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
pub(crate) struct Chunk<N: Counter = Off, T: Counter = Off> {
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
///
/// Byte edits may split UTF-8 sequences. Unicode measurements use the same
/// replacement semantics as [`String::from_utf8_lossy`]; edits return new
/// values and leave the original snapshot unchanged. `N` and `T` independently
/// enable newline and tab counts using [`On`](metrics::On) or [`Off`](metrics::Off).
#[derive(Clone, Debug)]
pub struct BigString<N: Counter = Off, T: Counter = Off>(SumTree<Chunk<N, T>>);

impl<N: Counter, T: Counter> Default for BigString<N, T> {
    fn default() -> Self {
        Self(SumTree::default())
    }
}

impl<N: Counter, T: Counter> BigString<N, T> {
    /// Builds scalar-aligned chunks and their aggregate lengths.
    pub fn from_text(text: &str) -> Self {
        Self::from_bytes(text.as_bytes())
    }

    /// Builds chunks without splitting a lossy UTF-8 decoding unit.
    pub fn from_bytes(mut bytes: &[u8]) -> Self {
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
        let chunks: Vec<_> = chunks.collect();
        let tree = SumTree::from_iter(chunks, ());
        Self(tree)
    }

    /// Returns the root's aggregate text lengths.
    pub(crate) fn summary(&self) -> TextSummary<N, T> {
        *self.0.summary()
    }

    /// Iterates over raw byte chunks without flattening the tree.
    pub fn chunks(&self) -> impl Iterator<Item = &[u8]> {
        self.0.iter().map(|chunk| chunk.text.as_slice())
    }

    /// Returns the number of stored bytes.
    pub fn len_bytes(&self) -> usize {
        self.summary().bytes
    }

    /// Returns the length in UTF-16 code units after lossy decoding.
    pub fn len_utf16(&self) -> usize {
        self.summary().utf16
    }

    /// Returns the number of decoded Unicode scalar values, including replacements.
    pub fn len_chars(&self) -> usize {
        self.summary().scalars
    }

    /// Returns whether the sequence contains no bytes.
    pub fn is_empty(&self) -> bool {
        self.len_bytes() == 0
    }

    /// Returns a lossy chunk containing a byte position and that chunk's absolute start.
    fn chunk_at(&self, position: usize) -> (usize, String) {
        let mut cursor = self.0.cursor::<TextSummary<N, T>>(());
        cursor.seek(&BytePosition(position), Bias::Right);
        let (start, chunk) = match cursor.item() {
            Some(chunk) => (*cursor.start(), chunk),
            None => return (position, String::new()),
        };
        (
            start.bytes,
            String::from_utf8_lossy(&chunk.text).into_owned(),
        )
    }

    /// Returns a lossy chunk ending at a byte position and that chunk's absolute start.
    fn chunk_ending_at(&self, position: usize) -> (usize, String) {
        let mut cursor = self.0.cursor::<TextSummary<N, T>>(());
        cursor.seek(&BytePosition(position), Bias::Left);
        let chunk = cursor.item().expect("byte position in range");
        (
            cursor.start().bytes,
            String::from_utf8_lossy(&chunk.text).into_owned(),
        )
    }

    /// Returns whether a byte position is an extended-grapheme boundary.
    ///
    /// The text must be valid UTF-8, and the position must be an in-bounds
    /// character boundary. These requirements are not fully checked.
    pub fn is_grapheme_boundary(&self, position: usize) -> bool {
        debug_assert!(position <= self.summary().bytes);
        if position == 0 || position == self.summary().bytes {
            return true;
        }
        let (chunk_start, chunk) = self.chunk_at(position);
        let mut cursor = GraphemeCursor::new(position, self.summary().bytes, true);
        loop {
            match cursor.is_boundary(&chunk, chunk_start) {
                Ok(boundary) => return boundary,
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let (context_start, context) = self.chunk_ending_at(end);
                    cursor.provide_context(&context, context_start);
                }
                Err(GraphemeIncomplete::InvalidOffset) => {
                    unreachable!("the containing chunk must contain the cursor")
                }
                Err(GraphemeIncomplete::PrevChunk | GraphemeIncomplete::NextChunk) => {
                    unreachable!("is_boundary never requests a neighbouring chunk")
                }
            }
        }
    }

    /// Returns the next grapheme boundary strictly after a byte position.
    ///
    /// The text must be valid UTF-8, and the position must be an in-bounds
    /// character boundary. These requirements are not fully checked.
    pub fn grapheme_boundary_after(&self, position: usize) -> Option<usize> {
        debug_assert!(position <= self.summary().bytes);
        if position == self.summary().bytes {
            return None;
        }
        let (mut chunk_start, mut chunk) = self.chunk_at(position);
        let mut cursor = GraphemeCursor::new(position, self.summary().bytes, true);
        loop {
            match cursor.next_boundary(&chunk, chunk_start) {
                Ok(boundary) => return boundary,
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let (context_start, context) = self.chunk_ending_at(end);
                    cursor.provide_context(&context, context_start);
                }
                Err(GraphemeIncomplete::NextChunk) => {
                    let (next_start, next_chunk) = self.chunk_at(cursor.cur_cursor());
                    chunk_start = next_start;
                    chunk = next_chunk;
                }
                Err(GraphemeIncomplete::InvalidOffset | GraphemeIncomplete::PrevChunk) => {
                    unreachable!("next_boundary cannot request a previous chunk")
                }
            }
        }
    }

    /// Returns the previous grapheme boundary strictly before a byte position.
    ///
    /// The text must be valid UTF-8, and the position must be an in-bounds
    /// character boundary. These requirements are not fully checked.
    pub fn grapheme_boundary_before(&self, position: usize) -> Option<usize> {
        debug_assert!(position <= self.summary().bytes);
        if position == 0 {
            return None;
        }
        let (mut chunk_start, mut chunk) = self.chunk_ending_at(position);
        let mut cursor = GraphemeCursor::new(position, self.summary().bytes, true);
        loop {
            match cursor.prev_boundary(&chunk, chunk_start) {
                Ok(boundary) => return boundary,
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let (context_start, context) = self.chunk_ending_at(end);
                    cursor.provide_context(&context, context_start);
                }
                Err(GraphemeIncomplete::PrevChunk) => {
                    let (previous_start, previous_chunk) =
                        self.chunk_ending_at(cursor.cur_cursor());
                    chunk_start = previous_start;
                    chunk = previous_chunk;
                }
                Err(GraphemeIncomplete::InvalidOffset | GraphemeIncomplete::NextChunk) => {
                    unreachable!("prev_boundary cannot request a following chunk")
                }
            }
        }
    }
}

impl<N: Counter, T: Counter> PartialEq for BigString<N, T> {
    fn eq(&self, other: &Self) -> bool {
        self.summary().bytes == other.summary().bytes
            && self.chunks().flatten().eq(other.chunks().flatten())
    }
}

impl<N: Counter, T: Counter> Eq for BigString<N, T> {}

#[cfg(test)]
mod grapheme_tests;
#[cfg(test)]
mod metric_tests;
#[cfg(test)]
mod tests;
