//! Attribute edits for mutable attributed strings.

use std::ops::Range;

use super::super::string::AttributedString;
use super::MutableAttributedString;
use crate::{
    AttributeMap, BigString, ByteOffset, PropertySet,
    attribute_runs::runs::AttributeRuns,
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

    /// Replaces the outward-normalized range with uniformly attributed plain text.
    /// Inserted text inherits the effective range's first map, or the adjacent map
    /// at an insertion point. An empty document supplies `M::new()`.
    /// Panics if the range is invalid or the resulting byte length overflows.
    pub fn replace_text<O: TextOffset>(&mut self, range: Range<O>, replacement: &str) {
        let range = self.current.text.normalize_edit_range(range);
        let inherited = if range.start < range.end {
            self.current.runs.attributes_at(range.start).0.clone()
        } else if range.start.0 > 0 {
            self.current
                .runs
                .attributes_at(ByteOffset(range.start.0 - 1))
                .0
                .clone()
        } else if range.start < ByteOffset(self.current.text.len_bytes()) {
            self.current.runs.attributes_at(range.start).0.clone()
        } else {
            M::new()
        };

        let replacement_text = BigString::from_text(replacement);
        let replacement_runs = AttributeRuns::new_uniform(replacement_text.len_bytes(), inherited);
        let updated_text = self.current.text.replace(range.clone(), &replacement_text);
        let updated_runs = self.current.runs.replace(range, &replacement_runs);
        self.current = AttributedString {
            text: updated_text,
            runs: updated_runs,
        };
    }

    /// Replaces the outward-normalized range with an attributed snapshot.
    /// Panics if the range is invalid or the resulting byte length overflows.
    pub fn replace_attributed<O: TextOffset>(
        &mut self,
        range: Range<O>,
        replacement: &AttributedString<M, L, T, P, N>,
    ) {
        let range = self.current.text.normalize_edit_range(range);
        let updated_text = self.current.text.replace(range.clone(), &replacement.text);
        let updated_runs = self.current.runs.replace(range, &replacement.runs);
        self.current = AttributedString {
            text: updated_text,
            runs: updated_runs,
        };
    }
}
