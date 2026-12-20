use sum_tree::Item;

use super::CHUNK_BYTES;

type Chunk = super::Chunk;

/// Bitmaps distinguish scalar starts from extra UTF-16 code units.
#[test]
fn chunk_bitmaps_index_unicode_scalars() {
    let chunk = Chunk::new("a😀é".as_bytes());
    assert_eq!(chunk.scalar_starts, (1 << 0) | (1 << 1) | (1 << 5));
    assert_eq!(chunk.utf16_units, (1 << 0) | (1 << 1) | (1 << 2) | (1 << 5));

    let end = Chunk::new(format!("{}😀", "a".repeat(124)).as_bytes());
    assert_eq!(end.summary(()).utf16, 126);
    assert_ne!(end.utf16_units & (1u128 << 125), 0);
}

/// UTF-8 starts and surrogate units are indexed across block and word boundaries.
#[test]
fn chunk_bitmaps_match_mixed_utf8_at_block_edges() {
    for suffix in [
        "😀é日\t",
        "\0\u{7f}\u{80}\u{7ff}\u{800}\u{d7ff}\u{e000}\u{ffff}\u{10000}\u{10ffff}",
    ] {
        for prefix in 0..=CHUNK_BYTES - suffix.len() {
            let text = format!("{}{suffix}", "a".repeat(prefix));
            let chunk = Chunk::new(text.as_bytes());
            let mut starts = 0u128;
            let mut units = 0u128;
            for (index, ch) in text.char_indices() {
                starts |= 1u128 << index;
                units |= 1u128 << index;
                if ch.len_utf16() == 2 {
                    units |= 1u128 << (index + 1);
                }
            }
            assert_eq!((chunk.scalar_starts, chunk.utf16_units), (starts, units));
        }
    }
}

/// Bitmap prefix counts agree with flat text at every scalar boundary.
#[test]
fn bitmap_prefixes_match_text() {
    let text = format!("{}😀é日", "a".repeat(119));
    let chunk = Chunk::new(text.as_bytes());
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
