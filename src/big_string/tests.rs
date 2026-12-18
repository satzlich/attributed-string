//! Tests for persistent text storage and edits.

use sum_tree::Item;

use super::{
    coordinates::{Utf8Offset, Utf16Offset, Utf32Offset},
    metrics::On,
};
use super::{edit::result_length, *};

type BigString = super::BigString;
type Chunk = super::Chunk;

/// Checks text, aggregate lengths, and chunk bounds against a flat string.
fn assert_matches(tree: &BigString, text: &str) {
    assert_eq!(
        tree.chunks().flatten().copied().collect::<Vec<_>>(),
        text.as_bytes()
    );
    assert_eq!(
        tree.summary(),
        TextSummary {
            bytes: text.len(),
            utf16: text.encode_utf16().count(),
            scalars: text.chars().count(),
            newlines: (),
            tabs: (),
        }
    );
    assert!(
        tree.chunks()
            .all(|chunk| !chunk.is_empty() && chunk.len() <= CHUNK_BYTES)
    );
}

/// Identical text compares equal even when stored in different chunks.
#[test]
fn equality_ignores_chunk_boundaries() {
    let split = super::BigString::<Off>(SumTree::from_iter(
        [Chunk::new(b"a"), Chunk::new("😀é".as_bytes())],
        (),
    ));
    let combined = BigString::from_text("a😀é");
    assert_eq!(split, combined);
    assert_ne!(split, BigString::from_text("a😀x"));
    assert_ne!(split, BigString::from_text("a😀"));
}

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

/// Slicing and replacement agree with flat strings at chunk and scalar boundaries.
#[test]
fn slicing_and_replacement_match_flat_text() {
    let text = format!("{}😀é日{}🚀end", "a".repeat(126), "b".repeat(260));
    let tree = BigString::from_text(&text);
    let replacement = BigString::from_text("x😀");
    let mut positions = vec![0, 1, 125, 126, 130, 132, 135, text.len()];
    positions.extend(
        [127, 128, 255, 256, 383, 384]
            .into_iter()
            .filter(|&p| p < text.len() && text.is_char_boundary(p)),
    );
    positions.sort_unstable();
    positions.dedup();
    for &start in &positions {
        for &end in positions.iter().filter(|&&end| end >= start) {
            assert_matches(
                &tree.substring(ByteOffset(start)..ByteOffset(end)),
                &text[start..end],
            );
            let mut expected = text.clone();
            expected.replace_range(start..end, "x😀");
            assert_matches(
                &tree.replace(ByteOffset(start)..ByteOffset(end), &replacement),
                &expected,
            );
        }
    }
    assert_matches(&tree, &text);
}

/// Invalid ranges fail debug assertions, and overflow is always rejected.
#[test]
fn rejects_overflow() {
    assert_eq!(result_length(usize::MAX, 1, 1), usize::MAX);
    assert!(std::panic::catch_unwind(|| result_length(usize::MAX, 0, 1)).is_err());
}

#[test]
#[cfg(debug_assertions)]
fn asserts_invalid_ranges() {
    let tree = BigString::from_text("a😀é");
    let replacement = BigString::from_text("x");
    for (start, end) in [(2, 1), (0, 8)] {
        assert!(
            std::panic::catch_unwind(|| tree.substring(ByteOffset(start)..ByteOffset(end)))
                .is_err()
        );
        assert!(
            std::panic::catch_unwind(
                || tree.replace(ByteOffset(start)..ByteOffset(end), &replacement)
            )
            .is_err()
        );
    }
    assert_matches(&tree, "a😀é");
}

/// Repeated persistent edits retain content, counts and compact boundaries.
#[test]
fn repeated_edits_preserve_text_and_snapshots() {
    let mut expected = "a😀é".repeat(120);
    let mut tree = BigString::from_text(&expected);
    let snapshot = tree.clone();
    let original = expected.clone();
    let mut state = 17u64;
    for iteration in 0..400 {
        let mut boundaries: Vec<_> = expected.char_indices().map(|(i, _)| i).collect();
        boundaries.push(expected.len());
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let a = (state as usize) % boundaries.len();
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        let b = (state as usize) % boundaries.len();
        let (start, end) = (boundaries[a.min(b)], boundaries[a.max(b)]);
        let insert = ["", "x", "é", "😀", "a😀bc"][iteration % 5];
        tree = tree.replace(
            ByteOffset(start)..ByteOffset(end),
            &BigString::from_text(insert),
        );
        expected.replace_range(start..end, insert);
        assert_matches(&tree, &expected);
        let lengths: Vec<_> = tree.chunks().map(<[u8]>::len).collect();
        assert!(
            lengths
                .windows(2)
                .all(|pair| { pair[0] >= MIN_CHUNK_BYTES || pair[1] >= MIN_CHUNK_BYTES })
        );
    }
    assert_matches(&snapshot, &original);
}

/// Repeated edits at one seam do not accumulate tiny adjacent chunks.
#[test]
fn repeated_local_edits_keep_chunks_compact() {
    let mut expected = "a".repeat(256);
    let mut tree = BigString::from_text(&expected);
    let inserted = BigString::from_text("x");
    for _ in 0..300 {
        tree = tree.insert(ByteOffset(65), &inserted);
        expected.insert(65, 'x');
    }
    for _ in 0..150 {
        tree = tree.delete(ByteOffset(65)..ByteOffset(66));
        expected.remove(65);
    }
    assert_matches(&tree, &expected);
    let lengths: Vec<_> = tree.chunks().map(<[u8]>::len).collect();
    assert!(
        lengths
            .windows(2)
            .all(|pair| pair[0] >= MIN_CHUNK_BYTES || pair[1] >= MIN_CHUNK_BYTES)
    );
}

/// Insert, delete and concatenate use the same validated persistent splice.
#[test]
fn editing_conveniences_handle_empty_and_self_derived_inputs() {
    let text = BigString::from_text("a😀b");
    let empty = BigString::default();
    assert_matches(&text.insert(ByteOffset(1), &text), "aa😀b😀b");
    assert_matches(&text.delete(ByteOffset(1)..ByteOffset(5)), "ab");
    assert_matches(&text.concat(&text), "a😀ba😀b");
    assert_matches(&empty.concat(&text), "a😀b");
    assert_matches(&text.concat(&empty), "a😀b");
    assert_matches(
        &text.delete(ByteOffset(0)..ByteOffset(text.summary().bytes)),
        "",
    );
    assert_eq!(text.insert(ByteOffset(2), &empty), text);
}

/// Seam repair merges short chunks and redistributes oversized pairs.
#[test]
fn concatenation_repairs_underfilled_seams() {
    let short = BigString::from_text(&"a".repeat(20));
    let medium = BigString::from_text(&"b".repeat(70));
    let full = BigString::from_text(&"😀".repeat(32));

    let merged = short.concat(&medium);
    assert_matches(&merged, &format!("{}{}", "a".repeat(20), "b".repeat(70)));
    assert_eq!(merged.chunks().count(), 1);

    for result in [short.concat(&full), full.concat(&short)] {
        let lengths: Vec<_> = result.chunks().map(<[u8]>::len).collect();
        assert_eq!(lengths.len(), 2);
        assert!(
            lengths
                .iter()
                .all(|&len| (MIN_CHUNK_BYTES..=CHUNK_BYTES).contains(&len))
        );
        assert_eq!(result.summary().bytes, 148);
    }
}

/// A large interior slice shares untouched leaf storage with its source.
#[test]
fn substring_shares_interior_storage() {
    let text = BigString::from_text(&"a".repeat(CHUNK_BYTES * 240));
    let slice = text.substring(ByteOffset(CHUNK_BYTES * 20)..ByteOffset(CHUNK_BYTES * 220));
    let source = text.chunks().nth(100).unwrap().as_ptr();
    let shared = slice.chunks().nth(80).unwrap().as_ptr();
    assert_eq!(source, shared);
}

/// Persistent self-concatenation rejects overflow without changing its inputs.
#[test]
fn concatenation_rejects_logical_length_overflow() {
    assert_eq!(result_length(1, 0, usize::MAX - 1), usize::MAX);
    assert!(std::panic::catch_unwind(|| result_length(1, 0, usize::MAX)).is_err());
    let text = BigString::from_text("x");
    let snapshot = text.clone();
    assert_matches(&text.concat(&BigString::from_text("y")), "xy");
    assert_matches(&text, "x");
    assert_eq!(text, snapshot);
}

fn assert_lossy_matches(tree: &super::BigString<On, On>, bytes: &[u8]) {
    let decoded = String::from_utf8_lossy(bytes);
    assert_eq!(tree.chunks().flatten().copied().collect::<Vec<_>>(), bytes);
    assert_eq!(tree.summary().bytes, bytes.len());
    assert_eq!(tree.summary().scalars, decoded.chars().count());
    assert_eq!(tree.summary().utf16, decoded.encode_utf16().count());
    assert_eq!(
        tree.newline_count(),
        bytes.iter().filter(|&&b| b == b'\n').count()
    );
    assert_eq!(
        tree.tab_count(),
        bytes.iter().filter(|&&b| b == b'\t').count()
    );

    let mut units = Vec::new();
    let mut offset = 0;
    for chunk in bytes.utf8_chunks() {
        for ch in chunk.valid().chars() {
            let end = offset + ch.len_utf8();
            units.push((offset, end, ch.len_utf16()));
            offset = end;
        }
        if !chunk.invalid().is_empty() {
            let end = offset + chunk.invalid().len();
            units.push((offset, end, 1));
            offset = end;
        }
    }

    let mut utf16 = 0;
    for (scalar, &(start, end, width)) in units.iter().enumerate() {
        for byte in start..end {
            assert_eq!(
                tree.convert_offset::<_, Utf8Offset>(ByteOffset(byte)),
                Utf8Offset(byte)
            );
            assert_eq!(
                tree.convert_offset::<_, Utf16Offset>(ByteOffset(byte)),
                Utf16Offset(utf16)
            );
            assert_eq!(
                tree.convert_offset::<_, Utf32Offset>(ByteOffset(byte)),
                Utf32Offset(scalar)
            );
        }
        for i in 0..width {
            assert_eq!(
                tree.convert_offset::<_, ByteOffset>(Utf16Offset(utf16 + i)),
                ByteOffset(start)
            );
            assert_eq!(
                tree.convert_offset::<_, Utf32Offset>(Utf16Offset(utf16 + i)),
                Utf32Offset(scalar)
            );
        }
        assert_eq!(
            tree.convert_offset::<_, ByteOffset>(Utf32Offset(scalar)),
            ByteOffset(start)
        );
        utf16 += width;
    }
    assert_eq!(
        tree.convert_offset::<_, ByteOffset>(Utf16Offset(utf16)),
        ByteOffset(bytes.len())
    );
    assert_eq!(
        tree.convert_offset::<_, ByteOffset>(Utf32Offset(units.len())),
        ByteOffset(bytes.len())
    );
}

#[test]
fn corrupt_bytes_and_full_chunk_seams_use_lossy_utf8() {
    type Tracked = super::BigString<On, On>;
    let mut left = vec![b'a'; 126];
    left.extend_from_slice(&[0xf0, 0x9f]);
    let mut right = vec![0x98, 0x80];
    right.extend_from_slice(&[b'b'; 126]);
    let a = Tracked::from_bytes(&left);
    let b = Tracked::from_bytes(&right);
    let mut joined = left.clone();
    joined.extend_from_slice(&right);
    assert_lossy_matches(&a, &left);
    assert_lossy_matches(&b, &right);
    assert_lossy_matches(&a.concat(&b), &joined);

    let mut fragmented = vec![b'x'; 127];
    fragmented.extend_from_slice(&[0x9f, 0x98, 0x80]);
    fragmented.extend_from_slice(&[b'y'; 70]);
    let tail =
        Tracked::from_bytes(&fragmented).substring(ByteOffset(127)..ByteOffset(fragmented.len()));
    let mut healed = vec![0xf0];
    healed.extend_from_slice(&fragmented[127..]);
    assert_lossy_matches(&Tracked::from_bytes(&[0xf0]).concat(&tail), &healed);

    for bytes in [
        &[0xe2, 0x82, b'X', 0x80, 0xf0, 0x9f][..],
        &[0xf0, 0x80, 0x80, 0x80, b'\n', b'\t'][..],
        &[0xed, 0xa0, 0x80, 0xc2][..],
    ] {
        assert_lossy_matches(&Tracked::from_bytes(bytes), bytes);
    }
}

#[test]
fn byte_edits_and_slices_match_lossy_oracle() {
    type Tracked = super::BigString<On, On>;
    let mut bytes = "a😀é\n\t".repeat(120).into_bytes();
    let mut tree = Tracked::from_bytes(&bytes);
    let snapshot = tree.clone();
    let original = bytes.clone();
    let mut state = 0x9e37_79b9_u64;
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as usize
    };
    for _ in 0..200 {
        let start = next() % (bytes.len() + 1);
        let end = (start + next() % 25).min(bytes.len());
        let input = [0xf0, 0x9f, 0x98, 0x80, 0xe2, 0x82, b'x', b'\n', b'\t'];
        let replacement: Vec<_> = (0..next() % 12)
            .map(|_| input[next() % input.len()])
            .collect();
        let slice = tree.substring(ByteOffset(start)..ByteOffset(end));
        assert_lossy_matches(&slice, &bytes[start..end]);
        tree = tree.replace(
            ByteOffset(start)..ByteOffset(end),
            &Tracked::from_bytes(&replacement),
        );
        bytes.splice(start..end, replacement);
        assert_lossy_matches(&tree, &bytes);
        let end = bytes.len();
        let start = next() % (end + 1);
        assert_eq!(
            tree.newline_count_in(ByteOffset(start)..ByteOffset(end)),
            bytes[start..end].iter().filter(|&&b| b == b'\n').count()
        );
        assert_eq!(
            tree.tab_count_in(ByteOffset(start)..ByteOffset(end)),
            bytes[start..end].iter().filter(|&&b| b == b'\t').count()
        );
    }
    assert_lossy_matches(&snapshot, &original);
}
