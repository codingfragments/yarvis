-- Migration 0005: Saved multi-tag filter presets for V2TagFilterBar

CREATE TABLE IF NOT EXISTS filter_presets (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE,
    tag_ids_json TEXT NOT NULL DEFAULT '[]',
    sort_order INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL            -- Canonical UTC RFC3339 (Z)
);
CREATE INDEX IF NOT EXISTS idx_filter_presets_order ON filter_presets(sort_order ASC, name ASC);
