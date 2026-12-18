//! Persistent slicing and editing operations.

use arrayvec::ArrayVec;
use std::{cmp::Ordering, ops::Range};
use sum_tree::{Bias, SeekTarget, SumTree};

use super::{
    BigString, ByteOffset, CHUNK_BYTES, Chunk, Counter, MIN_CHUNK_BYTES, TextOffset, TextSummary,
};

/// A byte offset used to seek within a text summary.
#[derive(Clone, Copy)]
pub(super) struct BytePosition(pub(super) usize);

impl<'a, N: Counter, T: Counter> SeekTarget<'a, TextSummary<N, T>, TextSummary<N, T>>
    for BytePosition
{
    fn cmp(&self, location: &TextSummary<N, T>, _: ()) -> Ordering {
        self.0.cmp(&location.bytes)
    }
}

impl<N: Counter, T: Counter> BigString<N, T> {
    /// Returns a persistent slice of a half-open typed range.
    /// Interior byte endpoints are clipped inward to character boundaries.
    /// Clipped endpoints are reported through the `log` crate.
    /// Panics if the range is reversed or out of bounds.
    pub fn substring<O: TextOffset>(&self, range: Range<O>) -> Self {
        let range = self.convert_range::<O, ByteOffset>(range);
        let start = self.char_boundaries(range.start.0).1;
        let end = self.char_boundaries(range.end.0).0.max(start);
        self.slice_validated(start..end)
    }

    /// Returns a new string with the half-open typed range replaced.
    /// Interior byte endpoints are clipped outward to character boundaries.
    /// An empty range inside a character therefore replaces that character.
    /// Clipped endpoints are reported through the `log` crate.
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
        let mut cursor = self.0.cursor::<TextSummary<N, T>>(());
        let mut result = Self(cursor.slice(&BytePosition(range.start), Bias::Right));
        if let Some(chunk) = cursor.item() {
            let prefix = range.start - cursor.start().bytes;
            if prefix != 0 {
                result.0.push(Chunk::new(&chunk.text[..prefix]), ());
            }
        }

        cursor.seek_forward(&BytePosition(range.end), Bias::Right);
        let mut suffix = SumTree::new(());
        if let Some(chunk) = cursor.item() {
            let offset = range.end - cursor.start().bytes;
            if offset != 0 {
                suffix.push(Chunk::new(&chunk.text[offset..]), ());
                cursor.next();
            }
        }
        suffix.append(cursor.suffix(), ());
        result.append_compacted(replacement.clone());
        result.append_compacted(Self(suffix));
        result
    }

    /// Rebuilds just one chunk when a replacement fits within it.
    fn replace_within_chunk(&self, range: &Range<usize>, replacement: &Self) -> Option<Self> {
        if range.start == self.len_bytes() || replacement.len_bytes() > CHUNK_BYTES {
            return None;
        }
        let (start, end, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &BytePosition(range.start), Bias::Right);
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
            .try_extend_from_slice(&chunk.text[..local_start])
            .expect("replacement fits in chunk");
        for part in replacement.chunks() {
            bytes
                .try_extend_from_slice(part)
                .expect("replacement fits in chunk");
        }
        bytes
            .try_extend_from_slice(&chunk.text[local_end..])
            .expect("replacement fits in chunk");

        let mut cursor = self.0.cursor::<TextSummary<N, T>>(());
        let mut result = Self(cursor.slice(&BytePosition(range.start), Bias::Right));
        if !bytes.is_empty() {
            result.append_compacted(Self(SumTree::from_item(Chunk::new(&bytes), ())));
        }
        cursor.next();
        result.append_compacted(Self(cursor.suffix()));
        Some(result)
    }

    /// Returns a new string with text inserted at an in-bounds typed offset.
    /// A byte offset inside a character replaces that character.
    /// Panics if the offset is out of bounds or the result's byte length overflows.
    pub fn insert<O: TextOffset>(&self, offset: O, text: &Self) -> Self {
        self.replace(offset..offset, text)
    }

    /// Returns a new string with a half-open typed range deleted.
    /// Interior byte endpoints are clipped outward to character boundaries.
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

    /// Finds the character boundaries surrounding a validated byte position.
    fn char_boundaries(&self, position: usize) -> (usize, usize) {
        if position == self.summary().bytes {
            return (position, position);
        }
        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &BytePosition(position), Bias::Right);
        let chunk = chunk.expect("in-bounds offset must have a chunk");
        let start = start.bytes;
        let local = position - start;
        if chunk.text[local] & 0xc0 != 0x80 {
            return (position, position);
        }
        log::error!("byte offset {position} is inside a UTF-8 character; clipping to a boundary");
        let mut floor = local;
        while chunk.text[floor] & 0xc0 == 0x80 {
            floor -= 1;
        }
        let mut ceil = local + 1;
        while ceil < chunk.text.len() && chunk.text[ceil] & 0xc0 == 0x80 {
            ceil += 1;
        }
        (start + floor, start + ceil)
    }

    /// Slices a previously validated byte range, sharing complete interior subtrees.
    fn slice_validated(&self, range: Range<usize>) -> Self {
        if range.is_empty() {
            return Self::default();
        }
        if range.start == 0 && range.end == self.summary().bytes {
            return self.clone();
        }

        let mut cursor = self.0.cursor::<TextSummary<N, T>>(());
        cursor.seek(&BytePosition(range.start), Bias::Right);
        let mut result = SumTree::new(());
        let chunk = cursor.item().expect("nonempty slice must start in a chunk");
        let start = range.start - cursor.start().bytes;
        if start != 0 {
            let stop = range.end.min(cursor.end().bytes) - cursor.start().bytes;
            result.push(Chunk::new(&chunk.text[start..stop]), ());
            if range.end <= cursor.end().bytes {
                return Self(result);
            }
            cursor.next();
        }

        result.append(cursor.slice(&BytePosition(range.end), Bias::Right), ());
        if let Some(chunk) = cursor.item() {
            let remaining = range.end - cursor.start().bytes;
            if remaining != 0 {
                result.push(Chunk::new(&chunk.text[..remaining]), ());
            }
        }
        Self(result)
    }

    /// Appends a tree, compacting the seam.
    /// The caller must ensure that the combined byte length fits in `usize`.
    fn append_compacted(&mut self, other: Self) {
        let (Some(left), Some(right)) = (self.0.last(), other.0.first()) else {
            self.0.append(other.0, ());
            return;
        };
        if left.text.len() >= MIN_CHUNK_BYTES && right.text.len() >= MIN_CHUNK_BYTES {
            self.0.append(other.0, ());
            return;
        }
        let mut seam = Vec::with_capacity(left.text.len() + right.text.len());
        seam.extend_from_slice(&left.text);
        seam.extend_from_slice(&right.text);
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
        cursor.seek(&BytePosition(right_len), Bias::Right);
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
/// The removed length must not exceed the original length.
pub(super) fn result_length(original: usize, removed: usize, inserted: usize) -> usize {
    debug_assert!(removed <= original);
    (original - removed)
        .checked_add(inserted)
        .expect("resulting byte length overflows usize")
}
