//! Persistence for calendar seasons and their fixed Telegram topics.

use chrono::NaiveDate;
use sqlx::{PgPool, Postgres, Transaction};

use crate::models::season::{Season, SeasonTrackingStatus};

/// Repository for the `seasons` and `season_topics` tables.
///
/// Cheap to clone: it only holds a [`PgPool`] handle. [`Self::get_or_create`]
/// runs inside a transaction supplied by the caller, so seasons are created
/// atomically together with the releases that reference them; the other
/// operations use the pool directly.
#[derive(Clone)]
pub struct SeasonRepository {
    pool: PgPool,
}

/// An `Active` season whose start has not been announced in its topic.
#[derive(Debug, sqlx::FromRow)]
pub struct SeasonStart {
    /// Database ID.
    pub id: i64,
    /// Season name as stored in `seasons.name`.
    pub name: String,
    /// Calendar year.
    pub year: i32,
    /// First day of the season.
    pub start_date: NaiveDate,
    /// Last day of the season.
    pub end_date: NaiveDate,
    /// Fixed topic of the season name.
    pub telegram_thread_id: i64,
    /// Releases whose season of origin is this season.
    pub release_count: i64,
}

/// Number of seasons moved to each status by
/// [`SeasonRepository::update_tracking_statuses`].
#[derive(Debug, Default)]
pub struct TrackingStatusUpdate {
    /// Seasons moved from `Scheduled` to `Prepared`.
    pub prepared: u64,
    /// Seasons moved to `Active`.
    pub activated: u64,
    /// Seasons moved to `Completed`.
    pub completed: u64,
}

impl SeasonRepository {
    /// Creates the repository.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Inserts `season` if no row exists for its `(name, year)` and returns it
    /// with its database ID set.
    ///
    /// Uses `ON CONFLICT (name, year) DO UPDATE SET name = EXCLUDED.name`, a
    /// no-op update whose only purpose is to make `RETURNING id` also return
    /// the ID of an existing row. Existing rows keep their stored dates and
    /// status; the returned struct carries the values computed in memory.
    ///
    /// # Errors
    ///
    /// Database error.
    pub async fn get_or_create(
        &self,
        transaction: &mut Transaction<'_, Postgres>,
        mut season: Season,
    ) -> Result<Season, sqlx::Error> {
        let id = sqlx::query_scalar::<_, i64>(
            r#"
    INSERT INTO seasons (
        name,
        year,
        start_date,
        end_date,
        activation_date,
        tracking_status
    )
    VALUES ($1, $2, $3, $4, $5, $6)
    ON CONFLICT (name, year)
    DO UPDATE SET name = EXCLUDED.name
    RETURNING id
    "#,
        )
        .bind(season.name.as_str())
        .bind(season.year)
        .bind(season.start_date)
        .bind(season.end_date)
        .bind(season.activation_date)
        .bind(season.tracking_status.as_str())
        .fetch_one(&mut **transaction)
        .await?;

        season.id = Some(id);
        Ok(season)
    }

    /// Advances the tracking lifecycle of every season as of `today`, in one
    /// transaction:
    ///
    /// 1. Any season that is not `Completed` and whose `end_date` is before
    ///    `today` becomes `Completed`.
    /// 2. Any `Scheduled` or `Prepared` season with
    ///    `start_date <= today <= end_date` becomes `Active`.
    /// 3. Any `Scheduled` season with `activation_date <= today < start_date`
    ///    becomes `Prepared`.
    ///
    /// Steps are skipped when the dates have already passed (e.g. a season
    /// created after its start goes from `Scheduled` straight to `Active`).
    ///
    /// Idempotent: running it again on the same day changes nothing.
    ///
    /// # Errors
    ///
    /// Database error.
    pub async fn update_tracking_statuses(
        &self,
        today: NaiveDate,
    ) -> Result<TrackingStatusUpdate, sqlx::Error> {
        let mut transaction = self.pool.begin().await?;

        let completed = sqlx::query(
            r#"
    UPDATE seasons
    SET tracking_status = $1
    WHERE tracking_status <> $1
      AND end_date < $2
    "#,
        )
        .bind(SeasonTrackingStatus::Completed.as_str())
        .bind(today)
        .execute(&mut *transaction)
        .await?
        .rows_affected();

        let activated = sqlx::query(
            r#"
    UPDATE seasons
    SET tracking_status = $1
    WHERE tracking_status IN ($2, $3)
      AND start_date <= $4
      AND end_date >= $4
    "#,
        )
        .bind(SeasonTrackingStatus::Active.as_str())
        .bind(SeasonTrackingStatus::Scheduled.as_str())
        .bind(SeasonTrackingStatus::Prepared.as_str())
        .bind(today)
        .execute(&mut *transaction)
        .await?
        .rows_affected();

        let prepared = sqlx::query(
            r#"
    UPDATE seasons
    SET tracking_status = $1
    WHERE tracking_status = $2
      AND activation_date <= $3
      AND start_date > $3
    "#,
        )
        .bind(SeasonTrackingStatus::Prepared.as_str())
        .bind(SeasonTrackingStatus::Scheduled.as_str())
        .bind(today)
        .execute(&mut *transaction)
        .await?
        .rows_affected();

        transaction.commit().await?;

        Ok(TrackingStatusUpdate {
            prepared,
            activated,
            completed,
        })
    }

    /// Returns the names of the seasons that are `Prepared` or `Active` but
    /// whose fixed topic (see `season_topics`) does not exist yet.
    ///
    /// # Errors
    ///
    /// Database error.
    pub async fn find_season_names_without_topic(&self) -> Result<Vec<String>, sqlx::Error> {
        sqlx::query_scalar::<_, String>(
            r#"
    SELECT s.name
    FROM seasons s
    LEFT JOIN season_topics t ON t.season_name = s.name
    WHERE s.tracking_status IN ($1, $2)
      AND t.season_name IS NULL
    GROUP BY s.name
    ORDER BY MIN(s.start_date)
    "#,
        )
        .bind(SeasonTrackingStatus::Prepared.as_str())
        .bind(SeasonTrackingStatus::Active.as_str())
        .fetch_all(&self.pool)
        .await
    }

    /// Stores the fixed Telegram topic created for a season name.
    ///
    /// # Errors
    ///
    /// Database error, including a unique violation if the name already has
    /// a topic.
    pub async fn insert_topic(&self, season_name: &str, thread_id: i64) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
    INSERT INTO season_topics (season_name, telegram_thread_id)
    VALUES ($1, $2)
    "#,
        )
        .bind(season_name)
        .bind(thread_id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// Returns the Telegram topic of a season (the fixed topic of its name),
    /// or `None` if the season does not exist or its topic is not created
    /// yet.
    ///
    /// # Errors
    ///
    /// Database error.
    pub async fn find_telegram_thread_id(
        &self,
        season_id: i64,
    ) -> Result<Option<i64>, sqlx::Error> {
        sqlx::query_scalar::<_, i64>(
            r#"
    SELECT t.telegram_thread_id
    FROM seasons s
    JOIN season_topics t ON t.season_name = s.name
    WHERE s.id = $1
    "#,
        )
        .bind(season_id)
        .fetch_optional(&self.pool)
        .await
    }

    /// Returns the `Active` seasons whose start has not been announced yet
    /// and whose topic exists, with the number of releases that premiere in
    /// them.
    ///
    /// # Errors
    ///
    /// Database error.
    pub async fn find_unannounced_starts(&self) -> Result<Vec<SeasonStart>, sqlx::Error> {
        sqlx::query_as::<_, SeasonStart>(
            r#"
    SELECT
        s.id,
        s.name,
        s.year,
        s.start_date,
        s.end_date,
        t.telegram_thread_id,
        (SELECT COUNT(*) FROM releases r WHERE r.season_id = s.id) AS release_count
    FROM seasons s
    JOIN season_topics t ON t.season_name = s.name
    WHERE s.tracking_status = $1
      AND s.start_announced_at IS NULL
    ORDER BY s.start_date
    "#,
        )
        .bind(SeasonTrackingStatus::Active.as_str())
        .fetch_all(&self.pool)
        .await
    }

    /// Records that the start of a season has been announced.
    ///
    /// # Errors
    ///
    /// Database error.
    pub async fn mark_start_announced(&self, season_id: i64) -> Result<(), sqlx::Error> {
        sqlx::query(
            r#"
    UPDATE seasons
    SET start_announced_at = NOW()
    WHERE id = $1
    "#,
        )
        .bind(season_id)
        .execute(&self.pool)
        .await?;

        Ok(())
    }
}
