//! Outgoing notification queued in the `notifications` table.
//!
//! Lifecycle:
//!
//! ```text
//! Pending ──claim──► Processing ──ok──────────────► Sent
//!    ▲                   │
//!    │                   ├─retryable error──► Pending (next_attempt_at in the future)
//!    │                   └─permanent error──► Failed
//!    └──── recover_abandoned (Processing for too long) ◄──┘
//! ```

use serde::{Deserialize, Serialize};

/// Processing state of a notification. Stored as text in
/// `notifications.status` (see [`NotificationStatus::as_str`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationStatus {
    /// Waiting to be sent (or to be retried after `next_attempt_at`).
    Pending,
    /// Claimed by a worker; `locked_at` holds the claim time.
    Processing,
    /// Delivered successfully.
    Sent,
    /// Permanently failed; will not be retried.
    Failed,
}

use chrono::{DateTime, Utc};
use serde_json::Value;

/// A notification row from the queue.
pub struct Notification {
    /// Database ID; `None` only before insertion.
    pub id: Option<i64>,
    /// Event type: `NewRelease` or `ReleaseUpdated`.
    pub event_type: String,
    /// Serialized [`ReleaseEvent`](crate::models::release_event::ReleaseEvent).
    pub payload: Value,
    /// Current processing state.
    pub status: NotificationStatus,
    /// Number of delivery attempts that ended in an error.
    pub attempts: i32,
    /// Earliest time the notification may be processed.
    pub next_attempt_at: DateTime<Utc>,
    /// Message of the last error, if any.
    pub last_error: Option<String>,
    /// Creation time.
    pub created_at: DateTime<Utc>,
    /// Successful delivery time.
    pub sent_at: Option<DateTime<Utc>>,
    /// Time the notification was claimed by a worker.
    pub locked_at: Option<DateTime<Utc>>,
}

impl NotificationStatus {
    /// Database representation; must match the `chk_notification_status`
    /// constraint.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Pending => "Pending",
            Self::Processing => "Processing",
            Self::Sent => "Sent",
            Self::Failed => "Failed",
        }
    }
}

/// Parses the database representation back into a [`NotificationStatus`].
impl TryFrom<&str> for NotificationStatus {
    type Error = String;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value {
            "Pending" => Ok(Self::Pending),
            "Processing" => Ok(Self::Processing),
            "Sent" => Ok(Self::Sent),
            "Failed" => Ok(Self::Failed),
            _ => Err(format!("Invalid notification status: {}", value)),
        }
    }
}
