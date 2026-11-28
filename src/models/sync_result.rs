//! Result returned by a synchronization run.

use crate::models::{release_event::ReleaseEvent, sync_summary::SyncSummary};

/// Counters plus the events generated during a sync.
///
/// The events have already been enqueued in `notifications`; they are
/// returned for logging only.
#[derive(Debug, Default)]
pub struct SyncResult {
    /// Counters by outcome.
    pub summary: SyncSummary,
    /// Events generated (new and updated releases).
    pub events: Vec<ReleaseEvent>,
}
