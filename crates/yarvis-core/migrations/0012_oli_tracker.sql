-- Migration 0012: Native Oli Ask Tracker tables (retiring standalone Python JSON store)

CREATE TABLE IF NOT EXISTS oli_asks (
    seq_id INTEGER PRIMARY KEY AUTOINCREMENT,
    id TEXT NOT NULL UNIQUE,                    -- Exact stable ID: g:<msg>#<n>, s:<ch>:<ts>#<n>, m:<mtg>#<n>
    source TEXT NOT NULL DEFAULT 'gmail',       -- gmail | slack | granola
    source_id TEXT NOT NULL DEFAULT '',
    url TEXT,
    also_json TEXT,
    subject TEXT NOT NULL DEFAULT '',
    topic TEXT NOT NULL DEFAULT '',
    theme TEXT NOT NULL DEFAULT 'Other',
    company TEXT,
    ask_date TEXT NOT NULL DEFAULT '',          -- YYYY-MM-DD (Europe/Berlin)
    ask_type TEXT NOT NULL DEFAULT 'question',  -- question | request | fyi | thought | intro
    summary TEXT NOT NULL DEFAULT '',
    quote TEXT NOT NULL DEFAULT '',
    to_json TEXT NOT NULL DEFAULT '[]',
    owner TEXT NOT NULL DEFAULT '',
    owner_title TEXT,
    owner_group TEXT NOT NULL DEFAULT 'other',  -- corpdev | product | eng | sales | other
    state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'in_progress', 'answered', 'passed', 'fyi')),
    interest TEXT NOT NULL DEFAULT 'medium',    -- high | medium | low
    reaction TEXT,
    next_step TEXT,
    first_seen TEXT NOT NULL DEFAULT '',
    last_activity TEXT NOT NULL DEFAULT '',
    last_changed TEXT NOT NULL DEFAULT '',
    oli_seen_at TEXT,
    first_response_days INTEGER,
    responses_json TEXT NOT NULL DEFAULT '[]',
    followups_json TEXT NOT NULL DEFAULT '[]',
    followup_notes_json TEXT NOT NULL DEFAULT '[]',
    aliases_json TEXT NOT NULL DEFAULT '[]',
    history_json TEXT NOT NULL DEFAULT '[]',
    thread_json TEXT,
    -- User-owned triage state (NEVER overwritten by routine MCP merges; Oli follow-up may wake snooze/mute)
    triage_state TEXT CHECK (triage_state IS NULL OR triage_state IN ('snooze', 'mute', 'answered')),
    triage_snooze_until TEXT,
    triage_pinned INTEGER NOT NULL DEFAULT 0,
    triage_note TEXT NOT NULL DEFAULT '',
    triage_note_seen_at TEXT,
    triage_updated_at TEXT,
    updated_at TEXT NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_oli_asks_state_date ON oli_asks (state, ask_date DESC);
CREATE INDEX IF NOT EXISTS idx_oli_asks_topic ON oli_asks (topic);
CREATE INDEX IF NOT EXISTS idx_oli_asks_group ON oli_asks (owner_group);

CREATE TABLE IF NOT EXISTS oli_topic_triage (
    topic TEXT PRIMARY KEY,
    pinned INTEGER NOT NULL DEFAULT 0,
    muted INTEGER NOT NULL DEFAULT 0,
    note TEXT NOT NULL DEFAULT '',
    note_seen_at TEXT,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS oli_updates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    dedup_key TEXT NOT NULL UNIQUE,
    topic TEXT NOT NULL DEFAULT '',
    company TEXT,
    update_date TEXT NOT NULL DEFAULT '',
    who TEXT NOT NULL DEFAULT '',
    owner_group TEXT NOT NULL DEFAULT 'other',
    summary TEXT NOT NULL DEFAULT '',
    url TEXT,
    source TEXT NOT NULL DEFAULT 'slack',
    meeting TEXT,
    first_seen TEXT NOT NULL DEFAULT ''
);

CREATE INDEX IF NOT EXISTS idx_oli_updates_date ON oli_updates (update_date DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_oli_updates_topic ON oli_updates (topic);

CREATE TABLE IF NOT EXISTS oli_people (
    name TEXT PRIMARY KEY,
    owner_group TEXT NOT NULL DEFAULT 'other',  -- corpdev | product | eng | sales | other | exec
    title TEXT,
    basis TEXT,
    notes TEXT NOT NULL DEFAULT '',
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS oli_runs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    run_at TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'incremental',   -- incremental | sweep | import | seed
    added INTEGER NOT NULL DEFAULT 0,
    changed INTEGER NOT NULL DEFAULT 0,
    updates_added INTEGER NOT NULL DEFAULT 0,
    problems_json TEXT NOT NULL DEFAULT '[]',
    cursors_json TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE IF NOT EXISTS oli_meta (
    key TEXT PRIMARY KEY,
    value_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
