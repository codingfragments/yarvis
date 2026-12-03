-- Migration 0004: Harness Configuration (Projects/Deals, VIP Slack Channels, Rules & Lookbacks)

CREATE TABLE IF NOT EXISTS harness_projects (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    slug TEXT NOT NULL UNIQUE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'project'
        CHECK (kind IN ('deal', 'project', 'initiative')),
    stage TEXT,
    keywords_json TEXT NOT NULL DEFAULT '[]',
    slack_channels_json TEXT NOT NULL DEFAULT '[]',
    key_contacts_json TEXT NOT NULL DEFAULT '[]',
    internal_leads_json TEXT NOT NULL DEFAULT '[]',
    tag_id INTEGER REFERENCES tags(id) ON DELETE SET NULL,
    show_in_lens INTEGER NOT NULL DEFAULT 1,
    active INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,           -- Canonical UTC RFC3339 (Z)
    updated_at TEXT NOT NULL            -- Canonical UTC RFC3339 (Z)
);
CREATE INDEX IF NOT EXISTS idx_harness_projects_active_kind
    ON harness_projects(active DESC, kind ASC, sort_order ASC, name ASC);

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
