//! Flat-string reference helpers and boundary tests for future text storage.

use crate::big_string::BigString;

/// Describes why an offset cannot be mapped to a scalar boundary.
#[derive(Debug, PartialEq, Eq)]
enum OffsetError {
    /// The offset exceeds the text length in its coordinate unit.
    OutOfBounds,
    /// The offset falls inside an encoded scalar.
    NotScalarBoundary,
}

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
fn byte_prefix_counts(text: &str, offset: usize) -> Result<Counts, OffsetError> {
    if offset > text.len() {
        return Err(OffsetError::OutOfBounds);
    }
    let prefix = text.get(..offset).ok_or(OffsetError::NotScalarBoundary)?;
    Ok(counts(prefix))
}

/// Converts a UTF-16 offset to a byte offset without splitting a scalar.
fn utf16_to_byte(text: &str, offset: usize) -> Result<usize, OffsetError> {
    let mut utf16 = 0;
    for (byte, ch) in text.char_indices() {
        if utf16 == offset {
            return Ok(byte);
        }
        utf16 += ch.len_utf16();
        if utf16 > offset {
            return Err(OffsetError::NotScalarBoundary);
        }
    }
    if offset == utf16 {
        Ok(text.len())
    } else {
        Err(OffsetError::OutOfBounds)
    }
}

/// Converts a Unicode scalar offset to a byte offset.
fn scalar_to_byte(text: &str, offset: usize) -> Result<usize, OffsetError> {
    if offset == text.chars().count() {
        return Ok(text.len());
    }
    text.char_indices()
        .nth(offset)
        .map(|(byte, _)| byte)
        .ok_or(OffsetError::OutOfBounds)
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
                assert_eq!(utf16_to_byte(&text, prefix.utf16), Ok(byte));
                assert_eq!(scalar_to_byte(&text, prefix.scalars), Ok(byte));
            } else {
                assert_eq!(
                    byte_prefix_counts(&text, byte),
                    Err(OffsetError::NotScalarBoundary)
                );
            }
        }
        assert_eq!(
            byte_prefix_counts(&text, text.len() + 1),
            Err(OffsetError::OutOfBounds)
        );
        assert_eq!(
            utf16_to_byte(&text, counts(&text).utf16 + 1),
            Err(OffsetError::OutOfBounds)
        );
        assert_eq!(
            scalar_to_byte(&text, counts(&text).scalars + 1),
            Err(OffsetError::OutOfBounds)
        );
    }
}

/// Ensures a UTF-16 offset inside a surrogate pair is rejected.
#[test]
fn rejects_offset_inside_surrogate_pair() {
    assert_eq!(
        utf16_to_byte("a😀é", 2),
        Err(OffsetError::NotScalarBoundary)
    );
    assert_eq!(utf16_to_byte("a😀é", 3), Ok(5));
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

        assert_eq!(chunks.concat(), text);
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
