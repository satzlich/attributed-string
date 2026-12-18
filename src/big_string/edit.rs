//! Persistent slicing and editing operations.

use std::{cmp::Ordering, ops::Range};
use sum_tree::{Bias, SeekTarget, SumTree};

use super::{
    BigString, ByteOffset, CHUNK_BYTES, Chunk, Counter, MIN_CHUNK_BYTES, TextOffset, TextSummary,
    decoding_units,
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
    /// Endpoints must be ordered and in bounds; byte ranges may split characters.
    /// Panics if the range is reversed or out of bounds.
    pub fn substring<O: TextOffset>(&self, range: Range<O>) -> Self {
        let range = self.convert_range::<O, ByteOffset>(range);
        self.slice_validated(range.start.0..range.end.0)
    }

    /// Returns a new string with the half-open typed range replaced.
    /// Endpoints must be ordered and in bounds.
    /// Panics if the range is invalid or the result's byte length overflows.
    pub fn replace<O: TextOffset>(&self, range: Range<O>, replacement: &Self) -> Self {
        let range = self.convert_range::<O, ByteOffset>(range);
        let range = range.start.0..range.end.0;
        result_length(
            self.summary().bytes,
            range.end - range.start,
            replacement.summary().bytes,
        );

        let mut result = self.slice_validated(0..range.start);
        result.append_compacted(replacement.clone());
        result.append_compacted(self.slice_validated(range.end..self.summary().bytes));
        result
    }

    /// Returns a new string with text inserted at an in-bounds typed offset.
    /// Panics if the offset is out of bounds or the result's byte length overflows.
    pub fn insert<O: TextOffset>(&self, offset: O, text: &Self) -> Self {
        self.replace(offset..offset, text)
    }

    /// Returns a new string with a half-open typed range deleted.
    /// Endpoints must be ordered and in bounds.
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

    /// Appends a tree, repairing decoding and compacting the seam.
    /// The caller must ensure that the combined byte length fits in `usize`.
    fn append_compacted(&mut self, other: Self) {
        let (Some(left), Some(right)) = (self.0.last(), other.0.first()) else {
            self.0.append(other.0, ());
            return;
        };
        // A truncated prefix at the left edge can become valid across the seam.
        let may_heal = right.text[0] & 0xc0 == 0x80
            && (left.text.len().saturating_sub(3)..left.text.len()).any(|start| {
                matches!(
                    std::str::from_utf8(&left.text[start..]),
                    Err(error) if error.valid_up_to() == 0 && error.error_len().is_none()
                )
            });
        if !may_heal && left.text.len() >= MIN_CHUNK_BYTES && right.text.len() >= MIN_CHUNK_BYTES {
            self.0.append(other.0, ());
            return;
        }
        let mut seam = Vec::with_capacity(left.text.len() + right.text.len());
        seam.extend_from_slice(&left.text);
        seam.extend_from_slice(&right.text);
        let mut split = seam.len();
        if split > CHUNK_BYTES {
            split = decoding_units(&seam)
                .map(|(_, end, _)| end)
                .take_while(|&end| end <= seam.len() / 2)
                .last()
                .unwrap();
            if seam.len() - split > CHUNK_BYTES {
                split = decoding_units(&seam)
                    .map(|(_, end, _)| end)
                    .take_while(|&end| end <= seam.len() / 3)
                    .last()
                    .unwrap();
            }
        }
        let right_len = right.text.len();
        self.0
            .update_last(|last| *last = Chunk::new(&seam[..split]), ());
        let mut cursor = other.0.cursor::<TextSummary<N, T>>(());
        cursor.seek(&BytePosition(right_len), Bias::Right);
        while split < seam.len() {
            let end = if seam.len() - split <= CHUNK_BYTES {
                seam.len()
            } else {
                decoding_units(&seam)
                    .map(|(_, end, _)| end)
                    .take_while(|&end| end <= split + (seam.len() - split) / 2)
                    .last()
                    .unwrap()
            };
            self.0.push(Chunk::new(&seam[split..end]), ());
            split = end;
        }
        // The character being repaired may continue into another right-hand chunk.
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
