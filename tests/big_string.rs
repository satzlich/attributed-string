use attributed_string::{BigString, ByteOffset, Off, On, Utf8Offset, Utf16Offset, Utf32Offset};

#[test]
fn byte_ranges_convert_to_utf16_at_chunk_and_scalar_boundaries() {
    let text = format!("{}😀é😀{}", "x".repeat(127), "y".repeat(160));
    let tree = BigString::<On, On>::from_text(&text);
    let positions = [
        0,
        126,
        127,
        128,
        129,
        130,
        131,
        132,
        133,
        136,
        137,
        text.len(),
    ];
    let utf16 = |mut byte: usize| {
        while !text.is_char_boundary(byte) {
            byte -= 1;
        }
        Utf16Offset(text[..byte].encode_utf16().count())
    };
    for (index, &start) in positions.iter().enumerate() {
        for &end in &positions[index..] {
            let expected = utf16(start)..utf16(end);
            assert_eq!(
                tree.convert_range::<_, Utf16Offset>(ByteOffset(start)..ByteOffset(end)),
                expected
            );
            assert_eq!(
                tree.convert_range::<_, Utf16Offset>(Utf8Offset(start)..Utf8Offset(end)),
                expected
            );
        }
    }
    assert!(
        std::panic::catch_unwind(
            || tree.convert_range::<_, Utf16Offset>(ByteOffset(0)..ByteOffset(text.len() + 1))
        )
        .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| tree.convert_range::<_, Utf16Offset>(
            ByteOffset(text.len() + 1)..ByteOffset(text.len() + 1)
        ))
        .is_err()
    );
    assert!(
        std::panic::catch_unwind(
            || tree.convert_range::<_, Utf16Offset>(Utf8Offset(2)..Utf8Offset(1))
        )
        .is_err()
    );
}

#[test]
fn public_edits_and_coordinates_preserve_snapshots() {
    let text = BigString::<On, On>::from_text("a😀\n\t");
    let original = text.clone();
    assert_eq!(
        (text.len_bytes(), text.len_utf16(), text.len_chars()),
        (7, 5, 4)
    );
    assert_eq!(text.newline_count(), 1);
    assert_eq!(text.tab_count(), 1);
    assert_eq!(
        text.convert_offset::<_, ByteOffset>(Utf16Offset(2)),
        ByteOffset(1)
    );
    assert_eq!(
        text.convert_offset::<_, Utf32Offset>(ByteOffset(5)),
        Utf32Offset(2)
    );
    let edited = text.replace(ByteOffset(1)..ByteOffset(5), &BigString::from_text("é"));
    assert_eq!(
        edited.chunks().flatten().copied().collect::<Vec<_>>(),
        "aé\n\t".as_bytes()
    );
    assert_eq!(original, text);
    assert_eq!(
        edited.newline_count_in(ByteOffset(0)..ByteOffset(edited.len_bytes())),
        1
    );
}

#[test]
fn public_grapheme_queries_preserve_snapshots() {
    let text = BigString::<Off, Off>::from_text("ab\u{301}z");
    assert!(text.is_grapheme_boundary(1));
    assert!(!text.is_grapheme_boundary(2));
    assert_eq!(text.grapheme_boundary_after(1), Some(4));
    assert_eq!(text.grapheme_boundary_before(4), Some(1));
    assert_eq!(text.floor_grapheme_boundary(ByteOffset(3)), ByteOffset(1));
    assert_eq!(text.ceil_grapheme_boundary(ByteOffset(3)), ByteOffset(4));
    let edited = text.delete(ByteOffset(1)..ByteOffset(2));
    assert_eq!(edited.grapheme_boundary_after(0), Some(3));
    assert_eq!(text.grapheme_boundary_after(0), Some(1));
    assert_eq!(edited.floor_grapheme_boundary(ByteOffset(1)), ByteOffset(0));
    assert_eq!(text.floor_grapheme_boundary(ByteOffset(1)), ByteOffset(1));
}

#[test]
fn grapheme_boundary_normalizers_reject_out_of_bounds_offsets() {
    let text = BigString::<On, On>::from_text("😀");
    let empty = BigString::<On, On>::from_text("");
    assert_eq!(empty.floor_grapheme_boundary(ByteOffset(0)), ByteOffset(0));
    assert_eq!(empty.ceil_grapheme_boundary(ByteOffset(0)), ByteOffset(0));
    for offset in [ByteOffset(5), ByteOffset(usize::MAX)] {
        assert!(std::panic::catch_unwind(|| text.floor_grapheme_boundary(offset)).is_err());
        assert!(std::panic::catch_unwind(|| text.ceil_grapheme_boundary(offset)).is_err());
    }
}

#[test]
fn public_operations_reject_invalid_positions() {
    let text = BigString::<Off, Off>::from_text("a😀");
    assert!(
        std::panic::catch_unwind(|| text.convert_offset::<_, ByteOffset>(ByteOffset(6))).is_err()
    );
    assert!(std::panic::catch_unwind(|| text.substring(ByteOffset(4)..ByteOffset(2))).is_err());
}

#[test]
fn interior_byte_edits_use_explicit_normalization() {
    let text = BigString::<On, On>::from_text("a😀bé");
    let x = BigString::from_text("X");
    let content = |value: &BigString<On, On>| {
        String::from_utf8(value.chunks().flatten().copied().collect()).unwrap()
    };
    let range = text.normalize_query_range(ByteOffset(2)..ByteOffset(6));
    assert_eq!(content(&text.substring(range)), "b");
    let range = text.normalize_edit_range(ByteOffset(2)..ByteOffset(2));
    assert_eq!(content(&text.replace(range, &x)), "aXbé");
    let range = text.normalize_edit_range(ByteOffset(6)..ByteOffset(7));
    assert_eq!(content(&text.delete(range)), "a😀b");
    assert_eq!(content(&text), "a😀bé");
}

#[test]
fn clipping_reports_character_interior_offsets() {
    use std::cell::Cell;

    thread_local! {
        static REPORTED: Cell<usize> = const { Cell::new(0) };
    }
    struct Logger;
    impl log::Log for Logger {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() == log::Level::Error
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata())
                && (record.args().to_string().contains("byte offset 2")
                    || record.args().to_string().contains("byte offset 127"))
            {
                REPORTED.set(REPORTED.get() + 1);
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: Logger = Logger;
    log::set_logger(&LOGGER).unwrap();
    log::set_max_level(log::LevelFilter::Error);

    let text = BigString::<Off, Off>::from_text("a😀");
    let range = text.normalize_query_range(ByteOffset(2)..ByteOffset(2));
    text.substring(range);
    assert_eq!(REPORTED.get(), 2);
    REPORTED.set(0);
    let range = text.normalize_query_range(ByteOffset(2)..ByteOffset(4));
    text.substring(range);
    assert_eq!(REPORTED.get(), 1);
    REPORTED.set(0);
    let range = text.normalize_query_range(ByteOffset(1)..ByteOffset(2));
    text.substring(range);
    assert_eq!(REPORTED.get(), 1);
    REPORTED.set(0);
    let range = text.normalize_query_range(ByteOffset(2)..ByteOffset(4));
    let _ = text.chunks_in_range(range);
    assert_eq!(REPORTED.get(), 1);
    REPORTED.set(0);
    let range = text.normalize_query_range(ByteOffset(2)..ByteOffset(2));
    let _ = text.chunks_in_range(range);
    assert_eq!(REPORTED.get(), 2);
    REPORTED.set(0);
    let range = text.normalize_query_range(ByteOffset(2)..ByteOffset(2));
    let _ = text.reversed_chunks_in_range(range);
    assert_eq!(REPORTED.get(), 2);
    REPORTED.set(0);
    let range = text.normalize_query_range(ByteOffset(2)..ByteOffset(2));
    let _ = text.chars_in_range(range);
    assert_eq!(REPORTED.get(), 2);
    REPORTED.set(0);
    let range = text.normalize_query_range(ByteOffset(2)..ByteOffset(2));
    let _ = text.reversed_chars_in_range(range);
    assert_eq!(REPORTED.get(), 2);
    REPORTED.set(0);
    let multi_chunk = BigString::<Off, Off>::from_text(&format!("{}😀", "a".repeat(126)));
    let range = multi_chunk.normalize_query_range(ByteOffset(0)..ByteOffset(127));
    let _ = multi_chunk.chunks_in_range(range);
    assert_eq!(REPORTED.get(), 1);
    REPORTED.set(0);
    let range = multi_chunk.normalize_query_range(ByteOffset(127)..ByteOffset(130));
    let _ = multi_chunk.reversed_chunks_in_range(range);
    assert_eq!(REPORTED.get(), 1);
    REPORTED.set(0);
    let range = text.normalize_query_range(ByteOffset(2)..ByteOffset(4));
    assert_eq!(text.string_in_range(range), "");
    assert_eq!(REPORTED.get(), 1);
    REPORTED.set(0);
    let range = text.normalize_query_range(ByteOffset(0)..ByteOffset(2));
    assert_eq!(text.string_in_range(range), "a");
    assert_eq!(REPORTED.get(), 1);
    REPORTED.set(0);
    let range = text.normalize_query_range(ByteOffset(2)..ByteOffset(2));
    assert_eq!(text.string_in_range(range), "");
    assert_eq!(REPORTED.get(), 2);
}

#[test]
fn zero_range_iterators_validate_and_stay_empty() {
    let text = BigString::<On, On>::from_text("");
    let mut chars = text.chars_in_range(ByteOffset(0)..ByteOffset(0));
    assert_eq!(chars.next(), None);
    assert_eq!(chars.next(), None);
    assert_eq!(
        text.reversed_chars_in_range(ByteOffset(0)..ByteOffset(0))
            .count(),
        0
    );
    assert_eq!(
        text.chunks_in_range(ByteOffset(0)..ByteOffset(0)).count(),
        0
    );
    assert_eq!(
        text.reversed_chunks_in_range(ByteOffset(0)..ByteOffset(0))
            .count(),
        0
    );
    assert!(
        std::panic::catch_unwind(|| {
            let _ = text.chars_in_range(ByteOffset(0)..ByteOffset(1));
        })
        .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| {
            let _ = text.reversed_chunks_in_range(ByteOffset(1)..ByteOffset(1));
        })
        .is_err()
    );
    assert!(
        std::panic::catch_unwind(|| {
            let _ = text.chunks_in_range(ByteOffset(1)..ByteOffset(0));
        })
        .is_err()
    );

    let text = BigString::<On, On>::from_text("😀x");
    assert_eq!(
        text.chars_in_range(text.normalize_query_range(Utf16Offset(0)..Utf16Offset(1)))
            .count(),
        0
    );
    assert_eq!(
        text.reversed_chunks_in_range(ByteOffset(0)..ByteOffset(0))
            .count(),
        0
    );
}

#[test]
fn text_queries_match_flat_ranges_and_chunk_boundaries() {
    let text = format!("{}😀é\n\t{}🚀fin", "a".repeat(126), "b".repeat(130));
    let tree = BigString::<Off, Off>::from_text(&text);
    let positions = [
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
        200,
        text.len() - 3,
        text.len(),
    ];
    for &p in &positions {
        assert_eq!(
            tree.is_char_boundary(ByteOffset(p)),
            text.is_char_boundary(p)
        );
        let mut floor = p;
        while !text.is_char_boundary(floor) {
            floor -= 1;
        }
        let mut ceil = p;
        while !text.is_char_boundary(ceil) {
            ceil += 1;
        }
        assert_eq!(tree.floor_char_boundary(ByteOffset(p)), ByteOffset(floor));
        assert_eq!(tree.ceil_char_boundary(ByteOffset(p)), ByteOffset(ceil));
        if p < text.len() {
            assert_eq!(tree.byte_at(ByteOffset(p)), text.as_bytes()[p]);
        }
        for &end in positions.iter().filter(|&&end| end >= p) {
            let mut end_floor = end;
            while !text.is_char_boundary(end_floor) {
                end_floor -= 1;
            }
            let expected = &text[ceil..end_floor.max(ceil)];
            let range = ByteOffset(p)..ByteOffset(end);
            let query_range = tree.normalize_query_range(range.clone());
            assert_eq!(tree.string_in_range(query_range.clone()), expected);
            assert_eq!(
                tree.chunks_in_range(query_range.clone())
                    .collect::<String>(),
                expected
            );
            assert_eq!(
                tree.reversed_chunks_in_range(query_range.clone())
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<String>(),
                expected
            );
            assert_eq!(
                tree.chars_in_range(query_range.clone()).collect::<String>(),
                expected
            );
            assert_eq!(
                tree.reversed_chars_in_range(query_range)
                    .collect::<String>(),
                expected.chars().rev().collect::<String>()
            );
            assert_eq!(
                tree.bytes_in_range(range.clone()).collect::<Vec<_>>(),
                text.as_bytes()[p..end]
            );
            assert_eq!(
                tree.reversed_bytes_in_range(range).collect::<Vec<_>>(),
                text.as_bytes()[p..end]
                    .iter()
                    .rev()
                    .copied()
                    .collect::<Vec<_>>()
            );
        }
    }
    assert_eq!(
        tree.string_in_range(tree.normalize_query_range(Utf16Offset(127)..Utf16Offset(129))),
        "😀é"
    );
    let empty = BigString::<Off, Off>::from_text("");
    assert_eq!(
        empty.chunks_in_range(ByteOffset(0)..ByteOffset(0)).count(),
        0
    );
    assert_eq!(
        empty
            .reversed_bytes_in_range(ByteOffset(0)..ByteOffset(0))
            .count(),
        0
    );
    assert!(std::panic::catch_unwind(|| tree.byte_at(ByteOffset(text.len()))).is_err());
    assert!(
        std::panic::catch_unwind(|| tree.is_char_boundary(ByteOffset(text.len() + 1))).is_err()
    );
    assert!(
        std::panic::catch_unwind(|| tree.string_in_range(ByteOffset(2)..ByteOffset(1))).is_err()
    );
}

#[test]
fn ranged_iterators_overlap_at_chunk_edges() {
    let text = format!(
        "{}😀{}é{}",
        "a".repeat(126),
        "b".repeat(254),
        "c".repeat(130)
    );
    let tree = BigString::<On, On>::from_text(&text);
    let mut positions = vec![0, text.len()];
    let mut edge = 0;
    for chunk in tree.chunks() {
        edge += chunk.len();
        positions.extend([edge.saturating_sub(1), edge, (edge + 1).min(text.len())]);
    }
    positions.sort_unstable();
    positions.dedup();
    for &start in &positions {
        for &end in positions.iter().filter(|&&end| end >= start) {
            let mut first = start;
            while !text.is_char_boundary(first) {
                first += 1;
            }
            let mut last = end;
            while !text.is_char_boundary(last) {
                last -= 1;
            }
            let expected = &text[first..last.max(first)];
            let range = ByteOffset(start)..ByteOffset(end);
            let query_range = tree.normalize_query_range(range.clone());
            assert_eq!(
                tree.chunks_in_range(query_range.clone())
                    .collect::<String>(),
                expected
            );
            assert_eq!(
                tree.reversed_chunks_in_range(query_range)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect::<String>(),
                expected
            );
            assert_eq!(
                tree.bytes_in_range(range.clone()).collect::<Vec<_>>(),
                text.as_bytes()[start..end]
            );
            assert_eq!(
                tree.reversed_bytes_in_range(range).collect::<Vec<_>>(),
                text.as_bytes()[start..end]
                    .iter()
                    .rev()
                    .copied()
                    .collect::<Vec<_>>()
            );
        }
    }
}

#[test]
fn ranged_iterators_preserve_mixed_metric_policies() {
    macro_rules! check {
        ($newlines:ty, $tabs:ty) => {{
            let text = format!("{}😀{}🚀", "a".repeat(126), "b".repeat(130));
            let tree = BigString::<$newlines, $tabs>::from_text(&text);
            for (start, end) in [(0, 127), (127, 128), (127, 260), (126, text.len())] {
                let mut first = start;
                while !text.is_char_boundary(first) {
                    first += 1;
                }
                let mut last = end;
                while !text.is_char_boundary(last) {
                    last -= 1;
                }
                let expected = &text[first..last.max(first)];
                let range = ByteOffset(start)..ByteOffset(end);
                let query_range = tree.normalize_query_range(range.clone());
                assert_eq!(
                    tree.chunks_in_range(query_range.clone())
                        .collect::<String>(),
                    expected
                );
                assert_eq!(
                    tree.reversed_chunks_in_range(query_range)
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect::<String>(),
                    expected
                );
                assert_eq!(
                    tree.reversed_bytes_in_range(range).collect::<Vec<_>>(),
                    text.as_bytes()[start..end]
                        .iter()
                        .rev()
                        .copied()
                        .collect::<Vec<_>>()
                );
            }
            assert_eq!(
                tree.chunks_in_range(
                    tree.normalize_query_range(Utf16Offset(126)..Utf16Offset(128))
                )
                .collect::<String>(),
                "😀"
            );
            assert_eq!(
                tree.reversed_chunks_in_range(
                    tree.normalize_query_range(Utf32Offset(126)..Utf32Offset(127))
                )
                .collect::<String>(),
                "😀"
            );
        }};
    }

    check!(On, On);
    check!(On, Off);
    check!(Off, On);
    check!(Off, Off);
}

#[test]
fn prefix_and_suffix_queries_cross_chunks() {
    let text = format!("{}😀é{}🚀", "a".repeat(127), "b".repeat(130));
    let tree = BigString::<Off, Off>::from_text(&text);
    for pattern in [
        String::new(),
        "a".repeat(127),
        format!("{}😀", "a".repeat(127)),
        format!("é{}🚀", "b".repeat(130)),
        "🚀".to_string(),
        format!("{text}x"),
        "😀".to_string(),
    ] {
        assert_eq!(tree.starts_with(&pattern), text.starts_with(&pattern));
        assert_eq!(tree.ends_with(&pattern), text.ends_with(&pattern));
    }
    let empty = BigString::<Off, Off>::from_text("");
    assert!(empty.starts_with("") && empty.ends_with(""));
    assert!(!empty.starts_with("x") && !empty.ends_with("x"));
}

#[test]
fn suffix_matching_handles_all_metric_policies() {
    let text = format!(
        "{}😀{}é{}",
        "a".repeat(127),
        "β".repeat(135),
        "z".repeat(140)
    );
    macro_rules! check {
        ($newlines:ty, $tabs:ty) => {{
            let tree = BigString::<$newlines, $tabs>::from_text(&text);
            assert!(tree.ends_with(""));
            for (start, _) in text.char_indices() {
                let suffix = &text[start..];
                assert!(tree.ends_with(suffix));
                assert!(!tree.ends_with(&format!("\0{suffix}")));
            }
            let updated = tree.replace(
                ByteOffset(127)..ByteOffset(131),
                &BigString::from_text("x😀"),
            );
            let updated_text = format!("{}x😀{}", &text[..127], &text[131..]);
            for (start, _) in updated_text.char_indices() {
                let suffix = &updated_text[start..];
                assert!(updated.ends_with(suffix));
                assert!(!updated.ends_with(&format!("\0{suffix}")));
            }
            assert!(tree.ends_with(&text));
        }};
    }
    check!(Off, Off);
    check!(Off, On);
    check!(On, Off);
    check!(On, On);
}

#[test]
fn copied_text_clips_unicode_across_many_chunks() {
    let text = format!(
        "{}😀{}é{}",
        "a".repeat(127),
        "β".repeat(300),
        "z".repeat(130)
    );
    let tree = BigString::<On, On>::from_text(&text);
    assert_eq!(
        tree.string_in_range(tree.normalize_query_range(ByteOffset(128)..ByteOffset(500))),
        text[131..499]
    );
    assert_eq!(
        tree.string_in_range(ByteOffset(0)..ByteOffset(text.len())),
        text
    );
    assert_eq!(
        tree.string_in_range(ByteOffset(text.len())..ByteOffset(text.len())),
        ""
    );
}

#[test]
fn metric_selection_and_line_lengths_match_flat_text() {
    let text = format!("{}\n😀é\t\r\n{}\t🚀\n", "a".repeat(127), "b".repeat(130));
    let tree = BigString::<On, On>::from_text(&text);
    for (index, (pos, _)) in text.match_indices('\n').enumerate() {
        assert_eq!(tree.byte_offset_of_newline(index), ByteOffset(pos));
    }

    for (index, (pos, _)) in text.match_indices('\t').enumerate() {
        assert_eq!(tree.byte_offset_of_tab(index), ByteOffset(pos));
    }
    for (row, line) in text.split('\n').enumerate() {
        assert_eq!(tree.line_len(row), line.len());
    }
    assert!(
        std::panic::catch_unwind(|| tree.byte_offset_of_newline(tree.newline_count())).is_err()
    );
    assert!(std::panic::catch_unwind(|| tree.byte_offset_of_tab(tree.tab_count())).is_err());
    assert!(std::panic::catch_unwind(|| tree.line_len(tree.newline_count() + 1)).is_err());
}

#[test]
fn line_queries_handle_empty_text_and_snapshots() {
    let empty = BigString::<On, On>::from_text("");
    assert_eq!(empty.line_len(0), 0);
    assert!(std::panic::catch_unwind(|| empty.line_len(1)).is_err());
    let original = BigString::<On, On>::from_text("😀\nlast");
    let changed = original.insert(ByteOffset(0), &BigString::<On, On>::from_text("\t\n"));
    assert_eq!(original.byte_offset_of_newline(0), ByteOffset(4));
    assert_eq!(changed.byte_offset_of_newline(1), ByteOffset(6));
    assert_eq!(changed.byte_offset_of_tab(0), ByteOffset(0));
    assert_eq!(original.line_len(1), 4);
    assert_eq!(changed.line_len(2), 4);
}
