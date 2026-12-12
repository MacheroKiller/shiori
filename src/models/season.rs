//! Calendar seasons used to group releases.
//!
//! Shiori uses fixed calendar quarters, independent of the season reported by
//! each provider:
//!
//! | Season | Months   | Start  | End    |
//! |--------|----------|--------|--------|
//! | Winter | Jan-Mar  | 01-01  | 03-31  |
//! | Spring | Apr-Jun  | 04-01  | 06-30  |
//! | Summer | Jul-Sep  | 07-01  | 09-30  |
//! | Autumn | Oct-Dec  | 10-01  | 12-31  |
//!
//! Each season has an activation date 15 days before it starts. Tracking
//! lifecycle (see `services::season_tracking_service`):
//!
//! ```text
//! Scheduled ──activation_date──► Prepared ──start_date──► Active ──after end_date──► Completed
//! ```
//!
//! A step can be skipped when the dates have already passed (e.g. a season
//! first created after its start goes straight to `Active`).
//!
//! - **Prepared:** the fixed Telegram topic of the season name (e.g.
//!   `🍂 Autumn`, reused every year) is created if it does not exist yet.
//!   Releases are not tracked yet.
//! - **Active:** the bot posts `STARTING AUTUMN <year>` in the topic, and
//!   releases of the season are tracked (queried by ID on every
//!   synchronization) until they reach a terminal status.
//! - **Completed:** the season is over, but its unfinished releases keep
//!   being tracked: a release never changes its season of origin.

use chrono::{Datelike, Duration, NaiveDate};

/// A calendar season, matching a row of the `seasons` table.
#[derive(Debug)]
pub struct Season {
    /// Database ID; `None` until persisted.
    pub id: Option<i64>,
    /// Quarter of the year.
    pub name: SeasonName,
    /// Calendar year.
    pub year: i32,
    /// First day of the season.
    pub start_date: NaiveDate,
    /// Last day of the season.
    pub end_date: NaiveDate,
    /// Date the season becomes eligible for preparation (`start_date - 15 days`).
    pub activation_date: NaiveDate,
    /// Tracking lifecycle status.
    pub tracking_status: SeasonTrackingStatus,
}

/// Season name. The `Debug` representation matches the values stored in
/// `seasons.name`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeasonName {
    /// January to March.
    Winter,
    /// April to June.
    Spring,
    /// July to September.
    Summer,
    /// October to December.
    Autumn,
}

/// Lifecycle of seasonal tracking. Stored as text in
/// `seasons.tracking_status` (see [`SeasonTrackingStatus::as_str`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeasonTrackingStatus {
    /// Created; its activation date has not been reached.
    Scheduled,
    /// Activation date reached, start date not yet: its Telegram topic exists
    /// but releases are not tracked yet.
    Prepared,
    /// Between its start and end dates: its releases are tracked.
    Active,
    /// Finished: its end date has passed.
    Completed,
}

impl SeasonName {
    /// Database representation; must match the `chk_seasons_name` constraint.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Winter => "Winter",
            Self::Spring => "Spring",
            Self::Summer => "Summer",
            Self::Autumn => "Autumn",
        }
    }
}

impl SeasonTrackingStatus {
    /// Database representation; must match the `chk_seasons_tracking_status`
    /// constraint.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Scheduled => "Scheduled",
            Self::Prepared => "Prepared",
            Self::Active => "Active",
            Self::Completed => "Completed",
        }
    }
}

/// Emoji shown with a season name (`seasons.name`); empty for an unknown
/// name.
pub fn season_emoji(name: &str) -> &'static str {
    match name {
        "Winter" => "❄️",
        "Spring" => "🌸",
        "Summer" => "☀️",
        "Autumn" => "🍂",
        _ => "",
    }
}

/// Builds the name of the fixed Telegram topic of a season name, e.g.
/// `❄️ Winter`. The same topic is reused every year.
pub fn topic_name(name: &str) -> String {
    format!("{} {}", season_emoji(name), name)
        .trim_start()
        .to_string()
}

impl Season {
    /// Builds the (not yet persisted) season that contains `date`.
    ///
    /// The returned season has `id: None` and status
    /// [`SeasonTrackingStatus::Scheduled`].
    ///
    /// # Panics
    ///
    /// Never in practice: the month always lies in 1..=12 and the season
    /// boundary dates are always valid.
    pub fn from_date(date: NaiveDate) -> Self {
        let year = date.year();
        let season_name = match date.month() {
            1..=3 => SeasonName::Winter,
            4..=6 => SeasonName::Spring,
            7..=9 => SeasonName::Summer,
            10..=12 => SeasonName::Autumn,
            _ => unreachable!("Invalid month"),
        };

        let start_date = match season_name {
            SeasonName::Winter => NaiveDate::from_ymd_opt(year, 1, 1),
            SeasonName::Spring => NaiveDate::from_ymd_opt(year, 4, 1),
            SeasonName::Summer => NaiveDate::from_ymd_opt(year, 7, 1),
            SeasonName::Autumn => NaiveDate::from_ymd_opt(year, 10, 1),
        }
        .expect("Invalid season start date");

        let end_date = match season_name {
            SeasonName::Winter => NaiveDate::from_ymd_opt(year, 3, 31),
            SeasonName::Spring => NaiveDate::from_ymd_opt(year, 6, 30),
            SeasonName::Summer => NaiveDate::from_ymd_opt(year, 9, 30),
            SeasonName::Autumn => NaiveDate::from_ymd_opt(year, 12, 31),
        }
        .expect("Invalid season end date");

        let activation_date = start_date - Duration::days(15);

        Season {
            id: None,
            name: season_name,
            year,
            start_date,
            end_date,
            activation_date,
            tracking_status: SeasonTrackingStatus::Scheduled,
        }
    }
}
