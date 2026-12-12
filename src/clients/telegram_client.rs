//! Client for the Telegram Bot API (`sendMessage`, `sendPhoto`,
//! `createForumTopic` and `closeForumTopic`).
//!
//! The client classifies failures into [`TelegramError`] variants so the
//! notification worker can decide whether to retry (rate limit, network,
//! server error) or give up (bad request, invalid chat, etc.).

use std::sync::Arc;

use serde::{Deserialize, Serialize, de::DeserializeOwned, de::IgnoredAny};

use crate::clients::http_client::HttpClient;

/// Base URL of the Telegram Bot API, up to and including the `bot` prefix.
///
/// Method URLs are built as `{TELEGRAM_URL}{token}/{method}`. Because the
/// token is part of the URL, transport errors are stripped of it when they
/// are converted into [`TelegramError::Http`].
const TELEGRAM_URL: &str = "https://api.telegram.org/bot";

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
    pub async fn send_message(&self, request: SendMessageRequest) -> Result<(), TelegramError> {
        self.send_request::<IgnoredAny, _>("sendMessage", &request)
            .await?;

        Ok(())
    }

    /// Sends a photo by URL with a caption (`sendPhoto`).
    ///
    /// Telegram downloads the image from `request.photo` itself.
    ///
    /// # Errors
    ///
    /// See [`TelegramError`].
    pub async fn send_photo(&self, request: SendPhotoRequest) -> Result<(), TelegramError> {
        self.send_request::<IgnoredAny, _>("sendPhoto", &request)
            .await?;

        Ok(())
    }

    /// Creates a forum topic in a supergroup (`createForumTopic`) and returns
    /// it.
    ///
    /// The bot must be an administrator with the `can_manage_topics` right.
    ///
    /// # Errors
    ///
    /// See [`TelegramError`].
    pub async fn create_forum_topic(
        &self,
        request: CreateForumTopicRequest,
    ) -> Result<ForumTopic, TelegramError> {
        self.send_request("createForumTopic", &request).await
    }

    /// Closes a forum topic (`closeForumTopic`): from then on only
    /// administrators with the `can_manage_topics` right can post in it.
    ///
    /// # Errors
    ///
    /// See [`TelegramError`]. Closing an already closed topic is reported by
    /// Telegram as an error (`TOPIC_NOT_MODIFIED`).
    pub async fn close_forum_topic(
        &self,
        request: CloseForumTopicRequest,
    ) -> Result<(), TelegramError> {
        self.send_request::<IgnoredAny, _>("closeForumTopic", &request)
            .await?;

        Ok(())
    }

    /// Posts `body` to the Bot API `method` and returns the `result` of the
    /// Telegram response envelope.
    ///
    /// Callers that do not need the result use [`IgnoredAny`] as `T`.
    ///
    /// Evaluation order:
    /// 1. Body that is not a valid Telegram envelope → [`TelegramError::InvalidResponse`].
    /// 2. `ok == false` → [`TelegramError::TelegramApi`] (includes `retry_after`
    ///    for HTTP 429).
    /// 3. Non-2xx status with `ok == true` → [`TelegramError::HttpStatus`].
    /// 4. `ok == true` without `result` → [`TelegramError::InvalidResponse`].
    async fn send_request<T, B>(&self, method: &str, body: &B) -> Result<T, TelegramError>
    where
        T: DeserializeOwned,
        B: Serialize + ?Sized,
    {
        let url = format!("{}{}/{}", TELEGRAM_URL, self.bot_token, method);
        let response = self.http_client.post_raw(&url, body).await?;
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

        telegram_response
            .result
            .ok_or(TelegramError::InvalidResponse {
                status: status.as_u16(),
                body,
            })
    }
}

/// Body of a `sendMessage` request.
#[derive(Debug, Serialize)]
pub struct SendMessageRequest {
    /// Destination chat ID (or `@channelusername`).
    pub chat_id: String,
    /// Forum topic ID. Omitted from the JSON when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message_thread_id: Option<i64>,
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
    pub message_thread_id: Option<i64>,
    /// Public URL of the image (or a Telegram `file_id`).
    pub photo: String,
    /// Photo caption (max 1024 characters after entity parsing).
    pub caption: String,
    /// Formatting mode, e.g. `"HTML"`. Omitted when `None`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parse_mode: Option<String>,
}

/// Body of a `createForumTopic` request.
#[derive(Debug, Serialize)]
pub struct CreateForumTopicRequest {
    /// Supergroup chat ID.
    pub chat_id: String,
    /// Topic name (1-128 characters).
    pub name: String,
}

/// Body of a `closeForumTopic` request.
#[derive(Debug, Serialize)]
pub struct CloseForumTopicRequest {
    /// Supergroup chat ID.
    pub chat_id: String,
    /// ID of the topic to close.
    pub message_thread_id: i64,
}

/// Subset of the Telegram `ForumTopic` object returned by
/// `createForumTopic`.
#[derive(Debug, Deserialize)]
pub struct ForumTopic {
    /// ID of the topic, used as `message_thread_id` when sending.
    pub message_thread_id: i64,
}

/// Standard Telegram Bot API response envelope.
#[derive(Debug, Deserialize)]
struct TelegramResponse<T> {
    /// `true` when the request succeeded.
    ok: bool,
    /// Method result when `ok` is `true`.
    result: Option<T>,
    /// Human-readable error description when `ok` is `false`.
    description: Option<String>,
    /// Error code (mirrors the HTTP status) when `ok` is `false`.
    error_code: Option<u16>,
    /// Extra error information, such as `retry_after`.
    parameters: Option<TelegramResponseParameters>,
}

/// Additional parameters Telegram attaches to some errors.
#[derive(Debug, Deserialize)]
struct TelegramResponseParameters {
    /// Seconds to wait before retrying, sent with HTTP 429 (flood control).
    retry_after: Option<u64>,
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
    /// Returns `true` when Telegram rejected the message because its forum
    /// topic does not exist (for example, it was deleted by hand).
    ///
    /// Telegram reports it as HTTP 400 with the description
    /// `Bad Request: message thread not found`; the match is on that text
    /// because the Bot API has no dedicated error code for it.
    pub fn is_topic_not_found(&self) -> bool {
        match self {
            Self::TelegramApi {
                error_code: Some(400),
                description,
                ..
            } => description
                .to_lowercase()
                .contains("message thread not found"),
            _ => false,
        }
    }
}

impl From<reqwest::Error> for TelegramError {
    fn from(error: reqwest::Error) -> Self {
        Self::Http(error.without_url())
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
