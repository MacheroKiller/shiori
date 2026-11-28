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
    ReleaseUpdated {
        /// Release with its new values.
        release: Release,
        /// List of field-level changes.
        changes: Vec<ReleaseChange>,
    },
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
