//! Attributed string library under development.

mod big_string;

pub use big_string::BigString;
pub use big_string::coordinates::{
    ByteOffset, OffsetUnit, TextOffset, Utf8Offset, Utf16Offset, Utf32Offset,
};
#[doc(hidden)]
pub use big_string::metrics::Counter;
pub use big_string::metrics::{Off, On};

#[cfg(test)]
mod tests;
