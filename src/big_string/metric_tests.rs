//! Tests for statically selected newline and tab metrics.

use std::mem::size_of;

use super::{
    BigString, Chunk, TextError, TextSummary,
    coordinates::{ByteOffset, Utf16Offset, Utf32Offset},
    metrics::{AvailablePolicy, Basic, MetricPolicy, Metrics, Off, On, TrackNewlines, TrackTabs},
};

type Lines = Metrics<Off, On, Off>;
type Tabs = Metrics<Off, Off, On>;
type Both = Metrics<Off, On, On>;

/// Checks totals and byte-range counts against a flat-string oracle.
fn assert_counts(tree: &BigString<Both>, text: &str) {
    let count = |slice: &str, byte| slice.bytes().filter(|&value| value == byte).count();
    assert_eq!(tree.newline_count(), count(text, b'\n'));
    assert_eq!(tree.tab_count(), count(text, b'\t'));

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

/// All eight policy types exist, and the four non-grapheme policies can be constructed.
#[test]
fn policies_and_enabled_methods_are_available() {
    fn policy<P: MetricPolicy>() {}
    fn available<P: AvailablePolicy>() {}
    policy::<Metrics<Off, Off, Off>>();
    policy::<Metrics<Off, Off, On>>();
    policy::<Metrics<Off, On, Off>>();
    policy::<Metrics<Off, On, On>>();
    policy::<Metrics<On, Off, Off>>();
    policy::<Metrics<On, Off, On>>();
    policy::<Metrics<On, On, Off>>();
    policy::<Metrics<On, On, On>>();
    available::<Basic>();
    available::<Lines>();
    available::<Tabs>();
    available::<Both>();

    let lines = BigString::<Lines>::from_text("\r\n\t\n");
    let tabs = BigString::<Tabs>::from_text("\r\n\t\t");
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
    let lines = BigString::<Lines>::from_text("a\r\n😀");
    let inserted = lines
        .insert(Utf32Offset(1), &BigString::<Lines>::from_text("\n\t"))
        .unwrap();
    assert_eq!(lines.newline_count(), 1);
    assert_eq!(inserted.newline_count(), 2);
    assert_eq!(
        inserted.newline_count_in(Utf32Offset(1)..Utf32Offset(5)),
        Ok(2)
    );

    let tabs = BigString::<Tabs>::from_text("a\t😀\t");
    let edited = tabs.delete(Utf16Offset(1)..Utf16Offset(2)).unwrap();
    assert_eq!(tabs.tab_count(), 2);
    assert_eq!(edited.tab_count(), 1);
    assert_eq!(edited.tab_count_in(ByteOffset(1)..ByteOffset(6)), Ok(1));
}

/// Disabled metric capabilities and unfinished grapheme policies are unavailable.
#[test]
fn disabled_capabilities_are_not_implemented() {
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
    assert_not_impl!(Basic, TrackNewlines);
    assert_not_impl!(Basic, TrackTabs);
    assert_not_impl!(Lines, TrackTabs);
    assert_not_impl!(Tabs, TrackNewlines);
    assert_not_impl!(Metrics<On, Off, Off>, AvailablePolicy);
    assert_not_impl!(Metrics<On, Off, On>, AvailablePolicy);
    assert_not_impl!(Metrics<On, On, Off>, AvailablePolicy);
    assert_not_impl!(Metrics<On, On, On>, AvailablePolicy);
}

/// Disabled counters occupy no summary or chunk storage.
#[test]
fn optional_counts_have_expected_layout() {
    let word = size_of::<usize>();
    assert_eq!(size_of::<TextSummary<Basic>>(), 3 * word);
    assert_eq!(size_of::<TextSummary<Lines>>(), 4 * word);
    assert_eq!(size_of::<TextSummary<Tabs>>(), 4 * word);
    assert_eq!(size_of::<TextSummary<Both>>(), 5 * word);
    assert_eq!(size_of::<Chunk<Basic>>(), size_of::<Chunk<Both>>());
}

/// Counts CRLF, lone CR, tabs, and occurrences at chunk seams.
#[test]
fn counts_and_ranges_match_flat_text() {
    for text in [
        String::new(),
        "\r\n\r\t😀\n\t".into(),
        format!("{}\r\n\t😀é{}\n\t", "x".repeat(126), "y".repeat(130)),
    ] {
        let tree = BigString::<Both>::from_text(&text);
        assert_counts(&tree, &text);
    }

    let tree = BigString::<Both>::from_text("a😀\n\t");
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
    let mut tree = BigString::<Both>::from_text(&expected);
    let snapshot = tree.clone();
    let original = expected.clone();
    let replacement = BigString::<Both>::from_text("\n\té\r");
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
