//! Tests for statically selected newline and tab metrics.

use std::{mem::size_of, ops::Range};

use super::{
    BigString, Chunk, TextError, TextSummary,
    coordinates::{ByteOffset, TextOffset, Utf16Offset, Utf32Offset},
    metrics::{Counter, Off, On},
};

type Basic = BigString;
type Lines = BigString<Off, On, Off>;
type Tabs = BigString<Off, Off, On>;
type Both = BigString<Off, On, On>;

/// Checks totals and byte-range counts against a flat-string oracle.
fn assert_counts(tree: &Both, text: &str) {
    let count = |slice: &str, byte| slice.bytes().filter(|&value| value == byte).count();
    assert_eq!(tree.newline_count(), count(text, b'\n'));
    assert_eq!(tree.tab_count(), count(text, b'\t'));
    for chunk in tree.0.iter() {
        let mut newlines = 0u128;
        let mut tabs = 0u128;
        for (index, byte) in chunk.text.bytes().enumerate() {
            if byte == b'\n' {
                newlines |= 1u128 << index;
            } else if byte == b'\t' {
                tabs |= 1u128 << index;
            }
        }
        assert_eq!(chunk.newline_bitmap, newlines);
        assert_eq!(chunk.tab_bitmap, tabs);
    }

    let mut positions = vec![0, text.len()];
    positions.extend(
        [1, 63, 64, 125, 126, 127, 128, 129, 255, 256]
            .into_iter()
            .filter(|&offset| offset <= text.len() && text.is_char_boundary(offset)),
    );
    positions.sort_unstable();
    positions.dedup();
    for &start in &positions {
        for &end in positions.iter().filter(|&&end| end >= start) {
            assert_eq!(
                tree.newline_count_in(ByteOffset(start)..ByteOffset(end)),
                Ok(count(&text[start..end], b'\n'))
            );
            assert_eq!(
                tree.tab_count_in(ByteOffset(start)..ByteOffset(end)),
                Ok(count(&text[start..end], b'\t'))
            );
        }
    }
}

/// All eight configurations exist, and the non-grapheme ones can be constructed.
#[test]
fn policies_and_enabled_methods_are_available() {
    let _: Option<BigString<On, Off, Off>> = None;
    let _: Option<BigString<On, Off, On>> = None;
    let _: Option<BigString<On, On, Off>> = None;
    let _: Option<BigString<On, On, On>> = None;
    let _ = Basic::from_text("");
    let _ = Both::from_text("");
    let lines = Lines::from_text("\r\n\t\n");
    let tabs = Tabs::from_text("\r\n\t\t");
    assert_eq!(lines.newline_count(), 2);
    assert_eq!(tabs.tab_count(), 2);
    assert_eq!(
        lines.newline_count_in(Utf32Offset(1)..Utf32Offset(4)),
        Ok(2)
    );
    assert_eq!(tabs.tab_count_in(Utf16Offset(0)..Utf16Offset(4)), Ok(2));
}

/// Single-metric policies retain their selected count after persistent edits.
#[test]
fn single_metric_policies_preserve_counts_after_edits() {
    let lines = Lines::from_text("a\r\n😀");
    let inserted = lines
        .insert(Utf32Offset(1), &Lines::from_text("\n\t"))
        .unwrap();
    assert_eq!(lines.newline_count(), 1);
    assert_eq!(inserted.newline_count(), 2);
    assert_eq!(
        inserted.newline_count_in(Utf32Offset(1)..Utf32Offset(5)),
        Ok(2)
    );

    let tabs = Tabs::from_text("a\t😀\t");
    let edited = tabs.delete(Utf16Offset(1)..Utf16Offset(2)).unwrap();
    assert_eq!(tabs.tab_count(), 2);
    assert_eq!(edited.tab_count(), 1);
    assert_eq!(edited.tab_count_in(ByteOffset(1)..ByteOffset(6)), Ok(1));
}

/// Disabled metric methods and unfinished grapheme constructors are unavailable.
#[test]
fn disabled_capabilities_are_not_implemented() {
    struct Unavailable;
    trait NoNewline {
        fn newline_count(&self) -> Unavailable {
            Unavailable
        }
        fn newline_count_in<O: TextOffset>(&self, _: Range<O>) -> Unavailable {
            Unavailable
        }
    }
    impl<T> NoNewline for T {}
    trait NoTab {
        fn tab_count(&self) -> Unavailable {
            Unavailable
        }
        fn tab_count_in<O: TextOffset>(&self, _: Range<O>) -> Unavailable {
            Unavailable
        }
    }
    impl<T> NoTab for T {}
    trait NoConstructor {
        fn from_text(_: &str) -> Unavailable {
            Unavailable
        }
    }
    impl<G, N: Counter, T: Counter> NoConstructor for BigString<G, N, T> {}
    let _: Unavailable = Basic::from_text("").newline_count();
    let _: Unavailable = Tabs::from_text("").newline_count();
    let _: Unavailable = Basic::from_text("").newline_count_in(ByteOffset(0)..ByteOffset(0));
    let _: Unavailable = Tabs::from_text("").newline_count_in(ByteOffset(0)..ByteOffset(0));
    let _: Unavailable = Basic::from_text("").tab_count();
    let _: Unavailable = Lines::from_text("").tab_count();
    let _: Unavailable = Basic::from_text("").tab_count_in(ByteOffset(0)..ByteOffset(0));
    let _: Unavailable = Lines::from_text("").tab_count_in(ByteOffset(0)..ByteOffset(0));
    let _: Unavailable = BigString::<On, Off, Off>::from_text("");
    let _: Unavailable = BigString::<On, Off, On>::from_text("");
    let _: Unavailable = BigString::<On, On, Off>::from_text("");
    let _: Unavailable = BigString::<On, On, On>::from_text("");
    macro_rules! assert_not_impl {
        ($ty:ty, $capability:path) => {{
            trait AmbiguousIfImplemented<A> {
                fn check() {}
            }
            impl<T: ?Sized> AmbiguousIfImplemented<()> for T {}
            impl<T: ?Sized + $capability> AmbiguousIfImplemented<u8> for T {}
            let _ = <$ty as AmbiguousIfImplemented<_>>::check;
        }};
    }
    assert_not_impl!(BigString<On, Off, Off>, Default);
    assert_not_impl!(BigString<On, Off, On>, Default);
    assert_not_impl!(BigString<On, On, Off>, Default);
    assert_not_impl!(BigString<On, On, On>, Default);
}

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

/// Bitmaps use byte positions, including the final bit of a full chunk.
#[test]
fn chunk_metric_bitmaps_track_byte_positions() {
    let text = format!("\té{}\n", "a".repeat(124));
    let chunk = Chunk::<On, On>::new(&text);
    assert_eq!(text.len(), 128);
    assert_eq!(chunk.tab_bitmap, 1);
    assert_eq!(chunk.newline_bitmap, 1u128 << 127);
    let lines = Chunk::<On, Off>::new(&text);
    let tabs = Chunk::<Off, On>::new(&text);
    assert_eq!(lines.newline_bitmap, 1u128 << 127);
    assert_eq!(tabs.tab_bitmap, 1);
    let tree = Both::from_text(&format!("{text}\t"));
    assert_counts(&tree, &format!("{text}\t"));
}

/// Every scalar-aligned range in a mixed chunk matches flat-text counts.
#[test]
fn all_local_scalar_ranges_match_flat_text() {
    let text = "a\t😀\r\né\t\nz";
    let tree = Both::from_text(text);
    let mut boundaries: Vec<_> = text.char_indices().map(|(index, _)| index).collect();
    boundaries.push(text.len());
    for (i, &start) in boundaries.iter().enumerate() {
        for &end in &boundaries[i..] {
            let slice = &text[start..end];
            assert_eq!(
                tree.newline_count_in(ByteOffset(start)..ByteOffset(end)),
                Ok(slice.bytes().filter(|&byte| byte == b'\n').count())
            );
            assert_eq!(
                tree.tab_count_in(ByteOffset(start)..ByteOffset(end)),
                Ok(slice.bytes().filter(|&byte| byte == b'\t').count())
            );
        }
    }
}

/// Counts CRLF, lone CR, tabs, and occurrences at chunk seams.
#[test]
fn counts_and_ranges_match_flat_text() {
    for text in [
        String::new(),
        "\r\n\r\t😀\n\t".into(),
        format!("{}\r\n\t😀é{}\n\t", "x".repeat(126), "y".repeat(130)),
    ] {
        let tree = Both::from_text(&text);
        assert_counts(&tree, &text);
    }

    let tree = Both::from_text("a😀\n\t");
    assert_eq!(
        tree.newline_count_in(Utf16Offset(2)..Utf16Offset(2)),
        Err(TextError::NotScalarBoundary)
    );
    assert_eq!(
        tree.tab_count_in(ByteOffset(0)..ByteOffset(99)),
        Err(TextError::OutOfBounds)
    );
    assert_eq!(
        tree.newline_count_in(Utf32Offset(3)..Utf32Offset(1)),
        Err(TextError::InvalidRange)
    );
}

/// Edits, slices, and concatenation retain accurate metadata and old snapshots.
#[test]
fn edits_preserve_counts_and_snapshots() {
    let mut expected = format!("{}\r\n\t😀{}\n", "a".repeat(127), "b".repeat(130));
    let mut tree = Both::from_text(&expected);
    let snapshot = tree.clone();
    let original = expected.clone();
    let replacement = Both::from_text("\n\té\r");
    for _ in 0..30 {
        tree = tree.insert(ByteOffset(126), &replacement).unwrap();
        expected.insert_str(126, "\n\té\r");
        assert_counts(&tree, &expected);
        tree = tree.delete(ByteOffset(126)..ByteOffset(131)).unwrap();
        expected.replace_range(126..131, "");
        assert_counts(&tree, &expected);
    }
    tree = tree
        .replace(ByteOffset(127)..ByteOffset(130), &replacement)
        .unwrap();
    expected.replace_range(127..130, "\n\té\r");
    assert_counts(&tree, &expected);
    let slice = tree
        .substring(ByteOffset(1)..ByteOffset(tree.summary().bytes))
        .unwrap();
    assert_counts(&slice, &expected[1..]);
    let joined = slice.concat(&replacement).unwrap();
    assert_counts(&joined, &format!("{}\n\té\r", &expected[1..]));
    assert_counts(&snapshot, &original);
}
