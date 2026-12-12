//! Worker that drains the notification queue.
//!
//! Each run:
//! 1. Returns notifications stuck in `Processing` for more than 5 minutes to
//!    `Pending` (e.g. after a crash or restart). This counts as an attempt.
//! 2. Claims up to 10 due `Pending` notifications that still have attempts
//!    left (`FOR UPDATE SKIP LOCKED`, so several workers could run safely).
//! 3. Sends them one by one and records the outcome.
//! 4. Marks as `Failed` every `Pending` notification that has used all its
//!    attempts.
//!
//! Each message is sent to the forum topic of the release's season when that
//! season already has one (see `services::season_tracking_service`), and to
//! the default AniList topic otherwise. If Telegram answers that the
//! seasonal topic no longer exists (it was deleted by hand), the message is
//! sent again right away to the default topic. The season keeps its stored
//! topic ID, so the bot does not create a new topic for it.
//!
//! If steps 1 to 3 hit a database or payload error, the run stops early and
//! step 4 is done on the next run.
//!
//! Retry policy:
//!
//! | Error                                   | Action                                                    | Counts as attempt |
//! |-----------------------------------------|-----------------------------------------------------------|-------------------|
//! | Telegram 429 (rate limit)               | Retry after `retry_after` s, or [`WAIT_TIME`] if missing. | No                |
//! | Transport error (`TelegramError::Http`) | Retry after [`WAIT_TIME`] s.                              | Yes               |
//! | HTTP status >= 500                      | Retry after [`WAIT_TIME`] s.                              | Yes               |
//! | Anything else (400, 401, 403, invalid body) | Mark as `Failed` (no retry).                          | —                 |
//!
//! A notification is given up after
//! [`MAX_ATTEMPTS`](crate::repositories::notification_repository::MAX_ATTEMPTS)
//! counted attempts. Rate limits never count, so a rate-limited message is
//! retried until Telegram accepts it.

use crate::clients::telegram_client::TelegramError;
use crate::models::notification::Notification;
use crate::models::release_event::ReleaseEvent;
use crate::repositories::notification_repository::{
    NotificationRepository, NotificationRepositoryError,
};
use crate::repositories::season_repository::SeasonRepository;
use crate::services::telegram_service::TelegramService;

/// Seconds to wait before retrying after a transport error or an HTTP 5xx,
/// and fallback delay for a 429 without `retry_after`.
const WAIT_TIME: i64 = 60;

/// Delivers queued notifications through [`TelegramService`].
pub struct TelegramWorker {
    notification_repository: NotificationRepository,
    season_repository: SeasonRepository,
    telegram_service: TelegramService,
}

impl TelegramWorker {
    /// Creates the worker.
    pub fn new(
        notification_repository: NotificationRepository,
        season_repository: SeasonRepository,
        telegram_service: TelegramService,
    ) -> Self {
        Self {
            notification_repository,
            season_repository,
            telegram_service,
        }
    }

    /// Runs one recovery-claim-deliver cycle.
    ///
    /// # Errors
    ///
    /// Returns [`TelegramWorkerError`] on a database or payload
    /// deserialization error. The cycle stops at that notification; the rest
    /// of the claimed batch stays in `Processing` until it is recovered.
    /// Telegram errors are not returned: they are recorded on the
    /// notification.
    pub async fn process_pending(&self) -> Result<(), TelegramWorkerError> {
        // Recover notifications abandoned by previous workers
        self.notification_repository.recover_abandoned(5).await?;

        // Claim pending notifications
        let notifications = self.notification_repository.claim_pending(10).await?;

        // Process notifications sequentially
        for notification in notifications {
            self.process_notification(notification).await?;
        }

        // Set failed if the notifitactions exceed 5 attepmts
        self.notification_repository
            .mark_exhausted_as_failed()
            .await?;

        Ok(())
    }

    /// Delivers a single notification and updates its state according to the
    /// retry policy described in the module documentation.
    async fn process_notification(
        &self,
        notification: Notification,
    ) -> Result<(), TelegramWorkerError> {
        let notification_id = notification.id;

        // Deserialize the stored event
        let event: ReleaseEvent = serde_json::from_value(notification.payload)?;

        // Route to the topic of the release's season, if it has one
        let message_thread_id = match event.release().season_id {
            Some(season_id) => {
                self.season_repository
                    .find_telegram_thread_id(season_id)
                    .await?
            }
            None => None,
        };

        // Send the notification through Telegram, falling back to the default
        // topic if the seasonal topic was deleted
        let events = [event];

        let result = match self
            .telegram_service
            .notify(&events, message_thread_id)
            .await
        {
            Err(error) if message_thread_id.is_some() && error.is_topic_not_found() => {
                eprintln!(
                    "Season topic {:?} not found, sending notification {} to the default topic",
                    message_thread_id, notification_id
                );

                self.telegram_service.notify(&events, None).await
            }
            result => result,
        };

        match result {
            Ok(()) => {
                self.notification_repository
                    .mark_as_sent(notification_id)
                    .await?;
            }

            Err(error) => {
                let error_message = error.to_string();

                match &error {
                    TelegramError::TelegramApi {
                        error_code: Some(429),
                        retry_after,
                        ..
                    } => {
                        let retry_seconds = retry_after.unwrap_or(WAIT_TIME as u64);

                        self.notification_repository
                            .reschedule(notification_id, retry_seconds as i64, &error_message)
                            .await?;
                    }

                    TelegramError::Http(_) => {
                        self.notification_repository
                            .schedule_retry(notification_id, WAIT_TIME, &error_message)
                            .await?;
                    }

                    TelegramError::HttpStatus { status, .. } if *status >= 500 => {
                        self.notification_repository
                            .schedule_retry(notification_id, WAIT_TIME, &error_message)
                            .await?;
                    }

                    _ => {
                        self.notification_repository
                            .mark_as_failed(notification_id, &error_message)
                            .await?;
                    }
                }
            }
        }

        Ok(())
    }
}

/// Errors that abort a worker cycle.
#[derive(Debug)]
pub enum TelegramWorkerError {
    /// Database error while reading or updating the queue.
    Repository(NotificationRepositoryError),
    /// The stored payload is not a valid `ReleaseEvent`.
    Serialization(serde_json::Error),
    /// Database error while looking up the season topic.
    Season(sqlx::Error),
}

impl From<NotificationRepositoryError> for TelegramWorkerError {
    fn from(error: NotificationRepositoryError) -> Self {
        Self::Repository(error)
    }
}

impl From<sqlx::Error> for TelegramWorkerError {
    fn from(error: sqlx::Error) -> Self {
        Self::Season(error)
    }
}

impl From<serde_json::Error> for TelegramWorkerError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error)
    }
}

impl std::fmt::Display for TelegramWorkerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Repository(error) => {
                write!(f, "Notification repository error: {}", error)
            }
            Self::Serialization(error) => {
                write!(f, "Notification serialization error: {}", error)
            }
            Self::Season(error) => {
                write!(f, "Season topic lookup error: {}", error)
            }
        }
    }
}

impl std::error::Error for TelegramWorkerError {}
