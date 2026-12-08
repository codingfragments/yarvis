use crate::models::{DbStatus, TableCounts};
use crate::time::now_utc;
use crate::Result;
use rusqlite::{Connection, OptionalExtension};
use std::fs;
use std::path::{Path, PathBuf};

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (
        1,
        "0001_initial",
        include_str!("../migrations/0001_initial.sql"),
    ),
    (
        2,
        "0002_tracked_topics",
        include_str!("../migrations/0002_tracked_topics.sql"),
    ),
    (
        3,
        "0003_deep_brief_docs",
        include_str!("../migrations/0003_deep_brief_docs.sql"),
    ),
    (
        4,
        "0004_harness_config",
        include_str!("../migrations/0004_harness_config.sql"),
    ),
    (
        5,
        "0005_filter_presets",
        include_str!("../migrations/0005_filter_presets.sql"),
    ),
    (
        6,
        "0006_search_guidance",
        include_str!("../migrations/0006_search_guidance.sql"),
    ),
    (
        7,
        "0007_notifications",
        include_str!("../migrations/0007_notifications.sql"),
    ),
    (
        8,
        "0008_feedback",
        include_str!("../migrations/0008_feedback.sql"),
    ),
    (
        9,
        "0009_partial_run_status",
        include_str!("../migrations/0009_partial_run_status.sql"),
    ),
    (
        10,
        "0010_slack_channel_cache",
        include_str!("../migrations/0010_slack_channel_cache.sql"),
    ),
    (
        11,
        "0011_claude_instructions",
        include_str!("../migrations/0011_claude_instructions.sql"),
    ),
    (
        12,
        "0012_oli_tracker",
        include_str!("../migrations/0012_oli_tracker.sql"),
    ),
    (
        13,
        "0013_multi_ask_trackers",
        include_str!("../migrations/0013_multi_ask_trackers.sql"),
    ),
];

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

/// Apply all pending schema migrations inside transactions. Returns the latest applied version.
pub fn migrate(conn: &Connection) -> Result<i64> {
    // Fast read-only check first so routine opens do not acquire a write lock
    // or touch WAL/SHM when the database is already at the latest schema version.
    let latest_defined = MIGRATIONS.last().map(|(v, _, _)| *v).unwrap_or(0);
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
    for &(version, name, sql) in MIGRATIONS {
        if version > current {
            // Standard SQLite migration pattern: disable FK checks outside the transaction
            // so table-rebuilding migrations preserve referencing child rows cleanly.
            conn.execute_batch("PRAGMA foreign_keys = OFF;")?;
            let tx = conn.unchecked_transaction()?;
            let res = tx.execute_batch(sql).and_then(|_| {
                tx.execute(
                    "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                    rusqlite::params![version, name, now_utc()],
                )
            });
            match res {
                Ok(_) => {
                    tx.commit()?;
                    conn.execute_batch("PRAGMA foreign_keys = ON;")?;
                    latest = version;
                }
                Err(e) => {
                    let _ = tx.rollback();
                    let _ = conn.execute_batch("PRAGMA foreign_keys = ON;");
                    return Err(e.into());
                }
            }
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
        let db_file = dir.path().join("test.db");
        let conn = open_and_migrate(&db_file).unwrap();
        let v1 = migrate(&conn).unwrap();
        let v2 = migrate(&conn).unwrap();
        assert_eq!(v1, 13);
        assert_eq!(v2, 13);

        let status = db_status(&conn, &db_file).unwrap();
        assert_eq!(status.journal_mode.to_lowercase(), "wal");
        assert_eq!(status.schema_version, 13);
        assert!(status.exists);
    }
}
