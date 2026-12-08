-- Migration 0013: Generalize Oli Ask Tracker into Multi-Principal Executive Ask Trackers

CREATE TABLE IF NOT EXISTS ask_trackers (
    slug TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    person_name TEXT NOT NULL,
    role_label TEXT NOT NULL DEFAULT '',
    email TEXT NOT NULL DEFAULT '',
    slack_user_id TEXT NOT NULL DEFAULT '',
    aliases_json TEXT NOT NULL DEFAULT '[]',
    exclude_names_json TEXT NOT NULL DEFAULT '[]',
    accent_color TEXT NOT NULL DEFAULT '#ed8796',
    show_on_home INTEGER NOT NULL DEFAULT 1,
    sort_order INTEGER NOT NULL DEFAULT 0,
    active INTEGER NOT NULL DEFAULT 1,
    updated_at TEXT NOT NULL
);

INSERT OR IGNORE INTO ask_trackers
    (slug, display_name, person_name, role_label, email, slack_user_id, aliases_json, exclude_names_json, accent_color, show_on_home, sort_order, active, updated_at)
VALUES
    ('oli',    'Oli Tracker',    'Olivier Pomel',  'CEO',     'oli@datadoghq.com',            'U02R6K50W', '["Oli","Ollie","Pomel"]', '["OP","Olivier Bonnet"]', '#ed8796', 1, 0, 1, '2026-12-08T00:00:00Z'),
    ('bharat', 'Bharat Tracker', 'Bharat Sajnani', 'CorpDev', 'bharat.sajnani@datadoghq.com', '',          '["Bharat"]',              '[]',                      '#8aadf4', 1, 1, 1, '2026-12-08T00:00:00Z'),
    ('alexis', 'Alexis Tracker', 'Alexis Lê-Quôc', 'CTO',     '',                             '',          '["Alexis","ALQ"]',        '[]',                      '#8bd5ca', 1, 2, 1, '2026-12-08T00:00:00Z'),
    ('sesh',   'Sesh Tracker',   'Sesh Nalla',     'VPE',     'sesh.nalla@datadoghq.com',     '',          '["Sesh"]',                '[]',                      '#c6a0f6', 1, 3, 1, '2026-12-08T00:00:00Z');

-- 1. Rebuild oli_asks with tracker_slug + UNIQUE(tracker_slug, id)
CREATE TABLE oli_asks_new (
    seq_id INTEGER PRIMARY KEY AUTOINCREMENT,
    tracker_slug TEXT NOT NULL DEFAULT 'oli',
    id TEXT NOT NULL,
    source TEXT NOT NULL DEFAULT 'gmail',
    source_id TEXT NOT NULL DEFAULT '',
    url TEXT,
    also_json TEXT,
    subject TEXT NOT NULL DEFAULT '',
    topic TEXT NOT NULL DEFAULT '',
    theme TEXT NOT NULL DEFAULT 'Other',
    company TEXT,
    ask_date TEXT NOT NULL DEFAULT '',
    ask_type TEXT NOT NULL DEFAULT 'question',
    summary TEXT NOT NULL DEFAULT '',
    quote TEXT NOT NULL DEFAULT '',
    to_json TEXT NOT NULL DEFAULT '[]',
    owner TEXT NOT NULL DEFAULT '',
    owner_title TEXT,
    owner_group TEXT NOT NULL DEFAULT 'other',
    state TEXT NOT NULL DEFAULT 'open' CHECK (state IN ('open', 'in_progress', 'answered', 'passed', 'fyi')),
    interest TEXT NOT NULL DEFAULT 'medium',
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
    triage_state TEXT CHECK (triage_state IS NULL OR triage_state IN ('snooze', 'mute', 'answered')),
    triage_snooze_until TEXT,
    triage_pinned INTEGER NOT NULL DEFAULT 0,
    triage_note TEXT NOT NULL DEFAULT '',
    triage_note_seen_at TEXT,
    triage_updated_at TEXT,
    updated_at TEXT NOT NULL,
    UNIQUE(tracker_slug, id)
);

INSERT INTO oli_asks_new (
    seq_id, tracker_slug, id, source, source_id, url, also_json, subject, topic, theme, company,
    ask_date, ask_type, summary, quote, to_json, owner, owner_title, owner_group,
    state, interest, reaction, next_step, first_seen, last_activity, last_changed, oli_seen_at,
    first_response_days, responses_json, followups_json, followup_notes_json, aliases_json,
    history_json, thread_json, triage_state, triage_snooze_until, triage_pinned,
    triage_note, triage_note_seen_at, triage_updated_at, updated_at
)
SELECT
    seq_id, 'oli', id, source, source_id, url, also_json, subject, topic, theme, company,
    ask_date, ask_type, summary, quote, to_json, owner, owner_title, owner_group,
    state, interest, reaction, next_step, first_seen, last_activity, last_changed, oli_seen_at,
    first_response_days, responses_json, followups_json, followup_notes_json, aliases_json,
    history_json, thread_json, triage_state, triage_snooze_until, triage_pinned,
    triage_note, triage_note_seen_at, triage_updated_at, updated_at
FROM oli_asks;

DROP TABLE oli_asks;
ALTER TABLE oli_asks_new RENAME TO oli_asks;

CREATE INDEX IF NOT EXISTS idx_oli_asks_tracker_state ON oli_asks (tracker_slug, state, ask_date DESC);
CREATE INDEX IF NOT EXISTS idx_oli_asks_tracker_topic ON oli_asks (tracker_slug, topic);
CREATE INDEX IF NOT EXISTS idx_oli_asks_group ON oli_asks (owner_group);

-- 2. Rebuild oli_topic_triage with PRIMARY KEY (tracker_slug, topic)
CREATE TABLE oli_topic_triage_new (
    tracker_slug TEXT NOT NULL DEFAULT 'oli',
    topic TEXT NOT NULL,
    pinned INTEGER NOT NULL DEFAULT 0,
    muted INTEGER NOT NULL DEFAULT 0,
    note TEXT NOT NULL DEFAULT '',
    note_seen_at TEXT,
    updated_at TEXT NOT NULL,
    PRIMARY KEY (tracker_slug, topic)
);

INSERT INTO oli_topic_triage_new (tracker_slug, topic, pinned, muted, note, note_seen_at, updated_at)
SELECT 'oli', topic, pinned, muted, note, note_seen_at, updated_at FROM oli_topic_triage;

DROP TABLE oli_topic_triage;
ALTER TABLE oli_topic_triage_new RENAME TO oli_topic_triage;

-- 3. Rebuild oli_updates with tracker_slug + UNIQUE(tracker_slug, dedup_key)
CREATE TABLE oli_updates_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    tracker_slug TEXT NOT NULL DEFAULT 'oli',
    dedup_key TEXT NOT NULL,
    topic TEXT NOT NULL DEFAULT '',
    company TEXT,
    update_date TEXT NOT NULL DEFAULT '',
    who TEXT NOT NULL DEFAULT '',
    owner_group TEXT NOT NULL DEFAULT 'other',
    summary TEXT NOT NULL DEFAULT '',
    url TEXT,
    source TEXT NOT NULL DEFAULT 'slack',
    meeting TEXT,
    first_seen TEXT NOT NULL DEFAULT '',
    UNIQUE(tracker_slug, dedup_key)
);

INSERT INTO oli_updates_new (id, tracker_slug, dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen)
SELECT id, 'oli', dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen FROM oli_updates;

DROP TABLE oli_updates;
ALTER TABLE oli_updates_new RENAME TO oli_updates;

CREATE INDEX IF NOT EXISTS idx_oli_updates_tracker_date ON oli_updates (tracker_slug, update_date DESC, id DESC);
CREATE INDEX IF NOT EXISTS idx_oli_updates_tracker_topic ON oli_updates (tracker_slug, topic);

-- 4. Rebuild oli_runs with tracker_slug
CREATE TABLE oli_runs_new (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    tracker_slug TEXT NOT NULL DEFAULT 'oli',
    run_at TEXT NOT NULL,
    kind TEXT NOT NULL DEFAULT 'incremental',
    added INTEGER NOT NULL DEFAULT 0,
    changed INTEGER NOT NULL DEFAULT 0,
    updates_added INTEGER NOT NULL DEFAULT 0,
    problems_json TEXT NOT NULL DEFAULT '[]',
    cursors_json TEXT NOT NULL DEFAULT '{}'
);

INSERT INTO oli_runs_new (id, tracker_slug, run_at, kind, added, changed, updates_added, problems_json, cursors_json)
SELECT id, 'oli', run_at, kind, added, changed, updates_added, problems_json, cursors_json FROM oli_runs;

DROP TABLE oli_runs;
ALTER TABLE oli_runs_new RENAME TO oli_runs;

CREATE INDEX IF NOT EXISTS idx_oli_runs_tracker ON oli_runs (tracker_slug, run_at DESC);

-- 5. Namespace legacy oli_meta keys under ':oli'
INSERT OR IGNORE INTO oli_meta (key, value_json, updated_at)
SELECT 'cursors:oli', value_json, updated_at FROM oli_meta WHERE key = 'cursors';
INSERT OR IGNORE INTO oli_meta (key, value_json, updated_at)
SELECT 'window:oli', value_json, updated_at FROM oli_meta WHERE key = 'window';
DELETE FROM oli_meta WHERE key IN ('cursors', 'window');
