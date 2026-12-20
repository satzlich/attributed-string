//! Attributed string library under development.

#![allow(private_bounds)]

mod big_string;

pub use big_string::BigString;
pub use big_string::coordinates::{
    ByteOffset, OffsetUnit, TextOffset, Utf8Offset, Utf16Offset, Utf32Offset,
};
pub use big_string::metrics::{Off, On};
