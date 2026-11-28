//! GraphQL query documents sent to the AniList API.
//!
//! Field names returned by these queries must match the DTOs in
//! `models::anilist` (camelCase fields are mapped with `#[serde(rename)]`).

/// Paginated list of anime that have not been released yet, ordered by start
/// date.
///
/// Variables:
/// - `$page`: page number, starting at 1.
/// - `$perPage`: items per page (AniList allows up to 50).
///
/// Deserialized into `models::anilist::UpcomingAnimeResponse`.
pub const UPCOMING_ANIME: &str = r#"
    query ($page: Int, $perPage: Int) {
    Page(page: $page, perPage: $perPage) {
        media(
            type: ANIME
            status: NOT_YET_RELEASED
            sort: START_DATE
        ) {
            id
            title {
                romaji
                english
                native
            }
            startDate {
                year
                month
                day
            }
            season
            seasonYear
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
        }
pageInfo {
    currentPage
    hasNextPage
}
    }
}
"#;
