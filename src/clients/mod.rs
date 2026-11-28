//! Low-level clients for external HTTP APIs.
//!
//! Clients only know how to talk to an API (URLs, request/response shapes,
//! transport errors). Business rules live in `services`.

pub mod anilist;
pub mod anilist_client;
pub mod http_client;
pub mod telegram_client;
