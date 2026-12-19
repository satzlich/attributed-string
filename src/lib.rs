//! Attributed string library under development.

mod big_string;

pub use big_string::BigString;
pub use big_string::coordinates::{
    ByteOffset, Point, PointUtf16, TextOffset, Utf8Offset, Utf16Offset, Utf32Offset,
};
pub use big_string::metrics::{Off, On};
#[doc(hidden)]
pub use big_string::{coordinates::OffsetUnit, metrics::Counter};

#[cfg(test)]
mod tests;
