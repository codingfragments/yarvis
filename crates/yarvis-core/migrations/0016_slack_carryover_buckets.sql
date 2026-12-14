-- 0016_slack_carryover_buckets.sql
-- Add carryover bucket classification ('recent' | 'rolling' | 'unanswered' | 'saved')
-- and soft-resolution timestamp (`resolved_at`) on slack_messages and slack_dms so
-- hourly update runs can reconcile answered/unsaved carryovers without touching today's recent stream.

ALTER TABLE slack_messages
    ADD COLUMN bucket TEXT NOT NULL DEFAULT 'recent'
    CHECK (bucket IN ('recent', 'rolling', 'unanswered', 'saved'));

ALTER TABLE slack_messages
    ADD COLUMN resolved_at TEXT;

ALTER TABLE slack_dms
    ADD COLUMN bucket TEXT NOT NULL DEFAULT 'recent'
    CHECK (bucket IN ('recent', 'rolling', 'unanswered', 'saved'));

ALTER TABLE slack_dms
    ADD COLUMN resolved_at TEXT;

CREATE INDEX IF NOT EXISTS idx_slack_messages_bucket_resolved
    ON slack_messages(channel_id, bucket, resolved_at);

CREATE INDEX IF NOT EXISTS idx_slack_dms_date_bucket_resolved
    ON slack_dms(date, bucket, resolved_at);
