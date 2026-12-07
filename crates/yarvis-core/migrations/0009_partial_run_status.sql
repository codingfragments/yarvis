-- Migration 0009: Allow honest 'partial' status on briefing_runs

CREATE TABLE briefing_runs_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL REFERENCES briefing_days(date) ON DELETE CASCADE,
    run_type TEXT NOT NULL CHECK (run_type IN ('morning', 'update', 'manual')),
    started_at TEXT NOT NULL,           -- Canonical UTC RFC3339 (Z)
    completed_at TEXT,                  -- Canonical UTC RFC3339 (Z)
    status TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'completed', 'partial', 'failed')),
    summary TEXT NOT NULL DEFAULT ''
);

INSERT INTO briefing_runs_new (id, date, run_type, started_at, completed_at, status, summary)
SELECT id, date, run_type, started_at, completed_at, status, summary FROM briefing_runs;

DROP TABLE briefing_runs;
ALTER TABLE briefing_runs_new RENAME TO briefing_runs;

CREATE INDEX IF NOT EXISTS idx_briefing_runs_date ON briefing_runs(date, started_at DESC);
