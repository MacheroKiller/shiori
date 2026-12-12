-- Add the Telegram forum topic of each season.
-- The bot creates one topic per season when the season becomes Active
-- (createForumTopic) and closes it so only administrators can post.
-- NULL means the topic has not been created yet.

ALTER TABLE seasons
    ADD COLUMN telegram_thread_id BIGINT;

ALTER TABLE seasons
    ADD CONSTRAINT uq_seasons_telegram_thread_id UNIQUE (telegram_thread_id);

COMMENT ON COLUMN seasons.telegram_thread_id IS
'message_thread_id of the Telegram forum topic created for the season. NULL until the season becomes Active and its topic is created.';
