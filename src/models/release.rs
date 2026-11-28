//! Provider-independent release model.
//!
//! A [`Release`] is the common representation every provider maps into. It
//! is also serialized into the notification payload (JSONB), so changes to
//! its fields affect notifications already stored in the queue.

use serde::{Deserialize, Serialize};

/// External provider a release comes from.
///
/// The `Debug` representation (`"AniList"`, `"TMDB"`) is stored in
/// `releases.source` and must match the `chk_releases_source` constraint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReleaseSource {
    /// AniList GraphQL API.
    AniList,
    /// The Movie Database (planned).
    TMDB,
}

/// A release date in which any component may be unknown.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseDate {
    /// Year, if known.
    pub year: Option<u32>,
    /// Month (1-12), if known.
    pub month: Option<u32>,
    /// Day of month, if known.
    pub day: Option<u32>,
}

/// A release as reported by a provider.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Release {
    /// Internal database ID; `None` until the release is persisted.
    pub id: Option<u64>,
    /// ID assigned by the provider; unique together with `source`.
    pub external_id: u32,
    /// Provider the release comes from.
    pub source: ReleaseSource,
    /// Display title (English preferred, then romaji).
    pub title: String,
    /// Synopsis as returned by the provider (may contain HTML).
    pub description: Option<String>,
    /// Genre names.
    pub genres: Vec<String>,
    /// Image used for the Telegram photo (banner, then cover).
    pub image_url: Option<String>,
    /// Premiere date, possibly incomplete.
    pub release_date: Option<ReleaseDate>,
    /// Provider status string, e.g. `NOT_YET_RELEASED`.
    pub status: String,
    /// Total episodes, when announced.
    pub episodes: Option<u32>,
    /// Episode duration in minutes.
    pub duration: Option<u32>,
    /// Unix timestamp (seconds) of the last provider update.
    pub last_provider_update: Option<u64>,
    /// Calendar season the release belongs to; set during synchronization.
    pub season_id: Option<i64>,
}

impl ReleaseDate {
    /// Formats the date with the precision available.
    ///
    /// | Known parts      | Output              |
    /// |------------------|---------------------|
    /// | year, month, day | `2027-01-09`        |
    /// | year, month      | `2027-01`           |
    /// | year             | `2027`              |
    /// | anything else    | `No date available` |
    pub fn to_formatted_string(&self) -> String {
        match (self.year, self.month, self.day) {
            (Some(y), Some(m), Some(d)) => format!("{}-{:02}-{:02}", y, m, d),

            (Some(y), Some(m), None) => format!("{}-{:02}", y, m),

            (Some(y), None, None) => format!("{}", y),
            _ => format!("No date available"),
        }
    }
}
