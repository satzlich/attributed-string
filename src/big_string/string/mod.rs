use sum_tree::SumTree;

use super::coordinates::{ByteOffset, TextOffset};
use super::metrics::{Counter, Off};
use super::{CHUNK_BYTES, Chunk, MIN_CHUNK_BYTES, TextSummary};

mod coordinates;
mod edit;
#[cfg(test)]
mod flat_text_tests;
mod grapheme;
#[cfg(test)]
mod grapheme_tests;
#[cfg(test)]
mod metric_tests;
mod metrics;
mod query;
#[cfg(test)]
mod tests;

/// Persistent UTF-8 text backed by a sum tree; edits leave the original snapshot unchanged.
/// `N` and `T` independently enable newline and tab counts using [`On`](super::metrics::On) or
/// [`Off`](super::metrics::Off). Custom [`Counter`] policies may be used, but metric query methods
/// require the relevant policy to be `On`.
#[derive(Clone, Debug)]
pub struct BigString<N: Counter = Off, T: Counter = Off>(SumTree<Chunk<N, T>>);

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

    /// Returns the root's aggregate text lengths.
    pub(crate) fn summary(&self) -> TextSummary<N, T> {
        *self.0.summary()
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
