//! Domain models and external API data transfer objects.
//!
//! - `anilist`: DTOs that mirror the AniList GraphQL responses.
//! - `release`, `release_event`, `season`: provider-independent domain types.
//! - `notification`: queued outgoing notification.
//! - `sync_result`, `sync_summary`: outcome of one synchronization run.

pub mod anilist;
pub mod notification;
pub mod release;
pub mod release_event;
pub mod season;
pub mod sync_result;
pub mod sync_summary;
