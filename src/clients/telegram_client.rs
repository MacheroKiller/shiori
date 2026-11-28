//! Client for the Telegram Bot API (`sendMessage` and `sendPhoto`).
//!
//! The client classifies failures into [`TelegramError`] variants so the
//! notification worker can decide whether to retry (rate limit, network,
//! server error) or give up (bad request, invalid chat, etc.).

use std::sync::Arc;

use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::clients::http_client::HttpClient;

/// Telegram Bot API client bound to a single bot token.
pub struct TelegramClient {
    http_client: Arc<HttpClient>,
    bot_token: String,
}

impl TelegramClient {
    /// Creates a client for the bot identified by `bot_token`.
    pub fn new(http_client: Arc<HttpClient>, bot_token: String) -> Self {
        Self {
            http_client,
            bot_token,
        }
    }

    /// Sends a text message (`sendMessage`).
    ///
    /// # Errors
    ///
    /// See [`TelegramError`].
    pub async fn send_message(
        &self,
        request: SendMessageRequest,
    ) -> Result<TelegramResponse<TelegramMessage>, TelegramError> {
        let url = format!("https://api.telegram.org/bot{}/sendMessage", self.bot_token);

        self.send_request(&url, &request).await
    }

    /// Sends a photo by URL with a caption (`sendPhoto`).
    ///
    /// Telegram downloads the image from `request.photo` itself.
    ///
    /// # Errors
    ///
    /// See [`TelegramError`].
    pub async fn send_photo(
        &self,
        request: SendPhotoRequest,
    ) -> Result<TelegramResponse<TelegramMessage>, TelegramError> {
        let url = format!("https://api.telegram.org/bot{}/sendPhoto", self.bot_token);

        self.send_request(&url, &request).await
    }

    /// Posts `body` to `url` and interprets the Telegram response envelope.
    ///
    /// Evaluation order:
    /// 1. Body that is not a valid Telegram envelope → [`TelegramError::InvalidResponse`].
    /// 2. `ok == false` → [`TelegramError::TelegramApi`] (includes `retry_after`
    ///    for HTTP 429).
    /// 3. Non-2xx status with `ok == true` → [`TelegramError::HttpStatus`].
    async fn send_request<T, B>(
        &self,
        url: &str,
        body: &B,
    ) -> Result<TelegramResponse<T>, TelegramError>
    where
        T: DeserializeOwned,
        B: Serialize + ?Sized,
    {
        let response = self.http_client.post_raw(url, body).await?;
        let status = response.status();
        let body = response.text().await?;

        let telegram_response: TelegramResponse<T> =
            serde_json::from_str(&body).map_err(|_| TelegramError::InvalidResponse {
                status: status.as_u16(),
                body: body.clone(),
            })?;

        if !telegram_response.ok {
            return Err(TelegramError::TelegramApi {
                error_code: telegram_response.error_code,
                description: telegram_response
                    .description
                    .unwrap_or_else(|| "Unknown Telegram API error".to_string()),
                retry_after: telegram_response
                    .parameters
                    .and_then(|parameters| parameters.retry_after),
            });
        }

        if !status.is_success() {
            return Err(TelegramError::HttpStatus {
                status: status.as_u16(),
                body,
            });
        }

        Ok(telegram_response)
    }
}

/// Body of a `sendMessage` request.
#[derive(Debug, Serialize)]
pub struct SendMessageRequest {
    /// Destination chat ID (or `@channelusername`).
    pub chat_id: String,
    /// Forum topic ID. Omitted from the JSON when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_thread_id: Option<u64>,
    /// Message text (max 4096 characters after entity parsing).
    pub text: String,
    /// Formatting mode, e.g. `"HTML"`. Omitted when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parse_mode: Option<String>,
}

/// Body of a `sendPhoto` request.
#[derive(Debug, Serialize)]
pub struct SendPhotoRequest {
    /// Destination chat ID (or `@channelusername`).
    pub chat_id: String,
    /// Forum topic ID. Omitted from the JSON when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_thread_id: Option<u64>,
    /// Public URL of the image (or a Telegram `file_id`).
    pub photo: String,
    /// Photo caption (max 1024 characters after entity parsing).
    pub caption: String,
    /// Formatting mode, e.g. `"HTML"`. Omitted when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parse_mode: Option<String>,
}

/// Standard Telegram Bot API response envelope.
#[derive(Debug, Deserialize)]
pub struct TelegramResponse<T> {
    /// `true` when the request succeeded.
    pub ok: bool,
    /// Method result when `ok` is `true`.
    pub result: Option<T>,
    /// Human-readable error description when `ok` is `false`.
    pub description: Option<String>,
    /// Error code (mirrors the HTTP status) when `ok` is `false`.
    pub error_code: Option<u16>,
    /// Extra error information, such as `retry_after`.
    pub parameters: Option<TelegramResponseParameters>,
}

/// Additional parameters Telegram attaches to some errors.
#[derive(Debug, Deserialize)]
pub struct TelegramResponseParameters {
    /// Seconds to wait before retrying, sent with HTTP 429 (flood control).
    pub retry_after: Option<u64>,
}

/// Subset of the Telegram `Message` object returned after sending.
///
/// Currently deserialized but not used by the application.
#[derive(Debug, Deserialize)]
pub struct TelegramMessage {
    message_id: u64,
    text: Option<String>,
    chat: TelegramChat,
    caption: Option<String>,
}

/// Subset of the Telegram `Chat` object.
#[derive(Debug, Deserialize)]
pub struct TelegramChat {
    id: i64,
}

/// Errors returned by [`TelegramClient`].
#[derive(Debug)]
pub enum TelegramError {
    /// Transport-level failure (DNS, TLS, connection, body read).
    Http(reqwest::Error),
    /// Telegram answered with `ok: false`.
    TelegramApi {
        /// Telegram error code, e.g. `400`, `403`, `429`.
        error_code: Option<u16>,
        /// Error description from Telegram.
        description: String,
        /// Seconds to wait before retrying (only for rate limits).
        retry_after: Option<u64>,
    },
    /// Non-2xx HTTP status with a body that still claims `ok: true`.
    HttpStatus {
        /// HTTP status code.
        status: u16,
        /// Raw response body.
        body: String,
    },
    /// The body could not be parsed as a Telegram response envelope
    /// (e.g. an HTML error page from a proxy).
    InvalidResponse {
        /// HTTP status code.
        status: u16,
        /// Raw response body.
        body: String,
    },
}

impl TelegramError {
    /// Returns the `retry_after` delay in seconds, if Telegram provided one.
    pub fn retry_after(&self) -> Option<u64> {
        match self {
            Self::TelegramApi { retry_after, .. } => *retry_after,
            _ => None,
        }
    }
}

impl From<reqwest::Error> for TelegramError {
    fn from(error: reqwest::Error) -> Self {
        Self::Http(error)
    }
}

impl std::fmt::Display for TelegramError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Http(error) => write!(f, "HTTP request error: {}", error),

            Self::TelegramApi {
                error_code,
                description,
                retry_after,
            } => {
                write!(
                    f,
                    "Telegram API error (code: {:?}): {}. Retry after: {:?}",
                    error_code, description, retry_after
                )
            }

            Self::HttpStatus { status, body } => {
                write!(f, "HTTP status {}: {}", status, body)
            }

            Self::InvalidResponse { status, body } => {
                write!(f, "Invalid Telegram response (HTTP {}): {}", status, body)
            }
        }
    }
}

impl std::error::Error for TelegramError {}
