use crate::db::expand_tilde;
use crate::search::rebuild_search_index;
use crate::time::{today_utc_date, validate_date};
use crate::{CoreError, Result};
use chrono::{Duration, NaiveDate};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurgeOptions {
    /// Cutoff date (`YYYY-MM-DD`) OR relative duration like `"30d"`, `"14d"`.
    pub older_than: String,
    pub keep_open_actions: bool,
    pub keep_unprocessed_questions: bool,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PurgeReport {
    pub cutoff_date: String,
    pub dry_run: bool,
    pub days_deleted: i64,
    pub topic_updates_deleted: i64,
    pub actions_deleted: i64,
    pub questions_deleted: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VacuumReport {
    pub db_path: String,
    pub size_before_bytes: u64,
    pub size_after_bytes: u64,
    pub bytes_reclaimed: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrokenDocEntry {
    pub id: i64,
    pub kind: String,
    pub ownership: String,
    pub title: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneDocsReport {
    pub dry_run: bool,
    pub broken_found: usize,
    pub pruned_count: usize,
    pub broken: Vec<BrokenDocEntry>,
}

/// Parse either `Nd` (e.g. `"30d"`) relative to today UTC, or an explicit `YYYY-MM-DD` date.
pub fn parse_cutoff_date(spec: &str) -> Result<String> {
    let trimmed = spec.trim();
    if let Some(days_str) = trimmed.strip_suffix('d').or_else(|| trimmed.strip_suffix('D')) {
        let days: i64 = days_str.parse().map_err(|_| {
            CoreError::Message(format!(
                "Invalid older-than duration '{spec}': expected e.g. '30d' or 'YYYY-MM-DD'"
            ))
        })?;
        if days < 0 {
            return Err(CoreError::Message("older-than days cannot be negative".into()));
        }
        let today = NaiveDate::parse_from_str(&today_utc_date(), "%Y-%m-%d")
            .map_err(|e| CoreError::Message(e.to_string()))?;
        let cutoff = today - Duration::days(days);
        return Ok(cutoff.format("%Y-%m-%d").to_string());
    }
    validate_date(trimmed)
}

/// Purge briefing history older than `cutoff_date`, optionally preserving open actions & unprocessed questions.
pub fn purge_old_data(conn: &Connection, opts: &PurgeOptions) -> Result<PurgeReport> {
    let cutoff = parse_cutoff_date(&opts.older_than)?;

    let days_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM briefing_days WHERE date < ?1",
        params![cutoff],
        |r| r.get(0),
    )?;

    let topic_updates_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM topic_updates WHERE date < ?1",
        params![cutoff],
        |r| r.get(0),
    )?;

    let actions_sql_where = if opts.keep_open_actions {
        "status != 'open' AND first_seen_date < ?1"
    } else {
        "first_seen_date < ?1"
    };
    let actions_count: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM action_items WHERE {actions_sql_where}"),
        params![cutoff],
        |r| r.get(0),
    )?;

    let questions_sql_where = if opts.keep_unprocessed_questions {
        "status = 'processed' AND asked_date < ?1"
    } else {
        "asked_date < ?1"
    };
    let questions_count: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM questions WHERE {questions_sql_where}"),
        params![cutoff],
        |r| r.get(0),
    )?;

    if !opts.dry_run {
        let tx = conn.unchecked_transaction()?;
        // Deleting briefing_days cascades briefing_runs, calendar_events, attendees, conflicts,
        // event_deep_briefs, event_updates, email_items, slack_channels/messages/dms, intel_items.
        tx.execute(
            "DELETE FROM briefing_days WHERE date < ?1",
            params![cutoff],
        )?;
        tx.execute(
            "DELETE FROM topic_updates WHERE date < ?1",
            params![cutoff],
        )?;
        tx.execute(
            &format!("DELETE FROM action_items WHERE {actions_sql_where}"),
            params![cutoff],
        )?;
        tx.execute(
            &format!("DELETE FROM questions WHERE {questions_sql_where}"),
            params![cutoff],
        )?;
        // Clean orphaned entity_tags rows pointing at purged entities
        tx.execute_batch(
            "DELETE FROM entity_tags WHERE entity_type = 'calendar_event' AND entity_id NOT IN (SELECT id FROM calendar_events);
             DELETE FROM entity_tags WHERE entity_type = 'action_item' AND entity_id NOT IN (SELECT id FROM action_items);
             DELETE FROM entity_tags WHERE entity_type = 'email_item' AND entity_id NOT IN (SELECT id FROM email_items);
             DELETE FROM entity_tags WHERE entity_type = 'slack_channel' AND entity_id NOT IN (SELECT id FROM slack_channels);
             DELETE FROM entity_tags WHERE entity_type = 'slack_message' AND entity_id NOT IN (SELECT id FROM slack_messages);
             DELETE FROM entity_tags WHERE entity_type = 'slack_dm' AND entity_id NOT IN (SELECT id FROM slack_dms);
             DELETE FROM entity_tags WHERE entity_type = 'intel_item' AND entity_id NOT IN (SELECT id FROM intel_items);
             DELETE FROM entity_tags WHERE entity_type = 'question' AND entity_id NOT IN (SELECT id FROM questions);",
        )?;
        rebuild_search_index(&tx)?;
        tx.commit()?;
    }

    Ok(PurgeReport {
        cutoff_date: cutoff,
        dry_run: opts.dry_run,
        days_deleted: days_count,
        topic_updates_deleted: topic_updates_count,
        actions_deleted: actions_count,
        questions_deleted: questions_count,
    })
}

/// Checkpoint WAL and vacuum SQLite to reclaim disk space.
pub fn vacuum_db<P: AsRef<Path>>(conn: &Connection, db_path: P) -> Result<VacuumReport> {
    let path = db_path.as_ref();
    let size_before = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE); VACUUM;")?;
    let size_after = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    Ok(VacuumReport {
        db_path: path.to_string_lossy().to_string(),
        size_before_bytes: size_before,
        size_after_bytes: size_after,
        bytes_reclaimed: size_before as i64 - size_after as i64,
    })
}

/// Find (and optionally remove) registered `documents` whose file no longer exists on disk.
pub fn prune_broken_docs(conn: &Connection, dry_run: bool) -> Result<PruneDocsReport> {
    let mut stmt = conn.prepare(
        "SELECT id, kind, ownership, title, path FROM documents ORDER BY id ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            Ok(BrokenDocEntry {
                id: r.get(0)?,
                kind: r.get(1)?,
                ownership: r.get(2)?,
                title: r.get(3)?,
                path: r.get(4)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let broken: Vec<BrokenDocEntry> = rows
        .into_iter()
        .filter(|d| !expand_tilde(&d.path).is_file())
        .collect();

    let mut pruned = 0usize;
    if !dry_run && !broken.is_empty() {
        let tx = conn.unchecked_transaction()?;
        for doc in &broken {
            tx.execute("DELETE FROM documents WHERE id = ?1", params![doc.id])?;
            tx.execute(
                "DELETE FROM search_fts WHERE entity_type = 'document' AND entity_id = ?1",
                params![doc.id],
            )?;
            pruned += 1;
        }
        tx.commit()?;
    }

    Ok(PruneDocsReport {
        dry_run,
        broken_found: broken.len(),
        pruned_count: pruned,
        broken,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{set_action_status, list_open_actions};
    use crate::db::{migrate, open_and_migrate, open_memory_db};
    use crate::docs::{register_document, RegisterDocumentInput};
    use crate::seed::{seed_demo, SeedDemoOpts};
    use tempfile::tempdir;

    #[test]
    fn purge_respects_dry_run_and_preserves_open_actions_and_unprocessed_questions() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let docs = tempdir().unwrap();

        seed_demo(
            &conn,
            docs.path(),
            &SeedDemoOpts {
                days: 5,
                tags: 40,
                write_sample_docs: false,
                reset: true,
                anchor_date: Some("2026-12-05".into()),
            },
        )
        .unwrap();

        // Mark one old action done so purge deletes only done old actions while keeping open ones
        let open_before = list_open_actions(&conn).unwrap();
        set_action_status(&conn, open_before[0].id, "done").unwrap();

        // Dry run deletes nothing
        let dry = purge_old_data(
            &conn,
            &PurgeOptions {
                older_than: "2026-12-03".into(),
                keep_open_actions: true,
                keep_unprocessed_questions: true,
                dry_run: true,
            },
        )
        .unwrap();
        assert_eq!(dry.days_deleted, 2); // 12-01 and 12-02
        assert_eq!(dry.actions_deleted, 1);

        let days_after_dry: i64 = conn
            .query_row("SELECT COUNT(*) FROM briefing_days", [], |r| r.get(0))
            .unwrap();
        assert_eq!(days_after_dry, 5);

        // Real purge
        let real = purge_old_data(
            &conn,
            &PurgeOptions {
                older_than: "2026-12-03".into(),
                keep_open_actions: true,
                keep_unprocessed_questions: true,
                dry_run: false,
            },
        )
        .unwrap();
        assert_eq!(real.days_deleted, 2);
        let days_left: i64 = conn
            .query_row("SELECT COUNT(*) FROM briefing_days", [], |r| r.get(0))
            .unwrap();
        assert_eq!(days_left, 3);
        // Remaining open actions preserved
        assert_eq!(list_open_actions(&conn).unwrap().len(), open_before.len() - 1);
    }

    #[test]
    fn vacuum_and_prune_broken_docs_work_cleanly() {
        let dir = tempdir().unwrap();
        let db_file = dir.path().join("maint.db");
        let conn = open_and_migrate(&db_file).unwrap();

        let existing = dir.path().join("exists.md");
        fs::write(&existing, "# Exists").unwrap();
        let missing = dir.path().join("gone.md");

        register_document(
            &conn,
            &RegisterDocumentInput {
                kind: "note".into(),
                title: "Exists".into(),
                path: existing.to_string_lossy().to_string(),
                ownership: "external".into(),
                summary: None,
            },
        )
        .unwrap();
        register_document(
            &conn,
            &RegisterDocumentInput {
                kind: "note".into(),
                title: "Gone".into(),
                path: missing.to_string_lossy().to_string(),
                ownership: "external".into(),
                summary: None,
            },
        )
        .unwrap();

        let dry = prune_broken_docs(&conn, true).unwrap();
        assert_eq!(dry.broken_found, 1);
        assert_eq!(dry.pruned_count, 0);

        let real = prune_broken_docs(&conn, false).unwrap();
        assert_eq!(real.broken_found, 1);
        assert_eq!(real.pruned_count, 1);

        let vac = vacuum_db(&conn, &db_file).unwrap();
        assert!(vac.size_after_bytes > 0);
    }
}
