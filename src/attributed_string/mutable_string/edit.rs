//! Attribute edits for mutable attributed strings.

use std::ops::Range;

use super::MutableAttributedString;
use crate::{
    AttributeMap, PropertySet,
    big_string::{coordinates::TextOffset, metrics::Counter},
};

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    MutableAttributedString<M, L, T, P, N>
{
    /// Replaces all complete maps in the outward-normalized range.
    pub fn set_attributes<O: TextOffset>(&mut self, range: Range<O>, attributes: M) {
        let range = self.current.text.normalize_edit_range(range);
        let updated = self.current.runs.set_attributes(range, attributes);
        self.current.runs = updated;
    }

    /// Overlays every association in `attributes` onto maps in the range.
    pub fn add_attributes<O: TextOffset>(&mut self, range: Range<O>, attributes: &M)
    where
        M::Key: Clone,
        M::Value: Clone,
    {
        let range = self.current.text.normalize_edit_range(range);
        let updated = self.current.runs.add_attributes(range, attributes);
        self.current.runs = updated;
    }

    /// Inserts or replaces one attribute in each map in the range.
    pub fn add_attribute<O: TextOffset>(&mut self, range: Range<O>, key: M::Key, value: M::Value)
    where
        M::Key: Clone,
        M::Value: Clone,
    {
        let range = self.current.text.normalize_edit_range(range);
        let updated = self.current.runs.add_attribute(range, key, value);
        self.current.runs = updated;
    }

    /// Removes one attribute from each map in the range.
    pub fn remove_attribute<O: TextOffset>(&mut self, range: Range<O>, key: &M::Key) {
        let range = self.current.text.normalize_edit_range(range);
        let updated = self.current.runs.remove_attribute(range, key);
        self.current.runs = updated;
    }
}
