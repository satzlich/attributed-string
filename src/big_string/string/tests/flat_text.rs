//! Flat-string reference helpers and boundary tests for persistent text.

use super::super::super::coordinates::{ByteOffset, Utf8Offset, Utf16Offset, Utf32Offset};

type BigString = super::super::BigString;

/// Text lengths in bytes, UTF-16 code units, and Unicode scalar values.
#[derive(Debug, PartialEq, Eq)]
struct Counts {
    /// Number of UTF-8 bytes.
    bytes: usize,
    /// Number of UTF-16 code units.
    utf16: usize,
    /// Number of Unicode scalar values.
    scalars: usize,
}

/// Computes text lengths using standard string iterators.
fn counts(text: &str) -> Counts {
    Counts {
        bytes: text.len(),
        utf16: text.encode_utf16().count(),
        scalars: text.chars().count(),
    }
}

/// Counts the prefix ending at a validated UTF-8 byte boundary.
fn byte_prefix_counts(text: &str, offset: usize) -> Option<Counts> {
    text.get(..offset).map(counts)
}

/// Converts a UTF-16 offset to a byte offset without splitting a scalar.
fn utf16_to_byte(text: &str, offset: usize) -> Option<usize> {
    let mut utf16 = 0;
    for (byte, ch) in text.char_indices() {
        if utf16 == offset {
            return Some(byte);
        }
        utf16 += ch.len_utf16();
        if utf16 > offset {
            return None;
        }
    }
    if offset == utf16 {
        Some(text.len())
    } else {
        None
    }
}

/// Converts a Unicode scalar offset to a byte offset.
fn scalar_to_byte(text: &str, offset: usize) -> Option<usize> {
    if offset == text.chars().count() {
        return Some(text.len());
    }
    text.char_indices().nth(offset).map(|(byte, _)| byte)
}

/// Builds deterministic text samples covering common Unicode boundaries.
fn corpus() -> Vec<String> {
    vec![
        String::new(),
        "plain ASCII".into(),
        "aé日".into(),
        "a😀é".into(),
        "e\u{301}".into(),
        "first\r\nsecond\rthird\n".into(),
        format!("{}😀e\u{301}\r\n{}", "a".repeat(4095), "é".repeat(64)),
    ]
}

/// Checks representative byte, UTF-16, and scalar counts.
#[test]
fn counts_bytes_utf16_and_scalars() {
    assert_eq!(
        counts("a😀é"),
        Counts {
            bytes: 7,
            utf16: 4,
            scalars: 3,
        }
    );
    assert_eq!(counts("").bytes, 0);
    assert_eq!(counts("e\u{301}").scalars, 2);
}

/// Checks valid offset round trips and rejects invalid byte positions.
#[test]
fn byte_and_utf16_offsets_round_trip_at_scalar_boundaries() {
    for text in corpus() {
        for byte in 0..=text.len() {
            if text.is_char_boundary(byte) {
                let prefix = byte_prefix_counts(&text, byte).unwrap();
                assert_eq!(prefix.bytes, byte);
                assert_eq!(utf16_to_byte(&text, prefix.utf16), Some(byte));
                assert_eq!(scalar_to_byte(&text, prefix.scalars), Some(byte));
            } else {
                assert_eq!(byte_prefix_counts(&text, byte), None);
            }
        }
        assert_eq!(byte_prefix_counts(&text, text.len() + 1), None);
        assert_eq!(utf16_to_byte(&text, counts(&text).utf16 + 1), None);
        assert_eq!(scalar_to_byte(&text, counts(&text).scalars + 1), None);
    }
}

/// The flat exact-boundary oracle does not map a surrogate-pair interior.
#[test]
fn flat_oracle_requires_scalar_boundaries() {
    assert_eq!(utf16_to_byte("a😀é", 2), None);
    assert_eq!(utf16_to_byte("a😀é", 3), Some(5));
}

/// Checks chunked text and root summaries against the flat-string oracle.
#[test]
fn chunked_text_matches_flat_oracle() {
    let mut samples = corpus();
    for scalar in ['é', '日', '😀'] {
        for padding in 125..=128 {
            samples.push(format!("{}{scalar}end", "a".repeat(padding)));
        }
    }
    samples.push("é😀\n".repeat(12_000));

    for text in samples {
        let tree = BigString::from_text(&text);
        let chunks: Vec<_> = tree.chunks().collect();
        let expected = counts(&text);
        let summary = tree.summary();

        assert_eq!(chunks.concat(), text.as_bytes());
        assert!(
            chunks
                .iter()
                .all(|chunk| !chunk.is_empty() && chunk.len() <= 128)
        );
        assert_eq!(summary.bytes, expected.bytes);
        assert_eq!(summary.utf16, expected.utf16);
        assert_eq!(summary.scalars, expected.scalars);
        assert_eq!(tree.clone(), tree);
    }
}

/// Checks every coordinate pair and interior encoded position against flat text.
#[test]
fn typed_conversions_match_flat_boundaries() {
    let mut samples = corpus();
    for padding in 125..=128 {
        samples.push(format!("{}😀é日😀end", "a".repeat(padding)));
    }
    let mut cases: Vec<_> = samples
        .into_iter()
        .map(|text| {
            let tree = BigString::from_text(&text);
            (text, tree)
        })
        .collect();
    let text = BigString::from_text(&format!("{}é日😀end", "a".repeat(127)));
    let insertion = text.normalize_point(Utf16Offset(127));
    let edited = text.insert(insertion, &BigString::from_text("😀"));
    cases.push((format!("{}😀é日😀end", "a".repeat(127)), edited));

    for (text, tree) in cases {
        let mut utf16 = 0;
        let mut scalars = 0;

        macro_rules! check_destinations {
            ($source:expr, $byte:expr, $utf16:expr, $scalars:expr) => {{
                assert_eq!(
                    tree.convert_offset::<_, ByteOffset>($source),
                    ByteOffset($byte)
                );
                assert_eq!(
                    tree.convert_offset::<_, Utf8Offset>($source),
                    Utf8Offset($byte)
                );
                assert_eq!(
                    tree.convert_offset::<_, Utf16Offset>($source),
                    Utf16Offset($utf16)
                );
                assert_eq!(
                    tree.convert_offset::<_, Utf32Offset>($source),
                    Utf32Offset($scalars)
                );
            }};
        }

        for (byte, ch) in text.char_indices() {
            check_destinations!(ByteOffset(byte), byte, utf16, scalars);
            check_destinations!(Utf8Offset(byte), byte, utf16, scalars);
            check_destinations!(Utf16Offset(utf16), byte, utf16, scalars);
            check_destinations!(Utf32Offset(scalars), byte, utf16, scalars);
            for interior in byte + 1..byte + ch.len_utf8() {
                assert_eq!(
                    tree.convert_offset::<_, Utf8Offset>(ByteOffset(interior)),
                    Utf8Offset(interior)
                );
                assert_eq!(
                    tree.convert_offset::<_, Utf16Offset>(ByteOffset(interior)),
                    Utf16Offset(utf16)
                );
                assert_eq!(
                    tree.convert_offset::<_, Utf32Offset>(Utf8Offset(interior)),
                    Utf32Offset(scalars)
                );
            }
            if ch.len_utf16() == 2 {
                assert_eq!(
                    tree.convert_offset::<_, ByteOffset>(Utf16Offset(utf16 + 1)),
                    ByteOffset(byte)
                );
                assert_eq!(
                    tree.convert_offset::<_, Utf16Offset>(Utf16Offset(utf16 + 1)),
                    Utf16Offset(utf16 + 1)
                );
            }
            utf16 += ch.len_utf16();
            scalars += 1;
        }
        let byte = text.len();
        check_destinations!(ByteOffset(byte), byte, utf16, scalars);
        check_destinations!(Utf8Offset(byte), byte, utf16, scalars);
        check_destinations!(Utf16Offset(utf16), byte, utf16, scalars);
        check_destinations!(Utf32Offset(scalars), byte, utf16, scalars);
    }
}

/// Checks typed ranges and edits, including empty ranges.
#[test]
fn typed_ranges_and_edits_validate_before_slicing() {
    let text = BigString::from_text("a😀é");
    let replacement = BigString::from_text("x");

    assert_eq!(
        text.convert_offset::<_, ByteOffset>(Utf32Offset(3)),
        ByteOffset(7)
    );
    assert_eq!(
        text.convert_offset::<_, Utf8Offset>(Utf32Offset(3)),
        Utf8Offset(7)
    );
    assert_eq!(
        text.convert_offset::<_, Utf16Offset>(Utf32Offset(3)),
        Utf16Offset(4)
    );
    assert_eq!(
        text.convert_offset::<_, Utf32Offset>(Utf32Offset(3)),
        Utf32Offset(3)
    );
    macro_rules! check_range {
        ($range:expr) => {{
            assert_eq!(
                text.convert_range::<_, ByteOffset>($range),
                ByteOffset(1)..ByteOffset(5)
            );
            assert_eq!(
                text.convert_range::<_, Utf8Offset>($range),
                Utf8Offset(1)..Utf8Offset(5)
            );
            assert_eq!(
                text.convert_range::<_, Utf16Offset>($range),
                Utf16Offset(1)..Utf16Offset(3)
            );
            assert_eq!(
                text.convert_range::<_, Utf32Offset>($range),
                Utf32Offset(1)..Utf32Offset(2)
            );
        }};
    }
    check_range!(ByteOffset(1)..ByteOffset(5));
    check_range!(Utf8Offset(1)..Utf8Offset(5));
    check_range!(Utf16Offset(1)..Utf16Offset(3));
    check_range!(Utf32Offset(1)..Utf32Offset(2));
    assert_eq!(
        text.convert_range::<_, Utf32Offset>(Utf8Offset(7)..Utf8Offset(7)),
        Utf32Offset(3)..Utf32Offset(3)
    );

    let query_range = text.normalize_query_range(Utf16Offset(1)..Utf16Offset(3));
    assert_eq!(
        text.substring(query_range)
            .chunks()
            .flatten()
            .copied()
            .collect::<Vec<_>>(),
        "😀".as_bytes()
    );
    let edit_range = text.normalize_edit_range(Utf32Offset(1)..Utf32Offset(2));
    assert_eq!(
        text.replace(edit_range, &replacement)
            .chunks()
            .flatten()
            .copied()
            .collect::<Vec<_>>(),
        "axé".as_bytes()
    );
    assert_eq!(
        text.chunks().flatten().copied().collect::<Vec<_>>(),
        "a😀é".as_bytes()
    );
}
