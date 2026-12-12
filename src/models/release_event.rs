//! Events produced by release synchronization.
//!
//! Events are serialized to JSON and stored in `notifications.payload`, then
//! deserialized again by the Telegram worker. Renaming variants or fields
//! breaks deserialization of notifications that are already queued.

use crate::models::release::Release;
use serde::{Deserialize, Serialize};

/// Something that happened to a release during a synchronization run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ReleaseEvent {
    /// The release was not in the database and has been inserted.
    NewRelease(Release),

    /// The release already existed and at least one tracked field changed.
    ///
    /// Never carries the `aired_episodes` change: that one produces an
    /// [`ReleaseEvent::EpisodeAired`] instead (or nothing, see below).
    ReleaseUpdated {
        /// Release with its new values.
        release: Release,
        /// List of field-level changes.
        changes: Vec<ReleaseChange>,
    },

    /// The last aired episode of a tracked release went up.
    ///
    /// Only emitted when both the stored and the incoming value are known
    /// and the incoming one is higher. A first known value or a decrease
    /// (provider correction) is only recorded in `release_history`.
    EpisodeAired {
        /// Release with its new values.
        release: Release,
        /// Last aired episode before this synchronization.
        previous_episode: u32,
        /// Last aired episode now. Several episodes may have aired at once.
        episode: u32,
    },
}

impl ReleaseEvent {
    /// The release the event is about.
    pub fn release(&self) -> &Release {
        match self {
            Self::NewRelease(release) => release,
            Self::ReleaseUpdated { release, .. } => release,
            Self::EpisodeAired { release, .. } => release,
        }
    }

    /// Value stored in `notifications.event_type`.
    pub fn event_type(&self) -> &'static str {
        match self {
            Self::NewRelease(_) => "NewRelease",
            Self::ReleaseUpdated { .. } => "ReleaseUpdated",
            Self::EpisodeAired { .. } => "EpisodeAired",
        }
    }

    /// Idempotency key stored in `notifications.dedup_key`.
    ///
    /// `EpisodeAired` uses `episode:<source>:<external_id>:<episode>`, so an
    /// episode is enqueued at most once even if the provider lowers and
    /// raises the count again. Other events return `None` (no deduplication).
    pub fn dedup_key(&self) -> Option<String> {
        match self {
            Self::EpisodeAired {
                release, episode, ..
            } => Some(format!(
                "episode:{:?}:{}:{}",
                release.source, release.external_id, episode
            )),
            _ => None,
        }
    }
}

/// A change in a single field, also recorded in `release_history`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseChange {
    /// Field name, e.g. `title`, `release_date`, `status`, `episodes`,
    /// `season`, `description`, `genres`, `image_url`, `duration`.
    pub field_changed: String,
    /// Value before the change, as text. `None` if there was no value.
    pub old_value: Option<String>,
    /// Value after the change, as text. `None` if the value was removed.
    pub new_value: Option<String>,
}
