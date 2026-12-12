//! Orchestrates one synchronization run: discovery plus tracking.
//!
//! - **Discovery:** the provider's list of upcoming releases
//!   ([`ReleaseProvider::fetch_releases`]); new entries become `NewRelease`.
//! - **Tracking:** stored releases whose season of origin is `Active` or
//!   `Completed` and whose status is not terminal, fetched again by ID
//!   ([`ReleaseProvider::fetch_by_ids`]) so status changes and new episodes
//!   are detected after they leave the upcoming list. IDs already returned
//!   by discovery are not requested twice.
//!
//! Both lists are persisted together in one transaction, sorted by release
//! date (oldest first), so their notifications are enqueued, and therefore
//! sent, in ascending date order.

use std::collections::HashSet;

use crate::{
    models::sync_result::SyncResult, provider::release_provider::ReleaseProvider,
    repositories::release_repository::ReleaseRepository,
};

/// Fetches releases from a [`ReleaseProvider`] and persists them through the
/// [`ReleaseRepository`].
pub struct ReleaseSyncService {
    provider: Box<dyn ReleaseProvider + Send + Sync>,
    release_repository: ReleaseRepository,
}

impl ReleaseSyncService {
    /// Creates the service from any provider implementation.
    pub fn new(
        provider: Box<dyn ReleaseProvider + Send + Sync>,
        release_repository: ReleaseRepository,
    ) -> Self {
        Self {
            provider,
            release_repository,
        }
    }

    /// Runs a full synchronization (discovery, then tracking).
    ///
    /// All releases are written in a single database transaction (see
    /// `ReleaseRepository::sync_many`), so a failure leaves the database
    /// unchanged and no notifications are enqueued.
    ///
    /// # Errors
    ///
    /// Provider errors (network, AniList) or database errors, boxed.
    pub async fn sync(&self) -> Result<SyncResult, Box<dyn std::error::Error + Send + Sync>> {
        let mut releases = self.provider.fetch_releases().await?;

        let discovered: HashSet<u32> = releases.iter().map(|release| release.external_id).collect();

        let tracked_ids: Vec<u32> = self
            .release_repository
            .find_tracked_external_ids(self.provider.source())
            .await?
            .into_iter()
            .filter(|id| !discovered.contains(id))
            .collect();

        let tracked = if tracked_ids.is_empty() {
            Vec::new()
        } else {
            self.provider.fetch_by_ids(&tracked_ids).await?
        };

        let tracked_requested = tracked_ids.len() as u64;
        let tracked_received = tracked.len() as u64;

        releases.extend(tracked);

        // Ascending release date; the sort is stable, so releases with the
        // same date keep the provider order.
        releases.sort_by_key(|release| {
            release
                .release_date
                .as_ref()
                .map(|date| (date.year, date.month, date.day))
        });

        let mut result = self.release_repository.sync_many(releases).await?;

        result.summary.tracked_requested = tracked_requested;
        result.summary.tracked_received = tracked_received;

        Ok(result)
    }
}
