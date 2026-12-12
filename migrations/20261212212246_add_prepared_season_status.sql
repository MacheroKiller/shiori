-- Add the Prepared tracking status to seasons.
--
-- Lifecycle: Scheduled -> Prepared -> Active -> Completed
--   Prepared:  activation_date reached (15 days before start_date); the
--              season's Telegram topic is created, but releases are not
--              tracked yet.
--   Active:    start_date reached; releases of the season are tracked.
--   Completed: end_date passed. Unfinished releases keep being tracked.

ALTER TABLE seasons
    DROP CONSTRAINT chk_seasons_tracking_status;

ALTER TABLE seasons
    ADD CONSTRAINT chk_seasons_tracking_status
        CHECK (tracking_status IN ('Scheduled', 'Prepared', 'Active', 'Completed'));

COMMENT ON COLUMN seasons.tracking_status IS
'Season tracking lifecycle status: Scheduled, Prepared (topic created, 15 days before start), Active (tracking, from start_date) or Completed (after end_date).';
