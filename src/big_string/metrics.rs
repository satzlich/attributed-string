//! Static configuration for optional text metrics.

use std::{fmt::Debug, ops::Range};
use sum_tree::Bias;

use super::{
    BigString, ByteOffset, Chunk, TextOffset, TextSummary, edit::BytePosition, pack_byte_high_bits,
};

/// Disables an optional metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Off;

/// Enables an optional metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct On;

mod sealed {
    pub trait Sealed {}
}

impl sealed::Sealed for Off {}
impl sealed::Sealed for On {}

/// Defines storage and accumulation for an enabled or disabled count.
#[doc(hidden)]
pub trait Counter: sealed::Sealed + Copy + Debug + Default + Eq {
    /// The count's storage, or a zero-sized value when disabled.
    type Storage: Copy + Debug + Default + Eq;
    /// The chunk bitmap, or a zero-sized value when disabled.
    type Bitmap: Copy + Debug + Default + Eq;

    /// Indexes occurrences of the selected byte in a chunk of at most 128 bytes.
    fn bitmap(text: &[u8], byte: u8) -> Self::Bitmap;
    /// Counts occurrences in the bitmap when enabled.
    fn count(bitmap: Self::Bitmap) -> Self::Storage;
    /// Adds two counts when enabled.
    fn add(total: &mut Self::Storage, other: Self::Storage);
}

impl Counter for Off {
    type Storage = ();
    type Bitmap = ();

    fn bitmap(_: &[u8], _: u8) {}

    fn count(_: ()) {}

    fn add(_: &mut (), _: ()) {}
}

impl Counter for On {
    type Storage = usize;
    type Bitmap = u128;

    fn bitmap(text: &[u8], byte: u8) -> u128 {
        let needle = u64::from_le_bytes([byte; 8]);
        let mut bits = 0u128;
        let mut blocks = text.chunks_exact(8);
        for (block_index, block) in blocks.by_ref().enumerate() {
            let word = u64::from_le_bytes(block.try_into().expect("eight-byte block")) ^ needle;
            // Mark zero bytes exactly, then pack their high bits into one byte.
            let low_bits = word & 0x7f7f_7f7f_7f7f_7f7f;
            let matches = !((low_bits + 0x7f7f_7f7f_7f7f_7f7f) | word | 0x7f7f_7f7f_7f7f_7f7f);
            let packed = pack_byte_high_bits(matches);
            bits |= u128::from(packed) << (block_index * 8);
        }
        let start = text.len() - blocks.remainder().len();
        for (offset, &value) in blocks.remainder().iter().enumerate() {
            if value == byte {
                bits |= 1u128 << (start + offset);
            }
        }
        bits
    }

    fn count(bitmap: u128) -> usize {
        bitmap.count_ones() as usize
    }

    fn add(total: &mut usize, other: usize) {
        *total += other;
    }
}

impl<N: Counter, T: Counter> BigString<N, T> {
    /// Counts a tracked byte before a previously validated byte position.
    fn count_prefix(
        &self,
        offset: usize,
        count: impl Fn(TextSummary<N, T>) -> usize,
        bitmap: impl Fn(&Chunk<N, T>) -> u128,
    ) -> usize {
        if offset == self.summary().bytes {
            return count(self.summary());
        }
        let mut cursor = self.0.cursor::<TextSummary<N, T>>(());
        cursor.seek(&BytePosition(offset), Bias::Right);
        let chunk = cursor.item().expect("in-bounds offset must have a chunk");
        let start = *cursor.start();
        let local = offset - start.bytes;
        let mask = if local == 128 {
            u128::MAX
        } else {
            (1u128 << local) - 1
        };
        count(start) + (bitmap(chunk) & mask).count_ones() as usize
    }
}

impl<T: Counter> BigString<On, T> {
    /// Returns the number of U+000A characters.
    pub fn newline_count(&self) -> usize {
        self.summary().newlines
    }

    /// Counts U+000A characters within a validated half-open range.
    pub fn newline_count_in<O: TextOffset>(&self, range: Range<O>) -> usize {
        let range = self.convert_range::<O, ByteOffset>(range);
        let count = |summary: TextSummary<On, T>| summary.newlines;
        let bitmap = |chunk: &Chunk<On, T>| chunk.newline_bitmap;
        self.count_prefix(range.end.0, count, bitmap)
            - self.count_prefix(range.start.0, count, bitmap)
    }
}

impl<N: Counter> BigString<N, On> {
    /// Returns the number of U+0009 characters.
    pub fn tab_count(&self) -> usize {
        self.summary().tabs
    }

    /// Counts U+0009 characters within a validated half-open range.
    pub fn tab_count_in<O: TextOffset>(&self, range: Range<O>) -> usize {
        let range = self.convert_range::<O, ByteOffset>(range);
        let count = |summary: TextSummary<N, On>| summary.tabs;
        let bitmap = |chunk: &Chunk<N, On>| chunk.tab_bitmap;
        self.count_prefix(range.end.0, count, bitmap)
            - self.count_prefix(range.start.0, count, bitmap)
    }
}
