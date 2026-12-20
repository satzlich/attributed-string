//! Attributed string library under development.

#![allow(private_bounds)]

mod attribute_runs;
mod attributed_string;
mod big_string;

pub use attribute_runs::{AttributeMap, NoProperties, Property, PropertySet};
pub use attributed_string::{AttributedString, MutableAttributedString};
pub use big_string::BigString;
pub use big_string::coordinates::{ByteOffset, Utf8Offset, Utf16Offset, Utf32Offset};
pub use big_string::metrics::{Off, On};
