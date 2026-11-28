//! # Shiori
//!
//! Release tracker that periodically pulls upcoming anime from AniList,
//! persists them in PostgreSQL, detects what changed since the previous
//! synchronization and notifies a Telegram chat only about new releases or
//! relevant updates.
//!
//! ## Architecture overview
//!
//! ```text
//! main ─► bootstrap (config + dependency wiring) ─► ApplicationRunner
//!                                                     ├─ sync loop (every 6 h)
//!                                                     │    ReleaseProvider (AniList)
//!                                                     │      └► ReleaseRepository ─► releases / release_history /
//!                                                     │                              seasons / notifications (enqueue)
//!                                                     └─ notification loop (every 30 s)
//!                                                          TelegramWorker ─► NotificationRepository (claim)
//!                                                                         └► TelegramService ─► Telegram Bot API
//! ```
//!
//! Synchronization and delivery are decoupled through the `notifications`
//! table (transactional outbox): an event is enqueued in the same database
//! transaction that stores the release change, and a separate worker delivers
//! it with retries.
//!
//! ## Module map
//!
//! | Module         | Responsibility                                                    |
//! |----------------|-------------------------------------------------------------------|
//! | `application`  | Long-running async loops (sync and notification delivery).        |
//! | `bootstrap`    | Loads configuration and wires every dependency.                   |
//! | `clients`      | Low-level HTTP clients for AniList (GraphQL) and Telegram.        |
//! | `config`       | Typed configuration loaded from environment variables / `.env`.   |
//! | `database`     | PostgreSQL connection pool.                                       |
//! | `models`       | Domain models and external API DTOs.                              |
//! | `provider`     | `ReleaseProvider` abstraction over release data sources.          |
//! | `repositories` | SQL persistence for releases, seasons and notifications.          |
//! | `services`     | Business logic: provider mapping, sync, formatting, delivery.     |

mod application;
mod bootstrap;
mod clients;
mod config;
mod database;
mod models;
mod provider;
mod repositories;
mod services;

/// Application entry point.
///
/// Starts the Tokio multi-threaded runtime and delegates all startup work to
/// [`bootstrap::run`]. Returns an error only if startup fails (missing
/// configuration, database unreachable); once running, the loops never return.
#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    bootstrap::run().await
}
