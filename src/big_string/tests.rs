//! Tests for persistent text storage and edits.

use sum_tree::Item;

use super::metrics::On;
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
    assert!(tree.chunks().all(|chunk| !chunk.is_empty()
        && chunk.len() <= CHUNK_BYTES
        && std::str::from_utf8(chunk).is_ok()));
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

#[test]
fn equality_compares_overlapping_chunk_fragments() {
    let text = "a😀bé🚀z";
    let boundaries: Vec<_> = text
        .char_indices()
        .map(|(index, _)| index)
        .chain([text.len()])
        .collect();
    let build = |text: &str, split: usize| {
        BigString(SumTree::from_iter(
            [
                Chunk::new(&text.as_bytes()[..split]),
                Chunk::new(&text.as_bytes()[split..]),
            ],
            (),
        ))
    };
    for &left_split in &boundaries {
        for &right_split in &boundaries {
            let left = build(text, left_split);
            let right = build(text, right_split);
            assert_eq!(left, right);
            assert_eq!(right, left);
            for different in ["b😀bé🚀z", "a😀bé🚀x", "a😀cé🚀z"] {
                assert_ne!(left, build(different, right_split));
            }
        }
    }
    assert_eq!(BigString::default(), BigString::from_text(""));
}

#[test]
fn equality_handles_shared_and_edited_snapshots_for_all_policies() {
    fn check<N: Counter, T: Counter>() {
        let text = format!("{}😀{}", "a".repeat(300), "b".repeat(300));
        let original = super::BigString::<N, T>::from_text(&text);
        let snapshot = original.clone();
        let edited = original.replace(
            ByteOffset(300)..ByteOffset(304),
            &super::BigString::from_text("🚀"),
        );
        let expected = super::BigString::from_text(&text.replace('😀', "🚀"));
        assert_eq!(original, snapshot);
        assert_eq!(edited, expected);
        assert_eq!(expected, edited);
        assert_ne!(original, edited);
        assert_ne!(edited, original);
    }
    check::<Off, Off>();
    check::<Off, On>();
    check::<On, Off>();
    check::<On, On>();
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

#[test]
fn short_substrings_preserve_clipping_and_metrics() {
    fn check<N: Counter, T: Counter>() {
        let text = format!("{}😀é\n\t{}🚀end", "a".repeat(126), "b".repeat(130));
        let tree = super::BigString::<N, T>::from_text(&text);
        let mut positions = vec![
            0,
            1,
            125,
            126,
            127,
            128,
            129,
            130,
            131,
            132,
            133,
            134,
            135,
            250,
            260,
            text.len(),
        ];
        let mut seam = 0;
        for chunk in tree.chunks() {
            seam += chunk.len();
            positions.extend([seam.saturating_sub(1), seam]);
            if seam < text.len() {
                positions.push(seam + 1);
            }
        }
        positions.sort_unstable();
        positions.dedup();
        for &start in &positions {
            for &end in positions.iter().filter(|&&end| end >= start) {
                let mut first = start;
                let mut last = end;
                while !text.is_char_boundary(first) {
                    first += 1;
                }
                while !text.is_char_boundary(last) {
                    last -= 1;
                }
                let expected = &text[first..last.max(first)];
                let slice = tree.substring(ByteOffset(start)..ByteOffset(end));
                assert_eq!(
                    slice.chunks().flatten().copied().collect::<Vec<_>>(),
                    expected.as_bytes()
                );
                assert_eq!(
                    slice.summary(),
                    super::BigString::<N, T>::from_text(expected).summary()
                );
            }
        }
        let full = tree.substring(ByteOffset(0)..ByteOffset(text.len()));
        assert_eq!(
            tree.chunks().next().unwrap().as_ptr(),
            full.chunks().next().unwrap().as_ptr()
        );
        let typed = tree
            .substring(super::coordinates::Utf16Offset(125)..super::coordinates::Utf16Offset(129));
        assert_eq!(
            typed.chunks().flatten().copied().collect::<Vec<_>>(),
            "a😀é".as_bytes()
        );
    }
    check::<Off, Off>();
    check::<Off, On>();
    check::<On, Off>();
    check::<On, On>();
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
    assert_matches(&text.insert(ByteOffset(2), &empty), "ab");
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

/// A local replacement preserves snapshots and shares untouched subtrees.
#[test]
fn local_replacement_shares_interior_storage() {
    let text = BigString::from_text(&"a".repeat(CHUNK_BYTES * 240));
    let snapshot = text.clone();
    let edited = text.replace(ByteOffset(65)..ByteOffset(66), &BigString::from_text("x"));
    let mut expected = "a".repeat(CHUNK_BYTES * 240);
    expected.replace_range(65..66, "x");
    assert_matches(&edited, &expected);
    assert_eq!(text, snapshot);
    assert_eq!(
        text.chunks().nth(100).unwrap().as_ptr(),
        edited.chunks().nth(100).unwrap().as_ptr()
    );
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

/// Character-interior ranges match Zed's inward slice and outward edit clipping.
#[test]
fn interior_byte_ranges_preserve_valid_utf8() {
    type Tracked = super::BigString<On, On>;
    for text in [
        "a😀bé".to_owned(),
        format!("{}😀\n\té{}", "a".repeat(126), "b".repeat(130)),
    ] {
        let tree = Tracked::from_text(&text);
        let replacement = Tracked::from_text("X😀\n");
        let mut positions: Vec<_> = (0..=text.len().min(9)).collect();
        if text.len() > 130 {
            positions.extend(124..=135);
            positions.push(text.len());
        }
        for &start in &positions {
            for &end in positions.iter().filter(|&&end| end >= start) {
                let floor = |mut p: usize| {
                    while !text.is_char_boundary(p) {
                        p -= 1;
                    }
                    p
                };
                let ceil = |mut p: usize| {
                    while !text.is_char_boundary(p) {
                        p += 1;
                    }
                    p
                };
                let slice_start = ceil(start);
                let slice_end = floor(end).max(slice_start);
                let slice = tree.substring(ByteOffset(start)..ByteOffset(end));
                let edited = tree.replace(ByteOffset(start)..ByteOffset(end), &replacement);
                let expected = format!("{}X😀\n{}", &text[..floor(start)], &text[ceil(end)..]);
                for (result, expected) in [
                    (slice, &text[slice_start..slice_end]),
                    (edited, expected.as_str()),
                ] {
                    assert_eq!(
                        result.chunks().flatten().copied().collect::<Vec<_>>(),
                        expected.as_bytes()
                    );
                    assert!(
                        result
                            .chunks()
                            .all(|chunk| std::str::from_utf8(chunk).is_ok())
                    );
                    assert_eq!(result.len_utf16(), expected.encode_utf16().count());
                    assert_eq!(result.len_chars(), expected.chars().count());
                    assert_eq!(
                        result.newline_count(),
                        expected.bytes().filter(|&b| b == b'\n').count()
                    );
                    assert_eq!(
                        result.tab_count(),
                        expected.bytes().filter(|&b| b == b'\t').count()
                    );
                }
            }
        }
        assert_eq!(
            tree.chunks().flatten().copied().collect::<Vec<_>>(),
            text.as_bytes()
        );
    }
}
