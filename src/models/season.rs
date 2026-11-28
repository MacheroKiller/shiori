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
//! Each season has an activation date 15 days before it starts, intended for
//! preparing seasonal tracking ahead of time.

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

/// Lifecycle of seasonal tracking.
///
/// Only `Scheduled` is assigned for now; the transitions to `Active` and
/// `Completed` are part of the seasonal organization roadmap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeasonTrackingStatus {
    /// Created, not yet started.
    Scheduled,
    /// Currently being tracked.
    Active,
    /// Finished.
    Completed,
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
            1 | 2 | 3 => SeasonName::Winter,
            4 | 5 | 6 => SeasonName::Spring,
            7 | 8 | 9 => SeasonName::Summer,
            10 | 11 | 12 => SeasonName::Autumn,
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
