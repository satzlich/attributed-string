//! Persistent slicing, replacement, and attribute edits.

use std::{marker::PhantomData, num::NonZeroUsize, ops::Range, sync::Arc};

use sum_tree::{Bias, SumTree};

use super::{AttributeMap, AttributeRuns, PropertySet, Run};
use crate::ByteOffset;

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by attributed-string wrappers in a later step"
    )
)]
impl<M: AttributeMap, P: PropertySet<M, N>, const N: usize> AttributeRuns<M, P, N> {
    /// Returns a rebased slice of the given byte range.
    /// Panics if the range is reversed or out of bounds.
    pub(crate) fn substring(&self, range: Range<ByteOffset>) -> Self {
        self.assert_valid_range(&range);
        self.slice_validated(range)
    }

    /// Returns a snapshot with the range replaced by `replacement`.
    /// Panics if the range is invalid or the resulting byte length overflows.
    pub(crate) fn replace(&self, range: Range<ByteOffset>, replacement: &Self) -> Self {
        self.assert_valid_range(&range);
        (self.len_bytes() - (range.end.0 - range.start.0))
            .checked_add(replacement.len_bytes())
            .expect("resulting byte length overflows usize");

        if range.is_empty() && replacement.is_empty() {
            return self.clone();
        }
        let mut result = self.slice_validated(ByteOffset(0)..range.start);
        let suffix = self.slice_validated(range.end..ByteOffset(self.len_bytes()));
        result.append_coalesced(replacement.clone());
        result.append_coalesced(suffix);
        result
    }

    /// Replaces the complete maps in the given byte range.
    /// Panics if the range is reversed or out of bounds.
    pub(crate) fn set_attributes(&self, range: Range<ByteOffset>, attributes: M) -> Self {
        self.assert_valid_range(&range);
        if range.is_empty() {
            return self.clone();
        }
        let (current, current_range) = self.attributes_at(range.start);
        if range.end <= current_range.end && current == &attributes {
            return self.clone();
        }
        let replacement = Self::new_uniform(range.end.0 - range.start.0, attributes);
        self.replace(range, &replacement)
    }

    /// Overlays every association in `attributes` onto the maps in the range.
    /// Panics if the range is reversed or out of bounds.
    pub(crate) fn add_attributes(&self, range: Range<ByteOffset>, attributes: &M) -> Self
    where
        M::Key: Clone,
        M::Value: Clone,
    {
        self.assert_valid_range(&range);
        if range.is_empty() || attributes.iter().next().is_none() {
            return self.clone();
        }
        self.transform_attributes(range, |original, _| {
            let mut map = original.clone();
            for (key, value) in attributes.iter() {
                map.insert(key.clone(), value.clone());
            }
            Some(map)
        })
    }

    /// Inserts or replaces one attribute in each map in the range.
    /// Panics if the range is reversed or out of bounds.
    pub(crate) fn add_attribute(
        &self,
        range: Range<ByteOffset>,
        key: M::Key,
        value: M::Value,
    ) -> Self
    where
        M::Key: Clone,
        M::Value: Clone,
    {
        let mut entry = Some((key, value));
        self.transform_attributes(range, |original, last| {
            let (key, value) = if last {
                entry.take().expect("last run must have an attribute entry")
            } else {
                let (key, value) = entry.as_ref().expect("attribute entry must be available");
                (key.clone(), value.clone())
            };
            let mut map = original.clone();
            map.insert(key, value);
            Some(map)
        })
    }

    /// Removes one attribute from each map in the range.
    /// Panics if the range is reversed or out of bounds.
    pub(crate) fn remove_attribute(&self, range: Range<ByteOffset>, key: &M::Key) -> Self {
        self.transform_attributes(range, |original, _| {
            if original.get(key).is_none() {
                return None;
            }
            let mut map = original.clone();
            map.remove(key);
            Some(map)
        })
    }

    /// Slices a range that has already been checked against this snapshot.
    /// Complete interior subtrees are shared, while partial edge runs are rebuilt.
    fn slice_validated(&self, range: Range<ByteOffset>) -> Self {
        if range.is_empty() {
            return Self::new();
        }
        if range.start.0 == 0 && range.end.0 == self.len_bytes() {
            return self.clone();
        }

        let mut cursor = self.0.cursor::<ByteOffset>(());
        cursor.seek(&range.start, Bias::Right);
        let run = cursor.item().expect("nonempty slice must start in a run");
        let offset = range.start.0 - cursor.start().0;
        let mut result = SumTree::<Run<M, P, N>>::new(());
        if offset != 0 {
            let end = range.end.0.min(cursor.end().0);
            result.push(Self::fragment(run, end - range.start.0), ());
            if range.end.0 <= cursor.end().0 {
                return Self(result, PhantomData);
            }
            cursor.next();
        }

        result.append(cursor.slice(&range.end, Bias::Right), ());
        if let Some(run) = cursor.item() {
            let remaining = range.end.0 - cursor.start().0;
            if remaining != 0 {
                result.push(Self::fragment(run, remaining), ());
            }
        }
        Self(result, PhantomData)
    }

    /// Copies a run boundary while sharing its attribute map.
    /// The requested length must be positive.
    fn fragment(run: &Run<M, P, N>, byte_len: usize) -> Run<M, P, N> {
        Run::new(
            NonZeroUsize::new(byte_len).expect("run fragment must be nonempty"),
            Arc::clone(&run.attributes),
        )
    }

    /// Appends a canonical tree, merging equal maps at the seam.
    /// The inputs must each already have coalesced adjacent runs.
    fn append_coalesced(&mut self, other: Self) {
        let (Some(left), Some(right)) = (self.0.last(), other.0.first()) else {
            self.0.append(other.0, ());
            return;
        };
        if left.attributes != right.attributes {
            self.0.append(other.0, ());
            return;
        }

        let right_len = right.bytes.get();
        let merged_len = left
            .bytes
            .get()
            .checked_add(right_len)
            .expect("attribute byte length overflows usize");
        self.0.update_last(
            |last| last.bytes = NonZeroUsize::new(merged_len).expect("merged run must be nonempty"),
            (),
        );
        let mut cursor = other.0.cursor::<ByteOffset>(());
        cursor.seek(&ByteOffset(right_len), Bias::Right);
        self.0.append(cursor.suffix(), ());
    }

    /// Appends a run, merging it with an equal final run.
    /// The input run must have a positive byte length.
    fn push_coalesced(&mut self, run: Run<M, P, N>) {
        if let Some(last) = self.0.last()
            && last.attributes == run.attributes
        {
            let merged_len = last
                .bytes
                .get()
                .checked_add(run.bytes.get())
                .expect("attribute byte length overflows usize");
            self.0.update_last(
                |last| {
                    last.bytes = NonZeroUsize::new(merged_len).expect("merged run must be nonempty")
                },
                (),
            );
        } else {
            self.0.push(run, ());
        }
    }

    /// Transforms covered maps and preserves the snapshot when none change.
    /// `None` leaves an individual map unchanged; changed maps are coalesced.
    fn transform_attributes(
        &self,
        range: Range<ByteOffset>,
        mut transform: impl FnMut(&M, bool) -> Option<M>,
    ) -> Self {
        self.assert_valid_range(&range);
        if range.is_empty() {
            return self.clone();
        }

        let mut cursor = self.0.cursor::<ByteOffset>(());
        cursor.seek(&range.start, Bias::Right);
        let mut replacement = Self::new();
        let mut position = range.start.0;
        let mut changed = false;
        let mut unchanged_start = position;
        while position < range.end.0 {
            let run = cursor.item().expect("nonempty range must overlap a run");
            let end = cursor.end().0.min(range.end.0);
            let attributes = transform(run.attributes.as_ref(), end == range.end.0);
            if let Some(attributes) = attributes
                && attributes != *run.attributes
            {
                if unchanged_start < position {
                    replacement.append_coalesced(
                        self.slice_validated(ByteOffset(unchanged_start)..ByteOffset(position)),
                    );
                }
                changed = true;
                replacement.push_coalesced(Run::new(
                    NonZeroUsize::new(end - position).expect("covered run must be nonempty"),
                    Arc::new(attributes),
                ));
                unchanged_start = end;
            }
            position = end;
            if position < range.end.0 {
                cursor.next();
            }
        }
        if changed {
            if unchanged_start < range.end.0 {
                replacement
                    .append_coalesced(self.slice_validated(ByteOffset(unchanged_start)..range.end));
            }
            self.replace(range, &replacement)
        } else {
            self.clone()
        }
    }
}
