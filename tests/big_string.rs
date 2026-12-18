use attributed_string::{BigString, ByteOffset, Off, On, Utf16Offset, Utf32Offset};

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
    let edited = text.delete(ByteOffset(1)..ByteOffset(2));
    assert_eq!(edited.grapheme_boundary_after(0), Some(3));
    assert_eq!(text.grapheme_boundary_after(0), Some(1));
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
fn interior_byte_edits_clip_like_zed() {
    let text = BigString::<On, On>::from_text("a😀bé");
    let x = BigString::from_text("X");
    let content = |value: &BigString<On, On>| {
        String::from_utf8(value.chunks().flatten().copied().collect()).unwrap()
    };
    assert_eq!(content(&text.substring(ByteOffset(2)..ByteOffset(6))), "b");
    assert_eq!(
        content(&text.replace(ByteOffset(2)..ByteOffset(2), &x)),
        "aXbé"
    );
    assert_eq!(content(&text.delete(ByteOffset(6)..ByteOffset(7))), "a😀b");
    assert_eq!(content(&text), "a😀bé");
}

#[test]
fn clipping_reports_character_interior_offsets() {
    use std::cell::Cell;

    thread_local! {
        static REPORTED: Cell<bool> = const { Cell::new(false) };
    }
    struct Logger;
    impl log::Log for Logger {
        fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
            metadata.level() == log::Level::Error
        }
        fn log(&self, record: &log::Record<'_>) {
            if self.enabled(record.metadata())
                && record.args().to_string().contains("byte offset 2")
            {
                REPORTED.set(true);
            }
        }
        fn flush(&self) {}
    }
    static LOGGER: Logger = Logger;
    log::set_logger(&LOGGER).unwrap();
    log::set_max_level(log::LevelFilter::Error);

    let text = BigString::<Off, Off>::from_text("a😀");
    text.substring(ByteOffset(2)..ByteOffset(2));
    assert!(REPORTED.get());
}
