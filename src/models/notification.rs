//! Outgoing notification queued in the `notifications` table.
//!
//! The processing state lives in `notifications.status` as text (checked by
//! the `chk_notification_status` constraint) and is only manipulated in SQL
//! by `NotificationRepository`:
//!
//! ```text
//! Pending ──claim──► Processing ──ok──────────────► Sent
//!    ▲                   │
//!    │                   ├─retryable error──► Pending (next_attempt_at in the future)
//!    │                   └─permanent error──► Failed
//!    └──── recover_abandoned (Processing for too long) ◄──┘
//! ```

use serde_json::Value;

/// A notification claimed from the queue, with only what the worker needs
/// to deliver it and record the outcome.
#[derive(Debug, sqlx::FromRow)]
pub struct Notification {
    /// Database ID, used to update the row after delivery.
    pub id: i64,
    /// Serialized [`ReleaseEvent`](crate::models::release_event::ReleaseEvent).
    pub payload: Value,
}
