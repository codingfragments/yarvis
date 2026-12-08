-- 0014_generalize_trackers_and_metadata.sql
-- 1. Introduce global/per-domain DB metadata (`db_metadata`) and structured migration/restore changelog (`schema_changelog`).
-- 2. Generalize legacy `oli_*` tables and columns to `tracker_*` while preserving 100% of existing rows across all principals.

CREATE TABLE IF NOT EXISTS db_metadata (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS schema_changelog (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    schema_version INTEGER NOT NULL,
    migration_name TEXT NOT NULL,
    domain TEXT NOT NULL DEFAULT 'global',
    app_version TEXT NOT NULL,
    event_kind TEXT NOT NULL DEFAULT 'migrate',
    summary TEXT NOT NULL,
    checksum TEXT NOT NULL DEFAULT '',
    applied_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_schema_changelog_version
    ON schema_changelog(schema_version DESC, id DESC);

-- Rename legacy oli_* tables & column cleanly (SQLite 3.25+ atomic ALTER TABLE)
ALTER TABLE oli_asks RENAME TO tracker_asks;
ALTER TABLE tracker_asks RENAME COLUMN oli_seen_at TO principal_seen_at;

ALTER TABLE oli_topic_triage RENAME TO tracker_topic_triage;
ALTER TABLE oli_updates RENAME TO tracker_updates;
ALTER TABLE oli_people RENAME TO tracker_people;
ALTER TABLE oli_runs RENAME TO tracker_runs;
ALTER TABLE oli_meta RENAME TO tracker_meta;

-- Rebuild legacy idx_oli_* indexes under generalized idx_tracker_* names
DROP INDEX IF EXISTS idx_oli_asks_tracker_state;
DROP INDEX IF EXISTS idx_oli_asks_tracker_topic;
DROP INDEX IF EXISTS idx_oli_asks_group;
DROP INDEX IF EXISTS idx_oli_asks_state_date;
DROP INDEX IF EXISTS idx_oli_asks_topic;
DROP INDEX IF EXISTS idx_oli_updates_tracker_topic;
DROP INDEX IF EXISTS idx_oli_updates_tracker_date;
DROP INDEX IF EXISTS idx_oli_updates_topic;
DROP INDEX IF EXISTS idx_oli_updates_date;
DROP INDEX IF EXISTS idx_oli_runs_tracker;

CREATE INDEX IF NOT EXISTS idx_tracker_asks_tracker_state
    ON tracker_asks(tracker_slug, state, last_activity DESC);
CREATE INDEX IF NOT EXISTS idx_tracker_asks_tracker_topic
    ON tracker_asks(tracker_slug, topic);
CREATE INDEX IF NOT EXISTS idx_tracker_asks_group
    ON tracker_asks(owner_group);
CREATE INDEX IF NOT EXISTS idx_tracker_updates_tracker_topic
    ON tracker_updates(tracker_slug, topic);
CREATE INDEX IF NOT EXISTS idx_tracker_updates_tracker_date
    ON tracker_updates(tracker_slug, update_date DESC);
CREATE INDEX IF NOT EXISTS idx_tracker_runs_tracker
    ON tracker_runs(tracker_slug, run_at DESC);

-- Remove legacy entity_type entries from FTS5; db::migrate rebuilds FTS5 immediately after 0014.
DELETE FROM search_fts WHERE entity_type = 'oli_ask';
