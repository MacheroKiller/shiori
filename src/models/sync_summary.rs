//! Counters for a single synchronization run.

/// Number of releases processed in a sync, by outcome.
#[derive(Default, Debug)]
pub struct SyncSummary {
    /// Releases received from the provider.
    pub total_received: u64,
    /// Releases inserted for the first time.
    pub inserted: u64,
    /// Releases with at least one detected change.
    ///
    /// Note: `ReleaseRepository::sync_many` does not increment this counter
    /// yet, so it always reports 0.
    pub updated: u64,
    /// Existing releases with no changes.
    pub unchanged: u64,
}
