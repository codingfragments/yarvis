-- Migration 0010: Persistent Slack channel ID cache on vip_slack_channels + lookup table

ALTER TABLE vip_slack_channels ADD COLUMN resolved_channel_id TEXT;

CREATE TABLE IF NOT EXISTS slack_channel_cache (
    channel_name TEXT PRIMARY KEY,
    channel_id TEXT NOT NULL,
    is_private INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);
