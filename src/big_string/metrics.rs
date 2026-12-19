//! Static configuration for optional text metrics.

use std::{cmp::Ordering, fmt::Debug, ops::Range};
use sum_tree::{Bias, SeekTarget};

use super::{
    BigString, ByteOffset, Chunk, TextOffset, TextSummary,
    coordinates::{Point, PointUtf16, Utf16Offset, select_bit},
    edit::BytePosition,
    pack_byte_high_bits,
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
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &BytePosition(offset), Bias::Right);
        let chunk = chunk.expect("in-bounds offset must have a chunk");
        let local = offset - start.bytes;
        count(start) + (bitmap(chunk) & low_bits(local)).count_ones() as usize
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
        self.count_prefix(range.end.0, count, bitmap)
            - self.count_prefix(range.start.0, count, bitmap)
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

    /// Returns the byte-column point for an in-bounds byte offset.
    /// Panics if the offset exceeds the byte length.
    pub fn offset_to_point(&self, offset: ByteOffset) -> Point {
        self.offset_to_points(offset).0
    }

    /// Computes byte and UTF-16 points from the same tree lookup.
    fn offset_to_points(&self, offset: ByteOffset) -> (Point, PointUtf16) {
        assert!(offset.0 <= self.len_bytes(), "byte offset out of bounds");
        if self.len_bytes() == 0 {
            return (Point::default(), PointUtf16::default());
        }
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<On, T>, _>((), &BytePosition(offset.0), Bias::Left);
        let chunk = chunk.expect("in-bounds offset must have a chunk");
        let local = offset.0 - start.bytes;
        let newlines = chunk.newline_bitmap & low_bits(local);
        let row = start.newlines + newlines.count_ones() as usize;
        let line_start = if newlines != 0 {
            start.bytes + (127 - newlines.leading_zeros() as usize) + 1
        } else if row == 0 {
            0
        } else {
            self.byte_offset_of_newline(row - 1).0 + 1
        };
        let mut floor = local;
        while floor < chunk.text.len() && chunk.text.as_bytes()[floor] & 0xc0 == 0x80 {
            floor -= 1;
        }
        let local_utf16 = (chunk.utf16_units & low_bits(floor)).count_ones() as usize;
        let column_utf16 = if line_start >= start.bytes {
            local_utf16
                - (chunk.utf16_units & low_bits(line_start - start.bytes)).count_ones() as usize
        } else {
            start.utf16 + local_utf16
                - self
                    .convert_offset::<_, Utf16Offset>(ByteOffset(line_start))
                    .0
        };
        let point = Point {
            row,
            column: offset.0 - line_start,
        };
        (
            point,
            PointUtf16 {
                row,
                column: column_utf16,
            },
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

    /// Converts a byte-column point to a byte offset.
    /// Panics if the line or column is out of bounds.
    pub fn point_to_offset(&self, point: Point) -> ByteOffset {
        let range = self.line_bounds(point.row);
        assert!(point.column <= range.len(), "column out of bounds");
        ByteOffset(range.start + point.column)
    }

    /// Converts a byte offset to a UTF-16-column point, flooring character-interior positions.
    /// Panics if the offset exceeds the byte length.
    pub fn offset_to_point_utf16(&self, offset: ByteOffset) -> PointUtf16 {
        self.offset_to_points(offset).1
    }

    /// Converts a byte-column point to a UTF-16-column point, flooring character interiors.
    /// Panics if the line or column is out of bounds.
    pub fn point_to_point_utf16(&self, point: Point) -> PointUtf16 {
        let offset = self.point_to_offset(point);
        self.offset_to_point_utf16(offset)
    }

    /// Converts a UTF-16-column point to a UTF-16 offset.
    /// Panics if the line or column is out of bounds.
    pub fn point_utf16_to_offset_utf16(&self, point: PointUtf16) -> Utf16Offset {
        self.utf16_point_offsets(point).1
    }

    /// Resolves a UTF-16 point to byte and UTF-16 offsets.
    fn utf16_point_offsets(&self, point: PointUtf16) -> (ByteOffset, Utf16Offset) {
        let range = self.line_bounds(point.row);
        if range.start == self.len_bytes() {
            assert!(point.column == 0, "column out of bounds");
            return (ByteOffset(range.start), Utf16Offset(self.len_utf16()));
        }
        let (chunk_start, chunk_end, chunk) =
            self.0
                .find::<TextSummary<On, T>, _>((), &BytePosition(range.start), Bias::Right);
        let chunk = chunk.expect("line start in range");
        if range.end <= chunk_end.bytes {
            let before = (chunk.utf16_units & low_bits(range.start - chunk_start.bytes))
                .count_ones() as usize;
            let end =
                (chunk.utf16_units & low_bits(range.end - chunk_start.bytes)).count_ones() as usize;
            assert!(point.column <= end - before, "column out of bounds");
            let utf16 = Utf16Offset(chunk_start.utf16 + before + point.column);
            let byte = if point.column == end - before {
                range.end
            } else {
                let unit = select_bit(chunk.utf16_units, before + point.column);
                let starts = chunk.scalar_starts & low_bits(unit + 1);
                chunk_start.bytes + (127 - starts.leading_zeros() as usize)
            };
            return (ByteOffset(byte), utf16);
        }
        let start = self
            .convert_offset::<_, Utf16Offset>(ByteOffset(range.start))
            .0;
        let end = self
            .convert_offset::<_, Utf16Offset>(ByteOffset(range.end))
            .0;
        assert!(point.column <= end - start, "column out of bounds");
        let utf16 = Utf16Offset(start + point.column);
        (self.convert_offset(utf16), utf16)
    }

    /// Converts a UTF-16-column point to a byte offset, flooring surrogate-pair interiors.
    /// Panics if the line or column is out of bounds.
    pub fn point_utf16_to_offset(&self, point: PointUtf16) -> ByteOffset {
        self.utf16_point_offsets(point).0
    }

    /// Converts a UTF-16-column point to a byte-column point, flooring surrogate-pair interiors.
    /// Panics if the line or column is out of bounds.
    pub fn point_utf16_to_point(&self, point: PointUtf16) -> Point {
        self.offset_to_point(self.point_utf16_to_offset(point))
    }

    /// Converts a byte-column point to a UTF-16 offset, flooring character interiors.
    /// Panics if the line or column is out of bounds.
    pub fn point_to_offset_utf16(&self, point: Point) -> Utf16Offset {
        self.convert_offset(self.point_to_offset(point))
    }

    /// Converts a UTF-16 offset to a UTF-16-column point, preserving surrogate-pair interiors.
    /// Panics if the offset exceeds the UTF-16 length.
    pub fn offset_utf16_to_point_utf16(&self, offset: Utf16Offset) -> PointUtf16 {
        let byte = self.convert_offset::<_, ByteOffset>(offset);
        let row = self.offset_to_point(byte).row;
        let start = self.line_bounds(row).start;
        let start = self.convert_offset::<_, Utf16Offset>(ByteOffset(start)).0;
        PointUtf16 {
            row,
            column: offset.0 - start,
        }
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

    /// Returns the byte offset of the zero-based tab occurrence.
    /// Panics if the index is outside the tab count.
    pub fn byte_offset_of_tab(&self, index: usize) -> ByteOffset {
        self.select_metric(index, |summary| summary.tabs, |chunk| chunk.tab_bitmap)
    }
}
