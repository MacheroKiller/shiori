//! GraphQL query documents sent to the AniList API.
//!
//! Field names returned by these queries must match the DTOs in
//! `models::anilist` (camelCase fields are mapped by serde). Both queries
//! select the same media fields, defined once in `media_fields!`.

/// Media fields selected by every query; expands to a string literal so it
/// can be used inside `concat!`.
macro_rules! media_fields {
    () => {
        r#"
            id
            title {
                romaji
                english
            }
            startDate {
                year
                month
                day
            }
            status
            genres
            description(asHtml: false)
            episodes
            coverImage {
                large
                extraLarge
            }
            bannerImage
            updatedAt
            duration
            nextAiringEpisode {
                episode
            }
        "#
    };
}

/// Paginated list of anime that have not been released yet, ordered by start
/// date. Used to discover new releases.
///
/// Variables:
/// - `$page`: page number, starting at 1.
/// - `$perPage`: items per page (AniList allows up to 50).
///
/// Deserialized into `models::anilist::UpcomingAnimeResponse`.
pub const UPCOMING_ANIME: &str = concat!(
    r#"
query ($page: Int, $perPage: Int) {
    Page(page: $page, perPage: $perPage) {
        media(type: ANIME, status: NOT_YET_RELEASED, sort: START_DATE) {
"#,
    media_fields!(),
    r#"
        }
        pageInfo {
            currentPage
            hasNextPage
        }
    }
}
"#
);

/// Anime by AniList ID, whatever their status. Used to track releases that
/// are already stored until they reach a terminal status.
///
/// Variables:
/// - `$ids`: AniList IDs (send at most `$perPage` of them).
/// - `$page`: page number, starting at 1.
/// - `$perPage`: items per page (AniList allows up to 50).
///
/// Deserialized into `models::anilist::UpcomingAnimeResponse` (same shape).
pub const ANIME_BY_IDS: &str = concat!(
    r#"
query ($ids: [Int], $page: Int, $perPage: Int) {
    Page(page: $page, perPage: $perPage) {
        media(type: ANIME, id_in: $ids) {
"#,
    media_fields!(),
    r#"
        }
        pageInfo {
            currentPage
            hasNextPage
        }
    }
}
"#
);
