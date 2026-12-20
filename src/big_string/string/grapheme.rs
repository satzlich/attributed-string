//! Grapheme boundary queries over chunked text.

use sum_tree::Bias;
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

use super::{BigString, ByteOffset, Counter, TextSummary};

impl<N: Counter, T: Counter> BigString<N, T> {
    /// Floors an in-bounds byte offset to an extended-grapheme boundary.
    ///
    /// The offset may be inside a UTF-8 character. Panics if it exceeds the byte length.
    pub fn floor_grapheme_boundary(&self, offset: ByteOffset) -> ByteOffset {
        let offset = self.floor_char_boundary(offset);
        if self.is_grapheme_boundary(offset.0) {
            offset
        } else {
            ByteOffset(
                self.grapheme_boundary_before(offset.0)
                    .expect("a preceding grapheme boundary exists"),
            )
        }
    }

    /// Ceils an in-bounds byte offset to an extended-grapheme boundary.
    ///
    /// The offset may be inside a UTF-8 character. Panics if it exceeds the byte length.
    pub fn ceil_grapheme_boundary(&self, offset: ByteOffset) -> ByteOffset {
        let offset = self.ceil_char_boundary(offset);
        if self.is_grapheme_boundary(offset.0) {
            offset
        } else {
            ByteOffset(
                self.grapheme_boundary_after(offset.0)
                    .expect("a following grapheme boundary exists"),
            )
        }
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

    /// Returns a chunk containing a byte position and that chunk's absolute start.
    fn chunk_at(&self, position: usize) -> (usize, &str) {
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &ByteOffset(position), Bias::Right);
        match chunk {
            Some(chunk) => (start.bytes, chunk.text.as_str()),
            None => (position, ""),
        }
    }

    /// Returns a chunk ending at a byte position and that chunk's absolute start.
    fn chunk_ending_at(&self, position: usize) -> (usize, &str) {
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &ByteOffset(position), Bias::Left);
        (
            start.bytes,
            chunk.expect("byte position in range").text.as_str(),
        )
    }
}
