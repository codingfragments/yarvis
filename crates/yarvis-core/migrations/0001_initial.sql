-- Dashboard v2 Initial Schema (SQLite WAL, UTC timestamps everywhere)

CREATE TABLE IF NOT EXISTS briefing_days (
    date TEXT PRIMARY KEY,              -- Logical briefing date: YYYY-MM-DD
    greeting TEXT NOT NULL DEFAULT '',
    focus_text TEXT NOT NULL DEFAULT '',
    calendar_summary TEXT NOT NULL DEFAULT '',
    fun_fact TEXT,
    fun_joke TEXT,
    updated_at TEXT NOT NULL            -- Canonical UTC RFC3339 (Z)
);

CREATE TABLE IF NOT EXISTS briefing_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL REFERENCES briefing_days(date) ON DELETE CASCADE,
    run_type TEXT NOT NULL CHECK (run_type IN ('morning', 'update', 'manual')),
    started_at TEXT NOT NULL,           -- Canonical UTC RFC3339 (Z)
    completed_at TEXT,                  -- Canonical UTC RFC3339 (Z)
    status TEXT NOT NULL DEFAULT 'running' CHECK (status IN ('running', 'completed', 'failed')),
    summary TEXT NOT NULL DEFAULT ''
);
CREATE INDEX IF NOT EXISTS idx_briefing_runs_date ON briefing_runs(date, started_at DESC);

CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    namespace TEXT NOT NULL CHECK (namespace IN ('deal', 'topic', 'person', 'category', 'custom')),
    slug TEXT NOT NULL,
    label TEXT NOT NULL,
    color TEXT,
    metadata_json TEXT NOT NULL DEFAULT '{}',
    pinned INTEGER NOT NULL DEFAULT 0,
    archived INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    UNIQUE(namespace, slug)
);
CREATE INDEX IF NOT EXISTS idx_tags_ns_archived ON tags(namespace, archived, pinned DESC);

CREATE TABLE IF NOT EXISTS entity_tags (
    entity_type TEXT NOT NULL CHECK (
        entity_type IN (
            'calendar_event',
            'action_item',
            'email_item',
            'slack_channel',
            'slack_message',
            'slack_dm',
            'intel_item',
            'question',
            'deep_brief'
        )
    ),
    entity_id INTEGER NOT NULL,
    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (entity_type, entity_id, tag_id)
);
CREATE INDEX IF NOT EXISTS idx_entity_tags_tag ON entity_tags(tag_id, entity_type, entity_id);

CREATE TABLE IF NOT EXISTS documents (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    kind TEXT NOT NULL CHECK (kind IN ('prep', 'deep_brief', 'memory', 'note')),
    title TEXT NOT NULL,
    path TEXT NOT NULL UNIQUE,
    ownership TEXT NOT NULL CHECK (ownership IN ('managed', 'external')),
    summary TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS calendar_events (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL REFERENCES briefing_days(date) ON DELETE CASCADE,
    external_id TEXT NOT NULL,
    series_id TEXT,
    title TEXT NOT NULL,
    start_at TEXT NOT NULL,             -- Canonical UTC RFC3339 (Z)
    end_at TEXT NOT NULL,               -- Canonical UTC RFC3339 (Z)
    event_type TEXT NOT NULL DEFAULT 'meeting',
    urgency TEXT NOT NULL DEFAULT 'normal' CHECK (urgency IN ('low', 'normal', 'high', 'critical')),
    location TEXT,
    meeting_url TEXT,
    doc_url TEXT,
    calendar_url TEXT,
    objective TEXT,
    talking_points_json TEXT NOT NULL DEFAULT '[]',
    prior_recap TEXT,
    prep_doc_id INTEGER REFERENCES documents(id) ON DELETE SET NULL,
    notes TEXT,
    updated_at TEXT NOT NULL,
    UNIQUE(date, external_id)
);
CREATE INDEX IF NOT EXISTS idx_calendar_events_date_start ON calendar_events(date, start_at ASC);

CREATE TABLE IF NOT EXISTS event_attendees (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id INTEGER NOT NULL REFERENCES calendar_events(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    email TEXT,
    rsvp_status TEXT NOT NULL DEFAULT 'needs_action'
        CHECK (rsvp_status IN ('accepted', 'tentative', 'declined', 'needs_action')),
    is_external INTEGER NOT NULL DEFAULT 0,
    is_organizer INTEGER NOT NULL DEFAULT 0,
    role TEXT,
    company TEXT,
    notes TEXT
);
CREATE INDEX IF NOT EXISTS idx_event_attendees_event ON event_attendees(event_id);

CREATE TABLE IF NOT EXISTS event_conflicts (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL REFERENCES briefing_days(date) ON DELETE CASCADE,
    event_a_id INTEGER REFERENCES calendar_events(id) ON DELETE CASCADE,
    event_b_id INTEGER REFERENCES calendar_events(id) ON DELETE CASCADE,
    conflict_time TEXT NOT NULL,        -- Canonical UTC RFC3339 (Z)
    description TEXT NOT NULL,
    action_needed TEXT,
    resolved INTEGER NOT NULL DEFAULT 0,
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_event_conflicts_date ON event_conflicts(date, resolved);

CREATE TABLE IF NOT EXISTS deep_briefs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    subject_type TEXT NOT NULL CHECK (subject_type IN ('company', 'candidate', 'person')),
    subject_name TEXT NOT NULL,
    summary TEXT NOT NULL,
    doc_id INTEGER REFERENCES documents(id) ON DELETE SET NULL,
    external_url TEXT,
    updated_at TEXT NOT NULL,
    UNIQUE(subject_type, subject_name)
);

CREATE TABLE IF NOT EXISTS event_deep_briefs (
    event_id INTEGER NOT NULL REFERENCES calendar_events(id) ON DELETE CASCADE,
    deep_brief_id INTEGER NOT NULL REFERENCES deep_briefs(id) ON DELETE CASCADE,
    PRIMARY KEY (event_id, deep_brief_id)
);

CREATE TABLE IF NOT EXISTS event_updates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id INTEGER NOT NULL REFERENCES calendar_events(id) ON DELETE CASCADE,
    run_id INTEGER REFERENCES briefing_runs(id) ON DELETE SET NULL,
    source TEXT NOT NULL CHECK (source IN ('slack', 'email', 'calendar', 'note')),
    title TEXT NOT NULL,
    summary TEXT NOT NULL,
    link_url TEXT,
    created_at TEXT NOT NULL            -- Canonical UTC RFC3339 (Z)
);
CREATE INDEX IF NOT EXISTS idx_event_updates_event ON event_updates(event_id, created_at DESC);

CREATE TABLE IF NOT EXISTS action_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    external_key TEXT UNIQUE,
    title TEXT NOT NULL,
    details TEXT,
    source TEXT NOT NULL DEFAULT 'briefing',
    urgency TEXT NOT NULL DEFAULT 'normal' CHECK (urgency IN ('low', 'normal', 'high', 'critical')),
    status TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'done', 'dismissed')),
    due_date TEXT,                      -- YYYY-MM-DD or null
    completed_at TEXT,                  -- Canonical UTC RFC3339 (Z) or null
    event_id INTEGER REFERENCES calendar_events(id) ON DELETE SET NULL,
    things_dedup_key TEXT,
    first_seen_date TEXT NOT NULL,      -- YYYY-MM-DD
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_action_items_status ON action_items(status, urgency, due_date);

CREATE TABLE IF NOT EXISTS questions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    external_key TEXT UNIQUE,
    title TEXT NOT NULL,
    context TEXT NOT NULL DEFAULT '',
    status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'answered', 'processed')),
    answer TEXT,
    asked_date TEXT NOT NULL,           -- YYYY-MM-DD
    answered_at TEXT,                   -- Canonical UTC RFC3339 (Z)
    processed_at TEXT,                  -- Canonical UTC RFC3339 (Z)
    updated_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_questions_status ON questions(status, asked_date DESC);

CREATE TABLE IF NOT EXISTS email_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL REFERENCES briefing_days(date) ON DELETE CASCADE,
    external_id TEXT NOT NULL,
    bucket TEXT NOT NULL CHECK (bucket IN ('act_today', 'fyi')),
    subject TEXT NOT NULL,
    sender TEXT NOT NULL,
    summary TEXT NOT NULL,
    action_needed TEXT,
    urgency TEXT NOT NULL DEFAULT 'normal' CHECK (urgency IN ('low', 'normal', 'high', 'critical')),
    link_url TEXT,
    thread_id TEXT,
    received_at TEXT,                   -- Canonical UTC RFC3339 (Z)
    updated_at TEXT NOT NULL,
    UNIQUE(date, external_id)
);
CREATE INDEX IF NOT EXISTS idx_email_items_date_bucket ON email_items(date, bucket);

CREATE TABLE IF NOT EXISTS slack_channels (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL REFERENCES briefing_days(date) ON DELETE CASCADE,
    channel_name TEXT NOT NULL,
    activity_level TEXT NOT NULL DEFAULT 'normal' CHECK (activity_level IN ('quiet', 'normal', 'busy', 'urgent')),
    summary TEXT NOT NULL DEFAULT '',
    message_count INTEGER NOT NULL DEFAULT 0,
    link_url TEXT,
    updated_at TEXT NOT NULL,
    UNIQUE(date, channel_name)
);

CREATE TABLE IF NOT EXISTS slack_messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    channel_id INTEGER NOT NULL REFERENCES slack_channels(id) ON DELETE CASCADE,
    external_ts TEXT NOT NULL,
    author TEXT NOT NULL,
    summary TEXT NOT NULL,
    urgency TEXT NOT NULL DEFAULT 'normal' CHECK (urgency IN ('low', 'normal', 'high', 'critical')),
    link_url TEXT,
    posted_at TEXT NOT NULL,            -- Canonical UTC RFC3339 (Z)
    UNIQUE(channel_id, external_ts)
);

CREATE TABLE IF NOT EXISTS slack_dms (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL REFERENCES briefing_days(date) ON DELETE CASCADE,
    external_id TEXT NOT NULL,
    sender TEXT NOT NULL,
    summary TEXT NOT NULL,
    action_needed TEXT,
    urgency TEXT NOT NULL DEFAULT 'normal' CHECK (urgency IN ('low', 'normal', 'high', 'critical')),
    link_url TEXT,
    posted_at TEXT NOT NULL,            -- Canonical UTC RFC3339 (Z)
    UNIQUE(date, external_id)
);

CREATE TABLE IF NOT EXISTS intel_categories (
    slug TEXT PRIMARY KEY,
    label TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    description TEXT NOT NULL DEFAULT ''
);

CREATE TABLE IF NOT EXISTS intel_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    date TEXT NOT NULL REFERENCES briefing_days(date) ON DELETE CASCADE,
    external_id TEXT NOT NULL,
    category_slug TEXT NOT NULL REFERENCES intel_categories(slug) ON DELETE RESTRICT,
    title TEXT NOT NULL,
    summary TEXT NOT NULL,
    source_name TEXT,
    link_url TEXT,
    published_at TEXT,                  -- Canonical UTC RFC3339 (Z)
    updated_at TEXT NOT NULL,
    UNIQUE(date, external_id)
);
CREATE INDEX IF NOT EXISTS idx_intel_items_date_cat ON intel_items(date, category_slug);

CREATE VIRTUAL TABLE IF NOT EXISTS search_fts USING fts5(
    entity_type UNINDEXED,
    entity_id UNINDEXED,
    date UNINDEXED,
    title,
    body,
    tags_text
);
