use std::{marker::PhantomData, num::NonZeroUsize, sync::Arc};

use sum_tree::Item;

use super::{AttributeMap, NoProperties, PropertySet, summary::RunSummary};

/// A nonempty byte span sharing one complete attribute map.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by attribute-run integration in later steps")
)]
pub(super) struct Run<M: AttributeMap, P: PropertySet<M, N> = NoProperties, const N: usize = 0> {
    /// The positive length of the span in UTF-8 bytes.
    pub(super) bytes: NonZeroUsize,
    /// The map shared by snapshots and run fragments.
    pub(super) attributes: Arc<M>,
    pub(super) property: PhantomData<P>,
}

impl<M: AttributeMap, P: PropertySet<M, N>, const N: usize> Clone for Run<M, P, N> {
    fn clone(&self) -> Self {
        Self {
            bytes: self.bytes,
            attributes: Arc::clone(&self.attributes),
            property: PhantomData,
        }
    }
}

impl<M: AttributeMap, P: PropertySet<M, N>, const N: usize> std::fmt::Debug for Run<M, P, N>
where
    M: std::fmt::Debug,
{
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Run")
            .field("bytes", &self.bytes)
            .field("attributes", &self.attributes)
            .finish()
    }
}

impl<M: AttributeMap, P: PropertySet<M, N>, const N: usize> Run<M, P, N> {
    pub(super) fn new(bytes: NonZeroUsize, attributes: Arc<M>) -> Self {
        Self {
            bytes,
            attributes,
            property: PhantomData,
        }
    }
}

impl<M: AttributeMap, P: PropertySet<M, N>, const N: usize> Item for Run<M, P, N> {
    type Summary = RunSummary<N>;

    fn summary(&self, _: ()) -> RunSummary<N> {
        RunSummary {
            bytes: self.bytes.get(),
            run_count: 1,
            counts: P::counts(self.attributes.as_ref()),
        }
    }
}
