//! DTOs for the AniList GraphQL API.
//!
//! These types mirror the JSON returned by AniList and are converted into the
//! provider-independent [`Release`](crate::models::release::Release) model by
//! `services::anilist_service`. AniList uses camelCase, so most fields are
//! renamed with `#[serde(rename = "...")]`.

use serde::{Deserialize, Serialize};

/// GraphQL request body: `{ "query": ..., "variables": ... }`.
#[derive(Debug, Serialize)]

pub struct AniListRequest<T> {
    /// GraphQL query document.
    pub query: String,
    /// Query variables, serialized as a JSON object.
    pub variables: T,
}

/// GraphQL response envelope.
///
/// Per the GraphQL spec, a response can contain `data`, `errors`, or both.
#[derive(Debug, Deserialize)]
pub struct AniListResponse<T> {
    /// Query result, when the query succeeded (fully or partially).
    pub data: Option<T>,
    /// Errors reported by the GraphQL server.
    pub errors: Option<Vec<GraphQLError>>,
}

/// A single GraphQL error entry.
#[derive(Debug, Deserialize)]

pub struct GraphQLError {
    /// Error message returned by AniList.
    pub message: String,
}

/// Response wrapper for a single-`Media` query.
///
/// Not used by the current queries; kept for future lookups by ID.
#[derive(Debug, Deserialize)]
pub struct MediaResponse {
    #[serde(rename = "Media")]
    pub media: Media,
}

/// An AniList media entry (anime).
#[derive(Debug, Deserialize)]
pub struct Media {
    /// AniList media ID; stored as `releases.external_id`.
    pub id: u32,
    /// Titles in the available languages.
    pub title: MediaTitle,
    /// Start (premiere) date; any component may be unknown.
    #[serde(rename = "startDate")]
    pub start_date: Option<MediaDate>,
    /// End date. Not requested by the current query.
    #[serde(rename = "endDate")]
    pub end_date: Option<MediaDate>,
    /// AniList season (`WINTER`, `SPRING`, `SUMMER`, `FALL`). Not used:
    /// Shiori computes its own calendar season from `start_date`.
    pub season: Option<String>,
    /// Year of the AniList season. Not used.
    #[serde(rename = "seasonYear")]
    pub season_year: Option<u32>,
    /// Release status, e.g. `NOT_YET_RELEASED`, `RELEASING`, `FINISHED`.
    pub status: String,
    /// Genre names.
    pub genres: Vec<String>,
    /// Synopsis. May still contain `<br>`/`<i>` tags even with `asHtml: false`.
    pub description: Option<String>,
    /// Total number of episodes, when announced.
    pub episodes: Option<u32>,

    /// Cover images in different sizes.
    #[serde(rename = "coverImage")]
    pub cover_image: Option<MediaImage>,

    /// Wide banner image URL; preferred for Telegram photos.
    #[serde(rename = "bannerImage")]
    pub banner_image: Option<String>,

    /// Unix timestamp (seconds) of the last AniList update.
    #[serde(rename = "updatedAt")]
    pub updated_at: u64,
    /// Episode duration in minutes.
    pub duration: Option<u32>,
}

/// Cover image URLs.
#[derive(Debug, Deserialize)]
pub struct MediaImage {
    /// Large cover URL.
    pub large: Option<String>,
    /// Extra-large cover URL (AniList field `extraLarge`).
    pub extra_large: Option<String>,
}

/// Media titles.
#[derive(Debug, Deserialize)]
pub struct MediaTitle {
    /// Romanized title.
    pub romaji: Option<String>,
    /// Official English title.
    pub english: Option<String>,
    /// Title in the original language. Not used.
    pub native: Option<String>,
}

/// A possibly incomplete date.
#[derive(Debug, Deserialize)]
pub struct MediaDate {
    /// Year, if known.
    pub year: Option<u32>,
    /// Month (1-12), if known.
    pub month: Option<u32>,
    /// Day of month, if known.
    pub day: Option<u32>,
}

/// `data` payload of the `UPCOMING_ANIME` query.
#[derive(Debug, Deserialize)]
pub struct UpcomingAnimeResponse {
    #[serde(rename = "Page")]
    pub page: AnimePage,
}

/// One page of media results.
#[derive(Debug, Deserialize)]
pub struct AnimePage {
    /// Media entries in this page.
    pub media: Vec<Media>,

    /// Pagination information.
    #[serde(rename = "pageInfo")]
    pub page_info: PageInfo,
}

/// AniList pagination information.
#[derive(Debug, Deserialize)]
pub struct PageInfo {
    /// Number of the current page.
    #[serde(rename = "currentPage")]
    pub current_page: u32,

    /// Whether another page is available.
    #[serde(rename = "hasNextPage")]
    pub has_next_page: bool,
}
