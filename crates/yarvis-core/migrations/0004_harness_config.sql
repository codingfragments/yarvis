-- Migration 0004: Unify Watchlist (Deals, Projects & Topics) on tracked_topics + VIP Slack & Harness Rules

ALTER TABLE tracked_topics ADD COLUMN kind TEXT NOT NULL DEFAULT 'topic';
ALTER TABLE tracked_topics ADD COLUMN stage TEXT;
ALTER TABLE tracked_topics ADD COLUMN keywords_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE tracked_topics ADD COLUMN slack_channels_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE tracked_topics ADD COLUMN key_contacts_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE tracked_topics ADD COLUMN internal_leads_json TEXT NOT NULL DEFAULT '[]';
ALTER TABLE tracked_topics ADD COLUMN show_in_lens INTEGER NOT NULL DEFAULT 1;
ALTER TABLE tracked_topics ADD COLUMN generate_brief INTEGER NOT NULL DEFAULT 1;

CREATE INDEX IF NOT EXISTS idx_tracked_topics_brief_active
    ON tracked_topics(active DESC, generate_brief DESC, sort_order ASC, id ASC);

CREATE TABLE IF NOT EXISTS vip_slack_channels (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    matcher_type TEXT NOT NULL CHECK (matcher_type IN ('name', 'pattern', 'id')),
    matcher_value TEXT NOT NULL,
    priority TEXT NOT NULL DEFAULT 'normal'
        CHECK (priority IN ('critical', 'high', 'normal', 'low')),
    description TEXT NOT NULL DEFAULT '',
    project_slug TEXT,
    active INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL,           -- Canonical UTC RFC3339 (Z)
    UNIQUE(matcher_type, matcher_value)
);
CREATE INDEX IF NOT EXISTS idx_vip_slack_active_order
    ON vip_slack_channels(active DESC, sort_order ASC, id ASC);

CREATE TABLE IF NOT EXISTS harness_rules (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL            -- Canonical UTC RFC3339 (Z)
);
