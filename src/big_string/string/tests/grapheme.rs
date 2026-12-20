use unicode_segmentation::UnicodeSegmentation;

use super::super::super::{
    coordinates::ByteOffset,
    metrics::{Off, On},
};
use super::super::BigString;

/// Compares chunked grapheme boundaries with segmentation of the complete text.
#[test]
fn grapheme_boundaries_match_flat_segmentation() {
    for text in [
        String::new(),
        "a\u{0301}b".into(),
        "🇺🇸🇨🇦".into(),
        "👩‍👩‍👧‍👦Z".into(),
        "\r\n\r\na".into(),
        format!("{}a\u{0301}{}", "x".repeat(127), "b".repeat(130)),
        format!("{}a{}z", "x".repeat(127), "\u{0301}".repeat(130)),
        format!("{}{}z", "x".repeat(125), "🇺".repeat(100)),
        format!("{}👩‍👩‍👧‍👦z", "x".repeat(125)),
    ] {
        assert_boundaries(&text);
    }
}

/// Verifies exact grapheme conversions and metadata rebuilt after an edit.
#[test]
fn exact_grapheme_conversions_and_edits() {
    type GraphemeText = BigString<On, On>;
    let text = GraphemeText::from_text("a\u{0301}😀");
    assert!(text.is_grapheme_boundary(0));
    assert!(text.is_grapheme_boundary(3));
    assert!(!text.is_grapheme_boundary(1));
    assert_eq!(text.grapheme_boundary_after(0), Some(3));
    assert_eq!(text.grapheme_boundary_before(3), Some(0));
    assert_eq!(text.grapheme_boundary_after(3), Some(7));

    let snapshot = text.clone();
    let edited = text.replace(
        ByteOffset(1)..ByteOffset(1),
        &GraphemeText::from_text("\u{0327}"),
    );
    assert!(snapshot.is_grapheme_boundary(3));
    assert!(!edited.is_grapheme_boundary(3));
    assert_boundaries("a\u{0301}\u{0327}😀");
}

/// Checks scalar positions and every byte offset against the flat grapheme oracle.
fn assert_boundaries(text: &str) {
    type GraphemeText = BigString<Off, Off>;
    let tree = GraphemeText::from_text(text);
    let boundaries: Vec<_> = text
        .grapheme_indices(true)
        .map(|(byte, _)| byte)
        .chain(std::iter::once(text.len()))
        .collect();

    for scalar in text
        .char_indices()
        .map(|(byte, _)| byte)
        .chain(std::iter::once(text.len()))
    {
        assert_eq!(
            tree.is_grapheme_boundary(scalar),
            boundaries.contains(&scalar)
        );
        assert_eq!(
            tree.grapheme_boundary_before(scalar),
            boundaries.iter().copied().rev().find(|&byte| byte < scalar)
        );
        assert_eq!(
            tree.grapheme_boundary_after(scalar),
            boundaries.iter().copied().find(|&byte| byte > scalar)
        );
    }

    for byte in 0..=text.len() {
        let floor = boundaries
            .iter()
            .copied()
            .rev()
            .find(|&b| b <= byte)
            .unwrap();
        let ceil = boundaries.iter().copied().find(|&b| b >= byte).unwrap();
        assert_eq!(
            tree.floor_grapheme_boundary(ByteOffset(byte)),
            ByteOffset(floor),
            "floor at byte {byte} in {text:?}"
        );
        assert_eq!(
            tree.ceil_grapheme_boundary(ByteOffset(byte)),
            ByteOffset(ceil),
            "ceil at byte {byte} in {text:?}"
        );
    }
}
