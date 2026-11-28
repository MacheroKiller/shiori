//! Rules that decide whether an event produces a Telegram message.

use crate::models::release_event::ReleaseEvent;

/// Stateless notification filter.
///
/// | Event            | Notified when                                                     |
/// |------------------|-------------------------------------------------------------------|
/// | `NewRelease`     | Always.                                                           |
/// | `ReleaseUpdated` | Any change in `title`, `release_date`, `status`, `episodes` or `season`. |
///
/// Changes only in `description`, `genres`, `image_url` or `duration` are
/// recorded in `release_history` but not notified.
pub struct NotificationPolicy;

impl NotificationPolicy {
    /// Returns `true` if `event` should be sent to Telegram.
    pub fn should_notify(event: &ReleaseEvent) -> bool {
        match event {
            ReleaseEvent::NewRelease(_) => true,
            ReleaseEvent::ReleaseUpdated { changes, .. } => changes.iter().any(|change| {
                change.field_changed == "title"
                    || change.field_changed == "release_date"
                    || change.field_changed == "status"
                    || change.field_changed == "episodes"
                    || change.field_changed == "season"
            }),
        }
    }
}
