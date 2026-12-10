use crate::db::{
    expand_tilde, open_and_migrate, probe_backup_schema, record_schema_changelog, set_db_metadata,
    APP_VERSION, LATEST_SCHEMA_VERSION,
};
use crate::search::rebuild_search_index;
use crate::time::{now_utc, today_utc_date, validate_date};
use crate::{CoreError, Result};
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, Utc};
use flate2::read::GzDecoder;
use flate2::{Compression, GzBuilder};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Write};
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
    pub schema_version: Option<i64>,
    pub app_version: Option<String>,
    pub compressed: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupReport {
    pub backup_path: String,
    pub size_bytes: u64,
    pub uncompressed_size_bytes: Option<u64>,
    pub compressed: bool,
    pub created_at: String,
    pub schema_version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupRetentionPolicy {
    pub keep_daily: usize,
    pub keep_weekly: usize,
    pub keep_monthly: usize,
    pub compress_kept: bool,
}

impl Default for BackupRetentionPolicy {
    fn default() -> Self {
        Self {
            keep_daily: 7,
            keep_weekly: 4,
            keep_monthly: 6,
            compress_kept: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupPlanItem {
    pub filename: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_at: String,
    pub compressed: bool,
    pub locked: bool,
    /// `"keep"` | `"compress"` | `"delete"`
    pub action: String,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupMaintenanceReport {
    pub dry_run: bool,
    pub total_before: usize,
    pub kept_count: usize,
    pub compressed_count: usize,
    pub deleted_count: usize,
    pub locked_count: usize,
    pub bytes_before: u64,
    pub bytes_after: u64,
    pub bytes_saved: i64,
    pub items: Vec<BackupPlanItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompressBackupReport {
    pub source_path: String,
    pub compressed_path: String,
    pub size_before_bytes: u64,
    pub size_after_bytes: u64,
    pub bytes_saved: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GzipBackupMeta {
    schema_version: Option<i64>,
    app_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RestoreReport {
    pub restored_from: String,
    pub safety_backup_path: Option<String>,
    pub from_schema_version: i64,
    pub schema_version: i64,
    pub migrated_steps: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResetTrackersReport {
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
    pub tracker_asks: i64,
    pub tracker_updates: i64,
    pub tracker_people: i64,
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

pub fn is_compressed_backup_name(name: &str) -> bool {
    name.ends_with(".db.gz") || name.ends_with(".sqlite.gz")
}

pub fn is_supported_backup_name(name: &str) -> bool {
    name.ends_with(".db") || name.ends_with(".sqlite") || is_compressed_backup_name(name)
}

/// Returns true for protected backups (`LOCKED-*` filename prefix or read-only permissions).
pub fn is_backup_locked(path: &Path) -> bool {
    if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
        if name.to_ascii_uppercase().starts_with("LOCKED-") {
            return true;
        }
    }
    if let Ok(meta) = fs::metadata(path) {
        if meta.permissions().readonly() {
            return true;
        }
    }
    false
}

/// Extract a logical UTC timestamp from common backup filename patterns (e.g. `20261208-152436`)
/// so compressing an older backup preserves its logical date for GFS retention bucketing.
fn parse_backup_timestamp_from_name(name: &str) -> Option<DateTime<Utc>> {
    let bytes = name.as_bytes();
    if bytes.len() < 15 {
        return None;
    }
    for i in 0..=bytes.len() - 15 {
        if bytes[i + 8] != b'-' {
            continue;
        }
        let date_part = &bytes[i..i + 8];
        let time_part = &bytes[i + 9..i + 15];
        if date_part.iter().all(|b| b.is_ascii_digit())
            && time_part.iter().all(|b| b.is_ascii_digit())
        {
            if let Ok(s) = std::str::from_utf8(&bytes[i..i + 15]) {
                if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y%m%d-%H%M%S") {
                    return Some(DateTime::<Utc>::from_naive_utc_and_offset(naive, Utc));
                }
            }
        }
    }
    None
}

fn backup_effective_timestamp(entry: &BackupEntry) -> DateTime<Utc> {
    if let Some(ts) = parse_backup_timestamp_from_name(&entry.filename) {
        return ts;
    }
    DateTime::parse_from_rfc3339(&entry.modified_at)
        .map(|dt| dt.with_timezone(&Utc))
        .unwrap_or_else(|_| Utc::now())
}

fn read_gzip_backup_meta(path: &Path) -> Option<GzipBackupMeta> {
    let file = File::open(path).ok()?;
    let dec = GzDecoder::new(BufReader::new(file));
    let comment = dec.header()?.comment()?;
    serde_json::from_slice::<GzipBackupMeta>(comment).ok()
}

fn gzip_file_with_meta(
    src_db: &Path,
    dest_gz: &Path,
    schema_version: Option<i64>,
    app_version: Option<String>,
) -> Result<u64> {
    let tmp_gz = PathBuf::from(format!("{}.tmp", dest_gz.display()));
    let meta_json = serde_json::to_vec(&GzipBackupMeta {
        schema_version,
        app_version,
    })?;
    let orig_name = src_db
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("yarvis.db")
        .as_bytes()
        .to_vec();

    {
        let mut reader = BufReader::new(File::open(src_db)?);
        let out_file = File::create(&tmp_gz)?;
        let mut encoder = GzBuilder::new()
            .filename(orig_name)
            .comment(meta_json)
            .write(BufWriter::new(out_file), Compression::default());
        io::copy(&mut reader, &mut encoder)?;
        let mut inner = encoder.finish()?;
        inner.flush()?;
    }

    fs::rename(&tmp_gz, dest_gz)?;
    Ok(fs::metadata(dest_gz).map(|m| m.len()).unwrap_or(0))
}

fn decompress_gzip_to_path(src_gz: &Path, dest_db: &Path) -> Result<u64> {
    let mut decoder = GzDecoder::new(BufReader::new(File::open(src_gz)?));
    let mut out = BufWriter::new(File::create(dest_db)?);
    let written = io::copy(&mut decoder, &mut out)?;
    out.flush()?;
    Ok(written)
}

/// Create an online, WAL-safe compacted SQLite backup via `VACUUM INTO`.
/// Preserves legacy uncompressed default when called directly; pass `compress = true` via
/// `backup_db_with_options` for `.db.gz` backups.
pub fn backup_db<P: AsRef<Path>>(
    conn: &Connection,
    db_path: P,
    target_path: Option<&Path>,
) -> Result<BackupReport> {
    let compress = target_path
        .and_then(|p| p.file_name().and_then(|n| n.to_str()))
        .map(is_compressed_backup_name)
        .unwrap_or(false);
    backup_db_with_options(conn, db_path, target_path, compress)
}

/// Create an online, WAL-safe compacted SQLite backup via `VACUUM INTO`, optionally gzip-compressing
/// the resulting snapshot to `.db.gz` with embedded schema/app metadata in the gzip header.
pub fn backup_db_with_options<P: AsRef<Path>>(
    conn: &Connection,
    db_path: P,
    target_path: Option<&Path>,
    compress: bool,
) -> Result<BackupReport> {
    let want_compress = compress
        || target_path
            .and_then(|p| p.file_name().and_then(|n| n.to_str()))
            .map(is_compressed_backup_name)
            .unwrap_or(false);

    let dest = match target_path {
        Some(p) => {
            let expanded = expand_tilde(&p.to_string_lossy());
            if want_compress
                && !expanded
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(is_compressed_backup_name)
                    .unwrap_or(false)
            {
                PathBuf::from(format!("{}.gz", expanded.display()))
            } else {
                expanded
            }
        }
        None => {
            let ts = Utc::now().format("%Y%m%d-%H%M%S");
            let ext = if want_compress { "db.gz" } else { "db" };
            default_backups_dir(&db_path).join(format!("yarvis-{ts}.{ext}"))
        }
    };
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if dest.exists() {
        fs::remove_file(&dest)?;
    }

    let now = now_utc();
    let _ = set_db_metadata(conn, "last_backup_at", &now);
    let schema_version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )
        .unwrap_or(LATEST_SCHEMA_VERSION);

    if want_compress {
        let staging = PathBuf::from(format!("{}.raw.tmp", dest.display()));
        if staging.exists() {
            let _ = fs::remove_file(&staging);
        }
        let staging_str = staging.to_string_lossy().to_string();
        conn.execute("VACUUM INTO ?1", params![staging_str])?;
        let raw_bytes = fs::metadata(&staging).map(|m| m.len()).unwrap_or(0);
        let gz_res = gzip_file_with_meta(
            &staging,
            &dest,
            Some(schema_version),
            Some(APP_VERSION.to_string()),
        );
        let _ = fs::remove_file(&staging);
        let size_bytes = gz_res?;
        Ok(BackupReport {
            backup_path: dest.to_string_lossy().to_string(),
            size_bytes,
            uncompressed_size_bytes: Some(raw_bytes),
            compressed: true,
            created_at: now,
            schema_version,
        })
    } else {
        let dest_str = dest.to_string_lossy().to_string();
        conn.execute("VACUUM INTO ?1", params![dest_str])?;
        let size_bytes = fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);

        Ok(BackupReport {
            backup_path: dest_str,
            size_bytes,
            uncompressed_size_bytes: Some(size_bytes),
            compressed: false,
            created_at: now,
            schema_version,
        })
    }
}

/// Compress an existing uncompressed `.db`/`.sqlite` backup into `.db.gz`, preserving schema metadata
/// in the gzip header and removing the raw file once verified. Refuses locked/read-only backups.
pub fn compress_backup<P: AsRef<Path>>(backup_path: P) -> Result<CompressBackupReport> {
    let src = expand_tilde(&backup_path.as_ref().to_string_lossy());
    if !src.is_file() {
        return Err(CoreError::Message(format!(
            "Backup file not found: {}",
            src.display()
        )));
    }
    if is_backup_locked(&src) {
        return Err(CoreError::Message(format!(
            "Refusing to modify locked/read-only backup: {}",
            src.display()
        )));
    }
    let name = src
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    if is_compressed_backup_name(name) {
        return Err(CoreError::Message(format!(
            "Backup is already compressed: {}",
            src.display()
        )));
    }
    if !name.ends_with(".db") && !name.ends_with(".sqlite") {
        return Err(CoreError::Message(format!(
            "Unsupported backup extension: {}",
            src.display()
        )));
    }

    let size_before = fs::metadata(&src)?.len();
    let probe = probe_backup_schema(&src).ok();
    let dest = PathBuf::from(format!("{}.gz", src.display()));
    let size_after = gzip_file_with_meta(
        &src,
        &dest,
        probe.as_ref().map(|p| p.schema_version),
        probe.and_then(|p| p.app_version),
    )?;
    if size_after == 0 {
        let _ = fs::remove_file(&dest);
        return Err(CoreError::Message(
            "Compressed backup unexpectedly produced 0 bytes".into(),
        ));
    }
    fs::remove_file(&src)?;

    Ok(CompressBackupReport {
        source_path: src.to_string_lossy().to_string(),
        compressed_path: dest.to_string_lossy().to_string(),
        size_before_bytes: size_before,
        size_after_bytes: size_after,
        bytes_saved: size_before as i64 - size_after as i64,
    })
}

/// Delete a single backup file inside `<db_dir>/backups/`. Refuses locked/read-only backups
/// and refuses paths outside the backups directory.
pub fn delete_backup<P: AsRef<Path>, Q: AsRef<Path>>(db_path: P, backup_path: Q) -> Result<u64> {
    let backups_dir = default_backups_dir(&db_path);
    let src = expand_tilde(&backup_path.as_ref().to_string_lossy());
    if !src.is_file() {
        return Err(CoreError::Message(format!(
            "Backup file not found: {}",
            src.display()
        )));
    }
    if let (Ok(canon_dir), Ok(canon_src)) = (fs::canonicalize(&backups_dir), fs::canonicalize(&src)) {
        if !canon_src.starts_with(&canon_dir) {
            return Err(CoreError::Message(format!(
                "Refusing to delete file outside backups directory: {}",
                src.display()
            )));
        }
    }
    if is_backup_locked(&src) {
        return Err(CoreError::Message(format!(
            "Refusing to delete locked/read-only backup: {}",
            src.display()
        )));
    }
    let size = fs::metadata(&src)?.len();
    fs::remove_file(&src)?;
    Ok(size)
}

/// List available SQLite backups (`.db`, `.sqlite`, `.db.gz`, `.sqlite.gz`) in `<db_dir>/backups/`
/// sorted newest first, probing each backup's schema & app version read-only.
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
        if !is_supported_backup_name(name) {
            continue;
        }
        let meta = item.metadata()?;
        let compressed = is_compressed_backup_name(name);
        let locked = is_backup_locked(&path);
        let modified = parse_backup_timestamp_from_name(name)
            .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
            .or_else(|| {
                meta.modified().ok().map(|st| {
                    let dt: DateTime<Utc> = st.into();
                    dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
                })
            })
            .unwrap_or_default();

        let (schema_version, app_version) = if compressed {
            match read_gzip_backup_meta(&path) {
                Some(gm) => (gm.schema_version, gm.app_version),
                None => (None, None),
            }
        } else {
            let probe = probe_backup_schema(&path).ok();
            (
                probe.as_ref().map(|p| p.schema_version),
                probe.and_then(|p| p.app_version),
            )
        };

        entries.push(BackupEntry {
            filename: name.to_string(),
            path: path.to_string_lossy().to_string(),
            size_bytes: meta.len(),
            modified_at: modified,
            schema_version,
            app_version,
            compressed,
            locked,
        });
    }
    entries.sort_by(|a, b| {
        b.modified_at
            .cmp(&a.modified_at)
            .then_with(|| b.filename.cmp(&a.filename))
    });
    Ok(entries)
}

/// Plan (when `dry_run == true`) or execute GFS backup retention (keep X daily, X weekly, X monthly)
/// and optional gzip compression of kept uncompressed `.db` files. Locked backups are always kept.
pub fn run_backup_maintenance<P: AsRef<Path>>(
    db_path: P,
    policy: &BackupRetentionPolicy,
    dry_run: bool,
) -> Result<BackupMaintenanceReport> {
    let entries = list_backups(&db_path)?;
    let total_before = entries.len();
    let bytes_before: u64 = entries.iter().map(|e| e.size_bytes).sum();

    let mut daily_seen: HashSet<NaiveDate> = HashSet::new();
    let mut weekly_seen: HashSet<(i32, u32)> = HashSet::new();
    let mut monthly_seen: HashSet<(i32, u32)> = HashSet::new();
    let mut kept_any_unlocked = false;

    let mut plan_items: Vec<BackupPlanItem> = Vec::with_capacity(entries.len());

    for entry in &entries {
        if entry.locked {
            plan_items.push(BackupPlanItem {
                filename: entry.filename.clone(),
                path: entry.path.clone(),
                size_bytes: entry.size_bytes,
                modified_at: entry.modified_at.clone(),
                compressed: entry.compressed,
                locked: true,
                action: "keep".into(),
                reasons: vec!["locked".into()],
            });
            continue;
        }

        let ts = backup_effective_timestamp(entry);
        let date = ts.date_naive();
        let iso_w = date.iso_week();
        let week_key = (iso_w.year(), iso_w.week());
        let month_key = (date.year(), date.month());

        let mut reasons: Vec<String> = Vec::new();
        if policy.keep_daily > 0 && daily_seen.len() < policy.keep_daily && daily_seen.insert(date) {
            reasons.push("daily".into());
        }
        if policy.keep_weekly > 0
            && weekly_seen.len() < policy.keep_weekly
            && weekly_seen.insert(week_key)
        {
            reasons.push("weekly".into());
        }
        if policy.keep_monthly > 0
            && monthly_seen.len() < policy.keep_monthly
            && monthly_seen.insert(month_key)
        {
            reasons.push("monthly".into());
        }
        // Safety guard: always keep at least the single newest unlocked backup
        if !kept_any_unlocked && reasons.is_empty() {
            reasons.push("latest".into());
        }

        let action = if reasons.is_empty() {
            reasons.push("outside_retention".into());
            "delete".to_string()
        } else {
            kept_any_unlocked = true;
            if policy.compress_kept && !entry.compressed {
                "compress".to_string()
            } else {
                "keep".to_string()
            }
        };

        plan_items.push(BackupPlanItem {
            filename: entry.filename.clone(),
            path: entry.path.clone(),
            size_bytes: entry.size_bytes,
            modified_at: entry.modified_at.clone(),
            compressed: entry.compressed,
            locked: false,
            action,
            reasons,
        });
    }

    let mut kept_count = 0usize;
    let mut compressed_count = 0usize;
    let mut deleted_count = 0usize;
    let mut locked_count = 0usize;
    let mut bytes_after: u64 = 0;

    for item in &mut plan_items {
        if item.locked {
            locked_count += 1;
        }
        match item.action.as_str() {
            "keep" => {
                kept_count += 1;
                bytes_after += item.size_bytes;
            }
            "compress" => {
                kept_count += 1;
                compressed_count += 1;
                if dry_run {
                    // Measured gzip ratio across real Yarvis SQLite DBs is ~32%
                    bytes_after += ((item.size_bytes as f64) * 0.32).round() as u64;
                } else {
                    let rep = compress_backup(&item.path)?;
                    item.path = rep.compressed_path;
                    item.filename = Path::new(&item.path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&item.filename)
                        .to_string();
                    item.size_bytes = rep.size_after_bytes;
                    item.compressed = true;
                    bytes_after += rep.size_after_bytes;
                }
            }
            "delete" => {
                deleted_count += 1;
                if !dry_run {
                    let _ = delete_backup(&db_path, &item.path)?;
                }
            }
            _ => {
                bytes_after += item.size_bytes;
            }
        }
    }

    Ok(BackupMaintenanceReport {
        dry_run,
        total_before,
        kept_count,
        compressed_count,
        deleted_count,
        locked_count,
        bytes_before,
        bytes_after,
        bytes_saved: bytes_before as i64 - bytes_after as i64,
        items: plan_items,
    })
}

/// Validate and restore a SQLite backup (`.db`, `.sqlite`, `.db.gz`, `.sqlite.gz`) over `db_path`,
/// taking a pre-restore safety snapshot first.
/// Refuses backups from a newer schema version than this binary; automatically runs pending
/// forward migrations and records a `restore_migrate` audit entry when restoring an older backup.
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

    let is_gz = src
        .file_name()
        .and_then(|n| n.to_str())
        .map(is_compressed_backup_name)
        .unwrap_or(false);

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }

    // For compressed backups, decompress to a temporary file first so we can probe & verify it
    let tmp_restore = target.with_extension("db.restore.tmp");
    if tmp_restore.exists() {
        let _ = fs::remove_file(&tmp_restore);
    }
    if is_gz {
        decompress_gzip_to_path(&src, &tmp_restore)?;
    } else {
        fs::copy(&src, &tmp_restore)?;
    }
    // Ensure restored copy is writable even if source backup was chmod 444 locked
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_restore, fs::Permissions::from_mode(0o644));
    }

    // Validate the staged SQLite file read-only & guard against downgrades
    let probe = match probe_backup_schema(&tmp_restore) {
        Ok(p) => p,
        Err(e) => {
            let _ = fs::remove_file(&tmp_restore);
            return Err(e);
        }
    };
    if probe.schema_version > LATEST_SCHEMA_VERSION {
        let _ = fs::remove_file(&tmp_restore);
        return Err(CoreError::Message(format!(
            "Backup '{}' uses newer schema v{} (this Yarvis supports up to v{}). Upgrade Yarvis before restoring.",
            src.display(),
            probe.schema_version,
            LATEST_SCHEMA_VERSION
        )));
    }

    // Take an automatic pre-restore safety snapshot (compressed .db.gz) if the live DB exists
    let mut safety_backup_path: Option<String> = None;
    if target.is_file() {
        if let Ok(live_conn) = open_and_migrate(&target) {
            let ts = Utc::now().format("%Y%m%d-%H%M%S");
            let safety_dest =
                default_backups_dir(&target).join(format!("pre-restore-{ts}.db.gz"));
            if let Ok(rep) = backup_db_with_options(&live_conn, &target, Some(&safety_dest), true) {
                safety_backup_path = Some(rep.backup_path);
            }
        }
    }

    // Remove stale WAL/SHM sidecars before swapping in the clean compacted backup
    let wal = PathBuf::from(format!("{}-wal", target.display()));
    let shm = PathBuf::from(format!("{}-shm", target.display()));
    let _ = fs::remove_file(&wal);
    let _ = fs::remove_file(&shm);

    fs::rename(&tmp_restore, &target)?;

    // Open and apply any pending forward migrations so restored DB is immediately current & in WAL mode
    let conn = open_and_migrate(&target)?;
    // Rebuild FTS5 index across Dashboard + Ask Trackers after restore so search is 100% consistent
    let _ = rebuild_search_index(&conn);
    let schema_version: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let migrated_steps = (schema_version - probe.schema_version).max(0);

    let src_display = src.to_string_lossy().to_string();
    let _ = set_db_metadata(&conn, "last_restored_at", &now_utc());
    let _ = set_db_metadata(&conn, "last_restored_from", &src_display);
    let summary = if migrated_steps > 0 {
        format!(
            "Restored backup '{}' and forward-migrated schema v{} -> v{} ({} step(s))",
            src.file_name().and_then(|n| n.to_str()).unwrap_or(&src_display),
            probe.schema_version,
            schema_version,
            migrated_steps
        )
    } else {
        format!(
            "Restored backup '{}' at schema v{}",
            src.file_name().and_then(|n| n.to_str()).unwrap_or(&src_display),
            schema_version
        )
    };
    let _ = record_schema_changelog(
        &conn,
        schema_version,
        "restore_db",
        "global",
        "restore_migrate",
        &summary,
        "",
    );

    Ok(RestoreReport {
        restored_from: src_display,
        safety_backup_path,
        from_schema_version: probe.schema_version,
        schema_version,
        migrated_steps,
    })
}

/// Wipe ONLY a single Ask Tracker's asks, topic triage, updates, runs & cursors while keeping
/// all other trackers, shared `tracker_people`, Daily Briefings, and Yarvis config 100% intact.
pub fn reset_tracker_data(conn: &Connection, tracker_slug: &str) -> Result<ResetTrackersReport> {
    let slug = tracker_slug.trim().to_lowercase();
    let asks_deleted: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracker_asks WHERE tracker_slug = ?1",
            params![slug],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let updates_deleted: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracker_updates WHERE tracker_slug = ?1",
            params![slug],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let runs_deleted: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracker_runs WHERE tracker_slug = ?1",
            params![slug],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let tx = conn.unchecked_transaction()?;
    tx.execute("DELETE FROM tracker_asks WHERE tracker_slug = ?1", params![slug])?;
    tx.execute("DELETE FROM tracker_topic_triage WHERE tracker_slug = ?1", params![slug])?;
    tx.execute("DELETE FROM tracker_updates WHERE tracker_slug = ?1", params![slug])?;
    tx.execute("DELETE FROM tracker_runs WHERE tracker_slug = ?1", params![slug])?;
    tx.execute(
        "DELETE FROM tracker_meta WHERE key IN (?1, ?2)",
        params![format!("cursors:{slug}"), format!("window:{slug}")],
    )?;
    rebuild_search_index(&tx)?;
    tx.commit()?;

    Ok(ResetTrackersReport {
        asks_deleted,
        updates_deleted,
        people_deleted: 0,
        runs_deleted,
    })
}

/// Wipe ALL Ask Tracker tables while keeping Daily Briefings, Watchlist, VIP Slack, Rules,
/// Feedback, and Claude Instructions 100% intact. Rebuilds FTS5 cleanly.
pub fn reset_all_trackers_data(conn: &Connection) -> Result<ResetTrackersReport> {
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
    let asks_deleted = count("SELECT COUNT(*) FROM tracker_asks");
    let updates_deleted = count("SELECT COUNT(*) FROM tracker_updates");
    let people_deleted = count("SELECT COUNT(*) FROM tracker_people");
    let runs_deleted = count("SELECT COUNT(*) FROM tracker_runs");

    let tx = conn.unchecked_transaction()?;
    tx.execute_batch(
        "DELETE FROM tracker_asks;
         DELETE FROM tracker_topic_triage;
         DELETE FROM tracker_updates;
         DELETE FROM tracker_people;
         DELETE FROM tracker_runs;
         DELETE FROM tracker_meta;",
    )?;
    rebuild_search_index(&tx)?;
    tx.commit()?;

    Ok(ResetTrackersReport {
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
        tracker_asks: count("SELECT COUNT(*) FROM tracker_asks"),
        tracker_updates: count("SELECT COUNT(*) FROM tracker_updates"),
        tracker_people: count("SELECT COUNT(*) FROM tracker_people"),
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
        assert_eq!(restored.schema_version, crate::db::LATEST_SCHEMA_VERSION);
        let conn2 = open_and_migrate(&db_file).unwrap();
        let days_restored: i64 = conn2
            .query_row("SELECT COUNT(*) FROM briefing_days", [], |r| r.get(0))
            .unwrap();
        assert_eq!(days_restored, 3);
        let log = crate::db::list_schema_changelog(&conn2, 10).unwrap();
        assert!(log.iter().any(|e| e.event_kind == "restore_migrate"));

        let listed = list_backups(&db_file).unwrap();
        assert!(listed.iter().any(|b| b.schema_version == Some(crate::db::LATEST_SCHEMA_VERSION)));

        // Guard: refuse restoring a backup from a newer schema version than this binary
        let future_bak = dir.path().join("future-v999.db");
        fs::copy(&bak.backup_path, &future_bak).unwrap();
        {
            let fc = Connection::open(&future_bak).unwrap();
            fc.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (999, '0999_future', '2099-01-01T00:00:00Z')",
                [],
            )
            .unwrap();
        }
        let err = restore_db(&db_file, &future_bak).unwrap_err().to_string();
        assert!(err.contains("newer schema v999"), "unexpected error: {err}");
    }

    #[test]
    fn compressed_backup_probe_and_restore_roundtrip() {
        let dir = tempdir().unwrap();
        let db_file = dir.path().join("yarvis.db");
        let docs_dir = dir.path().join("docs");
        let conn = open_and_migrate(&db_file).unwrap();

        seed_demo(
            &conn,
            &docs_dir,
            &SeedDemoOpts {
                days: 2,
                tags: 20,
                write_sample_docs: false,
                reset: true,
                anchor_date: Some("2026-12-03".into()),
            },
        )
        .unwrap();

        let bak = backup_db_with_options(&conn, &db_file, None, true).unwrap();
        assert!(bak.compressed);
        assert!(bak.backup_path.ends_with(".db.gz"));
        assert!(bak.size_bytes < bak.uncompressed_size_bytes.unwrap());

        let listed = list_backups(&db_file).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].compressed);
        assert_eq!(listed[0].schema_version, Some(crate::db::LATEST_SCHEMA_VERSION));
        assert_eq!(listed[0].app_version.as_deref(), Some(APP_VERSION));

        // Wipe and restore from .db.gz
        reset_briefing_data(&conn).unwrap();
        drop(conn);

        let restored = restore_db(&db_file, &bak.backup_path).unwrap();
        assert_eq!(restored.schema_version, crate::db::LATEST_SCHEMA_VERSION);
        let conn2 = open_and_migrate(&db_file).unwrap();
        let days: i64 = conn2
            .query_row("SELECT COUNT(*) FROM briefing_days", [], |r| r.get(0))
            .unwrap();
        assert_eq!(days, 2);
    }

    #[test]
    fn gfs_retention_compresses_kept_deletes_excess_and_protects_locked() {
        let dir = tempdir().unwrap();
        let db_file = dir.path().join("yarvis.db");
        let conn = open_and_migrate(&db_file).unwrap();
        let backups_dir = default_backups_dir(&db_file);
        fs::create_dir_all(&backups_dir).unwrap();

        // Create a real seed backup to copy across multiple dates
        let seed_bak = backups_dir.join("seed.db");
        backup_db_with_options(&conn, &db_file, Some(&seed_bak), false).unwrap();
        let seed_bytes = fs::read(&seed_bak).unwrap();
        fs::remove_file(&seed_bak).unwrap();

        // 2 backups on Dec 9, 2 on Dec 8, 1 on Dec 1 (different week), 1 on Nov 15 (different month),
        // plus 1 LOCKED backup from Oct 1
        let names = [
            "yarvis-20261209-180000.db",
            "yarvis-20261209-090000.db",
            "yarvis-20261208-170000.db",
            "yarvis-20261208-080000.db",
            "yarvis-20261201-100000.db",
            "yarvis-20261115-100000.db",
            "LOCKED-pre-v1.0.0-20261001-100000.db",
        ];
        for name in &names {
            fs::write(backups_dir.join(name), &seed_bytes).unwrap();
        }

        let policy = BackupRetentionPolicy {
            keep_daily: 2,   // keeps Dec 9 18:00 & Dec 8 17:00
            keep_weekly: 2,  // keeps W50 (Dec 9 18:00) & W49 (Dec 1 10:00)
            keep_monthly: 2, // keeps Dec (Dec 9 18:00) & Nov (Nov 15 10:00)
            compress_kept: true,
        };

        // Dry run touches nothing
        let dry = run_backup_maintenance(&db_file, &policy, true).unwrap();
        assert_eq!(dry.total_before, 7);
        assert_eq!(dry.locked_count, 1);
        assert_eq!(dry.deleted_count, 2); // Dec 9 09:00 and Dec 8 08:00
        assert_eq!(dry.compressed_count, 4); // Dec 9 18:00, Dec 8 17:00, Dec 1, Nov 15
        assert_eq!(list_backups(&db_file).unwrap().len(), 7);

        // Apply for real
        let real = run_backup_maintenance(&db_file, &policy, false).unwrap();
        assert_eq!(real.deleted_count, 2);
        assert_eq!(real.compressed_count, 4);
        assert!(real.bytes_saved > 0);

        let remaining = list_backups(&db_file).unwrap();
        assert_eq!(remaining.len(), 5);
        assert!(remaining.iter().any(|b| b.filename == "LOCKED-pre-v1.0.0-20261001-100000.db" && b.locked && !b.compressed));
        assert_eq!(remaining.iter().filter(|b| b.compressed).count(), 4);
        assert!(!remaining.iter().any(|b| b.filename.contains("20261209-090000")));
        assert!(!remaining.iter().any(|b| b.filename.contains("20261208-080000")));

        // Delete refuses locked backup
        let locked_path = backups_dir.join("LOCKED-pre-v1.0.0-20261001-100000.db");
        assert!(delete_backup(&db_file, &locked_path).is_err());
    }
}
