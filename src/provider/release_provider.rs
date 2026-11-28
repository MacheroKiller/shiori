//! The [`ReleaseProvider`] trait.

use async_trait::async_trait;

use crate::models::release::Release;

/// A source of releases (AniList today, TMDB in the future).
///
/// `ReleaseSyncService` depends on this trait instead of a concrete client,
/// so new providers can be added without changing the synchronization logic.
/// `#[async_trait]` is used so the trait can be used as a trait object
/// (`Box<dyn ReleaseProvider + Send + Sync>`).
#[async_trait]
pub trait ReleaseProvider {
    /// Fetches the current list of releases from the provider, already mapped
    /// to the domain [`Release`] model.
    ///
    /// # Errors
    ///
    /// Any provider error (network, API, parsing), boxed.
    async fn fetch_releases(
        &self,
    ) -> Result<Vec<Release>, Box<dyn std::error::Error + Send + Sync>>;
}
