//! Typed coordinates and UTF-8 coordinate conversions.
//! Offsets are relative to a particular text revision.

use std::{cmp::Ordering, ops::Range};
use sum_tree::{Bias, SeekTarget};

use super::{BigString, Counter, TextSummary};

/// The measurement used to locate an offset in tree summaries.
#[doc(hidden)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum OffsetUnit {
    /// UTF-8 bytes.
    Bytes,
    /// UTF-16 code units.
    Utf16,
    /// Unicode scalar values.
    Utf32,
}

impl OffsetUnit {
    /// Returns the length measured in this unit.
    pub(crate) fn measure<N: Counter, T: Counter>(self, summary: TextSummary<N, T>) -> usize {
        match self {
            Self::Bytes => summary.bytes,
            Self::Utf16 => summary.utf16,
            Self::Utf32 => summary.scalars,
        }
    }
}

/// A typed offset in one of the supported text coordinate systems.
pub trait TextOffset: sealed::Sealed + Copy + Ord {
    /// The coordinate system of this offset.
    const UNIT: OffsetUnit;

    /// Constructs an offset from a count in its coordinate system.
    fn new(value: usize) -> Self;

    /// Returns the count represented by this offset.
    fn value(self) -> usize;
}

mod sealed {
    pub trait Sealed {}
}

macro_rules! offset_type {
    ($name:ident, $unit:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
        pub struct $name(pub usize);

        impl sealed::Sealed for $name {}

        impl TextOffset for $name {
            const UNIT: OffsetUnit = OffsetUnit::$unit;

            fn new(value: usize) -> Self {
                Self(value)
            }

            fn value(self) -> usize {
                self.0
            }
        }
    };
}

offset_type!(ByteOffset, Bytes, "An offset measured in bytes.");
offset_type!(Utf8Offset, Bytes, "An offset measured in UTF-8 code units.");
offset_type!(
    Utf16Offset,
    Utf16,
    "An offset measured in UTF-16 code units."
);
offset_type!(
    Utf32Offset,
    Utf32,
    "An offset measured in Unicode scalar values."
);

/// A zero-based line and UTF-8 byte column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    /// Zero-based line number.
    pub row: usize,
    /// Byte offset from the line start.
    pub column: usize,
}

/// A zero-based line and UTF-16 code-unit column.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PointUtf16 {
    /// Zero-based line number.
    pub row: usize,
    /// UTF-16 code-unit offset from the line start.
    pub column: usize,
}

/// A seek target measured in the requested coordinate system.
struct OffsetPosition<O>(O);

impl<'a, O: TextOffset, N: Counter, T: Counter> SeekTarget<'a, TextSummary<N, T>, TextSummary<N, T>>
    for OffsetPosition<O>
{
    fn cmp(&self, location: &TextSummary<N, T>, _: ()) -> Ordering {
        self.0.value().cmp(&O::UNIT.measure(*location))
    }
}

impl<N: Counter, T: Counter> BigString<N, T> {
    /// Converts an in-bounds offset, flooring character-interior positions unless the units match.
    /// Panics if the offset exceeds the length in its source unit.
    pub fn convert_offset<S: TextOffset, D: TextOffset>(&self, offset: S) -> D {
        let total = self.summary();
        let position = offset.value();
        let length = S::UNIT.measure(total);
        assert!(position <= length, "offset out of bounds");
        if S::UNIT == D::UNIT {
            return D::new(position);
        }
        if position == length {
            return D::new(D::UNIT.measure(total));
        }

        let (start, _, chunk) =
            self.0
                .find::<TextSummary<N, T>, _>((), &OffsetPosition(offset), Bias::Right);
        let chunk = chunk.expect("in-bounds offset must have a chunk");
        let local = position - S::UNIT.measure(start);
        let mut byte = match S::UNIT {
            OffsetUnit::Bytes => local,
            OffsetUnit::Utf16 => select_bit(chunk.utf16_units, local),
            OffsetUnit::Utf32 => select_bit(chunk.scalar_starts, local),
        };
        let starts = chunk.scalar_starts & (u128::MAX >> (127 - byte));
        byte = 127 - starts.leading_zeros() as usize;

        let mask = if byte == 0 {
            0
        } else {
            u128::MAX >> (128 - byte)
        };
        let value = match D::UNIT {
            OffsetUnit::Bytes => start.bytes + byte,
            OffsetUnit::Utf16 => start.utf16 + (chunk.utf16_units & mask).count_ones() as usize,
            OffsetUnit::Utf32 => start.scalars + (chunk.scalar_starts & mask).count_ones() as usize,
        };
        D::new(value)
    }

    /// Converts both endpoints of an ordered, in-bounds half-open range.
    /// Panics if the endpoints are reversed or out of bounds.
    pub fn convert_range<S: TextOffset, D: TextOffset>(&self, range: Range<S>) -> Range<D> {
        assert!(range.start <= range.end, "range start exceeds end");
        self.convert_offset(range.start)..self.convert_offset(range.end)
    }
}

/// Finds the byte position of a zero-based set bit in a chunk bitmap.
/// The index must be smaller than the bitmap's population count.
pub(super) fn select_bit(mut bitmap: u128, mut index: usize) -> usize {
    debug_assert!(index < bitmap.count_ones() as usize);
    if index < 8 {
        for _ in 0..index {
            bitmap &= bitmap - 1;
        }
        return bitmap.trailing_zeros() as usize;
    }
    let low = bitmap as u64;
    let low_count = low.count_ones() as usize;
    let (word, base) = if index < low_count {
        (low, 0)
    } else {
        index -= low_count;
        ((bitmap >> 64) as u64, 64)
    };

    // Broadword byte-prefix counts, independently implemented from Vigna's method:
    // https://vigna.di.unimi.it/ftp/papers/Broadword.pdf
    let pairs = word - ((word >> 1) & 0x5555_5555_5555_5555);
    let nibbles = (pairs & 0x3333_3333_3333_3333) + ((pairs >> 2) & 0x3333_3333_3333_3333);
    let counts = (nibbles + (nibbles >> 4)) & 0x0f0f_0f0f_0f0f_0f0f;
    let prefix = counts.wrapping_mul(0x0101_0101_0101_0101);
    let target = (index as u64 + 1) * 0x0101_0101_0101_0101;
    // The high bit in each lane prevents cross-byte borrows and marks prefixes >= target.
    let matching = (prefix | 0x8080_8080_8080_8080).wrapping_sub(target) & 0x8080_8080_8080_8080;
    let byte = matching.trailing_zeros() as usize / 8;
    let preceding = if byte == 0 {
        0
    } else {
        (prefix >> ((byte - 1) * 8)) as u8 as usize
    };
    let mut selected = (word >> (byte * 8)) as u8;
    for _ in 0..index - preceding {
        selected &= selected - 1;
    }
    base + byte * 8 + selected.trailing_zeros() as usize
}

#[cfg(test)]
mod tests {
    use super::select_bit;

    /// Selection agrees with a linear oracle for dense and sparse bitmaps.
    #[test]
    fn select_bit_matches_bit_positions() {
        for position in 0..128 {
            assert_eq!(select_bit(1u128 << position, 0), position);
        }
        let mut masks = vec![
            u128::MAX,
            1,
            1 << 127,
            0x5555_5555_5555_5555_5555_5555_5555_5555,
        ];
        let mut state = 0x6a09_e667_f3bc_c909_bb67_ae85_84ca_a73bu128;
        for _ in 0..100 {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 43;
            masks.push(state);
            masks.push(state & (state >> 3) & (state >> 11));
        }
        for bitmap in masks {
            for (index, position) in (0..128)
                .filter(|&position| bitmap & (1u128 << position) != 0)
                .enumerate()
            {
                assert_eq!(select_bit(bitmap, index), position);
            }
        }
    }

    /// Selection handles all 16-bit patterns across byte and word boundaries.
    #[test]
    fn select_bit_matches_all_u16_patterns() {
        for pattern in 0..=u16::MAX {
            for shift in [0, 7, 56, 112] {
                let bitmap = u128::from(pattern) << shift;
                for (index, position) in (0..128)
                    .filter(|&position| bitmap & (1u128 << position) != 0)
                    .enumerate()
                {
                    assert_eq!(select_bit(bitmap, index), position);
                }
            }
        }
    }
}
