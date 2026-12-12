//! Formats release events as Telegram HTML messages and sends them.
//!
//! Each message goes to the forum topic chosen by the caller (the topic of
//! the release's season) or, when there is none, to the default topic.
//!
//! All messages use `parse_mode = "HTML"`, so every value coming from the
//! provider is escaped with [`TelegramService::escape_html`] before being
//! inserted into the template.

use std::sync::Arc;

use crate::{
    clients::telegram_client::{
        SendMessageRequest, SendPhotoRequest, TelegramClient, TelegramError,
    },
    models::{release::Release, release_event::ReleaseEvent},
    services::notification_policy::NotificationPolicy,
};

/// Maximum length of a photo caption, in characters after entity parsing.
const CAPTION_LIMIT: usize = 1024;

/// Sends release notifications to one chat.
pub struct TelegramService {
    telegram_client: Arc<TelegramClient>,
    chat_id: String,
    default_thread_id: i64,
}

impl TelegramService {
    /// Creates the service for `chat_id`. `default_thread_id` is the topic
    /// used when [`Self::notify`] is given no topic.
    pub fn new(
        telegram_client: Arc<TelegramClient>,
        chat_id: String,
        default_thread_id: i64,
    ) -> Self {
        TelegramService {
            telegram_client,
            chat_id,
            default_thread_id,
        }
    }

    /// Sends one message per event that passes [`NotificationPolicy`] to
    /// topic `message_thread_id`, or to the default topic when it is `None`.
    ///
    /// - `NewRelease` → short caption (no synopsis, to stay within the
    ///   1024-character caption limit).
    /// - `ReleaseUpdated` → each notified change as ~~old~~ → **new** (see
    ///   [`NotificationPolicy::is_notified_field`]).
    /// - `EpisodeAired` → the new episode(s).
    ///
    /// Every message is sent with the release image as a photo caption
    /// (`sendPhoto`) when the release has an image and the text fits in a
    /// caption; otherwise as a plain `sendMessage`.
    ///
    /// Events rejected by the policy are skipped and still count as success.
    ///
    /// # Errors
    ///
    /// Stops at the first [`TelegramError`]; events after it are not sent.
    pub async fn notify(
        &self,
        events: &[ReleaseEvent],
        message_thread_id: Option<i64>,
    ) -> Result<(), TelegramError> {
        let message_thread_id = Some(message_thread_id.unwrap_or(self.default_thread_id));

        for event in events {
            if !NotificationPolicy::should_notify(event) {
                continue;
            }

            let release = event.release();

            let text = match event {
                ReleaseEvent::NewRelease(release) => Self::format_new_release_caption(release),
                _ => Self::format_event(event),
            };

            match &release.image_url {
                Some(image_url) if Self::visible_len(&text) <= CAPTION_LIMIT => {
                    let request = SendPhotoRequest {
                        chat_id: self.chat_id.clone(),
                        message_thread_id,
                        photo: image_url.clone(),
                        caption: text,
                        parse_mode: Some("HTML".to_string()),
                    };

                    self.telegram_client.send_photo(request).await?;
                }

                _ => {
                    let request = SendMessageRequest {
                        chat_id: self.chat_id.clone(),
                        message_thread_id,
                        text,
                        parse_mode: Some("HTML".to_string()),
                    };

                    self.telegram_client.send_message(request).await?;
                }
            }
        }

        Ok(())
    }

    /// Upper bound of the length Telegram counts for an HTML text: the
    /// characters outside tags. Entities such as `&amp;` count as several
    /// characters here but as one in Telegram, so the bound is safe.
    fn visible_len(html: &str) -> usize {
        let mut inside_tag = false;
        let mut length = 0;

        for character in html.chars() {
            match character {
                '<' => inside_tag = true,
                '>' if inside_tag => inside_tag = false,
                _ if !inside_tag => length += 1,
                _ => {}
            }
        }

        length
    }

    /// Builds the full HTML text for an event.
    ///
    /// The `NewRelease` branch includes the synopsis (up to 600 characters);
    /// it is currently not reached from [`Self::notify`], which uses
    /// [`Self::format_new_release_caption`] for new releases. The
    /// `ReleaseUpdated` branch lists only the notified changes (see
    /// [`NotificationPolicy::is_notified_field`]). The `EpisodeAired` branch
    /// shows the episode (or range, if several aired since the last sync)
    /// and the announced total when known.
    fn format_event(event: &ReleaseEvent) -> String {
        match event {
            ReleaseEvent::NewRelease(data) => {
                let title = Self::escape_html(&data.title);

                let description = data
                    .description
                    .as_deref()
                    .map(Self::format_description)
                    .unwrap_or_else(|| "No synopsis available".to_string());

                let genres = if data.genres.is_empty() {
                    "Unknown".to_string()
                } else {
                    Self::escape_html(&data.genres.join(" · "))
                };

                let release_date = data
                    .release_date
                    .as_ref()
                    .map(|value| value.to_formatted_string())
                    .unwrap_or_else(|| "Unknown".to_string());

                let status = Self::format_status(&data.status);

                format!(
                    "🆕 <b>NEW ANIME RELEASE</b>\n\n\
                🎬 <b>{}</b>\n\n\
                📅 <b>Release date:</b> {}\n\
                📌 <b>Status:</b> {}\n\
                🏷 <b>Genres:</b> {}\n\n\
                📝 <b>Synopsis</b>\n\
                <i>{}</i>\n\n\
                🤖 <i>Eiko Reporter</i>",
                    title,
                    Self::escape_html(&release_date),
                    Self::escape_html(&status),
                    genres,
                    description
                )
            }

            ReleaseEvent::ReleaseUpdated { release, changes } => {
                let title = Self::escape_html(&release.title);

                let mut content = String::new();

                for change in changes
                    .iter()
                    .filter(|change| NotificationPolicy::is_notified_field(&change.field_changed))
                {
                    let field = Self::format_field_name(&change.field_changed);

                    let old_value =
                        Self::escape_html(change.old_value.as_deref().unwrap_or("Unknown"));

                    let new_value =
                        Self::escape_html(change.new_value.as_deref().unwrap_or("Unknown"));

                    content.push_str(&format!(
                        "🔹 <b>{}</b>\n<s>{}</s> → <b>{}</b>\n\n",
                        field, old_value, new_value
                    ));
                }

                format!(
                    "🔄 <b>ANIME UPDATED</b>\n\n\
                🎬 <b>{}</b>\n\n\
                📋 <b>Changes detected:</b>\n\n\
                {}\
                🤖 <i>Eiko Reporter</i>",
                    title, content
                )
            }

            ReleaseEvent::EpisodeAired {
                release,
                previous_episode,
                episode,
            } => {
                let title = Self::escape_html(&release.title);

                let aired = if episode - previous_episode > 1 {
                    format!("Episodes {}–{}", previous_episode + 1, episode)
                } else {
                    format!("Episode {}", episode)
                };

                let total = release
                    .episodes
                    .map(|total| format!(" of {}", total))
                    .unwrap_or_default();

                format!(
                    "📺 <b>NEW EPISODE</b>\n\n\
                🎬 <b>{}</b>\n\n\
                ▶️ <b>{}</b>{}\n\n\
                🤖 <i>Eiko Reporter</i>",
                    title, aired, total
                )
            }
        }
    }

    /// Escapes the five HTML-sensitive characters (`& < > " '`).
    ///
    /// `&` is replaced first so already produced entities are not
    /// double-escaped.
    fn escape_html(value: &str) -> String {
        value
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&#39;")
    }

    /// Converts an AniList synopsis into safe Telegram HTML.
    ///
    /// 1. Strips every HTML tag, turning `<br>`, `<p>` and `</p>` into line
    ///    breaks.
    /// 2. Decodes common entities (`&nbsp;`, `&mdash;`, `&quot;`, ...).
    /// 3. Trims and truncates to 600 characters, appending `...` if cut.
    /// 4. Re-escapes the result with [`Self::escape_html`].
    fn format_description(description: &str) -> String {
        let mut cleaned = String::new();
        let mut inside_tag = false;
        let mut tag = String::new();

        for character in description.chars() {
            match character {
                '<' => {
                    inside_tag = true;
                    tag.clear();
                }
                '>' if inside_tag => {
                    let tag_name = tag.trim().to_lowercase();

                    if tag_name.starts_with("br") || tag_name == "p" || tag_name.starts_with("/p") {
                        cleaned.push('\n');
                    }

                    inside_tag = false;
                }
                _ if inside_tag => tag.push(character),
                _ => cleaned.push(character),
            }
        }

        let cleaned = cleaned
            .replace("&nbsp;", " ")
            .replace("&mdash;", "—")
            .replace("&ndash;", "–")
            .replace("&hellip;", "…")
            .replace("&quot;", "\"")
            .replace("&#39;", "'")
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&amp;", "&");

        let cleaned = cleaned.trim();

        let truncated: String = cleaned.chars().take(600).collect();

        let truncated = if cleaned.chars().count() > 600 {
            format!("{}...", truncated)
        } else {
            truncated
        };

        Self::escape_html(&truncated)
    }

    /// Maps AniList status codes to readable text; unknown codes have `_`
    /// replaced by spaces.
    fn format_status(status: &str) -> String {
        match status {
            "NOT_YET_RELEASED" => "Not yet released".to_string(),
            "RELEASING" => "Currently releasing".to_string(),
            "FINISHED" => "Finished".to_string(),
            "CANCELLED" => "Cancelled".to_string(),
            "HIATUS" => "On hiatus".to_string(),
            _ => status.replace('_', " "),
        }
    }

    /// Maps internal field names (see `ReleaseChange::field_changed`) to
    /// labels shown in update messages.
    fn format_field_name(field: &str) -> String {
        match field {
            "title" => "Title".to_string(),
            "season" => "Release season".to_string(),
            "release_date" => "Release date".to_string(),
            "status" => "Status".to_string(),
            "episodes" => "Episodes".to_string(),
            "aired_episodes" => "Aired episodes".to_string(),
            "description" => "Description".to_string(),
            "genres" => "Genres".to_string(),
            "image_url" => "Cover image".to_string(),
            "duration" => "Episode duration".to_string(),
            _ => field.to_string(),
        }
    }

    /// Builds the short caption used for new releases (title, date, status,
    /// genres; no synopsis).
    fn format_new_release_caption(release: &Release) -> String {
        let title = Self::escape_html(&release.title);

        let genres = if release.genres.is_empty() {
            "Unknown".to_string()
        } else {
            Self::escape_html(&release.genres.join(" · "))
        };

        let release_date = release
            .release_date
            .as_ref()
            .map(|date| date.to_formatted_string())
            .unwrap_or_else(|| "Unknown".to_string());

        let status = Self::format_status(&release.status);

        format!(
            "🆕 <b>NEW ANIME RELEASE</b>\n\n\
        🎬 <b>{}</b>\n\n\
        📅 <b>Release date:</b> {}\n\
        📌 <b>Status:</b> {}\n\
        🏷 <b>Genres:</b> {}\n\n\
        🤖 <i>Eiko Reporter</i>",
            title,
            Self::escape_html(&release_date),
            Self::escape_html(&status),
            genres
        )
    }
}
