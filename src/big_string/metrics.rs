//! Static configuration for optional text metrics.

use std::{fmt::Debug, ops::Range};
use sum_tree::Bias;

use super::{BigString, ByteOffset, Chunk, TextError, TextOffset, TextSummary, edit::BytePosition};

/// Disables an optional metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Off;

/// Enables an optional metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct On;

/// Defines storage and accumulation for an enabled or disabled count.
pub(crate) trait Counter: Copy + Debug + Default + Eq {
    /// The count's storage, or a zero-sized value when disabled.
    type Storage: Copy + Debug + Default + Eq;
    /// The chunk bitmap, or a zero-sized value when disabled.
    type Bitmap: Copy + Debug + Default + Eq;

    /// Indexes occurrences of the selected byte in a chunk of at most 128 bytes.
    fn bitmap(text: &str, byte: u8) -> Self::Bitmap;
    /// Counts occurrences in the bitmap when enabled.
    fn count(bitmap: Self::Bitmap) -> Self::Storage;
    /// Adds two counts when enabled.
    fn add(total: &mut Self::Storage, other: Self::Storage);
}

impl Counter for Off {
    type Storage = ();
    type Bitmap = ();

    fn bitmap(_: &str, _: u8) {}

    fn count(_: ()) {}

    fn add(_: &mut (), _: ()) {}
}

impl Counter for On {
    type Storage = usize;
    type Bitmap = u128;

    fn bitmap(text: &str, byte: u8) -> u128 {
        text.bytes().enumerate().fold(0, |bits, (index, value)| {
            if value == byte {
                bits | (1u128 << index)
            } else {
                bits
            }
        })
    }

    fn count(bitmap: u128) -> usize {
        bitmap.count_ones() as usize
    }

    fn add(total: &mut usize, other: usize) {
        *total += other;
    }
}

impl<N: Counter, T: Counter> BigString<Off, N, T> {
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

impl<T: Counter> BigString<Off, On, T> {
    /// Returns the number of U+000A characters.
    pub(crate) fn newline_count(&self) -> usize {
        self.summary().newlines
    }

    /// Counts U+000A characters within a validated half-open range.
    pub(crate) fn newline_count_in<O: TextOffset>(
        &self,
        range: Range<O>,
    ) -> Result<usize, TextError> {
        let range = self.convert_range::<O, ByteOffset>(range)?;
        let count = |summary: TextSummary<On, T>| summary.newlines;
        let bitmap = |chunk: &Chunk<On, T>| chunk.newline_bitmap;
        Ok(self.count_prefix(range.end.0, count, bitmap)
            - self.count_prefix(range.start.0, count, bitmap))
    }
}

impl<N: Counter> BigString<Off, N, On> {
    /// Returns the number of U+0009 characters.
    pub(crate) fn tab_count(&self) -> usize {
        self.summary().tabs
    }

    /// Counts U+0009 characters within a validated half-open range.
    pub(crate) fn tab_count_in<O: TextOffset>(&self, range: Range<O>) -> Result<usize, TextError> {
        let range = self.convert_range::<O, ByteOffset>(range)?;
        let count = |summary: TextSummary<N, On>| summary.tabs;
        let bitmap = |chunk: &Chunk<N, On>| chunk.tab_bitmap;
        Ok(self.count_prefix(range.end.0, count, bitmap)
            - self.count_prefix(range.start.0, count, bitmap))
    }
}
