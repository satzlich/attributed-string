//! Static configuration for optional text metrics.

use std::fmt::Debug;

use super::pack_byte_high_bits;

/// Disables an optional metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Off;

/// Enables an optional metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct On;

/// Defines storage and accumulation for an enabled or disabled count.
///
/// `Storage::default()` must be an identity for `add`, which must be associative
/// and combine counts consistently across chunks. Enabled implementations must
/// count occurrences of the selected byte. Metric query methods are available
/// when the corresponding policy is [`On`].
pub(crate) trait Counter: Copy + Debug + Default + Eq {
    /// The count's storage, or a zero-sized value when disabled.
    type Storage: Copy + Debug + Default + Eq;
    /// The chunk bitmap, or a zero-sized value when disabled.
    type Bitmap: Copy + Debug + Default + Eq;

    /// Indexes occurrences of the selected byte in a chunk of at most 128 bytes.
    fn bitmap(text: &[u8], byte: u8) -> Self::Bitmap;
    /// Counts occurrences in the bitmap when enabled.
    fn count(bitmap: Self::Bitmap) -> Self::Storage;
    /// Adds two counts when enabled.
    fn add(total: &mut Self::Storage, other: Self::Storage);
}

impl Counter for Off {
    type Storage = ();
    type Bitmap = ();

    fn bitmap(_: &[u8], _: u8) {}

    fn count(_: ()) {}

    fn add(_: &mut (), _: ()) {}
}

impl Counter for On {
    type Storage = usize;
    type Bitmap = u128;

    fn bitmap(text: &[u8], byte: u8) -> u128 {
        let needle = u64::from_le_bytes([byte; 8]);
        let mut bits = 0u128;
        let mut blocks = text.chunks_exact(8);
        for (block_index, block) in blocks.by_ref().enumerate() {
            let word = u64::from_le_bytes(block.try_into().expect("eight-byte block")) ^ needle;
            // Mark zero bytes exactly, then pack their high bits into one byte.
            let low_bits = word & 0x7f7f_7f7f_7f7f_7f7f;
            let matches = !((low_bits + 0x7f7f_7f7f_7f7f_7f7f) | word | 0x7f7f_7f7f_7f7f_7f7f);
            let packed = pack_byte_high_bits(matches);
            bits |= u128::from(packed) << (block_index * 8);
        }
        let start = text.len() - blocks.remainder().len();
        for (offset, &value) in blocks.remainder().iter().enumerate() {
            if value == byte {
                bits |= 1u128 << (start + offset);
            }
        }
        bits
    }

    fn count(bitmap: u128) -> usize {
        bitmap.count_ones() as usize
    }

    fn add(total: &mut usize, other: usize) {
        *total += other;
    }
}
