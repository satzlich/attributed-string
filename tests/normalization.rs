use attributed_string::{BigString, ByteOffset, Off, Utf16Offset};

#[test]
fn public_normalizers_prepare_byte_ranges_for_strict_operations() {
    let text = BigString::<Off, Off>::from_text("a😀b");

    assert_eq!(text.normalize_point(ByteOffset(2)), ByteOffset(1));
    assert_eq!(
        text.normalize_query_range(ByteOffset(2)..ByteOffset(3)),
        ByteOffset(5)..ByteOffset(5)
    );
    assert_eq!(
        text.normalize_edit_range(ByteOffset(2)..ByteOffset(3)),
        ByteOffset(1)..ByteOffset(5)
    );
    assert_eq!(
        text.normalize_query_range(Utf16Offset(1)..Utf16Offset(3)),
        ByteOffset(1)..ByteOffset(5)
    );

    assert_eq!(text.string_in_range(ByteOffset(1)..ByteOffset(5)), "😀");
    assert!(std::panic::catch_unwind(|| text.substring(ByteOffset(2)..ByteOffset(3))).is_err());
}
