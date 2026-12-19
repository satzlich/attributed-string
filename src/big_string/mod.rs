//! Persistent UTF-8 text storage with aggregate lengths.

use arrayvec::ArrayString;
use std::marker::PhantomData;
use sum_tree::{Bias, ContextLessSummary, Item, SumTree};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

pub(crate) mod coordinates;
mod edit;
pub(crate) mod metrics;
mod query;

use coordinates::{ByteOffset, TextOffset};
use edit::BytePosition;
use metrics::{Counter, Off};

/// Maximum byte length of a chunk.
const CHUNK_BYTES: usize = 128;
/// Seam chunks below this size are candidates for compaction.
const MIN_CHUNK_BYTES: usize = CHUNK_BYTES / 2;

/// Packs the high bits of eight little-endian bytes into a byte-position bitmap.
fn pack_byte_high_bits(bits: u64) -> u8 {
    (bits.wrapping_mul(0x0002_0408_1020_4081) >> 56) as u8
}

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
pub(crate) struct Chunk<N: Counter = Off, T: Counter = Off> {
    /// Valid UTF-8, bounded by `CHUNK_BYTES`.
    text: ArrayString<CHUNK_BYTES>,
    /// Set at the first byte of each UTF-8 character.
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
    /// Builds a valid UTF-8 chunk and indexes its characters and UTF-16 code units.
    fn new(bytes: &[u8]) -> Self {
        Self::from_str(std::str::from_utf8(bytes).expect("chunk must contain valid UTF-8"))
    }

    /// Builds a chunk from already validated UTF-8.
    fn from_str(text: &str) -> Self {
        let bytes = text.as_bytes();
        let text = ArrayString::try_from(text).expect("chunk exceeds byte capacity");
        let mut scalar_starts = 0u128;
        let mut surrogate_units = 0u128;
        let mut blocks = bytes.chunks_exact(8);
        for (block_index, block) in blocks.by_ref().enumerate() {
            let start = block_index * 8;
            let word = u64::from_le_bytes(block.try_into().expect("eight-byte block"));
            // UTF-8 continuation bytes start with 10; supplementary scalars start with 1111.
            let continuation = word & !(word << 1) & 0x8080_8080_8080_8080;
            let supplementary =
                word & (word << 1) & (word << 2) & (word << 3) & 0x8080_8080_8080_8080;
            scalar_starts |=
                u128::from(pack_byte_high_bits(!continuation & 0x8080_8080_8080_8080)) << start;
            surrogate_units |= u128::from(pack_byte_high_bits(supplementary)) << (start + 1);
        }
        let start = bytes.len() - blocks.remainder().len();
        for (offset, &byte) in blocks.remainder().iter().enumerate() {
            if byte & 0xc0 != 0x80 {
                scalar_starts |= 1u128 << (start + offset);
                if byte & 0xf8 == 0xf0 {
                    surrogate_units |= 1u128 << (start + offset + 1);
                }
            }
        }
        let utf16_units = scalar_starts | surrogate_units;
        let newline_bitmap = N::bitmap(bytes, b'\n');
        let tab_bitmap = T::bitmap(bytes, b'\t');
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

/// Persistent UTF-8 text backed by a sum tree; edits leave the original snapshot unchanged.
/// `N` and `T` independently enable newline and tab counts using [`On`](metrics::On) or [`Off`].
/// Custom [`Counter`] policies may be used, but metric query methods require the relevant
/// policy to be `On`.
#[derive(Clone, Debug)]
pub struct BigString<N: Counter = Off, T: Counter = Off>(SumTree<Chunk<N, T>>);

impl<N: Counter, T: Counter> Default for BigString<N, T> {
    fn default() -> Self {
        Self(SumTree::default())
    }
}

impl<N: Counter, T: Counter> BigString<N, T> {
    /// Builds scalar-aligned chunks and their aggregate lengths.
    pub fn from_text(mut text: &str) -> Self {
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
            Some(Chunk::from_str(chunk))
        });
        let tree = SumTree::from_iter(chunks, ());
        Self(tree)
    }

    /// Returns the root's aggregate text lengths.
    pub(crate) fn summary(&self) -> TextSummary<N, T> {
        *self.0.summary()
    }

    /// Iterates over individually valid UTF-8 byte chunks without flattening the tree.
    pub fn chunks(&self) -> impl Iterator<Item = &[u8]> {
        self.0.iter().map(|chunk| chunk.text.as_bytes())
    }

    /// Returns the number of stored bytes.
    pub fn len_bytes(&self) -> usize {
        self.summary().bytes
    }

    /// Returns the length in UTF-16 code units.
    pub fn len_utf16(&self) -> usize {
        self.summary().utf16
    }

    /// Returns the number of Unicode scalar values.
    pub fn len_chars(&self) -> usize {
        self.summary().scalars
    }

    /// Returns whether the sequence contains no bytes.
    pub fn is_empty(&self) -> bool {
        self.len_bytes() == 0
    }

    /// Returns a chunk containing a byte position and that chunk's absolute start.
    fn chunk_at(&self, position: usize) -> (usize, &str) {
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &BytePosition(position), Bias::Right);
        match chunk {
            Some(chunk) => (start.bytes, chunk.text.as_str()),
            None => (position, ""),
        }
    }

    /// Returns a chunk ending at a byte position and that chunk's absolute start.
    fn chunk_ending_at(&self, position: usize) -> (usize, &str) {
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &BytePosition(position), Bias::Left);
        (
            start.bytes,
            chunk.expect("byte position in range").text.as_str(),
        )
    }

    /// Returns whether a byte position is an extended-grapheme boundary.
    ///
    /// The position must be an in-bounds character boundary; this is not fully checked.
    pub fn is_grapheme_boundary(&self, position: usize) -> bool {
        debug_assert!(position <= self.summary().bytes);
        if position == 0 || position == self.summary().bytes {
            return true;
        }
        let (chunk_start, chunk) = self.chunk_at(position);
        let mut cursor = GraphemeCursor::new(position, self.summary().bytes, true);
        loop {
            match cursor.is_boundary(chunk, chunk_start) {
                Ok(boundary) => return boundary,
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let (context_start, context) = self.chunk_ending_at(end);
                    cursor.provide_context(context, context_start);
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
    /// The position must be an in-bounds character boundary; this is not fully checked.
    pub fn grapheme_boundary_after(&self, position: usize) -> Option<usize> {
        debug_assert!(position <= self.summary().bytes);
        if position == self.summary().bytes {
            return None;
        }
        let (mut chunk_start, mut chunk) = self.chunk_at(position);
        let mut cursor = GraphemeCursor::new(position, self.summary().bytes, true);
        loop {
            match cursor.next_boundary(chunk, chunk_start) {
                Ok(boundary) => return boundary,
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let (context_start, context) = self.chunk_ending_at(end);
                    cursor.provide_context(context, context_start);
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
    /// The position must be an in-bounds character boundary; this is not fully checked.
    pub fn grapheme_boundary_before(&self, position: usize) -> Option<usize> {
        debug_assert!(position <= self.summary().bytes);
        if position == 0 {
            return None;
        }
        let (mut chunk_start, mut chunk) = self.chunk_ending_at(position);
        let mut cursor = GraphemeCursor::new(position, self.summary().bytes, true);
        loop {
            match cursor.prev_boundary(chunk, chunk_start) {
                Ok(boundary) => return boundary,
                Err(GraphemeIncomplete::PreContext(end)) => {
                    let (context_start, context) = self.chunk_ending_at(end);
                    cursor.provide_context(context, context_start);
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
        if self.summary().bytes != other.summary().bytes {
            return false;
        }
        let mut other_chunks = other.chunks();
        let mut other_chunk: &[u8] = &[];
        for mut chunk in self.chunks() {
            while !chunk.is_empty() {
                if other_chunk.is_empty() {
                    let Some(next) = other_chunks.next() else {
                        return false;
                    };
                    other_chunk = next;
                }
                let len = chunk.len().min(other_chunk.len());
                if !std::ptr::eq(chunk.as_ptr(), other_chunk.as_ptr())
                    && chunk[..len] != other_chunk[..len]
                {
                    return false;
                }
                chunk = &chunk[len..];
                other_chunk = &other_chunk[len..];
            }
        }
        other_chunk.is_empty() && other_chunks.all(|chunk| chunk.is_empty())
    }
}

impl<N: Counter, T: Counter> Eq for BigString<N, T> {}

#[cfg(test)]
mod grapheme_tests;
#[cfg(test)]
mod metric_tests;
#[cfg(test)]
mod tests;
