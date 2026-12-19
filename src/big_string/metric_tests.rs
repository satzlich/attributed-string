//! Tests for optional metric storage and bitmaps.

use std::mem::size_of;

use super::{
    Chunk, TextSummary,
    metrics::{Counter, Off, On},
};

/// Disabled counters and bitmaps occupy no summary or chunk storage.
#[test]
fn optional_counts_have_expected_layout() {
    let word = size_of::<usize>();
    assert_eq!(size_of::<TextSummary<Off, Off>>(), 3 * word);
    assert_eq!(size_of::<TextSummary<On, Off>>(), 4 * word);
    assert_eq!(size_of::<TextSummary<Off, On>>(), 4 * word);
    assert_eq!(size_of::<TextSummary<On, On>>(), 5 * word);
    let base = size_of::<Chunk<Off, Off>>();
    assert_eq!(size_of::<Chunk<On, Off>>(), base + size_of::<u128>());
    assert_eq!(size_of::<Chunk<Off, On>>(), base + size_of::<u128>());
    assert_eq!(size_of::<Chunk<On, On>>(), base + 2 * size_of::<u128>());
}

/// Sparse and adjacent tracked bytes retain their positions across scan blocks.
#[test]
fn chunk_metric_bitmaps_match_mixed_blocks() {
    for prefix in 0..8 {
        let text = format!("{}{}\n\t\t\n", "a".repeat(prefix), "é😀x\n\t".repeat(10));
        let chunk = Chunk::<On, On>::new(text.as_bytes());
        for (byte, actual) in [(b'\n', chunk.newline_bitmap), (b'\t', chunk.tab_bitmap)] {
            let expected = text.bytes().enumerate().fold(0u128, |bits, (i, value)| {
                bits | (u128::from(value == byte) << i)
            });
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn byte_bitmaps_handle_all_byte_values() {
    for first in [0u8, 128] {
        let bytes: Vec<_> = (0..128).map(|index| first + index).collect();
        for len in 0..=bytes.len() {
            for needle in 0..=u8::MAX {
                let expected = bytes[..len]
                    .iter()
                    .enumerate()
                    .fold(0u128, |bits, (i, &byte)| {
                        bits | (u128::from(byte == needle) << i)
                    });
                assert_eq!(On::bitmap(&bytes[..len], needle), expected);
            }
        }
    }
}
