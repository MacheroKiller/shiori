//! Persistence and change detection for releases.
//!
//! [`ReleaseRepository::sync_many`] is the core of the synchronization: for
//! each incoming release it assigns its season of origin, compares it with
//! the stored version, writes the differences to `release_history`, upserts
//! the row in `releases` and enqueues notification events — all inside one
//! transaction (transactional outbox pattern).
//!
//! Season of origin rules:
//! - It is derived from the complete release date with Shiori's calendar.
//! - Without a complete date, a release gets no season.
//! - While the stored release is `NOT_YET_RELEASED`, a date change moves it
//!   to the new season (a delay before the premiere is not a new origin).
//! - Once the stored release has started (any other status), its season is
//!   fixed: later date corrections are recorded but never move it.

use sqlx::PgPool;

use crate::{
    models::{
        release::{Release, ReleaseSource, STATUS_CANCELLED, STATUS_FINISHED},
        release_event::{ReleaseChange, ReleaseEvent},
        season::{Season, SeasonTrackingStatus},
        sync_result::SyncResult,
    },
    repositories::{
        notification_repository::NotificationRepository, season_repository::SeasonRepository,
    },
};

use chrono::NaiveDate;

/// `field_changed` value of the last-aired-episode change. It is recorded in
/// `release_history` but notified as an `EpisodeAired` event.
const AIRED_EPISODES_FIELD: &str = "aired_episodes";

/// A release row as stored in the database, joined with its season.
///
/// Column types follow PostgreSQL (`BIGINT` → `i64`, `INTEGER` → `i32`).
#[derive(Debug, sqlx::FromRow)]
pub struct StoredRelease {
    /// `releases.id`.
    pub id: i64,
    /// Stored title.
    pub title: String,
    /// Stored synopsis.
    pub description: Option<String>,
    /// Stored genres (`TEXT[]`).
    pub genres: Vec<String>,
    /// Stored image URL.
    pub image_url: Option<String>,
    /// Stored complete release date.
    pub release_date: Option<NaiveDate>,
    /// Stored provider status.
    pub status: String,
    /// Stored episode count.
    pub episodes: Option<i32>,
    /// Stored last aired episode.
    pub aired_episodes: Option<i32>,
    /// Stored episode duration in minutes.
    pub duration: Option<i32>,
    /// `releases.season_id`.
    pub season_id: Option<i64>,
    /// `seasons.name` from the join (`Winter`, `Spring`, ...).
    pub season_name: Option<String>,
    /// `seasons.year` from the join.
    pub season_year: Option<i32>,
}

/// Repository for the `releases` and `release_history` tables.
///
/// Uses [`SeasonRepository`] and [`NotificationRepository`] so that seasons
/// and notifications are written in the same transaction as the release.
pub struct ReleaseRepository {
    pool: PgPool,
    season_repository: SeasonRepository,
    notification_repository: NotificationRepository,
}

impl ReleaseRepository {
    /// Creates the repository.
    pub fn new(
        pool: PgPool,
        season_repository: SeasonRepository,
        notification_repository: NotificationRepository,
    ) -> Self {
        Self {
            pool,
            season_repository,
            notification_repository,
        }
    }

    /// Compares a stored release with the incoming version and returns one
    /// [`ReleaseChange`] per differing field.
    ///
    /// Compared fields: `title`, `description`, `genres`, `image_url`,
    /// `release_date`, `status`, `episodes`, `aired_episodes`, `duration` and
    /// `season`.
    ///
    /// - `release_date`: only a complete incoming date counts; an incomplete
    ///   date is treated as `None`.
    /// - `season`: compared as `"<Name> <Year>"`. When `season` is `None`
    ///   (incoming date incomplete) the stored season is kept, so no change
    ///   is reported.
    pub fn detect_changes(
        stored: &StoredRelease,
        incoming: &Release,
        season: Option<&Season>,
    ) -> Vec<ReleaseChange> {
        let mut changes = Vec::new();

        // Title
        if stored.title != incoming.title {
            changes.push(ReleaseChange {
                field_changed: "title".to_string(),
                old_value: Some(stored.title.clone()),
                new_value: Some(incoming.title.clone()),
            });
        }

        // Description
        if stored.description.as_deref() != incoming.description.as_deref() {
            changes.push(ReleaseChange {
                field_changed: "description".to_string(),
                old_value: stored.description.clone(),
                new_value: incoming.description.clone(),
            });
        }

        // Genres
        if stored.genres != incoming.genres {
            changes.push(ReleaseChange {
                field_changed: "genres".to_string(),
                old_value: Some(stored.genres.join(", ")),
                new_value: Some(incoming.genres.join(", ")),
            });
        }

        // Image
        if stored.image_url.as_deref() != incoming.image_url.as_deref() {
            changes.push(ReleaseChange {
                field_changed: "image_url".to_string(),
                old_value: stored.image_url.clone(),
                new_value: incoming.image_url.clone(),
            });
        }

        // Release Date
        let new_date = incoming.release_date.as_ref().and_then(|date| {
            match (date.year, date.month, date.day) {
                (Some(year), Some(month), Some(day)) => {
                    chrono::NaiveDate::from_ymd_opt(year as i32, month, day)
                }
                _ => None,
            }
        });

        if stored.release_date != new_date {
            changes.push(ReleaseChange {
                field_changed: "release_date".to_string(),
                old_value: stored.release_date.map(|date| date.to_string()),
                new_value: new_date.map(|date| date.to_string()),
            });
        }

        // Status
        if stored.status != incoming.status {
            changes.push(ReleaseChange {
                field_changed: "status".to_string(),
                old_value: Some(stored.status.clone()),
                new_value: Some(incoming.status.clone()),
            });
        }

        // Episodes
        let new_episodes = incoming.episodes.map(|value| value as i32);

        if stored.episodes != new_episodes {
            changes.push(ReleaseChange {
                field_changed: "episodes".to_string(),
                old_value: stored.episodes.map(|value| value.to_string()),
                new_value: new_episodes.map(|value| value.to_string()),
            });
        }

        // Aired episodes
        let new_aired_episodes = incoming.aired_episodes.map(|value| value as i32);

        if stored.aired_episodes != new_aired_episodes {
            changes.push(ReleaseChange {
                field_changed: AIRED_EPISODES_FIELD.to_string(),
                old_value: stored.aired_episodes.map(|value| value.to_string()),
                new_value: new_aired_episodes.map(|value| value.to_string()),
            });
        }

        // Duration
        let new_duration = incoming.duration.map(|value| value as i32);

        if stored.duration != new_duration {
            changes.push(ReleaseChange {
                field_changed: "duration".to_string(),
                old_value: stored.duration.map(|value| value.to_string()),
                new_value: new_duration.map(|value| value.to_string()),
            });
        }

        // Season
        let old_season = match (&stored.season_name, stored.season_year) {
            (Some(name), Some(year)) => Some(format!("{} {}", name, year)),
            _ => None,
        };

        let new_season = season
            .map(|season| format!("{:?} {}", season.name, season.year))
            .or_else(|| old_season.clone());

        if old_season != new_season {
            changes.push(ReleaseChange {
                field_changed: "season".to_string(),
                old_value: old_season,
                new_value: new_season,
            });
        }

        changes
    }

    /// Persists a batch of releases in a single transaction.
    ///
    /// For each release:
    /// 1. Looks up the stored row by `(external_id, source)` and locks it
    ///    (`FOR UPDATE OF r`).
    /// 2. Resolves the season of origin (see the module rules): fixed if the
    ///    stored release has started; otherwise from the complete release
    ///    date (getting or creating the [`Season`]), or the stored one if the
    ///    date is incomplete.
    /// 3. An unknown incoming `aired_episodes` keeps the stored value.
    /// 4. **Existing release:** detects changes, inserts them into
    ///    `release_history` and updates the row. Then enqueues a
    ///    `ReleaseUpdated` event with every change except `aired_episodes`
    ///    (if any), and an `EpisodeAired` event if the last aired episode
    ///    went up from a known value. `EpisodeAired` is deduplicated by
    ///    `notifications.dedup_key`.
    /// 5. **New release:** inserts the row and enqueues a `NewRelease` event.
    ///
    /// The transaction is committed only after the whole batch succeeds.
    ///
    /// # Errors
    ///
    /// Any database or serialization error rolls back the entire batch
    /// (the transaction is dropped without commit).
    pub async fn sync_many(
        &self,
        releases: Vec<Release>,
    ) -> Result<SyncResult, Box<dyn std::error::Error + Send + Sync>> {
        let mut sync_result = SyncResult::default();
        let mut transaction = self.pool.begin().await?;

        for mut release in releases {
            sync_result.summary.total_received += 1;

            let source_name = format!("{:?}", release.source);

            let release_date = release.release_date.as_ref().and_then(|date| {
                chrono::NaiveDate::from_ymd_opt(date.year? as i32, date.month?, date.day?)
            });

            // Find existing release
            let existing_release = sqlx::query_as::<_, StoredRelease>(
                r#"
       SELECT
    r.id,
    r.title,
    r.description,
    r.genres,
    r.image_url,
    r.release_date,
    r.status,
    r.episodes,
    r.aired_episodes,
    r.duration,
    r.season_id,
    s.name AS season_name,
    s.year AS season_year
FROM releases r
LEFT JOIN seasons s ON s.id = r.season_id
WHERE r.external_id = $1
  AND r.source = $2
FOR UPDATE OF r
            "#,
            )
            .bind(release.external_id as i64)
            .bind(&source_name)
            .fetch_optional(&mut *transaction)
            .await?;

            // Resolve the season of origin
            let mut assigned_season: Option<Season> = None;

            let origin_fixed = existing_release.as_ref().is_some_and(|existing| {
                existing.season_id.is_some() && Release::has_started(&existing.status)
            });

            if origin_fixed {
                // The release has started: its season of origin never changes
                release.season_id = existing_release.as_ref().and_then(|e| e.season_id);
            } else if let Some(release_date) = release_date {
                let season = Season::from_date(release_date);

                let persisted_season = self
                    .season_repository
                    .get_or_create(&mut transaction, season)
                    .await?;

                release.season_id = persisted_season.id;
                assigned_season = Some(persisted_season);
            } else if let Some(existing_release) = &existing_release {
                // Preserve the previous season when the release date is incomplete
                release.season_id = existing_release.season_id;
            }

            // Unknown aired episodes (e.g. on hiatus) keep the stored value
            if release.aired_episodes.is_none() {
                release.aired_episodes = existing_release
                    .as_ref()
                    .and_then(|existing| existing.aired_episodes)
                    .and_then(|value| u32::try_from(value).ok());
            }

            match existing_release {
                Some(existing_release) => {
                    // Detect changes
                    release.id = Some(existing_release.id as u64);

                    let release_changes =
                        Self::detect_changes(&existing_release, &release, assigned_season.as_ref());

                    // Save changes to history
                    for change in &release_changes {
                        sqlx::query(
                            r#"
                        INSERT INTO release_history (
                            release_id,
                            field_changed,
                            old_value,
                            new_value
                        )
                        VALUES ($1, $2, $3, $4)
                        "#,
                        )
                        .bind(existing_release.id)
                        .bind(&change.field_changed)
                        .bind(&change.old_value)
                        .bind(&change.new_value)
                        .execute(&mut *transaction)
                        .await?;
                    }

                    // Update existing release
                    sqlx::query(
                        r#"
                    UPDATE releases
                    SET
                        title = $1,
                        description = $2,
                        genres = $3,
                        image_url = $4,
                        release_date = $5,
                        status = $6,
                        episodes = $7,
                        duration = $8,
                        last_provider_update = $9,
                        season_id = $10,
                        aired_episodes = $11
                    WHERE id = $12
                    "#,
                    )
                    .bind(&release.title)
                    .bind(&release.description)
                    .bind(&release.genres)
                    .bind(&release.image_url)
                    .bind(release_date)
                    .bind(&release.status)
                    .bind(release.episodes.map(|value| value as i32))
                    .bind(release.duration.map(|value| value as i32))
                    .bind(release.last_provider_update.map(|value| value as i64))
                    .bind(release.season_id)
                    .bind(release.aired_episodes.map(|value| value as i32))
                    .bind(existing_release.id)
                    .execute(&mut *transaction)
                    .await?;

                    if release_changes.is_empty() {
                        sync_result.summary.unchanged += 1;
                        continue;
                    }

                    sync_result.summary.updated += 1;

                    let mut events = Vec::new();

                    // Episode progress: only an increase from a known value
                    let previous_episode = existing_release
                        .aired_episodes
                        .and_then(|value| u32::try_from(value).ok());

                    if let (Some(previous_episode), Some(episode)) =
                        (previous_episode, release.aired_episodes)
                        && episode > previous_episode
                    {
                        events.push(ReleaseEvent::EpisodeAired {
                            release: release.clone(),
                            previous_episode,
                            episode,
                        });
                    }

                    // Every other change
                    let other_changes: Vec<ReleaseChange> = release_changes
                        .into_iter()
                        .filter(|change| change.field_changed != AIRED_EPISODES_FIELD)
                        .collect();

                    if !other_changes.is_empty() {
                        events.insert(
                            0,
                            ReleaseEvent::ReleaseUpdated {
                                release,
                                changes: other_changes,
                            },
                        );
                    }

                    for event in events {
                        let enqueued = self
                            .notification_repository
                            .enqueue_in_transaction(&mut transaction, &event)
                            .await?;

                        if !enqueued {
                            continue;
                        }

                        if matches!(event, ReleaseEvent::EpisodeAired { .. }) {
                            sync_result.summary.episodes_aired += 1;
                        }

                        sync_result.events.push(event);
                    }
                }

                None => {
                    // Insert new release
                    let id: i64 = sqlx::query_scalar(
                        r#"
                    INSERT INTO releases (
                        external_id,
                        source,
                        title,
                        description,
                        genres,
                        image_url,
                        release_date,
                        status,
                        episodes,
                        duration,
                        last_provider_update,
                        season_id,
                        aired_episodes
                    )
                    VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)
                    RETURNING id
                    "#,
                    )
                    .bind(release.external_id as i64)
                    .bind(&source_name)
                    .bind(&release.title)
                    .bind(&release.description)
                    .bind(&release.genres)
                    .bind(&release.image_url)
                    .bind(release_date)
                    .bind(&release.status)
                    .bind(release.episodes.map(|value| value as i32))
                    .bind(release.duration.map(|value| value as i32))
                    .bind(release.last_provider_update.map(|value| value as i64))
                    .bind(release.season_id)
                    .bind(release.aired_episodes.map(|value| value as i32))
                    .fetch_one(&mut *transaction)
                    .await?;

                    release.id = Some(id as u64);

                    sync_result.summary.inserted += 1;
                    let event = ReleaseEvent::NewRelease(release);

                    self.notification_repository
                        .enqueue_in_transaction(&mut transaction, &event)
                        .await?;

                    sync_result.events.push(event);
                }
            }
        }

        transaction.commit().await?;

        Ok(sync_result)
    }

    /// Returns the provider IDs of the stored releases of `source` that must
    /// be tracked:
    ///
    /// - their season of origin has started tracking (`Active` or
    ///   `Completed`): nothing is tracked while a season is only `Scheduled`
    ///   or `Prepared`;
    /// - their status is not terminal (`FINISHED` or `CANCELLED`), so an
    ///   unfinished release keeps being tracked after its season ends.
    ///
    /// Releases without a season (no complete date) are never tracked.
    ///
    /// # Errors
    ///
    /// Database error.
    pub async fn find_tracked_external_ids(
        &self,
        source: ReleaseSource,
    ) -> Result<Vec<u32>, sqlx::Error> {
        let ids = sqlx::query_scalar::<_, i64>(
            r#"
    SELECT r.external_id
    FROM releases r
    JOIN seasons s ON s.id = r.season_id
    WHERE r.source = $1
      AND r.status NOT IN ($2, $3)
      AND s.tracking_status IN ($4, $5)
    ORDER BY r.external_id
    "#,
        )
        .bind(format!("{:?}", source))
        .bind(STATUS_FINISHED)
        .bind(STATUS_CANCELLED)
        .bind(SeasonTrackingStatus::Active.as_str())
        .bind(SeasonTrackingStatus::Completed.as_str())
        .fetch_all(&self.pool)
        .await?;

        Ok(ids
            .into_iter()
            .filter_map(|id| u32::try_from(id).ok())
            .collect())
    }
    /// Looks up a release by provider ID and source name (e.g. `"AniList"`),
    /// without locking.
    ///
    /// Not used by the application yet.
    #[expect(dead_code, reason = "planned lookup by provider ID")]
    pub async fn find_by_external_id(
        &self,
        external_id: i64,
        source: &str,
    ) -> Result<Option<StoredRelease>, sqlx::Error> {
        let release = sqlx::query_as::<_, StoredRelease>(
            r#"
    SELECT
        r.id,
        r.title,
        r.description,
        r.genres,
        r.image_url,
        r.release_date,
        r.status,
        r.episodes,
        r.aired_episodes,
        r.duration,
        r.season_id,
        s.name AS season_name,
        s.year AS season_year
    FROM releases r
    LEFT JOIN seasons s ON s.id = r.season_id
    WHERE r.external_id = $1
      AND r.source = $2
    "#,
        )
        .bind(external_id)
        .bind(source)
        .fetch_optional(&self.pool)
        .await?;

        Ok(release)
    }
}
