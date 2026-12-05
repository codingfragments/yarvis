-- Migration 0007: System notification deduplication log

CREATE TABLE IF NOT EXISTS notified_events (
    kind TEXT NOT NULL,
    entity_id INTEGER NOT NULL,
    notified_at TEXT NOT NULL,          -- Canonical UTC RFC3339 (Z)
    PRIMARY KEY (kind, entity_id)
);
