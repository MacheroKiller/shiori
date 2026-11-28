//! PostgreSQL connection pool creation.

use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

/// Creates a PostgreSQL connection pool with up to 5 connections.
///
/// The pool is cheap to clone (it is reference-counted internally) and is
/// shared by every repository.
///
/// # Errors
///
/// Returns [`sqlx::Error`] if the URL is invalid or the first connection
/// cannot be established.
pub async fn create_pool(database_url: &str) -> Result<PgPool, sqlx::Error> {
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect(database_url)
        .await?;

    Ok(pool)
}
