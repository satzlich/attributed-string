//! Coordinate conversions for persistent text.

use std::{cmp::Ordering, marker::PhantomData, ops::Range};
use sum_tree::{Bias, Dimension, SeekTarget};

use super::super::coordinates::{OffsetUnit, select_bit};
use super::{BigString, Counter, TextOffset, TextSummary};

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
