//! The [`ReleaseProvider`] trait.

use async_trait::async_trait;

use crate::models::release::{Release, ReleaseSource};

/// A source of releases (AniList today, TMDB in the future).
///
/// `ReleaseSyncService` depends on this trait instead of a concrete client,
/// so new providers can be added without changing the synchronization logic.
/// `#[async_trait]` is used so the trait can be used as a trait object
/// (`Box<dyn ReleaseProvider + Send + Sync>`).
#[async_trait]
pub trait ReleaseProvider {
    /// The source every release of this provider carries; used to select the
    /// stored releases that this provider must track.
    fn source(&self) -> ReleaseSource;

    /// Discovers releases: fetches the provider's current list of upcoming
    /// releases, already mapped to the domain [`Release`] model.
    ///
    /// # Errors
    ///
    /// Any provider error (network, API, parsing), boxed.
    async fn fetch_releases(
        &self,
    ) -> Result<Vec<Release>, Box<dyn std::error::Error + Send + Sync>>;

    /// Tracks known releases: fetches the releases with the given provider
    /// IDs, whatever their status. IDs the provider no longer knows are
    /// missing from the result.
    ///
    /// # Errors
    ///
    /// Any provider error (network, API, parsing), boxed.
    async fn fetch_by_ids(
        &self,
        ids: &[u32],
    ) -> Result<Vec<Release>, Box<dyn std::error::Error + Send + Sync>>;
}
