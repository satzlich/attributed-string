//! Mutable attributed-string snapshots.

use super::string::AttributedString;
use crate::{AttributeMap, NoProperties, Off, PropertySet, big_string::metrics::Counter};

mod edit;
mod property;
mod query;

/// A mutable handle that publishes persistent attributed-string snapshots.
pub struct MutableAttributedString<
    M: AttributeMap,
    L: Counter = Off,
    T: Counter = Off,
    P: PropertySet<M, N> = NoProperties,
    const N: usize = 0,
> {
    current: AttributedString<M, L, T, P, N>,
}

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    MutableAttributedString<M, L, T, P, N>
{
    /// Creates a uniformly attributed string. Empty text has no runs.
    pub fn new(text: &str, attributes: M) -> Self {
        Self {
            current: AttributedString::new(text, attributes),
        }
    }

    /// Returns an immutable snapshot of the current value.
    pub fn to_immutable(&self) -> AttributedString<M, L, T, P, N> {
        self.current.clone()
    }
}

impl<M: AttributeMap, L: Counter, T: Counter, P: PropertySet<M, N>, const N: usize>
    AttributedString<M, L, T, P, N>
{
    /// Creates a mutable handle sharing this immutable snapshot.
    pub fn to_mutable(&self) -> MutableAttributedString<M, L, T, P, N> {
        MutableAttributedString {
            current: self.clone(),
        }
    }
}
