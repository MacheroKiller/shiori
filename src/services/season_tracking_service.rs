//! Seasonal tracking: lifecycle of `seasons.tracking_status`, the four fixed
//! Telegram forum topics and the season start announcements.
//!
//! Each run:
//! 1. Advances the lifecycle as of today (UTC): `Scheduled → Prepared` on
//!    the activation date (15 days before the start), `→ Active` on the
//!    start date, and `→ Completed` once the end date has passed. Release
//!    tracking itself (queries by ID) only covers `Active` and `Completed`
//!    seasons; see `services::release_sync_service`.
//! 2. For every season name (Winter, Spring, Summer, Autumn) with a
//!    `Prepared` or `Active` season and no topic yet: creates the topic
//!    (`createForumTopic`, e.g. `🍂 Autumn`), stores its ID in
//!    `season_topics`, and closes it (`closeForumTopic`) so that only
//!    administrators (the bot and the owner) can post. The topic is reused by
//!    every later season with the same name.
//! 3. For every `Active` season not announced yet: posts
//!    `STARTING AUTUMN <year>` in its topic and records it in
//!    `seasons.start_announced_at`.
//!
//! The topic ID is stored **before** closing: if the close fails, the topic
//! stays open but is never created twice. If the start message is sent but
//! recording it fails, it is sent again on the next run.
//!
//! The run is idempotent; it is executed around every synchronization (see
//! `application::runner`).

use std::sync::Arc;

use chrono::{NaiveDate, Utc};

use crate::{
    clients::telegram_client::{
        CloseForumTopicRequest, CreateForumTopicRequest, SendMessageRequest, TelegramClient,
        TelegramError,
    },
    models::season::{season_emoji, topic_name},
    repositories::season_repository::{SeasonRepository, SeasonStart},
};

/// Advances the season lifecycle, creates the seasonal Telegram topics and
/// announces season starts.
pub struct SeasonTrackingService {
    season_repository: SeasonRepository,
    telegram_client: Arc<TelegramClient>,
    chat_id: String,
}

/// Outcome of one [`SeasonTrackingService::run`].
#[derive(Debug, Default)]
pub struct SeasonTrackingSummary {
    /// Seasons moved from `Scheduled` to `Prepared`.
    pub prepared: u64,
    /// Seasons moved to `Active`.
    pub activated: u64,
    /// Seasons moved to `Completed`.
    pub completed: u64,
    /// Names of the topics created in this run.
    pub topics_created: Vec<String>,
    /// Seasons whose start was announced in this run, e.g. `Autumn 2027`.
    pub starts_announced: Vec<String>,
}

impl SeasonTrackingService {
    /// Creates the service; topics are created in `chat_id`.
    pub fn new(
        season_repository: SeasonRepository,
        telegram_client: Arc<TelegramClient>,
        chat_id: String,
    ) -> Self {
        Self {
            season_repository,
            telegram_client,
            chat_id,
        }
    }

    /// Runs the lifecycle update, topic creation and start announcements as
    /// of today (UTC).
    ///
    /// # Errors
    ///
    /// Stops at the first database or Telegram error. Work done before the
    /// error is kept, and the rest is retried on the next run.
    pub async fn run(&self) -> Result<SeasonTrackingSummary, SeasonTrackingError> {
        self.run_on(Utc::now().date_naive()).await
    }

    /// Same as [`Self::run`], with an explicit date.
    async fn run_on(&self, today: NaiveDate) -> Result<SeasonTrackingSummary, SeasonTrackingError> {
        let update = self
            .season_repository
            .update_tracking_statuses(today)
            .await?;

        let mut summary = SeasonTrackingSummary {
            prepared: update.prepared,
            activated: update.activated,
            completed: update.completed,
            ..Default::default()
        };

        for season_name in self
            .season_repository
            .find_season_names_without_topic()
            .await?
        {
            let name = topic_name(&season_name);

            let topic = self
                .telegram_client
                .create_forum_topic(CreateForumTopicRequest {
                    chat_id: self.chat_id.clone(),
                    name: name.clone(),
                })
                .await?;

            self.season_repository
                .insert_topic(&season_name, topic.message_thread_id)
                .await?;

            summary.topics_created.push(name);

            self.telegram_client
                .close_forum_topic(CloseForumTopicRequest {
                    chat_id: self.chat_id.clone(),
                    message_thread_id: topic.message_thread_id,
                })
                .await?;
        }

        for season in self.season_repository.find_unannounced_starts().await? {
            self.telegram_client
                .send_message(SendMessageRequest {
                    chat_id: self.chat_id.clone(),
                    message_thread_id: Some(season.telegram_thread_id),
                    text: Self::format_season_start(&season),
                    parse_mode: Some("HTML".to_string()),
                })
                .await?;

            self.season_repository
                .mark_start_announced(season.id)
                .await?;

            summary
                .starts_announced
                .push(format!("{} {}", season.name, season.year));
        }

        Ok(summary)
    }

    /// Builds the HTML start message of a season, e.g.:
    ///
    /// ```text
    /// 🍂 STARTING AUTUMN 2027
    ///
    /// 📅 October 1 – December 31
    /// 🎬 Anime premiering this season: 42
    /// ```
    fn format_season_start(season: &SeasonStart) -> String {
        format!(
            "{} <b>STARTING {} {}</b>\n\n\
            📅 {} – {}\n\
            🎬 Anime premiering this season: {}\n\n\
            🤖 <i>Eiko Reporter</i>",
            season_emoji(&season.name),
            season.name.to_uppercase(),
            season.year,
            season.start_date.format("%B %-d"),
            season.end_date.format("%B %-d"),
            season.release_count
        )
    }
}

/// Errors returned by [`SeasonTrackingService::run`].
#[derive(Debug)]
pub enum SeasonTrackingError {
    /// SQL or connection error.
    Database(sqlx::Error),
    /// A topic could not be created or closed, or a message not sent.
    Telegram(TelegramError),
}

impl From<sqlx::Error> for SeasonTrackingError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error)
    }
}

impl From<TelegramError> for SeasonTrackingError {
    fn from(error: TelegramError) -> Self {
        Self::Telegram(error)
    }
}

impl std::fmt::Display for SeasonTrackingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Database(error) => write!(f, "Season database error: {}", error),
            Self::Telegram(error) => write!(f, "Season topic error: {}", error),
        }
    }
}

impl std::error::Error for SeasonTrackingError {}
