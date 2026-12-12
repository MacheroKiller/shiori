//! Main execution loops.
//!
//! [`ApplicationRunner`] runs two independent periodic tasks concurrently on
//! the same Tokio task:
//!
//! | Loop          | Interval | Work                                                  |
//! |---------------|----------|-------------------------------------------------------|
//! | Sync          | 6 hours  | Season tracking, then provider sync, then season tracking again. |
//! | Notification  | 30 s     | Deliver pending notifications to Telegram.            |
//!
//! Both loops use [`MissedTickBehavior::Skip`]: if one iteration takes longer
//! than the interval, missed ticks are dropped instead of firing in a burst.
//! The first tick of a Tokio interval completes immediately, so a sync runs
//! right after startup. Errors are logged and never stop a loop.
//!
//! Season tracking runs **before** the provider sync, so that seasons that
//! just started are tracked in that same sync and seasons that were just
//! prepared already have their topic when notifications are queued, and
//! **after** it for seasons created by that same sync.

use std::time::Duration;

use tokio::time::{MissedTickBehavior, interval};

use crate::services::{
    notification_worker::TelegramWorker, release_sync_service::ReleaseSyncService,
    season_tracking_service::SeasonTrackingService,
};

/// Owns the services driven by the periodic loops.
pub struct ApplicationRunner {
    release_sync_service: ReleaseSyncService,
    season_tracking_service: SeasonTrackingService,
    telegram_worker: TelegramWorker,
}

impl ApplicationRunner {
    /// Creates a runner from its services.
    pub fn new(
        release_sync_service: ReleaseSyncService,
        season_tracking_service: SeasonTrackingService,
        telegram_worker: TelegramWorker,
    ) -> Self {
        Self {
            release_sync_service,
            season_tracking_service,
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

    /// Every 6 hours runs season tracking, synchronizes releases and runs
    /// season tracking again, printing summaries to stdout.
    ///
    /// Failures are written to stderr and retried on the next tick.
    async fn run_sync_loop(&self) {
        let mut sync_interval = interval(Duration::from_secs(6 * 60 * 60));
        sync_interval.set_missed_tick_behavior(MissedTickBehavior::Skip);

        loop {
            sync_interval.tick().await;

            self.track_seasons().await;

            match self.release_sync_service.sync().await {
                Ok(result) => {
                    println!("Release synchronization completed!");

                    println!("Total received: {}", result.summary.total_received);
                    println!("Inserted: {}", result.summary.inserted);
                    println!("Updated: {}", result.summary.updated);
                    println!("Unchanged: {}", result.summary.unchanged);
                    println!(
                        "Tracked: {} requested, {} received",
                        result.summary.tracked_requested, result.summary.tracked_received
                    );
                    println!("Episodes aired: {}", result.summary.episodes_aired);
                    println!("Events generated: {}", result.events.len());
                }

                Err(error) => {
                    eprintln!("AniList synchronization failed: {}", error);
                }
            }

            self.track_seasons().await;
        }
    }

    /// Runs one season tracking pass and logs what changed.
    async fn track_seasons(&self) {
        match self.season_tracking_service.run().await {
            Ok(summary) => {
                if summary.prepared > 0 || summary.activated > 0 || summary.completed > 0 {
                    println!(
                        "Seasons prepared: {}, activated: {}, completed: {}",
                        summary.prepared, summary.activated, summary.completed
                    );
                }

                for topic in &summary.topics_created {
                    println!("Season topic created: {}", topic);
                }

                for season in &summary.starts_announced {
                    println!("Season start announced: {}", season);
                }
            }

            Err(error) => {
                eprintln!("Season tracking failed: {}", error);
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
