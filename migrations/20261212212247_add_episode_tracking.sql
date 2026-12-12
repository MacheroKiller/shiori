-- Track aired episodes and prevent duplicate episode notifications.

-- Number of the last aired episode, derived from AniList's
-- nextAiringEpisode (or the total for finished anime). NULL when unknown.
-- Different from releases.episodes, which is the announced total.
ALTER TABLE releases
    ADD COLUMN aired_episodes INTEGER;

COMMENT ON COLUMN releases.aired_episodes IS
'Number of the last aired episode, when known. Different from episodes, which is the announced total.';

-- Optional idempotency key of a notification. Events that must be notified
-- at most once (e.g. one message per aired episode) set it; inserts use
-- ON CONFLICT (dedup_key) DO NOTHING. NULL keys never conflict.
ALTER TABLE notifications
    ADD COLUMN dedup_key TEXT;

ALTER TABLE notifications
    ADD CONSTRAINT uq_notifications_dedup_key UNIQUE (dedup_key);

COMMENT ON COLUMN notifications.dedup_key IS
'Optional idempotency key, e.g. episode:AniList:<external_id>:<episode>. A second notification with the same key is never enqueued.';
