//! Typed coordinates and exact conversions between scalar boundaries.
//! Offsets are relative to a particular text revision.

use std::{cmp::Ordering, ops::Range};
use sum_tree::{Bias, SeekTarget};

use super::{BigString, TextError, TextSummary};

/// The measurement used to locate an offset in tree summaries.
#[derive(Clone, Copy)]
pub(crate) enum OffsetUnit {
    /// UTF-8 bytes.
    Bytes,
    /// UTF-16 code units.
    Utf16,
    /// Unicode scalar values.
    Utf32,
}

impl OffsetUnit {
    /// Returns the length measured in this unit.
    fn measure(self, summary: TextSummary) -> usize {
        match self {
            Self::Bytes => summary.bytes,
            Self::Utf16 => summary.utf16,
            Self::Utf32 => summary.scalars,
        }
    }
}

/// A typed offset in one of the supported text coordinate systems.
pub(crate) trait TextOffset: Copy + Ord {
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
        pub(crate) struct $name(pub(crate) usize);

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

/// A seek target measured in the requested coordinate system.
struct OffsetPosition<O>(O);

impl<'a, O: TextOffset> SeekTarget<'a, TextSummary, TextSummary> for OffsetPosition<O> {
    fn cmp(&self, location: &TextSummary, _: ()) -> Ordering {
        self.0.value().cmp(&O::UNIT.measure(*location))
    }
}

impl BigString {
    /// Converts an offset exactly, rejecting out-of-bounds and interior-scalar positions.
    pub(crate) fn convert_offset<S: TextOffset, D: TextOffset>(
        &self,
        offset: S,
    ) -> Result<D, TextError> {
        let total = self.summary();
        let position = offset.value();
        let length = S::UNIT.measure(total);
        if position > length {
            return Err(TextError::OutOfBounds);
        }
        if position == length {
            return Ok(D::new(D::UNIT.measure(total)));
        }

        let mut cursor = self.0.cursor::<TextSummary>(());
        cursor.seek(&OffsetPosition(offset), Bias::Right);
        let chunk = cursor.item().expect("in-bounds offset must have a chunk");
        let start = *cursor.start();
        let local = position - S::UNIT.measure(start);
        let byte = match S::UNIT {
            OffsetUnit::Bytes => local,
            OffsetUnit::Utf16 => select_bit(chunk.utf16_units, local),
            OffsetUnit::Utf32 => select_bit(chunk.scalar_starts, local),
        };
        if !chunk.text.is_char_boundary(byte) {
            return Err(TextError::NotScalarBoundary);
        }

        let mask = if byte == 0 {
            0
        } else {
            u128::MAX >> (128 - byte)
        };
        let prefix = TextSummary {
            bytes: start.bytes + byte,
            utf16: start.utf16 + (chunk.utf16_units & mask).count_ones() as usize,
            scalars: start.scalars + (chunk.scalar_starts & mask).count_ones() as usize,
        };
        Ok(D::new(D::UNIT.measure(prefix)))
    }

    /// Converts both endpoints of an ordered half-open range exactly.
    /// Ranges are validated against this string, including empty ranges.
    pub(crate) fn convert_range<S: TextOffset, D: TextOffset>(
        &self,
        range: Range<S>,
    ) -> Result<Range<D>, TextError> {
        if range.start > range.end {
            return Err(TextError::InvalidRange);
        }
        Ok(self.convert_offset(range.start)?..self.convert_offset(range.end)?)
    }
}

/// Finds the byte position of a zero-based set bit in a chunk bitmap.
/// For larger indices, population counts narrow the search to one byte.
fn select_bit(mut bitmap: u128, mut index: usize) -> usize {
    debug_assert!(index < bitmap.count_ones() as usize);
    if index < 8 {
        for _ in 0..index {
            bitmap &= bitmap - 1;
        }
        return bitmap.trailing_zeros() as usize;
    }
    let mut position = 0;
    for width in [64, 32, 16, 8] {
        let lower = bitmap & ((1u128 << width) - 1);
        let count = lower.count_ones() as usize;
        if index >= count {
            index -= count;
            bitmap >>= width;
            position += width;
        }
        if index == 0 {
            return position + bitmap.trailing_zeros() as usize;
        }
    }
    for _ in 0..index {
        bitmap &= bitmap - 1;
    }
    position + bitmap.trailing_zeros() as usize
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
}
