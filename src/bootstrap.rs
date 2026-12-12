//! Application startup and dependency injection.
//!
//! This module is the composition root of Shiori: it is the only place where
//! concrete types are instantiated and connected to each other. Every other
//! module receives its dependencies through constructors, which keeps them
//! decoupled and testable.

use std::sync::Arc;

use crate::{
    application::runner::ApplicationRunner,
    clients::{
        anilist_client::AniListClient, http_client::HttpClient, telegram_client::TelegramClient,
    },
    config::{Config, ConfigError},
    database::connection::create_pool,
    repositories::{
        notification_repository::NotificationRepository, release_repository::ReleaseRepository,
        season_repository::SeasonRepository,
    },
    services::{
        anilist_service::AniListService, notification_worker::TelegramWorker,
        release_sync_service::ReleaseSyncService, season_tracking_service::SeasonTrackingService,
        telegram_service::TelegramService,
    },
};

/// Builds the full dependency graph and runs the application.
///
/// Steps:
/// 1. Load [`Config`] from the environment (and `.env` if present).
/// 2. Require `TELEGRAM_ANIMELIST_THREAD_ID`, which is optional in the config
///    struct but mandatory for the AniList notification flow.
/// 3. Open the PostgreSQL pool.
/// 4. Apply pending database migrations. They are embedded in the binary at
///    compile time from `migrations/`; already applied versions are tracked
///    in `_sqlx_migrations` and skipped.
/// 5. Create a single shared [`HttpClient`] (wrapped in [`Arc`]) reused by the
///    AniList and Telegram clients, so both share one connection pool. The
///    [`TelegramClient`] is shared in turn by the notification flow and the
///    seasonal topic management.
/// 6. Build services, repositories, the [`SeasonTrackingService`], the
///    [`TelegramWorker`] and the [`ApplicationRunner`], then run it.
///
/// # Errors
///
/// Returns an error if a required environment variable is missing or invalid,
/// if the database connection cannot be established, or if a migration fails
/// (including an already applied migration whose file was modified). After
/// startup the runner loops forever, so this function does not return under
/// normal operation.
pub async fn run() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let config = Config::load()?;
    let animelist_thread_id =
        config.telegram.topics.animelist.ok_or_else(|| {
            ConfigError::MissingVariable("TELEGRAM_ANIMELIST_THREAD_ID".to_string())
        })?;

    let pool = create_pool(&config.database_url).await?;

    sqlx::migrate!().run(&pool).await?;

    let http_client = Arc::new(HttpClient::new());

    let anilist_client = AniListClient::new(Arc::clone(&http_client));
    let telegram_client = Arc::new(TelegramClient::new(
        Arc::clone(&http_client),
        config.telegram.bot_token,
    ));

    let anilist_service = AniListService::new(anilist_client);

    let telegram_service = TelegramService::new(
        Arc::clone(&telegram_client),
        config.telegram.chat_id.clone(),
        animelist_thread_id,
    );

    let season_repository = SeasonRepository::new(pool.clone());
    let notification_repository = NotificationRepository::new(pool.clone());

    let season_tracking_service = SeasonTrackingService::new(
        season_repository.clone(),
        telegram_client,
        config.telegram.chat_id,
    );

    let release_repository = ReleaseRepository::new(
        pool.clone(),
        season_repository.clone(),
        notification_repository.clone(),
    );

    let release_sync_service =
        ReleaseSyncService::new(Box::new(anilist_service), release_repository);

    let telegram_worker =
        TelegramWorker::new(notification_repository, season_repository, telegram_service);

    let runner = ApplicationRunner::new(
        release_sync_service,
        season_tracking_service,
        telegram_worker,
    );

    runner.run().await;
    Ok(())
}
