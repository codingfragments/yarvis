-- Migration 0008: Embedded contextual feedback & feature request loop

CREATE TABLE IF NOT EXISTS feedback_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL DEFAULT 'feature' CHECK (kind IN ('feature', 'bug', 'polish', 'idea')),
    status TEXT NOT NULL DEFAULT 'new' CHECK (status IN ('new', 'approved', 'in_progress', 'shipped', 'dismissed')),
    priority TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('low', 'normal', 'high')),
    title TEXT NOT NULL,
    notes TEXT NOT NULL DEFAULT '',
    route TEXT NOT NULL DEFAULT '/',
    context_json TEXT NOT NULL DEFAULT '{}',
    screenshot_path TEXT,
    app_version TEXT NOT NULL DEFAULT '',
    resolution_note TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,           -- Canonical UTC RFC3339 (Z)
    updated_at TEXT NOT NULL            -- Canonical UTC RFC3339 (Z)
);

CREATE INDEX IF NOT EXISTS idx_feedback_status_created
    ON feedback_items (status, created_at DESC);
