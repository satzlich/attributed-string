//! Static configuration for optional text metrics.

use std::{cmp::Ordering, fmt::Debug, ops::Range};
use sum_tree::{Bias, SeekTarget};

use super::{
    BigString, ByteOffset, Chunk, TextOffset, TextSummary, coordinates::select_bit,
    edit::BytePosition, pack_byte_high_bits,
};

/// Seeks by a selected tracked count in a text summary.
struct MetricPosition<F>(usize, F);

/// Produces a mask containing the given number of low bits.
fn low_bits(count: usize) -> u128 {
    if count == 128 {
        u128::MAX
    } else {
        (1u128 << count) - 1
    }
}

impl<'a, N: Counter, T: Counter, F: Fn(TextSummary<N, T>) -> usize>
    SeekTarget<'a, TextSummary<N, T>, TextSummary<N, T>> for MetricPosition<F>
{
    fn cmp(&self, location: &TextSummary<N, T>, _: ()) -> Ordering {
        self.0.cmp(&(self.1)(*location))
    }
}

/// Disables an optional metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Off;

/// Enables an optional metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct On;

/// Defines storage and accumulation for an enabled or disabled count.
///
/// `Storage::default()` must be an identity for `add`, which must be associative
/// and combine counts consistently across chunks. Enabled implementations must
/// count occurrences of the selected byte. Metric query methods are available
/// when the corresponding policy is [`On`].
pub trait Counter: Copy + Debug + Default + Eq {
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
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &BytePosition(offset), Bias::Right);
        let chunk = chunk.expect("in-bounds offset must have a chunk");
        let local = offset - start.bytes;
        count(start) + (bitmap(chunk) & low_bits(local)).count_ones() as usize
    }

    /// Counts a tracked byte in a previously validated half-open byte range.
    fn count_in_range(
        &self,
        range: Range<usize>,
        count: impl Fn(TextSummary<N, T>) -> usize,
        bitmap: impl Fn(&Chunk<N, T>) -> u128,
    ) -> usize {
        if range.is_empty() {
            return 0;
        }

        let (start_summary, _, start_chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &BytePosition(range.start), Bias::Right);
        let start_chunk = start_chunk.expect("nonempty range starts in a chunk");
        let start_local = range.start - start_summary.bytes;
        if range.end <= start_summary.bytes + start_chunk.text.len() {
            let mask = low_bits(range.end - start_summary.bytes) & !low_bits(start_local);
            return (bitmap(start_chunk) & mask).count_ones() as usize;
        }

        let before = count(start_summary)
            + (bitmap(start_chunk) & low_bits(start_local)).count_ones() as usize;
        self.count_prefix(range.end, &count, &bitmap) - before
    }

    /// Selects an occurrence using summary counts and chunk bitmaps.
    fn select_metric(
        &self,
        index: usize,
        count: impl Fn(TextSummary<N, T>) -> usize,
        bitmap: impl Fn(&Chunk<N, T>) -> u128,
    ) -> ByteOffset {
        assert!(index < count(self.summary()), "metric index out of bounds");
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &MetricPosition(index, &count), Bias::Right);
        let chunk = chunk.expect("metric index in range");
        ByteOffset(start.bytes + select_bit(bitmap(chunk), index - count(start)))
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
        self.count_in_range(range.start.0..range.end.0, count, bitmap)
    }

    /// Returns the byte offset of the zero-based newline occurrence.
    /// Panics if the index is outside the newline count.
    pub fn byte_offset_of_newline(&self, index: usize) -> ByteOffset {
        self.select_metric(
            index,
            |summary| summary.newlines,
            |chunk| chunk.newline_bitmap,
        )
    }

    /// Finds the byte range of a line without its terminating newline.
    fn line_bounds(&self, row: usize) -> Range<usize> {
        let count = self.newline_count();
        assert!(row <= count, "line out of bounds");
        if row == 0 {
            return 0..if count == 0 {
                self.len_bytes()
            } else {
                self.byte_offset_of_newline(0).0
            };
        }
        let (start, _, chunk) = self.0.find::<TextSummary<On, T>, _>(
            (),
            &MetricPosition(row - 1, |summary: TextSummary<On, T>| summary.newlines),
            Bias::Right,
        );
        let chunk = chunk.expect("newline index in range");
        let previous = select_bit(chunk.newline_bitmap, row - 1 - start.newlines);
        let following = chunk.newline_bitmap & !low_bits(previous + 1);
        let end = if following != 0 {
            start.bytes + following.trailing_zeros() as usize
        } else if row == count {
            self.len_bytes()
        } else {
            self.byte_offset_of_newline(row).0
        };
        start.bytes + previous + 1..end
    }

    /// Returns the byte length of a line, excluding its terminating newline.
    /// Panics if the zero-based line number is out of bounds.
    pub fn line_len(&self, row: usize) -> usize {
        self.line_bounds(row).len()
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
        self.count_in_range(range.start.0..range.end.0, count, bitmap)
    }

    /// Returns the byte offset of the zero-based tab occurrence.
    /// Panics if the index is outside the tab count.
    pub fn byte_offset_of_tab(&self, index: usize) -> ByteOffset {
        self.select_metric(index, |summary| summary.tabs, |chunk| chunk.tab_bitmap)
    }
}
