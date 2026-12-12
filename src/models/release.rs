//! Provider-independent release model.
//!
//! A [`Release`] is the common representation every provider maps into. It
//! is also serialized into the notification payload (JSONB), so changes to
//! its fields affect notifications already stored in the queue (new
//! `Option` fields are safe: they deserialize as `None` when missing).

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
    ///
    /// The name is kept upper case because its `Debug` form is stored in
    /// `releases.source` and must match `chk_releases_source`.
    #[expect(
        clippy::upper_case_acronyms,
        reason = "Debug representation is persisted and checked by the database"
    )]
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
    /// Number of the last aired episode, when known (`0` before the
    /// premiere). Different from `episodes`, the announced total.
    #[serde(default)]
    pub aired_episodes: Option<u32>,
    /// Episode duration in minutes.
    pub duration: Option<u32>,
    /// Unix timestamp (seconds) of the last provider update.
    pub last_provider_update: Option<u64>,
    /// Season of origin; set during synchronization.
    pub season_id: Option<i64>,
}

/// Provider status of a release that has not premiered yet.
pub const STATUS_NOT_YET_RELEASED: &str = "NOT_YET_RELEASED";
/// Provider status of a release that has finished airing. Together with
/// [`STATUS_CANCELLED`], a terminal status: tracking stops.
pub const STATUS_FINISHED: &str = "FINISHED";
/// Provider status of a cancelled release.
pub const STATUS_CANCELLED: &str = "CANCELLED";

impl Release {
    /// Returns `true` when a release with `status` has premiered (or ended),
    /// i.e. it is no longer `NOT_YET_RELEASED`. From then on its season of
    /// origin is fixed.
    pub fn has_started(status: &str) -> bool {
        status != STATUS_NOT_YET_RELEASED
    }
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
            _ => "No date available".to_string(),
        }
    }
}
