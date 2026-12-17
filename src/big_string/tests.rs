//! Tests for persistent text storage and edits.

use std::ops::Range;
use sum_tree::Item;

use super::{edit::result_length, *};

type BigString = super::BigString;
type Chunk = super::Chunk;

/// Checks text, aggregate lengths, and chunk bounds against a flat string.
fn assert_matches(tree: &BigString, text: &str) {
    assert_eq!(tree.chunks().collect::<String>(), text);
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
    let split = super::BigString::<Off>(
        SumTree::from_iter([Chunk::new("a"), Chunk::new("😀é")], ()),
        PhantomData,
    );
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
                &tree.substring(ByteOffset(start)..ByteOffset(end)).unwrap(),
                &text[start..end],
            );
            let mut expected = text.clone();
            expected.replace_range(start..end, "x😀");
            assert_matches(
                &tree
                    .replace(ByteOffset(start)..ByteOffset(end), &replacement)
                    .unwrap(),
                &expected,
            );
        }
    }
    assert_matches(&tree, &text);
}

/// Invalid byte ranges are rejected without changing the source snapshot.
#[test]
fn rejects_invalid_ranges() {
    let tree = BigString::from_text("a😀é");
    let replacement = BigString::from_text("x");
    for (range, error) in [
        (
            Range {
                start: ByteOffset(2),
                end: ByteOffset(1),
            },
            TextError::InvalidRange,
        ),
        (ByteOffset(0)..ByteOffset(8), TextError::OutOfBounds),
        (ByteOffset(2)..ByteOffset(2), TextError::NotScalarBoundary),
        (ByteOffset(0)..ByteOffset(3), TextError::NotScalarBoundary),
    ] {
        assert_eq!(tree.substring(range.clone()).unwrap_err(), error);
        assert_eq!(tree.replace(range, &replacement).unwrap_err(), error);
    }
    assert_matches(&tree, "a😀é");
    assert_eq!(
        result_length(usize::MAX, 0, 1),
        Err(TextError::LengthOverflow)
    );
    assert_eq!(result_length(usize::MAX, 1, 1), Ok(usize::MAX));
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
        tree = tree
            .replace(
                ByteOffset(start)..ByteOffset(end),
                &BigString::from_text(insert),
            )
            .unwrap();
        expected.replace_range(start..end, insert);
        assert_matches(&tree, &expected);
        let lengths: Vec<_> = tree.chunks().map(str::len).collect();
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
        tree = tree.insert(ByteOffset(65), &inserted).unwrap();
        expected.insert(65, 'x');
    }
    for _ in 0..150 {
        tree = tree.delete(ByteOffset(65)..ByteOffset(66)).unwrap();
        expected.remove(65);
    }
    assert_matches(&tree, &expected);
    let lengths: Vec<_> = tree.chunks().map(str::len).collect();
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
    assert_matches(&text.insert(ByteOffset(1), &text).unwrap(), "aa😀b😀b");
    assert_matches(&text.delete(ByteOffset(1)..ByteOffset(5)).unwrap(), "ab");
    assert_matches(&text.concat(&text).unwrap(), "a😀ba😀b");
    assert_matches(&empty.concat(&text).unwrap(), "a😀b");
    assert_matches(&text.concat(&empty).unwrap(), "a😀b");
    assert_matches(
        &text
            .delete(ByteOffset(0)..ByteOffset(text.summary().bytes))
            .unwrap(),
        "",
    );
    assert_eq!(
        text.insert(ByteOffset(2), &empty).unwrap_err(),
        TextError::NotScalarBoundary
    );
}

/// Seam repair merges short chunks and redistributes oversized pairs.
#[test]
fn concatenation_repairs_underfilled_seams() {
    let short = BigString::from_text(&"a".repeat(20));
    let medium = BigString::from_text(&"b".repeat(70));
    let full = BigString::from_text(&"😀".repeat(32));

    let merged = short.concat(&medium).unwrap();
    assert_matches(&merged, &format!("{}{}", "a".repeat(20), "b".repeat(70)));
    assert_eq!(merged.chunks().count(), 1);

    for result in [short.concat(&full).unwrap(), full.concat(&short).unwrap()] {
        let lengths: Vec<_> = result.chunks().map(str::len).collect();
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
    let slice = text
        .substring(ByteOffset(CHUNK_BYTES * 20)..ByteOffset(CHUNK_BYTES * 220))
        .unwrap();
    let source = text.chunks().nth(100).unwrap().as_ptr();
    let shared = slice.chunks().nth(80).unwrap().as_ptr();
    assert_eq!(source, shared);
}

/// Persistent self-concatenation rejects overflow without changing its inputs.
#[test]
fn concatenation_rejects_logical_length_overflow() {
    let mut text = BigString::from_text("x");
    for _ in 1..usize::BITS {
        text = text.concat(&text).unwrap();
    }
    let length = text.summary().bytes;
    assert_eq!(length, 1usize << (usize::BITS - 1));
    assert_eq!(text.concat(&text).unwrap_err(), TextError::LengthOverflow);
    assert_eq!(text.summary().bytes, length);
}
