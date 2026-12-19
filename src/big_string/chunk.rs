use arrayvec::ArrayString;
use std::marker::PhantomData;
use sum_tree::Item;

use super::{TextSummary, metrics::{Counter, Off}, pack_byte_high_bits};

/// Maximum byte length of a chunk.
pub(super) const CHUNK_BYTES: usize = 128;
/// Seam chunks below this size are candidates for compaction.
pub(super) const MIN_CHUNK_BYTES: usize = CHUNK_BYTES / 2;

/// Packs the high bits of eight little-endian bytes into a byte-position bitmap.
pub(super) fn pack_byte_high_bits(bits: u64) -> u8 {
    (bits.wrapping_mul(0x0002_0408_1020_4081) >> 56) as u8
}

/// An inline UTF-8 chunk indexed by byte-position bitmaps.
#[derive(Clone, Debug)]
pub(crate) struct Chunk<N: Counter = Off, T: Counter = Off> {
    /// Valid UTF-8, bounded by `CHUNK_BYTES`.
    pub(super) text: ArrayString<CHUNK_BYTES>,
    /// Set at the first byte of each UTF-8 character.
    pub(super) scalar_starts: u128,
    /// Set at each scalar start and one byte later for supplementary scalars.
    pub(super) utf16_units: u128,
    /// Set at each U+000A byte when newline tracking is enabled.
    pub(super) newline_bitmap: N::Bitmap,
    /// Set at each U+0009 byte when tab tracking is enabled.
    pub(super) tab_bitmap: T::Bitmap,
    /// Selects the summary metrics without storing policy data.
    policy: PhantomData<(N, T)>,
}

impl<N: Counter, T: Counter> Chunk<N, T> {
    /// Builds a valid UTF-8 chunk and indexes its characters and UTF-16 code units.
    pub(super) fn new(bytes: &[u8]) -> Self {
        Self::from_str(std::str::from_utf8(bytes).expect("chunk must contain valid UTF-8"))
    }

    /// Builds a chunk from already validated UTF-8.
    pub(super) fn from_str(text: &str) -> Self {
        let bytes = text.as_bytes();
        let text = ArrayString::try_from(text).expect("chunk exceeds byte capacity");
        let mut scalar_starts = 0u128;
        let mut surrogate_units = 0u128;
        let mut blocks = bytes.chunks_exact(8);
        for (block_index, block) in blocks.by_ref().enumerate() {
            let start = block_index * 8;
            let word = u64::from_le_bytes(block.try_into().expect("eight-byte block"));
            // UTF-8 continuation bytes start with 10; supplementary scalars start with 1111.
            let continuation = word & !(word << 1) & 0x8080_8080_8080_8080;
            let supplementary =
                word & (word << 1) & (word << 2) & (word << 3) & 0x8080_8080_8080_8080;
            scalar_starts |=
                u128::from(pack_byte_high_bits(!continuation & 0x8080_8080_8080_8080)) << start;
            surrogate_units |= u128::from(pack_byte_high_bits(supplementary)) << (start + 1);
        }
        let start = bytes.len() - blocks.remainder().len();
        for (offset, &byte) in blocks.remainder().iter().enumerate() {
            if byte & 0xc0 != 0x80 {
                scalar_starts |= 1u128 << (start + offset);
                if byte & 0xf8 == 0xf0 {
                    surrogate_units |= 1u128 << (start + offset + 1);
                }
            }
        }
        let utf16_units = scalar_starts | surrogate_units;
        let newline_bitmap = N::bitmap(bytes, b'\n');
        let tab_bitmap = T::bitmap(bytes, b'\t');
        Self {
            text,
            scalar_starts,
            utf16_units,
            newline_bitmap,
            tab_bitmap,
            policy: PhantomData,
        }
    }
}

impl<N: Counter, T: Counter> Item for Chunk<N, T> {
    type Summary = TextSummary<N, T>;

    fn summary(&self, _: ()) -> TextSummary<N, T> {
        TextSummary {
            bytes: self.text.len(),
            utf16: self.utf16_units.count_ones() as usize,
            scalars: self.scalar_starts.count_ones() as usize,
            newlines: N::count(self.newline_bitmap),
            tabs: T::count(self.tab_bitmap),
        }
    }
}
