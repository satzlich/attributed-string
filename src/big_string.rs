//! Private persistent text storage with aggregate Unicode lengths.

use arrayvec::ArrayString;
use sum_tree::{ContextLessSummary, Item, SumTree};

const CHUNK_BYTES: usize = 128;

/// Additive UTF-8 byte, UTF-16 code-unit, and scalar counts for a subtree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextSummary {
    /// UTF-8 byte count.
    pub(crate) bytes: usize,
    /// UTF-16 code-unit count.
    pub(crate) utf16: usize,
    /// Unicode scalar count.
    pub(crate) scalars: usize,
}

impl ContextLessSummary for TextSummary {
    fn zero() -> Self {
        Self::default()
    }

    fn add_summary(&mut self, other: &Self) {
        // Tree operations must validate total lengths before combining summaries.
        self.bytes += other.bytes;
        self.utf16 += other.utf16;
        self.scalars += other.scalars;
    }
}

/// An inline UTF-8 chunk indexed by byte-position bitmaps.
#[derive(Clone, Debug)]
struct Chunk {
    /// Valid UTF-8, bounded by `CHUNK_BYTES`.
    text: ArrayString<CHUNK_BYTES>,
    /// Set at the first byte of each Unicode scalar.
    scalar_starts: u128,
    /// Set at each scalar start and one byte later for supplementary scalars.
    utf16_units: u128,
}

impl Chunk {
    /// Builds a chunk and indexes scalar starts and UTF-16 code units by byte position.
    fn new(text: &str) -> Self {
        let text = ArrayString::try_from(text).expect("chunk exceeds byte capacity");
        let mut scalar_starts = 0u128;
        let mut utf16_units = 0u128;
        for (byte, scalar) in text.char_indices() {
            scalar_starts |= 1u128 << byte;
            utf16_units |= 1u128 << byte;
            if scalar.len_utf16() == 2 {
                utf16_units |= 1u128 << (byte + 1);
            }
        }
        Self {
            text,
            scalar_starts,
            utf16_units,
        }
    }
}

impl Item for Chunk {
    type Summary = TextSummary;

    fn summary(&self, _: ()) -> TextSummary {
        TextSummary {
            bytes: self.text.len(),
            utf16: self.utf16_units.count_ones() as usize,
            scalars: self.scalar_starts.count_ones() as usize,
        }
    }
}

/// A persistent UTF-8 sequence backed by a sum tree.
#[derive(Clone, Debug, Default)]
pub(crate) struct BigString(SumTree<Chunk>);

impl BigString {
    /// Builds scalar-aligned chunks and their aggregate lengths.
    pub(crate) fn from_text(mut text: &str) -> Self {
        // Every scalar and UTF-16 length is at most its UTF-8 byte length, so
        // all nonnegative subtree totals are bounded by the input slice length.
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
            Some(Chunk::new(chunk))
        });
        Self(SumTree::from_iter(chunks, ()))
    }

    /// Returns the root's aggregate text lengths.
    pub(crate) fn summary(&self) -> TextSummary {
        *self.0.summary()
    }

    /// Iterates over text chunks without flattening the tree.
    pub(crate) fn chunks(&self) -> impl Iterator<Item = &str> {
        self.0.iter().map(|chunk| chunk.text.as_str())
    }
}

impl PartialEq for BigString {
    fn eq(&self, other: &Self) -> bool {
        self.summary().bytes == other.summary().bytes
            && self
                .chunks()
                .flat_map(str::bytes)
                .eq(other.chunks().flat_map(str::bytes))
    }
}

impl Eq for BigString {}

#[cfg(test)]
mod tests {
    use super::*;

    /// Identical text compares equal even when stored in different chunks.
    #[test]
    fn equality_ignores_chunk_boundaries() {
        let split = BigString(SumTree::from_iter([Chunk::new("a"), Chunk::new("😀é")], ()));
        let combined = BigString::from_text("a😀é");
        assert_eq!(split, combined);
        assert_ne!(split, BigString::from_text("a😀x"));
        assert_ne!(split, BigString::from_text("a😀"));
    }

    /// Bitmaps distinguish scalar starts from extra UTF-16 code units.
    #[test]
    fn chunk_bitmaps_index_unicode_scalars() {
        let chunk = Chunk::new("a😀é");
        assert_eq!(chunk.scalar_starts, (1 << 0) | (1 << 1) | (1 << 5));
        assert_eq!(chunk.utf16_units, (1 << 0) | (1 << 1) | (1 << 2) | (1 << 5));

        let end = Chunk::new(&format!("{}😀", "a".repeat(124)));
        assert_eq!(end.summary(()).utf16, 126);
        assert_ne!(end.utf16_units & (1u128 << 125), 0);
    }

    /// Bitmap prefix counts agree with flat text at every scalar boundary.
    #[test]
    fn bitmap_prefixes_match_text() {
        let text = format!("{}😀é日", "a".repeat(119));
        let chunk = Chunk::new(&text);
        for byte in (0..=text.len()).filter(|&offset| text.is_char_boundary(offset)) {
            let prefix_mask = if byte == 128 {
                u128::MAX
            } else {
                (1u128 << byte) - 1
            };
            assert_eq!(
                (chunk.scalar_starts & prefix_mask).count_ones() as usize,
                text[..byte].chars().count()
            );
            assert_eq!(
                (chunk.utf16_units & prefix_mask).count_ones() as usize,
                text[..byte].encode_utf16().count()
            );
        }
    }
}
