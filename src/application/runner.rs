//! Main execution loops.
//!
//! [`ApplicationRunner`] runs two independent periodic tasks concurrently on
//! the same Tokio task:
//!
//! | Loop          | Interval | Work                                                  |
//! |---------------|----------|-------------------------------------------------------|
//! | Sync          | 6 hours  | Fetch releases from the provider and persist changes. |
//! | Notification  | 30 s     | Deliver pending notifications to Telegram.            |
//!
//! Both loops use [`MissedTickBehavior::Skip`]: if one iteration takes longer
//! than the interval, missed ticks are dropped instead of firing in a burst.
//! The first tick of a Tokio interval completes immediately, so a sync runs
//! right after startup. Errors are logged and never stop a loop.

use std::time::Duration;

use tokio::time::{MissedTickBehavior, interval};

use crate::services::{
    notification_worker::TelegramWorker, release_sync_service::ReleaseSyncService,
};

/// Owns the services driven by the periodic loops.
pub struct ApplicationRunner {
    release_sync_service: ReleaseSyncService,
    telegram_worker: TelegramWorker,
}

impl ApplicationRunner {
    /// Creates a runner from its two services.
    pub fn new(release_sync_service: ReleaseSyncService, telegram_worker: TelegramWorker) -> Self {
        Self {
            release_sync_service,
            telegram_worker,
        }
    }

    /// Runs the sync and notification loops concurrently.
    ///
    /// Uses [`tokio::join!`], so both futures are polled on the current task.
    /// Since neither loop ends, this method never returns.
    pub async fn run(&self) {
        tokio::join!(self.run_sync_loop(), self.run_notification_loop(),);
    }

    /// Synchronizes releases every 6 hours and prints a summary to stdout.
    ///
    /// Failures are written to stderr and retried on the next tick.
    async fn run_sync_loop(&self) {
        let mut sync_interval = interval(Duration::from_secs(6 * 60 * 60));
        sync_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

        loop {
            sync_interval.tick().await;

            match self.release_sync_service.sync().await {
                Ok(result) => {
                    println!("Release synchronization completed!");

                    println!("Total received: {}", result.summary.total_received);
                    println!("Inserted: {}", result.summary.inserted);
                    println!("Updated: {}", result.summary.updated);
                    println!("Unchanged: {}", result.summary.unchanged);
                    println!("Events generated: {}", result.events.len());
                }

                Err(error) => {
                    eprintln!("AniList synchronization failed: {}", error);
                }
            }
        }
    }

    /// Processes pending notifications every 30 seconds.
    ///
    /// Failures are written to stderr; affected notifications are retried by
    /// the worker according to their state in the database.
    async fn run_notification_loop(&self) {
        let mut notification_interval = interval(Duration::from_secs(30));

        notification_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

        loop {
            notification_interval.tick().await;

            if let Err(error) = self.telegram_worker.process_pending().await {
                eprintln!("Notification processing failed: {}", error);
            }
        }
    }
}
