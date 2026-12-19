//! Persistent UTF-8 text storage with aggregate lengths.

mod chunk;
pub(crate) mod coordinates;
#[cfg(test)]
mod metric_tests;
pub(crate) mod metrics;
mod summary;
mod string;

pub use string::BigString;
pub(crate) use chunk::{CHUNK_BYTES, Chunk, MIN_CHUNK_BYTES, pack_byte_high_bits};
pub(crate) use summary::TextSummary;

use coordinates::{ByteOffset, TextOffset};
use metrics::Counter;

#[cfg(test)]
mod chunk_tests;
