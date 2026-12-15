-- 0017_question_dismiss_expire.sql
-- Expand questions.status CHECK constraint to allow non-answer lifecycle retirement
-- ('dismissed' by user, 'expired' when a time-bound decision passes) without deleting history.

CREATE TABLE questions_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    external_key TEXT UNIQUE,
    title TEXT NOT NULL,
    context TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending'
        CHECK (status IN ('pending', 'answered', 'processed', 'dismissed', 'expired')),
    answer TEXT,
    asked_date TEXT NOT NULL,           -- YYYY-MM-DD
    answered_at TEXT,                   -- Canonical UTC RFC3339 (Z)
    processed_at TEXT,                  -- Canonical UTC RFC3339 (Z)
    updated_at TEXT NOT NULL
);

INSERT INTO questions_new (id, external_key, title, context, status, answer, asked_date, answered_at, processed_at, updated_at)
SELECT id, external_key, title, context, status, answer, asked_date, answered_at, processed_at, updated_at FROM questions;

DROP TABLE questions;
ALTER TABLE questions_new RENAME TO questions;

CREATE INDEX IF NOT EXISTS idx_questions_status ON questions(status, asked_date DESC);
