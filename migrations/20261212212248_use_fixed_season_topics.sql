-- Use one fixed Telegram forum topic per season name (Winter, Spring,
-- Summer, Autumn), reused every year, instead of one topic per season row.
-- When a season starts, the bot posts a "STARTING <SEASON> <YEAR>" message
-- in its topic.

CREATE TABLE season_topics (
    -- Season name the topic belongs to.
    season_name VARCHAR(10) PRIMARY KEY,

    -- message_thread_id of the Telegram forum topic.
    telegram_thread_id BIGINT NOT NULL,

    -- When the bot created the topic.
    created_at TIMESTAMPTZ NOT NULL DEFAULT NOW(),

    CONSTRAINT chk_season_topics_season_name
        CHECK (season_name IN ('Winter', 'Spring', 'Summer', 'Autumn')),

    CONSTRAINT uq_season_topics_telegram_thread_id
        UNIQUE (telegram_thread_id)
);

COMMENT ON TABLE season_topics IS
'Fixed Telegram forum topic of each season name, created once by the bot and reused every year.';

COMMENT ON COLUMN season_topics.season_name IS
'Season name: Winter, Spring, Summer or Autumn.';

COMMENT ON COLUMN season_topics.telegram_thread_id IS
'message_thread_id of the Telegram forum topic.';

COMMENT ON COLUMN season_topics.created_at IS
'Date and time when the bot created the topic.';

-- Keep the topics already created per season row (the most recent one of
-- each name).
INSERT INTO season_topics (season_name, telegram_thread_id)
SELECT DISTINCT ON (name) name, telegram_thread_id
FROM seasons
WHERE telegram_thread_id IS NOT NULL
ORDER BY name, start_date DESC;

ALTER TABLE seasons
    DROP COLUMN telegram_thread_id;

-- When the "STARTING <SEASON> <YEAR>" message was posted. NULL while it has
-- not been posted.
ALTER TABLE seasons
    ADD COLUMN start_announced_at TIMESTAMPTZ;

COMMENT ON COLUMN seasons.start_announced_at IS
'Date and time when the season start message was posted in its Telegram topic. NULL until posted.';

-- Seasons that already started before this migration are not announced.
UPDATE seasons
SET start_announced_at = NOW()
WHERE tracking_status IN ('Active', 'Completed');
