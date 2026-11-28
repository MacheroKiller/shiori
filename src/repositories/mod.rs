//! Data access layer (PostgreSQL via SQLx).
//!
//! Queries are built at runtime (`sqlx::query`, `query_as`), not with the
//! compile-time checked macros, so building the project does not require a
//! live database.

pub mod notification_repository;
pub mod release_repository;
pub mod season_repository;
