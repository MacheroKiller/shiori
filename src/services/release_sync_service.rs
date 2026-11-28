//! Orchestrates one synchronization run.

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

    /// Runs a full synchronization.
    ///
    /// All releases are written in a single database transaction (see
    /// `ReleaseRepository::sync_many`), so a failure leaves the database
    /// unchanged and no notifications are enqueued.
    ///
    /// # Errors
    ///
    /// Provider errors (network, AniList) or database errors, boxed.
    pub async fn sync(&self) -> Result<SyncResult, Box<dyn std::error::Error + Send + Sync>> {
        let releases = self.provider.fetch_releases().await?;

        let summary = self.release_repository.sync_many(releases).await?;

        Ok(summary)
    }
}
