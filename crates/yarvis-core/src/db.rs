use crate::models::{DbStatus, TableCounts};
use crate::search::rebuild_search_index;
use crate::time::now_utc;
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SCHEMA_BASELINE_VERSION: i64 = 14;
pub const DOMAIN_VERSION_DASHBOARD: &str = "3";
pub const DOMAIN_VERSION_TRACKERS: &str = "2";
pub const DOMAIN_VERSION_FEEDBACK: &str = "1";

#[derive(Debug, Clone, Copy)]
pub struct MigrationSpec {
    pub version: i64,
    pub name: &'static str,
    pub domain: &'static str,
    pub summary: &'static str,
    pub sql: &'static str,
}

pub const MIGRATIONS: &[MigrationSpec] = &[
    MigrationSpec {
        version: 1,
        name: "0001_initial",
        domain: "dashboard",
        summary: "Initial Dashboard v2 SQLite WAL schema (days, events, emails, slack, intel, actions, questions, tags, FTS5)",
        sql: include_str!("../migrations/0001_initial.sql"),
    },
    MigrationSpec {
        version: 2,
        name: "0002_tracked_topics",
        domain: "dashboard",
        summary: "Tracked topics, hybrid managed/external documents, and topic updates",
        sql: include_str!("../migrations/0002_tracked_topics.sql"),
    },
    MigrationSpec {
        version: 3,
        name: "0003_deep_brief_docs",
        domain: "dashboard",
        summary: "Link deep briefs to managed/external markdown documents",
        sql: include_str!("../migrations/0003_deep_brief_docs.sql"),
    },
    MigrationSpec {
        version: 4,
        name: "0004_harness_config",
        domain: "dashboard",
        summary: "Watchlist, VIP Slack channels, and email auto-file rules in SQLite",
        sql: include_str!("../migrations/0004_harness_config.sql"),
    },
    MigrationSpec {
        version: 5,
        name: "0005_filter_presets",
        domain: "dashboard",
        summary: "Saved Dashboard filter presets",
        sql: include_str!("../migrations/0005_filter_presets.sql"),
    },
    MigrationSpec {
        version: 6,
        name: "0006_search_guidance",
        domain: "dashboard",
        summary: "Per-topic search guidance fields for daily briefings",
        sql: include_str!("../migrations/0006_search_guidance.sql"),
    },
    MigrationSpec {
        version: 7,
        name: "0007_notifications",
        domain: "global",
        summary: "macOS notification dispatch ledger",
        sql: include_str!("../migrations/0007_notifications.sql"),
    },
    MigrationSpec {
        version: 8,
        name: "0008_feedback",
        domain: "feedback",
        summary: "Embedded contextual feedback backlog and screenshot attachments",
        sql: include_str!("../migrations/0008_feedback.sql"),
    },
    MigrationSpec {
        version: 9,
        name: "0009_partial_run_status",
        domain: "dashboard",
        summary: "Support partial briefing run status for resilient degraded runs",
        sql: include_str!("../migrations/0009_partial_run_status.sql"),
    },
    MigrationSpec {
        version: 10,
        name: "0010_slack_channel_cache",
        domain: "dashboard",
        summary: "Cached Slack channel IDs for direct permalinks",
        sql: include_str!("../migrations/0010_slack_channel_cache.sql"),
    },
    MigrationSpec {
        version: 11,
        name: "0011_claude_instructions",
        domain: "dashboard",
        summary: "Persistent next-run and recurring Claude instructions",
        sql: include_str!("../migrations/0011_claude_instructions.sql"),
    },
    MigrationSpec {
        version: 12,
        name: "0012_oli_tracker",
        domain: "trackers",
        summary: "Initial executive ask tracker schema",
        sql: include_str!("../migrations/0012_oli_tracker.sql"),
    },
    MigrationSpec {
        version: 13,
        name: "0013_multi_ask_trackers",
        domain: "trackers",
        summary: "Multi-principal ask_trackers registry and tracker_slug scoping",
        sql: include_str!("../migrations/0013_multi_ask_trackers.sql"),
    },
    MigrationSpec {
        version: 14,
        name: "0014_generalize_trackers_and_metadata",
        domain: "global",
        summary: "v1.0.0 baseline: generalize tracker_* tables/columns, add db_metadata and schema_changelog",
        sql: include_str!("../migrations/0014_generalize_trackers_and_metadata.sql"),
    },
    MigrationSpec {
        version: 15,
        name: "0015_action_source_links",
        domain: "dashboard",
        summary: "Add optional source_url and source_label columns on action_items for direct task source links",
        sql: include_str!("../migrations/0015_action_source_links.sql"),
    },
    MigrationSpec {
        version: 16,
        name: "0016_slack_carryover_buckets",
        domain: "dashboard",
        summary: "Add bucket ('recent'|'rolling'|'unanswered'|'saved') and resolved_at columns on slack_messages and slack_dms",
        sql: include_str!("../migrations/0016_slack_carryover_buckets.sql"),
    },
    MigrationSpec {
        version: 17,
        name: "0017_question_dismiss_expire",
        domain: "dashboard",
        summary: "Allow 'dismissed' and 'expired' lifecycle statuses on questions for clean retirement",
        sql: include_str!("../migrations/0017_question_dismiss_expire.sql"),
    },
];

pub const LATEST_SCHEMA_VERSION: i64 = 17;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SchemaChangelogEntry {
    pub id: i64,
    pub schema_version: i64,
    pub migration_name: String,
    pub domain: String,
    pub app_version: String,
    pub event_kind: String,
    pub summary: String,
    pub checksum: String,
    pub applied_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupSchemaProbe {
    pub schema_version: i64,
    pub app_version: Option<String>,
    pub has_db_metadata: bool,
}

/// Deterministic 64-bit FNV-1a checksum encoded as 16 lowercase hex chars (zero external deps).
pub fn fnv1a_hex(data: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in data.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

pub fn default_data_dir() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".yarvis")
}

pub fn default_db_path() -> PathBuf {
    default_data_dir().join("yarvis.db")
}

pub fn default_managed_docs_dir() -> PathBuf {
    default_data_dir().join("docs")
}

/// Expand a leading `~` or `~/` to the user's home directory.
pub fn expand_tilde(path: &str) -> PathBuf {
    let trimmed = path.trim();
    if trimmed == "~" {
        return dirs::home_dir().unwrap_or_else(|| PathBuf::from(trimmed));
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

/// Open (creating parent directories if needed) and configure SQLite in WAL mode.
pub fn open_db<P: AsRef<Path>>(path: P) -> Result<Connection> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let conn = Connection::open(path)?;
    configure_connection(&conn)?;
    Ok(conn)
}

/// Open an in-memory SQLite database configured like production (for tests).
pub fn open_memory_db() -> Result<Connection> {
    let conn = Connection::open_in_memory()?;
    conn.execute_batch(
        "PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;",
    )?;
    Ok(conn)
}

fn configure_connection(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA foreign_keys = ON;
         PRAGMA busy_timeout = 5000;
         PRAGMA synchronous = NORMAL;",
    )?;
    Ok(())
}

fn has_table(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
        params![name],
        |r| r.get::<_, i64>(0),
    )
    .unwrap_or(0)
        > 0
}

pub fn set_db_metadata(conn: &Connection, key: &str, value: &str) -> Result<()> {
    if !has_table(conn, "db_metadata") {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO db_metadata (key, value, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
        params![key, value, now_utc()],
    )?;
    Ok(())
}

pub fn get_db_metadata(conn: &Connection) -> Result<BTreeMap<String, String>> {
    let mut map = BTreeMap::new();
    if !has_table(conn, "db_metadata") {
        return Ok(map);
    }
    let mut stmt = conn.prepare("SELECT key, value FROM db_metadata ORDER BY key ASC")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
    for row in rows {
        let (k, v) = row?;
        map.insert(k, v);
    }
    Ok(map)
}

pub fn record_schema_changelog(
    conn: &Connection,
    schema_version: i64,
    migration_name: &str,
    domain: &str,
    event_kind: &str,
    summary: &str,
    checksum: &str,
) -> Result<()> {
    if !has_table(conn, "schema_changelog") {
        return Ok(());
    }
    conn.execute(
        "INSERT INTO schema_changelog
            (schema_version, migration_name, domain, app_version, event_kind, summary, checksum, applied_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            schema_version,
            migration_name,
            domain,
            APP_VERSION,
            event_kind,
            summary,
            checksum,
            now_utc()
        ],
    )?;
    Ok(())
}

pub fn list_schema_changelog(conn: &Connection, limit: usize) -> Result<Vec<SchemaChangelogEntry>> {
    if !has_table(conn, "schema_changelog") {
        return Ok(Vec::new());
    }
    let cap = if limit == 0 { 50 } else { limit.min(500) } as i64;
    let mut stmt = conn.prepare(
        "SELECT id, schema_version, migration_name, domain, app_version, event_kind, summary, checksum, applied_at
         FROM schema_changelog
         ORDER BY id DESC
         LIMIT ?1",
    )?;
    let rows = stmt.query_map(params![cap], |r| {
        Ok(SchemaChangelogEntry {
            id: r.get(0)?,
            schema_version: r.get(1)?,
            migration_name: r.get(2)?,
            domain: r.get(3)?,
            app_version: r.get(4)?,
            event_kind: r.get(5)?,
            summary: r.get(6)?,
            checksum: r.get(7)?,
            applied_at: r.get(8)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

/// Read-only probe of a backup SQLite file's schema & app version (safe even on locked chmod 444 files).
pub fn probe_backup_schema<P: AsRef<Path>>(path: P) -> Result<BackupSchemaProbe> {
    let p = path.as_ref();
    let conn = Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    if !has_table(&conn, "schema_migrations") {
        return Err(CoreError::Message(format!(
            "File '{}' is not a valid Yarvis SQLite backup (missing schema_migrations table)",
            p.display()
        )));
    }
    let schema_version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let has_meta = has_table(&conn, "db_metadata");
    let app_version: Option<String> = if has_meta {
        conn.query_row(
            "SELECT value FROM db_metadata WHERE key = 'app_version'",
            [],
            |r| r.get(0),
        )
        .optional()
        .unwrap_or(None)
    } else {
        None
    };
    Ok(BackupSchemaProbe {
        schema_version,
        app_version,
        has_db_metadata: has_meta,
    })
}

fn sync_metadata_after_migrate(conn: &Connection, latest: i64) -> Result<()> {
    if !has_table(conn, "db_metadata") {
        return Ok(());
    }
    let now = now_utc();
    // Preserve created_at if already present
    conn.execute(
        "INSERT OR IGNORE INTO db_metadata (key, value, updated_at) VALUES ('created_at', ?1, ?1)",
        params![now],
    )?;
    for (k, v) in [
        ("schema_version", latest.to_string()),
        ("app_version", APP_VERSION.to_string()),
        ("schema_baseline", SCHEMA_BASELINE_VERSION.to_string()),
        ("domain_version.dashboard", DOMAIN_VERSION_DASHBOARD.to_string()),
        ("domain_version.trackers", DOMAIN_VERSION_TRACKERS.to_string()),
        ("domain_version.feedback", DOMAIN_VERSION_FEEDBACK.to_string()),
        ("last_migrated_at", now),
    ] {
        set_db_metadata(conn, k, &v)?;
    }
    conn.execute_batch(&format!("PRAGMA user_version = {latest};"))?;
    Ok(())
}

/// Apply all pending schema migrations inside transactions. Returns the latest applied version.
pub fn migrate(conn: &Connection) -> Result<i64> {
    // Fast read-only check first so routine opens do not acquire a write lock
    // or touch WAL/SHM when the database is already at the latest schema version.
    let latest_defined = MIGRATIONS.last().map(|m| m.version).unwrap_or(0);
    if let Ok(existing) = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |r| r.get::<_, i64>(0),
    ) {
        if existing >= latest_defined {
            return Ok(existing);
        }
    }

    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )?;

    let current: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |r| r.get(0),
    )?;

    let mut latest = current;
    let mut applied_v14 = false;

    for spec in MIGRATIONS {
        if spec.version > current {
            // Standard SQLite migration pattern: disable FK checks outside the transaction
            // so table-rebuilding migrations preserve referencing child rows cleanly.
            conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
            let tx = conn.unchecked_transaction()?;
            let res = tx.execute_batch(spec.sql).and_then(|_| {
                tx.execute(
                    "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                    params![spec.version, spec.name, now_utc()],
                )
            });
            match res {
                Ok(_) => {
                    tx.commit()?;
                    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
                    latest = spec.version;
                    if spec.version == SCHEMA_BASELINE_VERSION {
                        applied_v14 = true;
                    }
                    if spec.version >= SCHEMA_BASELINE_VERSION {
                        let event_kind = if spec.version == SCHEMA_BASELINE_VERSION {
                            "baseline"
                        } else {
                            "migrate"
                        };
                        let _ = record_schema_changelog(
                            conn,
                            spec.version,
                            spec.name,
                            spec.domain,
                            event_kind,
                            spec.summary,
                            &fnv1a_hex(spec.sql),
                        );
                    }
                }
                Err(e) => {
                    let _ = tx.rollback();
                    let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
                    return Err(e.into());
                }
            }
        }
    }

    if latest > current {
        sync_metadata_after_migrate(conn, latest)?;
        if applied_v14 {
            // Re-index tracker_asks into FTS5 under the new 'tracker_ask' entity_type
            let _ = rebuild_search_index(conn);
        }
    }

    Ok(latest)
}

/// Open the database and ensure all migrations are applied.
pub fn open_and_migrate<P: AsRef<Path>>(path: P) -> Result<Connection> {
    let conn = open_db(path)?;
    migrate(&conn)?;
    Ok(conn)
}

pub fn db_status<P: AsRef<Path>>(conn: &Connection, path: P) -> Result<DbStatus> {
    let path_ref = path.as_ref();
    let journal_mode: String = conn.query_row("PRAGMA journal_mode", [], |r| r.get(0))?;
    let schema_version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let file_size_bytes = fs::metadata(path_ref).map(|m| m.len()).unwrap_or(0);

    let count = |table: &str| -> i64 {
        conn.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap_or(0)
    };

    let latest_date: Option<String> = conn
        .query_row("SELECT MAX(date) FROM briefing_days", [], |r| r.get(0))
        .optional()?
        .flatten();

    let latest_run_at: Option<String> = conn
        .query_row(
            "SELECT COALESCE(completed_at, started_at) FROM briefing_runs ORDER BY id DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?
        .flatten();

    Ok(DbStatus {
        db_path: path_ref.to_string_lossy().to_string(),
        exists: path_ref.exists(),
        journal_mode,
        schema_version,
        file_size_bytes,
        latest_date,
        latest_run_at,
        counts: TableCounts {
            days: count("briefing_days"),
            runs: count("briefing_runs"),
            tags: count("tags"),
            documents: count("documents"),
            calendar_events: count("calendar_events"),
            event_updates: count("event_updates"),
            deep_briefs: count("deep_briefs"),
            action_items: count("action_items"),
            questions: count("questions"),
            email_items: count("email_items"),
            slack_channels: count("slack_channels"),
            intel_items: count("intel_items"),
            tracked_topics: count("tracked_topics"),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn wal_mode_and_idempotent_migrations() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("test.db");

        let conn = open_and_migrate(&db_path).unwrap();
        let jm: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(jm.to_lowercase(), "wal");

        let uv: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(uv, LATEST_SCHEMA_VERSION);

        let v2 = migrate(&conn).unwrap();
        assert_eq!(v2, LATEST_SCHEMA_VERSION);

        let meta = get_db_metadata(&conn).unwrap();
        assert_eq!(
            meta.get("schema_version").map(String::as_str),
            Some("17")
        );
        assert_eq!(
            meta.get("domain_version.trackers").map(String::as_str),
            Some(DOMAIN_VERSION_TRACKERS)
        );
        let log = list_schema_changelog(&conn, 10).unwrap();
        assert_eq!(log.len(), 4);
        assert_eq!(log[0].schema_version, 17);
        assert_eq!(log[0].event_kind, "migrate");
        assert_eq!(log[1].schema_version, 16);
        assert_eq!(log[1].event_kind, "migrate");
        assert_eq!(log[2].schema_version, 15);
        assert_eq!(log[2].event_kind, "migrate");
        assert_eq!(log[3].schema_version, 14);
        assert_eq!(log[3].event_kind, "baseline");

        let status = db_status(&conn, &db_path).unwrap();
        assert_eq!(status.schema_version, LATEST_SCHEMA_VERSION);
        assert_eq!(status.counts.days, 0);
    }
}
