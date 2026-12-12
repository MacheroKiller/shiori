//! AniList implementation of [`ReleaseProvider`].

use async_trait::async_trait;

use crate::{
    clients::{
        anilist::queries::{ANIME_BY_IDS, UPCOMING_ANIME},
        anilist_client::{AniListClient, AniListError},
    },
    models::{
        anilist::{Media, UpcomingAnimeResponse},
        release::{Release, ReleaseDate, ReleaseSource, STATUS_FINISHED},
    },
    provider::release_provider::ReleaseProvider,
};

/// Maximum page size allowed by AniList, also used as the number of IDs per
/// `ANIME_BY_IDS` request.
const PAGE_SIZE: usize = 50;

/// Fetches anime from AniList and maps them to [`Release`].
pub struct AniListService {
    anilist_client: AniListClient,
}

impl AniListService {
    /// Creates the service.
    pub fn new(anilist_client: AniListClient) -> Self {
        Self { anilist_client }
    }

    /// Returns every not-yet-released anime that has a complete start date.
    ///
    /// Walks all pages of [`UPCOMING_ANIME`] (50 items per page) until
    /// `hasNextPage` is `false`. Pages are requested back to back, with no
    /// delay between them. See [`Self::to_release`] for the mapping.
    ///
    /// # Errors
    ///
    /// Returns the first [`AniListError`] encountered; releases collected from
    /// previous pages are discarded.
    pub async fn get_upcoming_anime(&self) -> Result<Vec<Release>, AniListError> {
        let mut releases = Vec::new();
        let mut current_page = 1;

        loop {
            let variables = serde_json::json!({
                "page": current_page,
                "perPage": PAGE_SIZE,
            });

            let response = self
                .anilist_client
                .execute::<UpcomingAnimeResponse, _>(UPCOMING_ANIME, &variables)
                .await?;

            releases.extend(response.page.media.iter().filter_map(Self::to_release));

            if !response.page.page_info.has_next_page {
                break;
            }

            current_page = response.page.page_info.current_page + 1;
        }

        Ok(releases)
    }

    /// Returns the anime with the given AniList IDs, whatever their status.
    ///
    /// IDs are requested in chunks of 50 with [`ANIME_BY_IDS`]. IDs unknown to
    /// AniList (e.g. deleted entries) and anime whose start date became
    /// incomplete are silently missing from the result.
    ///
    /// # Errors
    ///
    /// Returns the first [`AniListError`] encountered.
    pub async fn get_anime_by_ids(&self, ids: &[u32]) -> Result<Vec<Release>, AniListError> {
        let mut releases = Vec::new();

        for chunk in ids.chunks(PAGE_SIZE) {
            let variables = serde_json::json!({
                "ids": chunk,
                "page": 1,
                "perPage": PAGE_SIZE,
            });

            let response = self
                .anilist_client
                .execute::<UpcomingAnimeResponse, _>(ANIME_BY_IDS, &variables)
                .await?;

            releases.extend(response.page.media.iter().filter_map(Self::to_release));
        }

        Ok(releases)
    }

    /// Maps an AniList entry to a [`Release`].
    ///
    /// - Returns `None` when the start date lacks year, month or day: such
    ///   releases get no season and are not stored.
    /// - Title: English, then romaji, then `"No title registered!"`.
    /// - Image: banner, then extra-large cover, then large cover.
    /// - Aired episodes: `nextAiringEpisode - 1` when an episode is scheduled
    ///   (`0` before the premiere); the total episode count when the anime is
    ///   `FINISHED`; otherwise unknown (`None`).
    fn to_release(media: &Media) -> Option<Release> {
        let start_date = media.start_date.as_ref()?;

        if start_date.year.is_none() || start_date.month.is_none() || start_date.day.is_none() {
            return None;
        }

        let image_url = media
            .banner_image
            .clone()
            .or_else(|| {
                media
                    .cover_image
                    .as_ref()
                    .and_then(|image| image.extra_large.clone())
            })
            .or_else(|| {
                media
                    .cover_image
                    .as_ref()
                    .and_then(|image| image.large.clone())
            });

        let aired_episodes = match &media.next_airing_episode {
            Some(next) => Some(next.episode.saturating_sub(1)),
            None if media.status == STATUS_FINISHED => media.episodes,
            None => None,
        };

        Some(Release {
            id: None,
            external_id: media.id,
            source: ReleaseSource::AniList,
            title: media
                .title
                .english
                .as_deref()
                .or(media.title.romaji.as_deref())
                .unwrap_or("No title registered!")
                .to_string(),
            description: media.description.clone(),
            genres: media.genres.clone(),
            image_url,
            release_date: Some(ReleaseDate {
                year: start_date.year,
                month: start_date.month,
                day: start_date.day,
            }),
            status: media.status.clone(),
            episodes: media.episodes,
            aired_episodes,
            duration: media.duration,
            last_provider_update: Some(media.updated_at),
            season_id: None,
        })
    }
}

/// Exposes [`AniListService`] through the generic provider interface.
#[async_trait]
impl ReleaseProvider for AniListService {
    fn source(&self) -> ReleaseSource {
        ReleaseSource::AniList
    }

    async fn fetch_releases(
        &self,
    ) -> Result<Vec<Release>, Box<dyn std::error::Error + Send + Sync>> {
        Ok(self.get_upcoming_anime().await?)
    }

    async fn fetch_by_ids(
        &self,
        ids: &[u32],
    ) -> Result<Vec<Release>, Box<dyn std::error::Error + Send + Sync>> {
        Ok(self.get_anime_by_ids(ids).await?)
    }
}
