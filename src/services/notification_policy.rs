//! Rules that decide whether an event produces a Telegram message.

use crate::models::release_event::ReleaseEvent;

/// Stateless notification filter.
///
/// | Event            | Notified when                                                     |
/// |------------------|-------------------------------------------------------------------|
/// | `NewRelease`     | Always.                                                           |
/// | `ReleaseUpdated` | Any change in `title`, `release_date`, `status`, `episodes` or `season`. |
/// | `EpisodeAired`   | Always (it is only emitted when the last aired episode goes up).  |
///
/// Changes only in `description`, `genres`, `image_url` or `duration` are
/// recorded in `release_history` but not notified.
pub struct NotificationPolicy;

impl NotificationPolicy {
    /// Returns `true` if `event` should be sent to Telegram.
    pub fn should_notify(event: &ReleaseEvent) -> bool {
        match event {
            ReleaseEvent::NewRelease(_) => true,
            ReleaseEvent::ReleaseUpdated { changes, .. } => changes
                .iter()
                .any(|change| Self::is_notified_field(&change.field_changed)),
            ReleaseEvent::EpisodeAired { .. } => true,
        }
    }

    /// Returns `true` for the fields whose change is worth a message:
    /// `title`, `release_date`, `status`, `episodes` and `season`. Only these
    /// are shown in update messages; the rest stay in `release_history`.
    pub fn is_notified_field(field: &str) -> bool {
        matches!(
            field,
            "title" | "release_date" | "status" | "episodes" | "season"
        )
    }
}
