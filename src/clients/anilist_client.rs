//! Generic GraphQL client for the AniList API (`https://graphql.anilist.co`).

use std::sync::Arc;

use crate::{
    clients::http_client::HttpClient,
    models::anilist::{AniListRequest, AniListResponse, GraphQLError},
};

/// Errors returned by [`AniListClient`].
#[derive(Debug)]
pub enum AniListError {
    /// Transport error, non-2xx status, or response body that could not be
    /// deserialized.
    Http(reqwest::Error),
    /// The request reached AniList but the GraphQL response contains errors.
    GraphQL(Vec<GraphQLError>),
    /// The response has neither `data` nor `errors`.
    MissingData,
}

/// Executes GraphQL queries against AniList.
pub struct AniListClient {
    http_client: Arc<HttpClient>,
}

impl AniListClient {
    /// Creates a client that uses the shared [`HttpClient`].
    pub fn new(http_client: Arc<HttpClient>) -> Self {
        AniListClient { http_client }
    }

    /// Executes `query` with `variables` and returns the `data` field as `T`.
    ///
    /// If the response contains `errors`, they take precedence over any
    /// partial `data`.
    ///
    /// # Errors
    ///
    /// See [`AniListError`].
    pub async fn execute<T, V>(&self, query: &str, variables: V) -> Result<T, AniListError>
    where
        T: serde::de::DeserializeOwned,
        V: serde::Serialize,
    {
        let body = AniListRequest {
            query: query.to_string(),
            variables,
        };
        let response = self
            .http_client
            .post::<AniListResponse<T>, _>("https://graphql.anilist.co", &body)
            .await?;

        if let Some(errors) = response.errors {
            Err(AniListError::GraphQL(errors))
        } else if let Some(data) = response.data {
            Ok(data)
        } else {
            Err(AniListError::MissingData)
        }
    }
}

impl From<reqwest::Error> for AniListError {
    fn from(error: reqwest::Error) -> Self {
        AniListError::Http(error)
    }
}

impl std::fmt::Display for AniListError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AniListError::Http(error) => write!(f, "HTTP error: {}", error),
            AniListError::GraphQL(errors) => {
                let messages: Vec<&str> =
                    errors.iter().map(|error| error.message.as_str()).collect();
                write!(f, "GraphQL errors: {}", messages.join("; "))
            }
            AniListError::MissingData => write!(f, "AniList returned no data"),
        }
    }
}

impl std::error::Error for AniListError {}
