use attributed_string::{BigString, ByteOffset, Counter, Off, On, Utf8Offset, Utf16Offset};
use unicode_segmentation::UnicodeSegmentation;

fn check_text<N: Counter, T: Counter>(text: &str) {
    let big = BigString::<N, T>::from_text(text);
    assert_eq!(
        big.chunks().flatten().copied().collect::<Vec<_>>(),
        text.as_bytes()
    );
    assert_eq!(big.len_bytes(), text.len());
    assert_eq!(big.len_utf16(), text.encode_utf16().count());
    assert_eq!(big.len_chars(), text.chars().count());
    assert_eq!(big.is_empty(), text.is_empty());
    let graphemes: Vec<_> = text
        .grapheme_indices(true)
        .map(|(i, _)| i)
        .chain([text.len()])
        .collect();
    for offset in 0..=text.len() {
        let boundary = text.is_char_boundary(offset);
        assert_eq!(big.is_char_boundary(ByteOffset(offset)), boundary);
        let floor = (0..=offset)
            .rev()
            .find(|&i| text.is_char_boundary(i))
            .unwrap();
        let ceil = (offset..=text.len())
            .find(|&i| text.is_char_boundary(i))
            .unwrap();
        assert_eq!(
            big.floor_char_boundary(ByteOffset(offset)),
            ByteOffset(floor)
        );
        assert_eq!(big.ceil_char_boundary(ByteOffset(offset)), ByteOffset(ceil));
        assert_eq!(
            big.convert_offset::<_, Utf8Offset>(ByteOffset(offset)),
            Utf8Offset(offset)
        );
        assert_eq!(
            big.convert_offset::<_, Utf16Offset>(ByteOffset(offset)),
            Utf16Offset(text[..floor].encode_utf16().count())
        );
        if boundary {
            assert_eq!(
                big.is_grapheme_boundary(offset),
                graphemes.contains(&offset)
            );
            assert_eq!(
                big.grapheme_boundary_before(offset),
                graphemes.iter().copied().rfind(|&p| p < offset)
            );
            assert_eq!(
                big.grapheme_boundary_after(offset),
                graphemes.iter().copied().find(|&p| p > offset)
            );
        }
    }
    let bytes = ByteOffset(0)..ByteOffset(text.len());
    assert_eq!(big.string_in_range(bytes.clone()), text);
    assert_eq!(big.chars_in_range(bytes.clone()).collect::<String>(), text);
    assert_eq!(
        big.reversed_chars_in_range(bytes.clone())
            .collect::<String>(),
        text.chars().rev().collect::<String>()
    );
    assert_eq!(
        big.bytes_in_range(bytes.clone()).collect::<Vec<_>>(),
        text.as_bytes()
    );
    assert_eq!(
        big.substring(bytes)
            .chunks()
            .flatten()
            .copied()
            .collect::<Vec<_>>(),
        text.as_bytes()
    );
    let suffix = BigString::<N, T>::from_text("😀");
    let edited = big.concat(&suffix);
    assert_eq!(
        edited.chunks().flatten().copied().collect::<Vec<_>>(),
        format!("{text}😀").as_bytes()
    );
    assert_eq!(
        big.chunks().flatten().copied().collect::<Vec<_>>(),
        text.as_bytes()
    );
}

#[test]
fn edge_corpora_and_metric_policies() {
    let fixtures = [
        String::new(),
        "x".to_owned(),
        "newline-free 😀".to_owned(),
        "a\r\nb\t\n".to_owned(),
        format!("{}é😀\n", "a".repeat(127)),
        format!("a{}", "\u{301}".repeat(160)),
    ];
    for text in fixtures {
        check_text::<Off, Off>(&text);
        check_text::<On, Off>(&text);
        check_text::<Off, On>(&text);
        check_text::<On, On>(&text);
        let newline_only = BigString::<On, Off>::from_text(&text);
        let tab_only = BigString::<Off, On>::from_text(&text);
        assert_eq!(
            newline_only.newline_count(),
            text.bytes().filter(|&b| b == b'\n').count()
        );
        assert_eq!(
            tab_only.tab_count(),
            text.bytes().filter(|&b| b == b'\t').count()
        );
    }
}
