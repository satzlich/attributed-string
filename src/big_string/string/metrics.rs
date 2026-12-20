//! Metric queries for persistent text.

use std::{cmp::Ordering, ops::Range};
use sum_tree::{Bias, SeekTarget};

use super::super::{coordinates::select_bit, metrics::On};
use super::{BigString, ByteOffset, Chunk, Counter, TextOffset, TextSummary};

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

    /// Returns the byte length of a line, excluding its terminating newline.
    /// Panics if the zero-based line number is out of bounds.
    pub fn line_len(&self, row: usize) -> usize {
        self.line_bounds(row).len()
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

/// Seeks by a selected tracked count in a text summary.
struct MetricPosition<F>(usize, F);

impl<'a, N: Counter, T: Counter, F: Fn(TextSummary<N, T>) -> usize>
    SeekTarget<'a, TextSummary<N, T>, TextSummary<N, T>> for MetricPosition<F>
{
    fn cmp(&self, location: &TextSummary<N, T>, _: ()) -> Ordering {
        self.0.cmp(&(self.1)(*location))
    }
}

/// Produces a mask containing the given number of low bits.
fn low_bits(count: usize) -> u128 {
    if count == 128 {
        u128::MAX
    } else {
        (1u128 << count) - 1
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
                .find::<TextSummary<N, T>, _>((), &ByteOffset(offset), Bias::Right);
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
                .find::<TextSummary<N, T>, _>((), &ByteOffset(range.start), Bias::Right);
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
