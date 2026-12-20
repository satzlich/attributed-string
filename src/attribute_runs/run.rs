use std::{num::NonZeroUsize, sync::Arc};

use sum_tree::Item;

use super::{AttributeMap, summary::RunSummary};

/// A nonempty byte span sharing one complete attribute map.
#[derive(Clone, Debug)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "used by attribute-run integration in later steps")
)]
pub(super) struct Run<M: AttributeMap> {
    /// The positive length of the span in UTF-8 bytes.
    pub(super) bytes: NonZeroUsize,
    /// The map shared by snapshots and run fragments.
    pub(super) attributes: Arc<M>,
}

impl<M: AttributeMap> Item for Run<M> {
    type Summary = RunSummary;

    fn summary(&self, _: ()) -> RunSummary {
        RunSummary {
            bytes: self.bytes.get(),
            run_count: 1,
            counts: [],
        }
    }
}
