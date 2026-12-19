//! Persistent UTF-8 text storage with aggregate lengths.

mod big_string;
mod chunk;
pub(crate) mod coordinates;
mod edit;
#[cfg(test)]
mod grapheme_tests;
#[cfg(test)]
mod metric_tests;
pub(crate) mod metrics;
mod query;
mod summary;

pub use big_string::BigString;
pub(crate) use chunk::{CHUNK_BYTES, Chunk, MIN_CHUNK_BYTES, pack_byte_high_bits};
pub(crate) use summary::TextSummary;

use coordinates::{ByteOffset, TextOffset};
use metrics::{Counter, Off};

#[cfg(test)]
mod big_string_tests;
#[cfg(test)]
mod chunk_tests;
