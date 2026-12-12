//! Business logic.
//!
//! | Service               | Role                                                         |
//! |-----------------------|--------------------------------------------------------------|
//! | `anilist_service`     | Fetches AniList pages and maps them to `Release`.            |
//! | `release_sync_service`| Orchestrates provider → repository synchronization.          |
//! | `notification_policy` | Decides which events deserve a Telegram message.             |
//! | `telegram_service`    | Formats events as HTML messages and sends them.              |
//! | `notification_worker` | Drains the notification queue with retry handling.           |
//! | `season_tracking_service` | Advances season lifecycle and creates seasonal topics.   |

pub mod anilist_service;
pub mod notification_policy;
pub mod notification_worker;
pub mod release_sync_service;
pub mod season_tracking_service;
pub mod telegram_service;
