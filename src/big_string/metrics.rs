//! Static policies for optional text metrics.

use std::{fmt::Debug, marker::PhantomData, ops::Range};
use sum_tree::Bias;

use super::{BigString, ByteOffset, TextError, TextOffset, TextSummary, edit::BytePosition};

mod sealed {
    pub trait Sealed {}
    pub trait Available {}
    pub trait Newlines {}
    pub trait Tabs {}
}

/// Disables an optional metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Off;

/// Enables an optional metric.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct On;

impl sealed::Sealed for Off {}
impl sealed::Sealed for On {}

/// Defines storage and accumulation for an enabled or disabled count.
pub(crate) trait Toggle: sealed::Sealed + Copy + Debug + Default + Eq {
    /// The count's storage, or a zero-sized value when disabled.
    type Count: Copy + Debug + Default + Eq;

    /// Counts the selected byte when enabled.
    fn count(text: &str, byte: u8) -> Self::Count;
    /// Adds two counts when enabled.
    fn add(total: &mut Self::Count, other: Self::Count);
}

impl Toggle for Off {
    type Count = ();

    fn count(_: &str, _: u8) {}

    fn add(_: &mut (), _: ()) {}
}

impl Toggle for On {
    type Count = usize;

    fn count(text: &str, byte: u8) -> usize {
        text.bytes().filter(|&value| value == byte).count()
    }

    fn add(total: &mut usize, other: usize) {
        *total += other;
    }
}

/// Independently selects grapheme, newline, and tab metrics.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Metrics<G: Toggle, N: Toggle, T: Toggle>(PhantomData<(G, N, T)>);

/// The default policy, with no optional metrics.
pub(crate) type Basic = Metrics<Off, Off, Off>;

impl<G: Toggle, N: Toggle, T: Toggle> sealed::Sealed for Metrics<G, N, T> {}

/// A sealed configuration for the optional text metrics.
pub(crate) trait MetricPolicy: sealed::Sealed + Copy + Debug + Default + Eq {
    /// The newline count policy.
    type Newlines: Toggle;
    /// The tab count policy.
    type Tabs: Toggle;
}

impl<G: Toggle, N: Toggle, T: Toggle> MetricPolicy for Metrics<G, N, T> {
    type Newlines = N;
    type Tabs = T;
}

/// A policy whose promised metrics are implemented and may be constructed.
pub(crate) trait AvailablePolicy: MetricPolicy + sealed::Available {}

impl<N: Toggle, T: Toggle> sealed::Available for Metrics<Off, N, T> {}
impl<N: Toggle, T: Toggle> AvailablePolicy for Metrics<Off, N, T> {}

/// A policy that tracks U+000A occurrences.
pub(crate) trait TrackNewlines: AvailablePolicy + sealed::Newlines {
    /// Reads the enabled newline count.
    fn newline_count(count: <Self::Newlines as Toggle>::Count) -> usize;
}

impl<T: Toggle> sealed::Newlines for Metrics<Off, On, T> {}
impl<T: Toggle> TrackNewlines for Metrics<Off, On, T> {
    fn newline_count(count: usize) -> usize {
        count
    }
}

/// A policy that tracks U+0009 occurrences.
pub(crate) trait TrackTabs: AvailablePolicy + sealed::Tabs {
    /// Reads the enabled tab count.
    fn tab_count(count: <Self::Tabs as Toggle>::Count) -> usize;
}

impl<N: Toggle> sealed::Tabs for Metrics<Off, N, On> {}
impl<N: Toggle> TrackTabs for Metrics<Off, N, On> {
    fn tab_count(count: usize) -> usize {
        count
    }
}

impl<P: AvailablePolicy> BigString<P> {
    /// Counts a tracked byte before a previously validated byte position.
    fn count_prefix(
        &self,
        offset: usize,
        byte: u8,
        count: impl Fn(TextSummary<P>) -> usize,
    ) -> usize {
        if offset == self.summary().bytes {
            return count(self.summary());
        }
        let mut cursor = self.0.cursor::<TextSummary<P>>(());
        cursor.seek(&BytePosition(offset), Bias::Right);
        let chunk = cursor.item().expect("in-bounds offset must have a chunk");
        let start = *cursor.start();
        count(start)
            + chunk.text.as_bytes()[..offset - start.bytes]
                .iter()
                .filter(|&&value| value == byte)
                .count()
    }
}

impl<P: TrackNewlines> BigString<P> {
    /// Returns the number of U+000A characters.
    pub(crate) fn newline_count(&self) -> usize {
        P::newline_count(self.summary().newlines)
    }

    /// Counts U+000A characters within a validated half-open range.
    pub(crate) fn newline_count_in<O: TextOffset>(
        &self,
        range: Range<O>,
    ) -> Result<usize, TextError> {
        let range = self.convert_range::<O, ByteOffset>(range)?;
        let count = |summary: TextSummary<P>| P::newline_count(summary.newlines);
        Ok(self.count_prefix(range.end.0, b'\n', count)
            - self.count_prefix(range.start.0, b'\n', count))
    }
}

impl<P: TrackTabs> BigString<P> {
    /// Returns the number of U+0009 characters.
    pub(crate) fn tab_count(&self) -> usize {
        P::tab_count(self.summary().tabs)
    }

    /// Counts U+0009 characters within a validated half-open range.
    pub(crate) fn tab_count_in<O: TextOffset>(&self, range: Range<O>) -> Result<usize, TextError> {
        let range = self.convert_range::<O, ByteOffset>(range)?;
        let count = |summary: TextSummary<P>| P::tab_count(summary.tabs);
        Ok(self.count_prefix(range.end.0, b'\t', count)
            - self.count_prefix(range.start.0, b'\t', count))
    }
}
