//! Thin wrapper around [`reqwest::Client`] for JSON POST requests.
//!
//! A single instance is created in `bootstrap` and shared through an `Arc`,
//! so every API client reuses the same connection pool.

use reqwest::{Client, Response};

/// Shared HTTP client used by all external API clients.
pub struct HttpClient {
    client: Client,
}

impl HttpClient {
    /// Creates a client with reqwest's default settings.
    ///
    /// Note: the default configuration has no request timeout.
    pub fn new() -> Self {
        Self {
            client: Client::new(),
        }
    }

    /// Sends `body` as JSON to `url` and deserializes a JSON response into `T`.
    ///
    /// # Errors
    ///
    /// Returns [`reqwest::Error`] on transport failure, on a non-2xx status
    /// code (via `error_for_status`) or if the body cannot be parsed as `T`.
    pub async fn post<T, B>(&self, url: &str, body: &B) -> Result<T, reqwest::Error>
    where
        T: serde::de::DeserializeOwned,
        B: serde::Serialize + ?Sized,
    {
        let response = self.post_raw(url, body).await?.error_for_status()?;

        Ok(response.json::<T>().await?)
    }

    /// Sends `body` as JSON to `url` and returns the raw [`Response`].
    ///
    /// The status code is **not** checked, so callers can inspect error
    /// bodies themselves (used by the Telegram client).
    ///
    /// # Errors
    ///
    /// Returns [`reqwest::Error`] only on transport failure.
    pub async fn post_raw<B>(&self, url: &str, body: &B) -> Result<Response, reqwest::Error>
    where
        B: serde::Serialize + ?Sized,
    {
        self.client.post(url).json(body).send().await
    }
}
