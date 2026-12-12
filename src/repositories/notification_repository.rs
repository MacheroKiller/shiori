//! Queue operations on the `notifications` table.
//!
//! The table works as a durable queue (transactional outbox). Producers
//! enqueue inside their own transaction; the worker claims, delivers and
//! updates rows. See `models::notification` for the state diagram.

use sqlx::{PgPool, Postgres, Transaction};

use crate::models::{notification::Notification, release_event::ReleaseEvent};

/// Maximum number of counted delivery attempts per notification.
///
/// Counted: transport errors, HTTP 5xx and recoveries from `Processing`.
/// Not counted: HTTP 429 (rate limit). Notifications that reach this value
/// are no longer claimed and are marked `Failed` by
/// [`NotificationRepository::mark_exhausted_as_failed`].
pub const MAX_ATTEMPTS: i64 = 5;

/// Repository for the notification queue.
///
/// Cheap to clone: it only holds a [`PgPool`] handle. One clone is used by
/// `ReleaseRepository` (producer) and another by `TelegramWorker` (consumer).
#[derive(Clone)]
pub struct NotificationRepository {
    pool: PgPool,
}

impl NotificationRepository {
    /// Creates the repository.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Inserts `event` as a `Pending` notification using the caller's
    /// transaction, so it is only visible if that transaction commits.
    ///
    /// Events with a [`ReleaseEvent::dedup_key`] are inserted with
    /// `ON CONFLICT (dedup_key) DO NOTHING`: if a notification with the same
    /// key already exists (in any status), nothing is inserted.
    ///
    /// Returns `true` if the notification was inserted, `false` if it was
    /// skipped as a duplicate.
    ///
    /// # Errors
    ///
    /// Serialization or database error.
    pub async fn enqueue_in_transaction(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        event: &ReleaseEvent,
    ) -> Result<bool, NotificationRepositoryError> {
        let payload = serde_json::to_value(event)?;

        let result = sqlx::query(
            r#"
        INSERT INTO notifications (
            event_type,
            payload,
            status,
            dedup_key
        )
        VALUES ($1, $2, 'Pending', $3)
        ON CONFLICT (dedup_key) DO NOTHING
        "#,
        )
        .bind(event.event_type())
        .bind(payload)
        .bind(event.dedup_key())
        .execute(&mut **transaction)
        .await?;

        Ok(result.rows_affected() == 1)
    }
    /// Atomically moves up to `limit` due `Pending` notifications with fewer
    /// than [`MAX_ATTEMPTS`] attempts to `Processing` and returns them.
    ///
    /// Rows are claimed and returned ordered by `next_attempt_at`, then `id`.
    /// All notifications of one synchronization share the same
    /// `next_attempt_at` (`NOW()` is the transaction start time), so `id`,
    /// which follows insertion order, keeps the order in which they were
    /// enqueued. The outer `SELECT` is needed because `UPDATE ... RETURNING`
    /// does not guarantee any row order.
    /// `FOR UPDATE SKIP LOCKED` lets concurrent workers claim disjoint sets
    /// without blocking each other.
    ///
    /// # Errors
    ///
    /// Database error.
    pub async fn claim_pending(
        &self,
        limit: i64,
    ) -> Result<Vec<Notification>, NotificationRepositoryError> {
        let mut transaction = self.pool.begin().await?;

        let notifications = sqlx::query_as::<_, Notification>(
            r#"
        WITH claimed AS (
            UPDATE notifications
            SET status = 'Processing',
             locked_at = NOW()
            WHERE id IN (
                SELECT id
                FROM notifications
                WHERE status = 'Pending'
                  AND next_attempt_at <= NOW()
                  AND attempts < $1
                ORDER BY next_attempt_at, id
                LIMIT $2
                FOR UPDATE SKIP LOCKED
            )
            RETURNING
                id,
                payload,
                next_attempt_at
        )
        SELECT id, payload
        FROM claimed
        ORDER BY next_attempt_at, id
        "#,
        )
        .bind(MAX_ATTEMPTS)
        .bind(limit)
        .fetch_all(&mut *transaction)
        .await?;

        transaction.commit().await?;

        Ok(notifications)
    }
    /// Marks a notification as `Sent`, sets `sent_at` and clears the lock and
    /// last error.
    pub async fn mark_as_sent(
        &self,
        notification_id: i64,
    ) -> Result<(), NotificationRepositoryError> {
        sqlx::query(
            r#"
        UPDATE notifications
        SET
            status = 'Sent',
            sent_at = NOW(),
            last_error = NULL,
            locked_at = NULL
        WHERE id = $1
        "#,
        )
        .bind(notification_id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Returns a notification to `Pending` after a failed attempt.
    ///
    /// Increments `attempts`, delays the notification by `retry_after` seconds
    /// and records `error`. Used for transport errors and HTTP 5xx.
    pub async fn schedule_retry(
        &self,
        notification_id: i64,
        retry_after: i64,
        error: &str,
    ) -> Result<(), NotificationRepositoryError> {
        sqlx::query(
            r#"
        UPDATE notifications
        SET
            status = 'Pending',
            attempts = attempts + 1,
            next_attempt_at = NOW() + ($1 * INTERVAL '1 second'),
            locked_at = NULL,
            last_error = $2
        WHERE id = $3
        "#,
        )
        .bind(retry_after)
        .bind(error)
        .bind(notification_id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }
    /// Returns a notification to `Pending` without counting an attempt.
    ///
    /// Delays the notification by `retry_after` seconds and records `error`.
    /// Used for rate limits (HTTP 429), which do not mean the message is wrong.
    pub async fn reschedule(
        &self,
        notification_id: i64,
        retry_after: i64,
        error: &str,
    ) -> Result<(), NotificationRepositoryError> {
        sqlx::query(
            r#"
        UPDATE notifications
        SET
            status = 'Pending',
            next_attempt_at = NOW() + ($1 * INTERVAL '1 second'),
            locked_at = NULL,
            last_error = $2
        WHERE id = $3
        "#,
        )
        .bind(retry_after)
        .bind(error)
        .bind(notification_id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Marks a notification as permanently `Failed`, increments `attempts`
    /// and records `error`.
    pub async fn mark_as_failed(
        &self,
        notification_id: i64,
        error: &str,
    ) -> Result<(), NotificationRepositoryError> {
        sqlx::query(
            r#"
        UPDATE notifications
        SET
            status = 'Failed',
            attempts = attempts + 1,
            locked_at = NULL,
            last_error = $1
        WHERE id = $2
        "#,
        )
        .bind(error)
        .bind(notification_id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Returns to `Pending` every notification that has been `Processing`
    /// for more than `timeout_minutes` (or has no `locked_at`).
    ///
    /// Covers workers that crashed or were stopped mid-delivery. Each recovery
    /// increments `attempts`, so a notification that keeps crashing the worker
    /// eventually reaches [`MAX_ATTEMPTS`]. Returns the number of recovered rows.
    pub async fn recover_abandoned(
        &self,
        timeout_minutes: i64,
    ) -> Result<u64, NotificationRepositoryError> {
        let result = sqlx::query(
            r#"
        UPDATE notifications
        SET
            status = 'Pending',
            locked_at = NULL,  
            attempts = attempts + 1,
            next_attempt_at = NOW(),
            last_error = 'Recovered after processing timeout'
        WHERE status = 'Processing'
          AND (
      locked_at IS NULL
      OR locked_at < NOW() - ($1 * INTERVAL '1 minute')
  )        "#,
        )
        .bind(timeout_minutes)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected())
    }

    /// Marks as `Failed` every `Pending` notification that has used all its
    /// attempts (see [`MAX_ATTEMPTS`]).
    ///
    /// `last_error` is kept, so the cause of the final failure stays visible.
    /// Returns the number of affected rows.
    ///
    /// # Errors
    ///
    /// Database error.
    pub async fn mark_exhausted_as_failed(&self) -> Result<u64, NotificationRepositoryError> {
        let result = sqlx::query(
            r#"
        UPDATE notifications
        SET
            status = 'Failed'
        WHERE status = 'Pending' AND attempts >= $1
          "#,
        )
        .bind(MAX_ATTEMPTS)
        .execute(&self.pool)
        .await?;

        Ok(result.rows_affected())
    }
}

/// Errors returned by [`NotificationRepository`].
#[derive(Debug)]
pub enum NotificationRepositoryError {
    /// The event could not be serialized to JSON.
    Serialization(serde_json::Error),
    /// SQL or connection error.
    Database(sqlx::Error),
}

impl From<serde_json::Error> for NotificationRepositoryError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error)
    }
}

impl From<sqlx::Error> for NotificationRepositoryError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl std::fmt::Display for NotificationRepositoryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Serialization(error) => {
                write!(f, "Notification serialization error: {}", error)
            }
            Self::Database(error) => {
                write!(f, "Notification database error: {}", error)
            }
        }
    }
}

impl std::error::Error for NotificationRepositoryError {}
