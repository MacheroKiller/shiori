//! Typed application configuration.
//!
//! Configuration is read from environment variables. During local development
//! a `.env` file in the working directory is loaded first (via `dotenvy`);
//! variables already set in the environment take precedence over the file.
//!
//! | Variable                       | Required | Description                                   |
//! |--------------------------------|----------|-----------------------------------------------|
//! | `DATABASE_URL`                 | yes      | PostgreSQL connection URL.                    |
//! | `TELEGRAM_BOT_TOKEN`           | yes      | Bot token issued by @BotFather.               |
//! | `TELEGRAM_CHAT_ID`             | yes      | Destination chat (group) ID.                  |
//! | `TELEGRAM_ANIMELIST_THREAD_ID` | yes\*    | Forum topic ID for AniList notifications.     |
//!
//! \* Optional for [`Config::load`], but required by `bootstrap::run`.

/// Application configuration.
pub struct Config {
    /// PostgreSQL connection URL.
    pub database_url: String,
    /// Telegram configuration.
    pub telegram: TelegramConfig,
}

/// Telegram bot configuration.
pub struct TelegramConfig {
    /// Telegram bot authentication token.
    pub bot_token: String,
    /// Telegram destination chat ID.
    pub chat_id: String,
    /// Available Telegram notification topics.
    pub topics: TelegramTopics,
}

/// Telegram notification topics.
///
/// Each field is the `message_thread_id` of a forum topic inside the
/// destination chat. `None` means the topic is not configured.
pub struct TelegramTopics {
    /// AniList notification topic ID.
    pub animelist: Option<i64>,
    /// TMDB notification topic ID.
    ///
    /// Reserved for the planned TMDB provider; always `None` for now.
    #[expect(dead_code, reason = "reserved for the planned TMDB provider")]
    pub tmdb: Option<i64>,
}

/// Errors produced while loading configuration.
#[derive(Debug)]
pub enum ConfigError {
    /// A required environment variable is not set. Contains the variable name.
    MissingVariable(String),
    /// A variable is set but cannot be parsed. Contains the variable name.
    InvalidValue(String),
}

impl Config {
    /// Loads application configuration from environment variables.
    ///
    /// Loads `.env` if it exists (silently ignored otherwise), then reads the
    /// required variables.
    ///
    /// # Errors
    ///
    /// - [`ConfigError::MissingVariable`] if `DATABASE_URL`,
    ///   `TELEGRAM_BOT_TOKEN` or `TELEGRAM_CHAT_ID` is missing.
    /// - [`ConfigError::InvalidValue`] if `TELEGRAM_ANIMELIST_THREAD_ID` is
    ///   set but is not a valid `i64`.
    pub fn load() -> Result<Self, ConfigError> {
        dotenvy::dotenv().ok();

        let database_url = Self::get_data("DATABASE_URL")?;
        let telegram_bot_token = Self::get_data("TELEGRAM_BOT_TOKEN")?;
        let telegram_chat_id = Self::get_data("TELEGRAM_CHAT_ID")?;

        let telegram_animelist_thread_id = dotenvy::var("TELEGRAM_ANIMELIST_THREAD_ID")
            .ok()
            .map(|value| {
                value.parse::<i64>().map_err(|_| {
                    ConfigError::InvalidValue("TELEGRAM_ANIMELIST_THREAD_ID".to_string())
                })
            })
            .transpose()?;

        Ok(Config {
            database_url,
            telegram: TelegramConfig {
                bot_token: telegram_bot_token,
                chat_id: telegram_chat_id,
                topics: TelegramTopics {
                    animelist: telegram_animelist_thread_id,
                    tmdb: None,
                },
            },
        })
    }

    /// Reads a required variable, mapping its absence to
    /// [`ConfigError::MissingVariable`].
    fn get_data(key: &str) -> Result<String, ConfigError> {
        dotenvy::var(key).map_err(|_| ConfigError::MissingVariable(key.to_string()))
    }
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::MissingVariable(error) => {
                write!(f, "Missing Variable: {}", error)
            }
            ConfigError::InvalidValue(error) => {
                write!(f, "Invalid Value: {}", error)
            }
        }
    }
}

impl std::error::Error for ConfigError {}
