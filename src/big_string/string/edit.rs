//! Persistent slicing and editing operations.

use arrayvec::ArrayVec;
use std::ops::Range;
use sum_tree::{Bias, SumTree};

use super::{
    BigString, ByteOffset, CHUNK_BYTES, Chunk, Counter, MIN_CHUNK_BYTES, TextOffset, TextSummary,
};

impl<N: Counter, T: Counter> BigString<N, T> {
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "used by attributed-string wrapper stages after shared normalization"
        )
    )]
    /// Converts and inward-clips a typed range for reads and slicing.
    /// Panics if the range is reversed or out of bounds.
    pub(crate) fn normalize_query_range<O: TextOffset>(
        &self,
        range: Range<O>,
    ) -> Range<ByteOffset> {
        let range = self.convert_range::<O, ByteOffset>(range);
        let range = self.clip_text_range(range.start.0..range.end.0);
        ByteOffset(range.start)..ByteOffset(range.end)
    }

    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "used by attributed-string wrapper stages after shared normalization"
        )
    )]
    /// Converts and outward-clips a typed range for edits.
    /// Panics if the range is reversed or out of bounds.
    pub(crate) fn normalize_edit_range<O: TextOffset>(&self, range: Range<O>) -> Range<ByteOffset> {
        let range = self.convert_range::<O, ByteOffset>(range);
        let start = Self::report_char_boundaries(
            range.start.0,
            self.char_boundaries_unlogged(range.start.0),
        )
        .0;
        let end =
            Self::report_char_boundaries(range.end.0, self.char_boundaries_unlogged(range.end.0)).1;
        ByteOffset(start)..ByteOffset(end)
    }

    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "used by attributed-string wrapper stages after shared normalization"
        )
    )]
    /// Converts and floors a typed point to the containing scalar boundary.
    /// Panics if the point is at or beyond the end or out of bounds.
    pub(crate) fn normalize_point<O: TextOffset>(&self, position: O) -> ByteOffset {
        let position = self.convert_offset::<O, ByteOffset>(position);
        assert!(
            position.0 < self.len_bytes(),
            "point is at or beyond the end"
        );
        ByteOffset(self.char_boundaries_unlogged(position.0).0)
    }

    /// Returns a persistent slice of a half-open range, logging via `log` and clipping interior
    /// byte endpoints inward.
    /// Panics if the range is reversed or out of bounds.
    pub fn substring<O: TextOffset>(&self, range: Range<O>) -> Self {
        let range = self.convert_range::<O, ByteOffset>(range);
        let range = range.start.0..range.end.0;
        let text_len = self.len_bytes();
        if range.start == 0 && range.end == text_len {
            return if range.is_empty() {
                Self::default()
            } else {
                self.clone()
            };
        }
        if range.len() <= CHUNK_BYTES && range.start < text_len {
            let (start, end, chunk) =
                self.0
                    .find::<TextSummary<N, T>, _>((), &ByteOffset(range.start), Bias::Right);
            let chunk = chunk.expect("in-bounds offset must have a chunk");
            // Complete chunks remain on the sharing-preserving slice path.
            if range.end <= end.bytes && (range.start != start.bytes || range.end != end.bytes) {
                let first = Self::report_char_boundaries(
                    range.start,
                    Self::chunk_char_boundaries(chunk, start.bytes, range.start),
                )
                .1;
                let last = Self::report_char_boundaries(
                    range.end,
                    Self::chunk_char_boundaries(chunk, start.bytes, range.end),
                )
                .0
                .max(first);
                if first == last {
                    return Self::default();
                }
                let text = &chunk.text[first - start.bytes..last - start.bytes];
                return Self(SumTree::from_item(Chunk::from_str(text), ()));
            }
        }
        self.slice_validated(self.clip_text_range(range))
    }

    /// Returns a new string with the half-open range replaced, logging via `log` and clipping
    /// interior byte endpoints outward (so an empty range inside a character replaces it).
    /// Panics if the range is invalid or the result's byte length overflows.
    pub fn replace<O: TextOffset>(&self, range: Range<O>, replacement: &Self) -> Self {
        let range = self.convert_range::<O, ByteOffset>(range);
        let range = self.char_boundaries(range.start.0).0..self.char_boundaries(range.end.0).1;
        result_length(
            self.summary().bytes,
            range.end - range.start,
            replacement.summary().bytes,
        );

        if let Some(result) = self.replace_within_chunk(&range, replacement) {
            return result;
        }
        // Reuse the cursor so the prefix and suffix share unchanged subtrees.
        let mut cursor = self.0.cursor::<TextSummary<N, T>>(());
        let mut result = Self(cursor.slice(&ByteOffset(range.start), Bias::Right));
        if let Some(chunk) = cursor.item() {
            let prefix = range.start - cursor.start().bytes;
            if prefix != 0 {
                result
                    .0
                    .push(Chunk::new(&chunk.text.as_bytes()[..prefix]), ());
            }
        }

        cursor.seek_forward(&ByteOffset(range.end), Bias::Right);
        let mut suffix = SumTree::new(());
        if let Some(chunk) = cursor.item() {
            let offset = range.end - cursor.start().bytes;
            if offset != 0 {
                suffix.push(Chunk::new(&chunk.text.as_bytes()[offset..]), ());
                cursor.next();
            }
        }
        suffix.append(cursor.suffix(), ());
        result.append_compacted(replacement.clone());
        result.append_compacted(Self(suffix));
        result
    }

    /// Returns a new string with text inserted, replacing the character if the byte offset is
    /// inside it.
    /// Panics if the offset is out of bounds or the result's byte length overflows.
    pub fn insert<O: TextOffset>(&self, offset: O, text: &Self) -> Self {
        self.replace(offset..offset, text)
    }

    /// Returns a new string with the half-open range deleted, logging via `log` and clipping
    /// interior byte endpoints outward.
    /// Panics if the range is reversed or out of bounds.
    pub fn delete<O: TextOffset>(&self, range: Range<O>) -> Self {
        self.replace(range, &Self::default())
    }

    /// Concatenates two strings without flattening either tree.
    /// Panics if the resulting byte length does not fit in `usize`.
    pub fn concat(&self, other: &Self) -> Self {
        result_length(self.summary().bytes, 0, other.summary().bytes);
        let mut result = self.clone();
        result.append_compacted(other.clone());
        result
    }

    /// Returns the edited string if the replacement fits within one chunk.
    fn replace_within_chunk(&self, range: &Range<usize>, replacement: &Self) -> Option<Self> {
        if range.start == self.len_bytes() || replacement.len_bytes() > CHUNK_BYTES {
            return None;
        }
        let (start, end, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &ByteOffset(range.start), Bias::Right);
        let chunk = chunk.expect("in-bounds offset must have a chunk");
        if range.end > end.bytes {
            return None;
        }
        let local_start = range.start - start.bytes;
        let local_end = range.end - start.bytes;
        if local_start + replacement.len_bytes() + chunk.text.len() - local_end > CHUNK_BYTES {
            return None;
        }

        let mut bytes = ArrayVec::<u8, CHUNK_BYTES>::new();
        bytes
            .try_extend_from_slice(&chunk.text.as_bytes()[..local_start])
            .expect("replacement fits in chunk");
        for part in replacement.chunks() {
            bytes
                .try_extend_from_slice(part)
                .expect("replacement fits in chunk");
        }
        bytes
            .try_extend_from_slice(&chunk.text.as_bytes()[local_end..])
            .expect("replacement fits in chunk");

        let mut cursor = self.0.cursor::<TextSummary<N, T>>(());
        let mut result = Self(cursor.slice(&ByteOffset(range.start), Bias::Right));
        if !bytes.is_empty() {
            result.append_compacted(Self(SumTree::from_item(Chunk::new(&bytes), ())));
        }
        cursor.next();
        result.append_compacted(Self(cursor.suffix()));
        Some(result)
    }

    /// Clips a validated byte range inward to character boundaries.
    pub(crate) fn clip_text_range(&self, range: Range<usize>) -> Range<usize> {
        let start = self.char_boundaries(range.start).1;
        let end = self.char_boundaries(range.end).0.max(start);
        start..end
    }

    /// Reports an interior byte position and returns its surrounding boundaries.
    pub(crate) fn report_char_boundaries(
        position: usize,
        boundaries: (usize, usize),
    ) -> (usize, usize) {
        if boundaries.0 != position {
            log::error!(
                "byte offset {position} is inside a UTF-8 character; clipping to a boundary"
            );
        }
        boundaries
    }

    /// Finds and reports the boundaries around a validated byte position.
    fn char_boundaries(&self, position: usize) -> (usize, usize) {
        Self::report_char_boundaries(position, self.char_boundaries_unlogged(position))
    }

    /// Finds the character boundaries surrounding a validated byte position.
    pub(crate) fn char_boundaries_unlogged(&self, position: usize) -> (usize, usize) {
        if position == self.summary().bytes {
            return (position, position);
        }
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &ByteOffset(position), Bias::Right);
        let chunk = chunk.expect("in-bounds offset must have a chunk");
        Self::chunk_char_boundaries(chunk, start.bytes, position)
    }

    /// Finds the boundaries around a position within a chunk.
    pub(crate) fn chunk_char_boundaries(
        chunk: &Chunk<N, T>,
        start: usize,
        position: usize,
    ) -> (usize, usize) {
        let local = position - start;
        if local == chunk.text.len() {
            return (position, position);
        }
        if chunk.text.as_bytes()[local] & 0xc0 != 0x80 {
            return (position, position);
        }
        let mut floor = local;
        while chunk.text.as_bytes()[floor] & 0xc0 == 0x80 {
            floor -= 1;
        }
        let mut ceil = local + 1;
        while ceil < chunk.text.len() && chunk.text.as_bytes()[ceil] & 0xc0 == 0x80 {
            ceil += 1;
        }
        (start + floor, start + ceil)
    }

    /// Slices a previously validated byte range.
    fn slice_validated(&self, range: Range<usize>) -> Self {
        if range.is_empty() {
            return Self::default();
        }
        if range.start == 0 && range.end == self.summary().bytes {
            return self.clone();
        }

        let mut cursor = self.0.cursor::<TextSummary<N, T>>(());
        cursor.seek(&ByteOffset(range.start), Bias::Right);
        let mut result = SumTree::new(());
        let chunk = cursor.item().expect("nonempty slice must start in a chunk");
        let start = range.start - cursor.start().bytes;
        if start != 0 {
            let stop = range.end.min(cursor.end().bytes) - cursor.start().bytes;
            result.push(Chunk::new(&chunk.text.as_bytes()[start..stop]), ());
            if range.end <= cursor.end().bytes {
                return Self(result);
            }
            cursor.next();
        }

        // Share complete interior subtrees between the edge fragments.
        result.append(cursor.slice(&ByteOffset(range.end), Bias::Right), ());
        if let Some(chunk) = cursor.item() {
            let remaining = range.end - cursor.start().bytes;
            if remaining != 0 {
                result.push(Chunk::new(&chunk.text.as_bytes()[..remaining]), ());
            }
        }
        Self(result)
    }

    /// Appends a tree, compacting the seam.
    fn append_compacted(&mut self, other: Self) {
        // Callers must ensure the combined byte length fits in usize.
        let (Some(left), Some(right)) = (self.0.last(), other.0.first()) else {
            self.0.append(other.0, ());
            return;
        };
        if left.text.len() >= MIN_CHUNK_BYTES && right.text.len() >= MIN_CHUNK_BYTES {
            self.0.append(other.0, ());
            return;
        }
        let mut seam = Vec::with_capacity(left.text.len() + right.text.len());
        seam.extend_from_slice(left.text.as_bytes());
        seam.extend_from_slice(right.text.as_bytes());
        let text = std::str::from_utf8(&seam).expect("valid UTF-8 chunks");
        let mut split = seam.len();
        if split > CHUNK_BYTES {
            split = seam.len() / 2;
            while !text.is_char_boundary(split) {
                split -= 1;
            }
            if seam.len() - split > CHUNK_BYTES {
                split = seam.len() / 3;
                while !text.is_char_boundary(split) {
                    split -= 1;
                }
            }
        }
        let right_len = right.text.len();
        self.0
            .update_last(|last| *last = Chunk::new(&seam[..split]), ());
        let mut cursor = other.0.cursor::<TextSummary<N, T>>(());
        cursor.seek(&ByteOffset(right_len), Bias::Right);
        while split < seam.len() {
            let mut end = if seam.len() - split <= CHUNK_BYTES {
                seam.len()
            } else {
                split + (seam.len() - split) / 2
            };
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            self.0.push(Chunk::new(&seam[split..end]), ());
            split = end;
        }
        let suffix = cursor.suffix();
        self.append_compacted(Self(suffix));
    }
}

/// Computes the byte length after a splice, panicking on overflow.
pub(super) fn result_length(original: usize, removed: usize, inserted: usize) -> usize {
    // Callers must validate the removed length even when debug assertions are disabled.
    debug_assert!(removed <= original);
    (original - removed)
        .checked_add(inserted)
        .expect("resulting byte length overflows usize")
}
