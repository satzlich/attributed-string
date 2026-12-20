//! Tracked property query forwarding for mutable attributed strings.

use std::ops::Range;

use super::MutableAttributedString;
use crate::{AttributeMap, ByteOffset, Property, PropertySet, big_string::metrics::Counter};

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    MutableAttributedString<M, L, T, P, N>
{
    /// Returns the number of canonical runs matching a tracked property.
    pub fn property_run_count<Prop: Property<M>>(&self) -> usize {
        self.current.property_run_count::<Prop>()
    }

    /// Returns the number of matching canonical runs intersecting `range`.
    /// Panics if the range is reversed or out of bounds.
    pub fn property_run_count_in<Prop: Property<M>>(&self, range: Range<ByteOffset>) -> usize {
        self.current.property_run_count_in::<Prop>(range)
    }

    /// Returns the matching map and its complete canonical range at `position`.
    /// Returns `None` when the containing run does not match.
    /// Panics if the position is at or beyond the end.
    pub fn property_run_at<Prop: Property<M>>(
        &self,
        position: ByteOffset,
    ) -> Option<(&M, Range<ByteOffset>)> {
        self.current.property_run_at::<Prop>(position)
    }

    /// Iterates over matching canonical runs, clipped to `range`.
    /// Panics if the range is reversed or out of bounds.
    pub fn property_runs<'a, Prop: Property<M> + 'a>(
        &'a self,
        range: Range<ByteOffset>,
    ) -> impl Iterator<Item = (Range<ByteOffset>, &'a M)> + 'a {
        self.current.property_runs::<Prop>(range)
    }
}
