//! Borrowed text and byte queries.

use std::ops::Range;
use sum_tree::{Bias, Cursor};

use super::{BigString, ByteOffset, Chunk, Counter, TextOffset, TextSummary, edit::BytePosition};

impl<N: Counter, T: Counter> BigString<N, T> {
    /// Returns the byte at an in-bounds byte offset.
    /// Panics if the offset is at or beyond the end.
    pub fn byte_at(&self, offset: ByteOffset) -> u8 {
        assert!(offset.0 < self.len_bytes(), "byte offset out of bounds");
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &BytePosition(offset.0), Bias::Right);
        chunk.expect("byte offset in range").text.as_bytes()[offset.0 - start.bytes]
    }

    /// Iterates over the exact bytes in a half-open range.
    /// Panics if the range is reversed or out of bounds.
    pub fn bytes_in_range(&self, range: Range<ByteOffset>) -> impl Iterator<Item = u8> {
        let range = self.convert_range::<ByteOffset, ByteOffset>(range);
        RangeChunks::new(self, range.start.0..range.end.0, false)
            .flat_map(|chunk| chunk.iter().copied())
    }

    /// Iterates over the exact bytes in a half-open range in reverse.
    /// Panics if the range is reversed or out of bounds.
    pub fn reversed_bytes_in_range(&self, range: Range<ByteOffset>) -> impl Iterator<Item = u8> {
        let range = self.convert_range::<ByteOffset, ByteOffset>(range);
        RangeChunks::new(self, range.start.0..range.end.0, true)
            .flat_map(|chunk| chunk.iter().rev().copied())
    }

    /// Returns whether an in-bounds byte offset is a character boundary.
    /// Panics if the offset exceeds the byte length.
    pub fn is_char_boundary(&self, offset: ByteOffset) -> bool {
        assert!(offset.0 <= self.len_bytes(), "byte offset out of bounds");
        self.char_boundaries_unlogged(offset.0).0 == offset.0
    }

    /// Floors an in-bounds byte offset to a character boundary.
    /// Panics if the offset exceeds the byte length.
    pub fn floor_char_boundary(&self, offset: ByteOffset) -> ByteOffset {
        assert!(offset.0 <= self.len_bytes(), "byte offset out of bounds");
        ByteOffset(self.char_boundaries_unlogged(offset.0).0)
    }

    /// Ceils an in-bounds byte offset to a character boundary.
    /// Panics if the offset exceeds the byte length.
    pub fn ceil_char_boundary(&self, offset: ByteOffset) -> ByteOffset {
        assert!(offset.0 <= self.len_bytes(), "byte offset out of bounds");
        ByteOffset(self.char_boundaries_unlogged(offset.0).1)
    }

    /// Iterates over text chunks in a typed range, clipping interior byte endpoints inward.
    /// Clipped endpoints are logged; invalid ranges panic.
    pub fn chunks_in_range<O: TextOffset>(&self, range: Range<O>) -> impl Iterator<Item = &str> {
        let mut chunks = self.range_chunks(range, false);
        std::iter::from_fn(move || chunks.next_text())
    }

    /// Iterates over text chunks in reverse order, clipping interior byte endpoints inward.
    /// Clipped endpoints are logged; invalid ranges panic.
    pub fn reversed_chunks_in_range<O: TextOffset>(
        &self,
        range: Range<O>,
    ) -> impl Iterator<Item = &str> {
        let mut chunks = self.range_chunks(range, true);
        std::iter::from_fn(move || chunks.next_text())
    }

    /// Iterates over the characters in a typed range.
    /// Interior byte endpoints are clipped inward and logged; invalid ranges panic.
    pub fn chars_in_range<O: TextOffset>(&self, range: Range<O>) -> impl Iterator<Item = char> {
        self.chunks_in_range(range).flat_map(str::chars)
    }

    /// Iterates over the characters in a typed range in reverse.
    /// Interior byte endpoints are clipped inward and logged; invalid ranges panic.
    pub fn reversed_chars_in_range<O: TextOffset>(
        &self,
        range: Range<O>,
    ) -> impl Iterator<Item = char> {
        self.reversed_chunks_in_range(range)
            .flat_map(|chunk| chunk.chars().rev())
    }

    /// Copies a typed range into a string, clipping and logging interior byte endpoints inward.
    /// Panics if the range is reversed or out of bounds.
    pub fn string_in_range<O: TextOffset>(&self, range: Range<O>) -> String {
        let range = self.convert_range::<O, ByteOffset>(range);
        let range = range.start.0..range.end.0;
        if range.is_empty() {
            self.clip_text_range(range);
            return String::new();
        }

        let mut cursor = self.0.cursor::<TextSummary<N, T>>(());
        cursor.seek(&BytePosition(range.start), Bias::Right);
        let chunk = cursor.item().expect("nonempty range starts in a chunk");
        let start = Self::report_char_boundaries(
            range.start,
            Self::chunk_char_boundaries(chunk, cursor.start().bytes, range.start),
        )
        .1;
        let mut result = String::with_capacity(range.len());
        // Check the end boundary when traversal reaches it, avoiding a second seek.
        loop {
            let chunk = cursor.item().expect("range ends in a chunk");
            let chunk_start = cursor.start().bytes;
            let chunk_end = cursor.end().bytes;
            let end = if range.end <= chunk_end {
                Self::report_char_boundaries(
                    range.end,
                    Self::chunk_char_boundaries(chunk, chunk_start, range.end),
                )
                .0
            } else {
                chunk_end
            };
            let begin = start.max(chunk_start);
            if begin < end {
                result.push_str(&chunk.text[begin - chunk_start..end - chunk_start]);
            }
            if range.end <= chunk_end {
                break;
            }
            cursor.next();
        }
        result
    }

    /// Returns whether the text starts with the given string.
    pub fn starts_with(&self, pattern: &str) -> bool {
        let mut remaining = pattern.as_bytes();
        for chunk in self.chunks() {
            let len = remaining.len().min(chunk.len());
            if chunk[..len] != remaining[..len] {
                return false;
            }
            remaining = &remaining[len..];
            if remaining.is_empty() {
                return true;
            }
        }
        remaining.is_empty()
    }

    /// Returns whether the text ends with the given string.
    pub fn ends_with(&self, pattern: &str) -> bool {
        if pattern.is_empty() {
            return true;
        }
        if pattern.len() > self.len_bytes() {
            return false;
        }
        let mut remaining = pattern.as_bytes();
        let mut cursor = self.0.cursor::<()>(());
        cursor.prev();
        while let Some(item) = cursor.item() {
            let chunk = item.text.as_bytes();
            let len = remaining.len().min(chunk.len());
            if chunk[chunk.len() - len..] != remaining[remaining.len() - len..] {
                return false;
            }
            remaining = &remaining[..remaining.len() - len];
            if remaining.is_empty() {
                return true;
            }
            cursor.prev();
        }
        false
    }

    /// Converts and clips a typed range before traversing its chunks.
    fn range_chunks<O: TextOffset>(&self, range: Range<O>, reverse: bool) -> RangeChunks<'_, N, T> {
        let range = self.convert_range::<O, ByteOffset>(range);
        RangeChunks::new_text(self, range.start.0..range.end.0, reverse)
    }
}

/// Traverses the overlapping portions of chunks within a byte range.
struct RangeChunks<'a, N: Counter, T: Counter> {
    cursor: Cursor<'a, 'static, Chunk<N, T>, ByteOffset>,
    range: Range<usize>,
    reverse: bool,
}

impl<'a, N: Counter, T: Counter> RangeChunks<'a, N, T> {
    /// Positions the cursor at the first chunk in the requested direction.
    fn new(text: &'a BigString<N, T>, range: Range<usize>, reverse: bool) -> Self {
        let mut cursor = text.0.cursor::<ByteOffset>(());
        let (position, bias) = if reverse {
            (range.end, Bias::Left)
        } else {
            (range.start, Bias::Right)
        };
        cursor.seek(&ByteOffset(position), bias);
        Self {
            cursor,
            range,
            reverse,
        }
    }

    /// Clips text range endpoints and positions the cursor unless the range starts and ends at zero.
    fn new_text(text: &'a BigString<N, T>, range: Range<usize>, reverse: bool) -> Self {
        if range.start == 0 && range.end == 0 {
            // Zero is a character boundary, and an empty range never accesses the unseeked cursor.
            return Self {
                cursor: text.0.cursor::<ByteOffset>(()),
                range,
                reverse,
            };
        }
        let mut result = Self::new(text, range, reverse);
        let boundary = |position| {
            let boundaries = match result.cursor.item() {
                Some(chunk)
                    if position >= result.cursor.start().0
                        && position <= result.cursor.start().0 + chunk.text.len() =>
                {
                    BigString::chunk_char_boundaries(chunk, result.cursor.start().0, position)
                }
                _ => text.char_boundaries_unlogged(position),
            };
            BigString::<N, T>::report_char_boundaries(position, boundaries)
        };
        let start = boundary(result.range.start).1;
        let end = boundary(result.range.end).0.max(start);
        result.range = start..end;
        if !result.range.is_empty() && result.cursor.item().is_some() {
            if reverse && end <= result.cursor.start().0 {
                result.cursor.prev();
            } else if !reverse && start >= result.cursor.end().0 {
                result.cursor.next();
            }
        }
        result
    }

    /// Returns the next chunk and its local byte range.
    fn next_piece(&mut self) -> Option<(&'a str, Range<usize>)> {
        if self.range.is_empty() {
            return None;
        }
        let chunk = self.cursor.item()?;
        let start = self.cursor.start().0;
        let end = start + chunk.text.len();
        // A positioned cursor overlaps the nonempty remaining range.
        debug_assert!(start < self.range.end && end > self.range.start);
        let local = self.range.start.saturating_sub(start)..self.range.end.min(end) - start;
        if self.reverse {
            self.range.end = start.max(self.range.start);
            if !self.range.is_empty() {
                self.cursor.prev();
            }
        } else {
            self.range.start = end.min(self.range.end);
            if !self.range.is_empty() {
                self.cursor.next();
            }
        }
        Some((chunk.text.as_str(), local))
    }

    /// Returns the next character-aligned text fragment.
    fn next_text(&mut self) -> Option<&'a str> {
        let (chunk, range) = self.next_piece()?;
        Some(&chunk[range])
    }
}

impl<'a, N: Counter, T: Counter> Iterator for RangeChunks<'a, N, T> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<Self::Item> {
        let (chunk, range) = self.next_piece()?;
        Some(&chunk.as_bytes()[range])
    }
}
