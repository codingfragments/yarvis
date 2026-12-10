use crate::Result;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static EVENT_SEQ: AtomicU64 = AtomicU64::new(1);
static SESSION_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityLogEvent {
    pub id: String,
    pub ts: String,
    pub session_id: String,
    /// `"mcp"` | `"calendar_sync"` | `"wal_watcher"` | `"cli"` | `"app"`
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    /// `"session_start"` | `"tool_call"` | `"resource_read"` | `"sync"` | `"db_change"` | `"maintenance"` | `"protocol"`
    pub kind: String,
    pub name: String,
    /// `"write"` | `"read"` | `"sync"` | `"system"` | `"protocol"`
    pub category: String,
    /// `"ok"` | `"error"`
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub args: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ActivityLogQuery {
    pub source: Option<String>,
    pub category: Option<String>,
    pub status: Option<String>,
    pub session_id: Option<String>,
    pub search: Option<String>,
    #[serde(default)]
    pub hide_protocol: bool,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityLogSession {
    pub session_id: String,
    pub source: String,
    pub client: Option<String>,
    pub started_at: String,
    pub last_event_at: String,
    pub event_count: usize,
    pub write_count: usize,
    pub read_count: usize,
    pub error_count: usize,
    pub total_duration_ms: u64,
    pub events: Vec<ActivityLogEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityLogStats {
    pub log_path: String,
    pub exists: bool,
    pub size_bytes: u64,
    pub total_entries: usize,
    pub total_sessions: usize,
    pub error_entries: usize,
    pub oldest_ts: Option<String>,
    pub newest_ts: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityLogResponse {
    pub stats: ActivityLogStats,
    pub matched_entries: usize,
    pub entries: Vec<ActivityLogEvent>,
    pub sessions: Vec<ActivityLogSession>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PruneLogOptions {
    pub older_than_days: Option<u32>,
    pub keep_last_entries: Option<usize>,
    #[serde(default)]
    pub clear_all: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneLogReport {
    pub log_path: String,
    pub entries_before: usize,
    pub entries_after: usize,
    pub entries_removed: usize,
    pub bytes_before: u64,
    pub bytes_after: u64,
}

pub fn now_utc_millis() -> String {
    Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

pub fn new_session_id(prefix: &str) -> String {
    let seq = SESSION_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let ts = Utc::now().format("%Y%m%dT%H%M%SZ");
    format!("{prefix}-{ts}-p{pid}-{seq}")
}

pub fn new_event_id() -> String {
    let seq = EVENT_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let ms = Utc::now().timestamp_millis();
    format!("evt-{ms}-{pid}-{seq}")
}

pub fn default_activity_log_path_for_db<P: AsRef<Path>>(db_path: P) -> PathBuf {
    db_path
        .as_ref()
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("logs")
        .join("update-log.jsonl")
}

pub fn default_activity_log_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".yarvis")
        .join("logs")
        .join("update-log.jsonl")
}

/// Check `~/.yarvis/settings.json` for `update_log_enabled` (defaults to `true`).
pub fn is_activity_log_enabled_in_settings() -> bool {
    if let Ok(v) = std::env::var("YARVIS_UPDATE_LOG") {
        let lower = v.trim().to_ascii_lowercase();
        if lower == "0" || lower == "false" || lower == "off" {
            return false;
        }
        if lower == "1" || lower == "true" || lower == "on" {
            return true;
        }
    }
    let Some(home) = dirs::home_dir() else {
        return true;
    };
    let settings_file = home.join(".yarvis").join("settings.json");
    let Ok(raw) = fs::read_to_string(settings_file) else {
        return true;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return true;
    };
    val.get("update_log_enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true)
}

/// Truncate long string values and large arrays so debug log entries stay compact & readable.
pub fn sanitize_json_value(val: &Value, max_str_len: usize, max_array_len: usize) -> Value {
    sanitize_inner(val, max_str_len, max_array_len, 0)
}

fn sanitize_inner(val: &Value, max_str_len: usize, max_array_len: usize, depth: usize) -> Value {
    if depth >= 6 {
        return Value::String("… [max depth]".into());
    }
    match val {
        Value::String(s) => {
            let char_count = s.chars().count();
            if char_count <= max_str_len {
                Value::String(s.clone())
            } else {
                let prefix: String = s.chars().take(max_str_len).collect();
                let omitted = char_count - max_str_len;
                Value::String(format!("{prefix}… [+{omitted} chars]"))
            }
        }
        Value::Array(arr) => {
            let mut out: Vec<Value> = arr
                .iter()
                .take(max_array_len)
                .map(|v| sanitize_inner(v, max_str_len, max_array_len, depth + 1))
                .collect();
            if arr.len() > max_array_len {
                out.push(Value::String(format!(
                    "[+{} more items]",
                    arr.len() - max_array_len
                )));
            }
            Value::Array(out)
        }
        Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (k, v) in map {
                out.insert(
                    k.clone(),
                    sanitize_inner(v, max_str_len, max_array_len, depth + 1),
                );
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Append a single JSON line atomically (`O_APPEND`) to `log_path`.
pub fn append_event<P: AsRef<Path>>(log_path: P, event: &ActivityLogEvent) -> Result<()> {
    let path = log_path.as_ref();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut line = serde_json::to_string(event)?;
    line.push('\n');
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(line.as_bytes())?;
    Ok(())
}

/// Append an event to `<db_dir>/logs/update-log.jsonl` if `update_log_enabled` is true.
/// Logging errors are swallowed so observability never breaks app/MCP operation.
pub fn record_event_for_db<P: AsRef<Path>>(db_path: P, event: &ActivityLogEvent) {
    if !is_activity_log_enabled_in_settings() {
        return;
    }
    let log_path = default_activity_log_path_for_db(db_path);
    let _ = append_event(&log_path, event);
}

fn read_all_events(log_path: &Path) -> Result<(Vec<ActivityLogEvent>, u64, bool)> {
    if !log_path.is_file() {
        return Ok((Vec::new(), 0, false));
    }
    let size_bytes = fs::metadata(log_path).map(|m| m.len()).unwrap_or(0);
    let file = File::open(log_path)?;
    let reader = BufReader::new(file);
    let mut events = Vec::new();
    for line in reader.lines() {
        let Ok(line) = line else {
            continue;
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(evt) = serde_json::from_str::<ActivityLogEvent>(trimmed) {
            events.push(evt);
        }
    }
    Ok((events, size_bytes, true))
}

fn matches_filter(evt: &ActivityLogEvent, q: &ActivityLogQuery, search_lower: Option<&str>) -> bool {
    if q.hide_protocol && evt.category == "protocol" {
        return false;
    }
    if let Some(ref src) = q.source {
        let s = src.trim();
        if !s.is_empty() && s != "all" && evt.source != s {
            return false;
        }
    }
    if let Some(ref cat) = q.category {
        let c = cat.trim();
        if !c.is_empty() && c != "all" && evt.category != c {
            return false;
        }
    }
    if let Some(ref st) = q.status {
        let s = st.trim();
        if !s.is_empty() && s != "all" && evt.status != s {
            return false;
        }
    }
    if let Some(ref sid) = q.session_id {
        let s = sid.trim();
        if !s.is_empty() && evt.session_id != s {
            return false;
        }
    }
    if let Some(needle) = search_lower {
        let in_name = evt.name.to_ascii_lowercase().contains(needle);
        let in_session = evt.session_id.to_ascii_lowercase().contains(needle);
        let in_source = evt.source.to_ascii_lowercase().contains(needle);
        let in_client = evt
            .client
            .as_deref()
            .map(|c| c.to_ascii_lowercase().contains(needle))
            .unwrap_or(false);
        let in_summary = evt
            .summary
            .as_deref()
            .map(|s| s.to_ascii_lowercase().contains(needle))
            .unwrap_or(false);
        let in_error = evt
            .error
            .as_deref()
            .map(|e| e.to_ascii_lowercase().contains(needle))
            .unwrap_or(false);
        let in_args = evt
            .args
            .as_ref()
            .map(|a| a.to_string().to_ascii_lowercase().contains(needle))
            .unwrap_or(false);
        if !(in_name || in_session || in_source || in_client || in_summary || in_error || in_args) {
            return false;
        }
    }
    true
}

/// Query JSONL activity log with filters, returning flat entries (newest first) AND grouped sessions.
pub fn query_activity_log<P: AsRef<Path>>(
    log_path: P,
    query: &ActivityLogQuery,
) -> Result<ActivityLogResponse> {
    let path = log_path.as_ref();
    let (all_events, size_bytes, exists) = read_all_events(path)?;

    let mut session_ids: HashSet<&str> = HashSet::new();
    let mut error_entries = 0usize;
    for e in &all_events {
        session_ids.insert(&e.session_id);
        if e.status == "error" {
            error_entries += 1;
        }
    }

    let stats = ActivityLogStats {
        log_path: path.to_string_lossy().to_string(),
        exists,
        size_bytes,
        total_entries: all_events.len(),
        total_sessions: session_ids.len(),
        error_entries,
        oldest_ts: all_events.first().map(|e| e.ts.clone()),
        newest_ts: all_events.last().map(|e| e.ts.clone()),
    };

    let search_lower = query
        .search
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_lowercase());

    let limit = query.limit.unwrap_or(300).clamp(1, 2000);

    // Collect matching events in reverse (newest first) up to limit
    let mut matched_all: Vec<ActivityLogEvent> = all_events
        .into_iter()
        .filter(|e| matches_filter(e, query, search_lower.as_deref()))
        .collect();
    let matched_entries = matched_all.len();

    // Keep the most recent `limit` matching events
    if matched_all.len() > limit {
        let start = matched_all.len() - limit;
        matched_all = matched_all.split_off(start);
    }

    // Group into sessions preserving chronological order inside each session
    let mut session_map: BTreeMap<String, Vec<ActivityLogEvent>> = BTreeMap::new();
    for evt in &matched_all {
        session_map
            .entry(evt.session_id.clone())
            .or_default()
            .push(evt.clone());
    }

    let mut sessions: Vec<ActivityLogSession> = session_map
        .into_iter()
        .map(|(session_id, evts)| {
            let source = evts
                .first()
                .map(|e| e.source.clone())
                .unwrap_or_else(|| "unknown".into());
            let client = evts.iter().find_map(|e| e.client.clone());
            let started_at = evts.first().map(|e| e.ts.clone()).unwrap_or_default();
            let last_event_at = evts.last().map(|e| e.ts.clone()).unwrap_or_default();
            let write_count = evts.iter().filter(|e| e.category == "write").count();
            let read_count = evts.iter().filter(|e| e.category == "read").count();
            let error_count = evts.iter().filter(|e| e.status == "error").count();
            let total_duration_ms = evts.iter().filter_map(|e| e.duration_ms).sum();
            let event_count = evts.len();
            ActivityLogSession {
                session_id,
                source,
                client,
                started_at,
                last_event_at,
                event_count,
                write_count,
                read_count,
                error_count,
                total_duration_ms,
                events: evts,
            }
        })
        .collect();
    // Sort sessions newest activity first
    sessions.sort_by(|a, b| {
        b.last_event_at
            .cmp(&a.last_event_at)
            .then_with(|| b.session_id.cmp(&a.session_id))
    });

    // Return flat entries newest first
    matched_all.reverse();

    Ok(ActivityLogResponse {
        stats,
        matched_entries,
        entries: matched_all,
        sessions,
    })
}

/// Prune the JSONL update log by age, entry cap, or full clear. Writes atomically via temp file + rename.
pub fn prune_activity_log<P: AsRef<Path>>(
    log_path: P,
    opts: &PruneLogOptions,
) -> Result<PruneLogReport> {
    let path = log_path.as_ref();
    let (all_events, bytes_before, exists) = read_all_events(path)?;
    let entries_before = all_events.len();

    if !exists {
        return Ok(PruneLogReport {
            log_path: path.to_string_lossy().to_string(),
            entries_before: 0,
            entries_after: 0,
            entries_removed: 0,
            bytes_before: 0,
            bytes_after: 0,
        });
    }

    let mut kept: Vec<ActivityLogEvent> = if opts.clear_all {
        Vec::new()
    } else {
        let mut filtered = all_events;
        if let Some(days) = opts.older_than_days {
            let cutoff = Utc::now() - Duration::days(days as i64);
            filtered.retain(|e| {
                DateTime::parse_from_rfc3339(&e.ts)
                    .map(|dt| dt.with_timezone(&Utc) >= cutoff)
                    .unwrap_or(true)
            });
        }
        if let Some(keep_n) = opts.keep_last_entries {
            if filtered.len() > keep_n {
                let start = filtered.len() - keep_n;
                filtered = filtered.split_off(start);
            }
        }
        filtered
    };

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = PathBuf::from(format!("{}.prune.tmp", path.display()));
    {
        let mut writer = BufWriter::new(File::create(&tmp)?);
        for evt in &kept {
            let line = serde_json::to_string(evt)?;
            writeln!(writer, "{line}")?;
        }
        writer.flush()?;
    }
    fs::rename(&tmp, path)?;

    let bytes_after = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let entries_after = kept.len();
    kept.clear();

    Ok(PruneLogReport {
        log_path: path.to_string_lossy().to_string(),
        entries_before,
        entries_after,
        entries_removed: entries_before.saturating_sub(entries_after),
        bytes_before,
        bytes_after,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::tempdir;

    fn sample_event(
        session_id: &str,
        ts: &str,
        source: &str,
        name: &str,
        category: &str,
        status: &str,
    ) -> ActivityLogEvent {
        ActivityLogEvent {
            id: new_event_id(),
            ts: ts.into(),
            session_id: session_id.into(),
            source: source.into(),
            client: Some("claude-code".into()),
            kind: "tool_call".into(),
            name: name.into(),
            category: category.into(),
            status: status.into(),
            duration_ms: Some(12),
            summary: Some(format!("{name} done")),
            args: Some(json!({"date": "2026-12-10"})),
            error: if status == "error" {
                Some("boom".into())
            } else {
                None
            },
        }
    }

    #[test]
    fn append_query_group_and_filter_jsonl() {
        let dir = tempdir().unwrap();
        let log_path = dir.path().join("logs/update-log.jsonl");

        append_event(
            &log_path,
            &sample_event("mcp-1", "2026-12-09T09:00:00.000Z", "mcp", "initialize", "protocol", "ok"),
        )
        .unwrap();
        append_event(
            &log_path,
            &sample_event("mcp-1", "2026-12-09T09:00:01.000Z", "mcp", "upsert_calendar_event", "write", "ok"),
        )
        .unwrap();
        append_event(
            &log_path,
            &sample_event("mcp-1", "2026-12-09T09:00:02.000Z", "mcp", "upsert_email_item", "write", "error"),
        )
        .unwrap();
        append_event(
            &log_path,
            &sample_event("app-1", "2026-12-09T09:15:00.000Z", "calendar_sync", "sync_calendar_gws", "sync", "ok"),
        )
        .unwrap();

        let all = query_activity_log(
            &log_path,
            &ActivityLogQuery {
                hide_protocol: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(all.stats.total_entries, 4);
        assert_eq!(all.stats.total_sessions, 2);
        assert_eq!(all.stats.error_entries, 1);
        assert_eq!(all.matched_entries, 3);
        assert_eq!(all.sessions.len(), 2);
        assert_eq!(all.sessions[0].session_id, "app-1");
        assert_eq!(all.sessions[1].session_id, "mcp-1");
        assert_eq!(all.sessions[1].write_count, 2);
        assert_eq!(all.sessions[1].error_count, 1);

        let errors = query_activity_log(
            &log_path,
            &ActivityLogQuery {
                status: Some("error".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(errors.matched_entries, 1);
        assert_eq!(errors.entries[0].name, "upsert_email_item");
    }

    #[test]
    fn sanitize_truncates_large_strings_and_arrays() {
        let big = "a".repeat(500);
        let arr: Vec<Value> = (0..30).map(|i| json!(i)).collect();
        let cleaned = sanitize_json_value(&json!({"md": big, "items": arr}), 50, 5);
        let md = cleaned["md"].as_str().unwrap();
        assert!(md.contains("[+450 chars]"));
        assert_eq!(cleaned["items"].as_array().unwrap().len(), 6);
    }

    #[test]
    fn prune_by_keep_last_and_age_and_clear() {
        let dir = tempdir().unwrap();
        let log_path = dir.path().join("update-log.jsonl");
        let old_ts = (Utc::now() - Duration::days(30)).to_rfc3339();
        let fresh_ts = now_utc_millis();

        append_event(&log_path, &sample_event("s-old", &old_ts, "mcp", "old_call", "read", "ok")).unwrap();
        append_event(&log_path, &sample_event("s-new", &fresh_ts, "mcp", "new_1", "write", "ok")).unwrap();
        append_event(&log_path, &sample_event("s-new", &fresh_ts, "mcp", "new_2", "write", "ok")).unwrap();

        let rep_age = prune_activity_log(
            &log_path,
            &PruneLogOptions {
                older_than_days: Some(7),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(rep_age.entries_removed, 1);
        assert_eq!(rep_age.entries_after, 2);

        let rep_cap = prune_activity_log(
            &log_path,
            &PruneLogOptions {
                keep_last_entries: Some(1),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(rep_cap.entries_removed, 1);
        assert_eq!(rep_cap.entries_after, 1);

        let rep_clear = prune_activity_log(
            &log_path,
            &PruneLogOptions {
                clear_all: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(rep_clear.entries_after, 0);
    }
}
