//! Persistent slicing and editing operations.

use std::{cmp::Ordering, marker::PhantomData, ops::Range};
use sum_tree::{Bias, SeekTarget, SumTree};

use super::{
    BigString, ByteOffset, CHUNK_BYTES, Chunk, Counter, MIN_CHUNK_BYTES, Off, TextError,
    TextOffset, TextSummary,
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

impl<N: Counter, T: Counter> BigString<Off, N, T> {
    /// Returns a persistent slice of a half-open typed range.
    /// Both endpoints must be in bounds and on Unicode scalar boundaries.
    pub(crate) fn substring<O: TextOffset>(&self, range: Range<O>) -> Result<Self, TextError> {
        let range = self.convert_range::<O, ByteOffset>(range)?;
        Ok(self.slice_validated(range.start.0..range.end.0))
    }

    /// Returns a new string with the half-open typed range replaced.
    /// Rejects invalid or non-scalar-aligned ranges and resulting length overflow.
    pub(crate) fn replace<O: TextOffset>(
        &self,
        range: Range<O>,
        replacement: &Self,
    ) -> Result<Self, TextError> {
        let range = self.convert_range::<O, ByteOffset>(range)?;
        let range = range.start.0..range.end.0;
        result_length(
            self.summary().bytes,
            range.end - range.start,
            replacement.summary().bytes,
        )?;

        let mut result = self.slice_validated(0..range.start);
        result.append_compacted(replacement.clone());
        result.append_compacted(self.slice_validated(range.end..self.summary().bytes));
        Ok(result)
    }

    /// Returns a new string with text inserted at a scalar-aligned typed offset.
    /// Rejects invalid offsets and resulting length overflow.
    pub(crate) fn insert<O: TextOffset>(&self, offset: O, text: &Self) -> Result<Self, TextError> {
        self.replace(offset..offset, text)
    }

    /// Returns a new string with a half-open typed range deleted.
    /// Both endpoints must be in bounds and on Unicode scalar boundaries.
    pub(crate) fn delete<O: TextOffset>(&self, range: Range<O>) -> Result<Self, TextError> {
        self.replace(range, &Self::default())
    }

    /// Concatenates two strings without flattening either tree.
    /// Rejects resulting byte lengths that do not fit in `usize`.
    pub(crate) fn concat(&self, other: &Self) -> Result<Self, TextError> {
        result_length(self.summary().bytes, 0, other.summary().bytes)?;
        let mut result = self.clone();
        result.append_compacted(other.clone());
        Ok(result)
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
                return Self(result, PhantomData);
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
        Self(result, PhantomData)
    }

    /// Appends a tree, merging or redistributing underfilled seam chunks.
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

        let mut seam = String::with_capacity(left.text.len() + right.text.len());
        seam.push_str(&left.text);
        seam.push_str(&right.text);
        let mut split = seam.len();
        if split > CHUNK_BYTES {
            split /= 2;
            while !seam.is_char_boundary(split) {
                split -= 1;
            }
        }
        let first = Chunk::new(&seam[..split]);
        let second = (split < seam.len()).then(|| Chunk::new(&seam[split..]));
        let right_len = right.text.len();
        self.0.update_last(|last| *last = first, ());
        let mut cursor = other.0.cursor::<TextSummary<N, T>>(());
        cursor.seek(&BytePosition(right_len), Bias::Right);
        if let Some(second) = second {
            self.0.push(second, ());
        }
        self.0.append(cursor.suffix(), ());
    }
}

/// Computes the byte length after a splice, rejecting overflow.
/// The removed length must not exceed the original length.
pub(super) fn result_length(
    original: usize,
    removed: usize,
    inserted: usize,
) -> Result<usize, TextError> {
    (original - removed)
        .checked_add(inserted)
        .ok_or(TextError::LengthOverflow)
}
