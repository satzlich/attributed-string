//! Attribute edits for mutable attributed strings.

use std::ops::Range;

use super::super::string::AttributedString;
use super::MutableAttributedString;
use crate::{
    AttributeMap, BigString, ByteOffset, PropertySet, attribute_runs::runs::AttributeRuns,
    big_string::metrics::Counter,
};

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    MutableAttributedString<M, L, T, P, N>
{
    /// Replaces all complete maps in the exact byte range.
    /// Use [`crate::BigString::normalize_edit_range`] when endpoints may fall inside UTF-8 characters.
    pub fn set_attributes(&mut self, range: Range<ByteOffset>, attributes: M) {
        let updated = self.current.runs.set_attributes(range, attributes);
        self.current.runs = updated;
    }

    /// Overlays every association in `attributes` onto maps in the exact byte range.
    /// Use [`crate::BigString::normalize_edit_range`] when endpoints may fall inside UTF-8 characters.
    pub fn add_attributes(&mut self, range: Range<ByteOffset>, attributes: &M)
    where
        M::Key: Clone,
        M::Value: Clone,
    {
        let updated = self.current.runs.add_attributes(range, attributes);
        self.current.runs = updated;
    }

    /// Inserts or replaces one attribute in each map in the exact byte range.
    /// Use [`crate::BigString::normalize_edit_range`] when endpoints may fall inside UTF-8 characters.
    pub fn add_attribute(&mut self, range: Range<ByteOffset>, key: M::Key, value: M::Value)
    where
        M::Key: Clone,
        M::Value: Clone,
    {
        let updated = self.current.runs.add_attribute(range, key, value);
        self.current.runs = updated;
    }

    /// Removes one attribute from each map in the exact byte range.
    /// Use [`crate::BigString::normalize_edit_range`] when endpoints may fall inside UTF-8 characters.
    pub fn remove_attribute(&mut self, range: Range<ByteOffset>, key: &M::Key) {
        let updated = self.current.runs.remove_attribute(range, key);
        self.current.runs = updated;
    }

    /// Replaces the character-aligned byte range with uniformly attributed plain text.
    /// Inserted text inherits the effective range's first map, or the adjacent map
    /// at an insertion point. An empty document supplies `M::new()`.
    /// Panics if the range is invalid, not character-aligned, or the resulting byte length
    /// overflows.
    pub fn replace_text(&mut self, range: Range<ByteOffset>, replacement: &str) {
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

    /// Replaces the character-aligned byte range with an attributed snapshot.
    /// Panics if the range is invalid, not character-aligned, or the resulting byte length
    /// overflows.
    pub fn replace_attributed(
        &mut self,
        range: Range<ByteOffset>,
        replacement: &AttributedString<M, L, T, P, N>,
    ) {
        let updated_text = self.current.text.replace(range.clone(), &replacement.text);
        let updated_runs = self.current.runs.replace(range, &replacement.runs);
        self.current = AttributedString {
            text: updated_text,
            runs: updated_runs,
        };
    }
}
