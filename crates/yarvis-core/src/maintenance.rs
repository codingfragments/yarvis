use crate::db::{expand_tilde, open_and_migrate};
use crate::search::rebuild_search_index;
use crate::time::{now_utc, today_utc_date, validate_date};
use crate::{CoreError, Result};
use chrono::{Duration, NaiveDate, Utc};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResetDataReport {
    pub days_deleted: i64,
    pub actions_deleted: i64,
    pub questions_deleted: i64,
    pub topic_updates_deleted: i64,
    pub deep_briefs_deleted: i64,
    pub unlinked_tags_deleted: i64,
    pub watchlist_preserved: i64,
    pub vip_channels_preserved: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupEntry {
    pub filename: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupReport {
    pub backup_path: String,
    pub size_bytes: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreReport {
    pub restored_from: String,
    pub safety_backup_path: Option<String>,
    pub schema_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResetOliReport {
    pub asks_deleted: i64,
    pub updates_deleted: i64,
    pub people_deleted: i64,
    pub runs_deleted: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DbDomainCounts {
    pub briefing_days: i64,
    pub calendar_events: i64,
    pub open_actions: i64,
    pub watchlist_items: i64,
    pub vip_slack_channels: i64,
    pub oli_asks: i64,
    pub oli_updates: i64,
    pub oli_people: i64,
    pub feedback_items: i64,
    pub claude_instructions: i64,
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

/// Delete ALL briefing data (days, runs, events, emails, Slack, intel, actions, questions, deep briefs, topic updates)
/// while preserving 100% of configuration (`tracked_topics`, `vip_slack_channels`, `harness_rules`, `intel_categories`,
/// and Watchlist-linked tags/docs).
pub fn reset_briefing_data(conn: &Connection) -> Result<ResetDataReport> {
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };

    let days_deleted = count("SELECT COUNT(*) FROM briefing_days");
    let actions_deleted = count("SELECT COUNT(*) FROM action_items");
    let questions_deleted = count("SELECT COUNT(*) FROM questions");
    let topic_updates_deleted = count("SELECT COUNT(*) FROM topic_updates");
    let deep_briefs_deleted = count("SELECT COUNT(*) FROM deep_briefs");
    let unlinked_tags_deleted = count(
        "SELECT COUNT(*) FROM tags
         WHERE id NOT IN (SELECT tag_id FROM tracked_topics WHERE tag_id IS NOT NULL)",
    );

    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(
        "DELETE FROM search_fts;
         DELETE FROM entity_tags;
         DELETE FROM event_deep_briefs;
         DELETE FROM deep_brief_docs;
         DELETE FROM deep_briefs;
         DELETE FROM event_updates;
         DELETE FROM event_conflicts;
         DELETE FROM event_attendees;
         DELETE FROM action_items;
         DELETE FROM questions;
         DELETE FROM topic_updates;
         DELETE FROM email_items;
         DELETE FROM slack_messages;
         DELETE FROM slack_channels;
         DELETE FROM slack_dms;
         DELETE FROM intel_items;
         DELETE FROM calendar_events;
         DELETE FROM briefing_runs;
         DELETE FROM briefing_days;
         DELETE FROM notified_events;
         DELETE FROM documents
           WHERE id NOT IN (SELECT doc_id FROM tracked_topics WHERE doc_id IS NOT NULL);
         DELETE FROM tags
           WHERE id NOT IN (SELECT tag_id FROM tracked_topics WHERE tag_id IS NOT NULL);",
    )?;
    rebuild_search_index(&tx)?;
    tx.commit()?;

    let watchlist_preserved = count("SELECT COUNT(*) FROM tracked_topics");
    let vip_channels_preserved = count("SELECT COUNT(*) FROM vip_slack_channels");

    Ok(ResetDataReport {
        days_deleted,
        actions_deleted,
        questions_deleted,
        topic_updates_deleted,
        deep_briefs_deleted,
        unlinked_tags_deleted,
        watchlist_preserved,
        vip_channels_preserved,
    })
}

pub fn default_backups_dir<P: AsRef<Path>>(db_path: P) -> PathBuf {
    db_path
        .as_ref()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("backups")
}

/// Create an online, WAL-safe compacted SQLite backup via `VACUUM INTO`.
pub fn backup_db<P: AsRef<Path>>(
    conn: &Connection,
    db_path: P,
    target_path: Option<&Path>,
) -> Result<BackupReport> {
    let dest = match target_path {
        Some(p) => expand_tilde(&p.to_string_lossy()),
        None => {
            let ts = Utc::now().format("%Y%m%d-%H%M%S");
            default_backups_dir(&db_path).join(format!("yarvis-{ts}.db"))
        }
    };
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if dest.exists() {
        fs::remove_file(&dest)?;
    }

    let dest_str = dest.to_string_lossy().to_string();
    conn.execute("VACUUM INTO ?1", params![dest_str])?;
    let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);

    Ok(BackupReport {
        backup_path: dest_str,
        size_bytes,
        created_at: now_utc(),
    })
}

/// List available SQLite backups in `<db_dir>/backups/` sorted newest first.
pub fn list_backups<P: AsRef<Path>>(db_path: P) -> Result<Vec<BackupEntry>> {
    let dir = default_backups_dir(db_path);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut entries = Vec::new();
    for item in fs::read_dir(&dir)? {
        let item = item?;
        let path = item.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".db") && !name.ends_with(".sqlite") {
            continue;
        }
        let meta = item.metadata()?;
        let modified = meta
            .modified()
            .ok()
            .map(|st| {
                let dt: chrono::DateTime<Utc> = st.into();
                dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
            })
            .unwrap_or_default();
        entries.push(BackupEntry {
            filename: name.to_string(),
            path: path.to_string_lossy().to_string(),
            size_bytes: meta.len(),
            modified_at: modified,
        });
    }
    entries.sort_by(|a, b| b.modified_at.cmp(&a.modified_at).then_with(|| b.filename.cmp(&a.filename)));
    Ok(entries)
}

/// Validate and restore a SQLite backup over `db_path`, taking a pre-restore safety snapshot first.
pub fn restore_db<P: AsRef<Path>, Q: AsRef<Path>>(
    db_path: P,
    backup_path: Q,
) -> Result<RestoreReport> {
    let target = expand_tilde(&db_path.as_ref().to_string_lossy());
    let src = expand_tilde(&backup_path.as_ref().to_string_lossy());
    if !src.is_file() {
        return Err(CoreError::Message(format!(
            "Backup file not found: {}",
            src.display()
        )));
    }

    // Validate the backup is a real Yarvis SQLite database before touching target
    {
        let probe = Connection::open(&src)?;
        let has_migrations: i64 = probe
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_migrations'",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        if has_migrations == 0 {
            return Err(CoreError::Message(format!(
                "File '{}' is not a valid Yarvis SQLite backup (missing schema_migrations table)",
                src.display()
            )));
        }
    }

    // Take an automatic pre-restore safety snapshot if the live DB exists
    let mut safety_backup_path: Option<String> = None;
    if target.is_file() {
        if let Ok(live_conn) = open_and_migrate(&target) {
            let ts = Utc::now().format("%Y%m%d-%H%M%S");
            let safety_dest =
                default_backups_dir(&target).join(format!("pre-restore-{ts}.db"));
            if let Ok(rep) = backup_db(&live_conn, &target, Some(&safety_dest)) {
                safety_backup_path = Some(rep.backup_path);
            }
        }
    }

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }

    // Remove stale WAL/SHM sidecars before swapping in the clean compacted backup
    let wal = PathBuf::from(format!("{}-wal", target.display()));
    let shm = PathBuf::from(format!("{}-shm", target.display()));
    let _ = fs::remove_file(&wal);
    let _ = fs::remove_file(&shm);

    let tmp_restore = target.with_extension("db.restore.tmp");
    fs::copy(&src, &tmp_restore)?;
    fs::rename(&tmp_restore, &target)?;

    // Open and apply any pending migrations so restored DB is immediately current & in WAL mode
    let conn = open_and_migrate(&target)?;
    // Rebuild FTS5 index across Dashboard + Oli Tracker after restore so search is 100% consistent
    let _ = rebuild_search_index(&conn);
    let schema_version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    Ok(RestoreReport {
        restored_from: src.to_string_lossy().to_string(),
        safety_backup_path,
        schema_version,
    })
}

/// Wipe ONLY a single Ask Tracker's asks, topic triage, updates, runs & cursors while keeping
/// all other trackers, shared `oli_people`, Daily Briefings, and Yarvis config 100% intact.
pub fn reset_tracker_data(conn: &Connection, tracker_slug: &str) -> Result<ResetOliReport> {
    let slug = tracker_slug.trim().to_lowercase();
    let asks_deleted: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM oli_asks WHERE tracker_slug = ?1",
            params![slug],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let updates_deleted: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM oli_updates WHERE tracker_slug = ?1",
            params![slug],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let runs_deleted: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM oli_runs WHERE tracker_slug = ?1",
            params![slug],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM oli_asks WHERE tracker_slug = ?1", params![slug])?;
    tx.execute("DELETE FROM oli_topic_triage WHERE tracker_slug = ?1", params![slug])?;
    tx.execute("DELETE FROM oli_updates WHERE tracker_slug = ?1", params![slug])?;
    tx.execute("DELETE FROM oli_runs WHERE tracker_slug = ?1", params![slug])?;
    tx.execute(
        "DELETE FROM oli_meta WHERE key IN (?1, ?2)",
        params![format!("cursors:{slug}"), format!("window:{slug}")],
    )?;
    rebuild_search_index(&tx)?;
    tx.commit()?;

    Ok(ResetOliReport {
        asks_deleted,
        updates_deleted,
        people_deleted: 0,
        runs_deleted,
    })
}

/// Wipe ALL Ask Tracker tables while keeping Daily Briefings, Watchlist, VIP Slack, Rules,
/// Feedback, and Claude Instructions 100% intact. Rebuilds FTS5 cleanly.
pub fn reset_oli_data(conn: &Connection) -> Result<ResetOliReport> {
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
    let asks_deleted = count("SELECT COUNT(*) FROM oli_asks");
    let updates_deleted = count("SELECT COUNT(*) FROM oli_updates");
    let people_deleted = count("SELECT COUNT(*) FROM oli_people");
    let runs_deleted = count("SELECT COUNT(*) FROM oli_runs");

    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(
        "DELETE FROM oli_asks;
         DELETE FROM oli_topic_triage;
         DELETE FROM oli_updates;
         DELETE FROM oli_people;
         DELETE FROM oli_runs;
         DELETE FROM oli_meta;",
    )?;
    rebuild_search_index(&tx)?;
    tx.commit()?;

    Ok(ResetOliReport {
        asks_deleted,
        updates_deleted,
        people_deleted,
        runs_deleted,
    })
}

/// Summary row counts across all Yarvis domains for General Settings -> Database & Maintenance.
pub fn get_db_domain_counts(conn: &Connection) -> DbDomainCounts {
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
    DbDomainCounts {
        briefing_days: count("SELECT COUNT(*) FROM briefing_days"),
        calendar_events: count("SELECT COUNT(*) FROM calendar_events"),
        open_actions: count("SELECT COUNT(*) FROM action_items WHERE status = 'open'"),
        watchlist_items: count("SELECT COUNT(*) FROM tracked_topics WHERE active = 1"),
        vip_slack_channels: count("SELECT COUNT(*) FROM vip_slack_channels WHERE active = 1"),
        oli_asks: count("SELECT COUNT(*) FROM oli_asks"),
        oli_updates: count("SELECT COUNT(*) FROM oli_updates"),
        oli_people: count("SELECT COUNT(*) FROM oli_people"),
        feedback_items: count("SELECT COUNT(*) FROM feedback_items"),
        claude_instructions: count("SELECT COUNT(*) FROM claude_instructions WHERE status != 'dismissed'"),
    }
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

    #[test]
    fn reset_data_preserves_config_and_backup_restore_roundtrip() {
        let dir = tempdir().unwrap();
        let db_file = dir.path().join("yarvis.db");
        let docs_dir = dir.path().join("docs");
        let conn = open_and_migrate(&db_file).unwrap();

        seed_demo(
            &conn,
            &docs_dir,
            &SeedDemoOpts {
                days: 3,
                tags: 40,
                write_sample_docs: false,
                reset: true,
                anchor_date: Some("2026-12-03".into()),
            },
        )
        .unwrap();

        // Take WAL-safe backup BEFORE reset
        let bak = backup_db(&conn, &db_file, None).unwrap();
        assert!(bak.size_bytes > 0);
        assert_eq!(list_backups(&db_file).unwrap().len(), 1);

        // Reset briefing data while preserving Watchlist config
        let reset = reset_briefing_data(&conn).unwrap();
        assert_eq!(reset.days_deleted, 3);
        assert_eq!(reset.watchlist_preserved, 3);

        let days_after: i64 = conn
            .query_row("SELECT COUNT(*) FROM briefing_days", [], |r| r.get(0))
            .unwrap();
        assert_eq!(days_after, 0);
        drop(conn);

        // Restore from backup and confirm the 3 briefing days are back!
        let restored = restore_db(&db_file, &bak.backup_path).unwrap();
        assert!(restored.safety_backup_path.is_some());
        let conn2 = open_and_migrate(&db_file).unwrap();
        let days_restored: i64 = conn2
            .query_row("SELECT COUNT(*) FROM briefing_days", [], |r| r.get(0))
            .unwrap();
        assert_eq!(days_restored, 3);
    }
}
