-- Migration 0002: Tracked Topics Watchlist & Scheduled Short/Long Summaries

CREATE TABLE IF NOT EXISTS tracked_topics (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    slug TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    description TEXT NOT NULL DEFAULT '',
    tag_id INTEGER REFERENCES tags(id) ON DELETE SET NULL,
    tracking_prompt TEXT NOT NULL DEFAULT '',
    sources_json TEXT NOT NULL DEFAULT '{}',
    cadence TEXT NOT NULL DEFAULT 'daily'
        CHECK (cadence IN ('every_run', 'daily', 'weekly', 'on_demand')),
    active INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0,
    doc_ownership TEXT NOT NULL DEFAULT 'managed'
        CHECK (doc_ownership IN ('managed', 'external')),
    doc_path_override TEXT,
    doc_id INTEGER REFERENCES documents(id) ON DELETE SET NULL,
    created_at TEXT NOT NULL,           -- Canonical UTC RFC3339 (Z)
    updated_at TEXT NOT NULL            -- Canonical UTC RFC3339 (Z)
);
CREATE INDEX IF NOT EXISTS idx_tracked_topics_active_order ON tracked_topics(active DESC, sort_order ASC, id ASC);

CREATE TABLE IF NOT EXISTS topic_updates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    topic_id INTEGER NOT NULL REFERENCES tracked_topics(id) ON DELETE CASCADE,
    run_id INTEGER REFERENCES briefing_runs(id) ON DELETE SET NULL,
    date TEXT NOT NULL,                 -- Logical briefing date YYYY-MM-DD
    headline TEXT NOT NULL,
    delta_note TEXT NOT NULL DEFAULT '',
    bullets_json TEXT NOT NULL DEFAULT '[]',
    signal_level TEXT NOT NULL DEFAULT 'notable'
        CHECK (signal_level IN ('quiet', 'notable', 'action_needed')),
    sources_json TEXT NOT NULL DEFAULT '[]',
    created_at TEXT NOT NULL            -- Canonical UTC RFC3339 (Z)
);
CREATE INDEX IF NOT EXISTS idx_topic_updates_topic_created ON topic_updates(topic_id, created_at DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_topic_updates_date ON topic_updates(date DESC);
