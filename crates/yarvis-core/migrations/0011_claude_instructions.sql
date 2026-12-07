-- Migration 0011: Per-item instructions for Claude (closed review loop)

CREATE TABLE IF NOT EXISTS claude_instructions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    entity_type TEXT NOT NULL CHECK (
        entity_type IN (
            'calendar_event',
            'email_item',
            'slack_channel',
            'slack_message',
            'slack_dm',
            'tracked_topic',
            'action_item',
            'global'
        )
    ),
    entity_id INTEGER,
    entity_title TEXT NOT NULL DEFAULT '',
    date TEXT,
    instruction TEXT NOT NULL,
    scope TEXT NOT NULL DEFAULT 'next_run' CHECK (scope IN ('next_run', 'recurring')),
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'applied', 'dismissed')),
    applied_note TEXT NOT NULL DEFAULT '',
    applied_at TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_claude_instructions_status
    ON claude_instructions (status, scope, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_claude_instructions_entity
    ON claude_instructions (entity_type, entity_id);
