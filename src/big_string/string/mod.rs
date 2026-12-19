use sum_tree::{Bias, SumTree};
use unicode_segmentation::{GraphemeCursor, GraphemeIncomplete};

use super::coordinates::{ByteOffset, TextOffset};
use super::metrics::{Counter, Off};
use super::{CHUNK_BYTES, Chunk, MIN_CHUNK_BYTES, TextSummary};
#[cfg(test)]
use super::{coordinates, metrics};

mod edit;
#[cfg(test)]
mod grapheme_tests;
mod query;
#[cfg(test)]
mod tests;

/// Persistent UTF-8 text backed by a sum tree; edits leave the original snapshot unchanged.
/// `N` and `T` independently enable newline and tab counts using [`On`](super::metrics::On) or
/// [`Off`](super::metrics::Off). Custom [`Counter`] policies may be used, but metric query methods
/// require the relevant policy to be `On`.
#[derive(Clone, Debug)]
pub struct BigString<N: Counter = Off, T: Counter = Off>(
    pub(in crate::big_string) SumTree<Chunk<N, T>>,
);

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

    /// Returns the root's aggregate text lengths.
    pub(crate) fn summary(&self) -> TextSummary<N, T> {
        *self.0.summary()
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
