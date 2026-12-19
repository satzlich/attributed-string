//! Typed coordinates and UTF-8 coordinate conversions.
//! Offsets are relative to a particular text revision.

use std::{cmp::Ordering, marker::PhantomData, ops::Range};
use sum_tree::{Bias, Dimension, SeekTarget};

use super::{BigString, Counter, TextSummary};

/// The unit used to measure a text offset.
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
///
/// Implementations must measure values in `UNIT`, preserve every `usize` through
/// `new(value).value()`, and order offsets by their `value()`.
pub trait TextOffset: Copy + Ord {
    /// The coordinate system of this offset.
    const UNIT: OffsetUnit;

    /// Constructs an offset from a count in its coordinate system.
    fn new(value: usize) -> Self;

    /// Returns the count represented by this offset.
    fn value(self) -> usize;
}

macro_rules! offset_type {
    ($name:ident, $unit:ident, $doc:literal) => {
        #[doc = $doc]
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
        pub struct $name(pub usize);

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

impl<'a, N: Counter, T: Counter> Dimension<'a, TextSummary<N, T>> for ByteOffset {
    fn zero(_: ()) -> Self {
        Self(0)
    }

    fn add_summary(&mut self, summary: &'a TextSummary<N, T>, _: ()) {
        self.0 += summary.bytes;
    }
}

impl<'a, N: Counter, T: Counter> SeekTarget<'a, TextSummary<N, T>, TextSummary<N, T>>
    for ByteOffset
{
    fn cmp(&self, location: &TextSummary<N, T>, _: ()) -> Ordering {
        self.0.cmp(&location.bytes)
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
        self.convert_valid_offset::<S, D>(offset, total, length)
    }

    /// Converts both endpoints of an ordered, in-bounds half-open range.
    /// Panics if the endpoints are reversed or out of bounds.
    pub fn convert_range<S: TextOffset, D: TextOffset>(&self, range: Range<S>) -> Range<D> {
        assert!(range.start <= range.end, "range start exceeds end");
        if S::UNIT == OffsetUnit::Bytes && D::UNIT == OffsetUnit::Utf16 {
            let total = self.summary();
            let length = S::UNIT.measure(total);
            assert!(range.end.value() <= length, "offset out of bounds");
            return self.convert_valid_offset::<S, D>(range.start, total, length)
                ..self.convert_valid_offset::<S, D>(range.end, total, length);
        }
        self.convert_offset(range.start)..self.convert_offset(range.end)
    }
    /// Converts an offset using the current summary and its length in the source unit.
    /// The caller must ensure the offset is in bounds.
    fn convert_valid_offset<S: TextOffset, D: TextOffset>(
        &self,
        offset: S,
        total: TextSummary<N, T>,
        length: usize,
    ) -> D {
        let position = offset.value();
        if S::UNIT == D::UNIT {
            return D::new(position);
        }
        if position == length {
            return D::new(D::UNIT.measure(total));
        }

        let (start, _, chunk) =
            self.0
                .find::<OffsetDimension<S, D>, _>((), &OffsetPosition(offset), Bias::Right);
        let chunk = chunk.expect("in-bounds offset must have a chunk");
        let local = position - start.source;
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
            OffsetUnit::Bytes => start.destination + byte,
            OffsetUnit::Utf16 => {
                start.destination + (chunk.utf16_units & mask).count_ones() as usize
            }
            OffsetUnit::Utf32 => {
                start.destination + (chunk.scalar_starts & mask).count_ones() as usize
            }
        };
        D::new(value)
    }
}

/// Tracks only the source and destination dimensions while seeking an offset.
#[derive(Clone)]
struct OffsetDimension<S: TextOffset, D: TextOffset> {
    source: usize,
    destination: usize,
    units: PhantomData<(S, D)>,
}

impl<'a, S: TextOffset, D: TextOffset, N: Counter, T: Counter> Dimension<'a, TextSummary<N, T>>
    for OffsetDimension<S, D>
{
    fn zero(_: ()) -> Self {
        Self {
            source: 0,
            destination: 0,
            units: PhantomData,
        }
    }

    fn add_summary(&mut self, summary: &'a TextSummary<N, T>, _: ()) {
        self.source += S::UNIT.measure(*summary);
        self.destination += D::UNIT.measure(*summary);
    }
}

/// A seek target measured in the requested coordinate system.
struct OffsetPosition<O>(O);

impl<'a, S: TextOffset, D: TextOffset, N: Counter, T: Counter>
    SeekTarget<'a, TextSummary<N, T>, OffsetDimension<S, D>> for OffsetPosition<S>
{
    fn cmp(&self, location: &OffsetDimension<S, D>, _: ()) -> Ordering {
        self.0.value().cmp(&location.source)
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
