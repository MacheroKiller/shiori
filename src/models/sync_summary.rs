//! Counters for a single synchronization run.

/// Number of releases processed in a sync, by outcome.
#[derive(Default, Debug)]
pub struct SyncSummary {
    /// Releases received from the provider.
    pub total_received: u64,
    /// Releases inserted for the first time.
    pub inserted: u64,
    /// Releases with at least one detected change.
    pub updated: u64,
    /// Existing releases with no changes.
    pub unchanged: u64,
    /// Stored releases requested from the provider for tracking (not
    /// already returned by discovery).
    pub tracked_requested: u64,
    /// Tracked releases actually returned by the provider; fewer than
    /// `tracked_requested` means some IDs are gone or lost their full date.
    pub tracked_received: u64,
    /// `EpisodeAired` events enqueued (duplicates excluded).
    pub episodes_aired: u64,
}
