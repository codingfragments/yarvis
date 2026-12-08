use crate::db::expand_tilde;
use crate::search::rebuild_search_index;
use crate::time::now_utc;
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::Path;

pub const DEFAULT_TRACKER_SLUG: &str = "oli";
pub const VALID_TRACKER_STATES: &[&str] = &["open", "in_progress", "answered", "passed", "fyi"];
pub const VALID_TRACKER_GROUPS: &[&str] = &["corpdev", "product", "eng", "sales", "other"];
pub const VALID_TRACKER_PEOPLE_GROUPS: &[&str] = &["corpdev", "product", "eng", "sales", "other", "exec"];
pub const VALID_TRACKER_TRIAGE_STATES: &[&str] = &["snooze", "mute", "answered"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AskTrackerRecord {
    pub slug: String,
    pub display_name: String,
    pub person_name: String,
    pub role_label: String,
    pub email: String,
    pub slack_user_id: String,
    pub aliases: Vec<String>,
    pub exclude_names: Vec<String>,
    pub accent_color: String,
    pub show_on_home: bool,
    pub sort_order: i64,
    pub active: bool,
    pub updated_at: String,
    pub ask_count: i64,
    pub open_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertAskTrackerInput {
    pub slug: String,
    pub display_name: String,
    pub person_name: String,
    #[serde(default)]
    pub role_label: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub slack_user_id: Option<String>,
    #[serde(default)]
    pub aliases: Option<Vec<String>>,
    #[serde(default)]
    pub exclude_names: Option<Vec<String>>,
    #[serde(default)]
    pub accent_color: Option<String>,
    #[serde(default)]
    pub show_on_home: Option<bool>,
    #[serde(default)]
    pub sort_order: Option<i64>,
    #[serde(default)]
    pub active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerResponseItem {
    pub who: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerAskRecord {
    pub seq_id: i64,
    #[serde(default = "default_tracker_slug")]
    pub tracker_slug: String,
    pub id: String,
    pub source: String,
    pub source_id: String,
    pub url: Option<String>,
    pub also: Option<Value>,
    pub subject: String,
    pub topic: String,
    pub theme: String,
    pub company: Option<String>,
    pub ask_date: String,
    pub ask_type: String,
    pub summary: String,
    pub quote: String,
    pub to: Vec<String>,
    pub owner: String,
    pub owner_title: Option<String>,
    pub owner_group: String,
    pub state: String,
    pub interest: String,
    pub reaction: Option<String>,
    pub next_step: Option<String>,
    pub first_seen: String,
    pub last_activity: String,
    pub last_changed: String,
    pub principal_seen_at: Option<String>,
    pub first_response_days: Option<i64>,
    pub responses: Vec<TrackerResponseItem>,
    pub followups: Vec<String>,
    pub followup_notes: Vec<String>,
    pub aliases: Vec<String>,
    pub history: Vec<Value>,
    pub thread: Option<Value>,
    // User-owned triage
    pub triage_state: Option<String>,
    pub triage_snooze_until: Option<String>,
    pub triage_pinned: bool,
    pub triage_note: String,
    pub triage_note_seen_at: Option<String>,
    pub triage_updated_at: Option<String>,
    pub updated_at: String,
}

fn default_tracker_slug() -> String {
    DEFAULT_TRACKER_SLUG.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerTopicTriageRecord {
    #[serde(default = "default_tracker_slug")]
    pub tracker_slug: String,
    pub topic: String,
    #[serde(default)]
    pub pinned: bool,
    pub muted: bool,
    pub note: String,
    pub note_seen_at: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerUpdateRecord {
    pub id: i64,
    #[serde(default = "default_tracker_slug")]
    pub tracker_slug: String,
    pub dedup_key: String,
    pub topic: String,
    pub company: Option<String>,
    pub update_date: String,
    pub who: String,
    pub owner_group: String,
    pub summary: String,
    pub url: Option<String>,
    pub source: String,
    pub meeting: Option<String>,
    pub first_seen: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerPersonRecord {
    pub name: String,
    pub owner_group: String,
    pub title: Option<String>,
    pub basis: Option<String>,
    #[serde(default)]
    pub notes: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerRunRecord {
    pub id: i64,
    #[serde(default = "default_tracker_slug")]
    pub tracker_slug: String,
    pub run_at: String,
    pub kind: String,
    pub added: i64,
    pub changed: i64,
    pub updates_added: i64,
    pub problems: Vec<String>,
    pub cursors: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerDashboardState {
    pub tracker_slug: Option<String>,
    pub trackers: Vec<AskTrackerRecord>,
    pub asks: Vec<TrackerAskRecord>,
    pub topic_triage: Vec<TrackerTopicTriageRecord>,
    pub updates: Vec<TrackerUpdateRecord>,
    pub people: Vec<TrackerPersonRecord>,
    pub runs: Vec<TrackerRunRecord>,
    pub cursors: HashMap<String, String>,
    pub window: Value,
    pub unknown_people: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerImportReport {
    pub tracker_slug: String,
    pub source_dir: String,
    pub asks_imported: usize,
    pub updates_imported: usize,
    pub people_imported: usize,
    pub runs_imported: usize,
    pub triage_imported: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerExportBundle {
    pub version: u32,
    #[serde(default)]
    pub schema_version: i64,
    #[serde(default)]
    pub domain_version: String,
    #[serde(default)]
    pub app_version: String,
    #[serde(default = "default_tracker_slug")]
    pub tracker_slug: String,
    pub exported_at: String,
    pub asks: Vec<TrackerAskRecord>,
    pub topic_triage: Vec<TrackerTopicTriageRecord>,
    pub updates: Vec<TrackerUpdateRecord>,
    pub people: Vec<TrackerPersonRecord>,
    pub runs: Vec<TrackerRunRecord>,
    pub cursors: HashMap<String, String>,
    pub window: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerExportReport {
    pub tracker_slug: String,
    pub export_path: String,
    pub asks_count: usize,
    pub updates_count: usize,
    pub people_count: usize,
    pub runs_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerStatusReport {
    pub tracker_slug: String,
    pub total_asks: i64,
    pub by_state: BTreeMap<String, i64>,
    pub total_updates: i64,
    pub total_people: i64,
    pub unknown_people_count: usize,
    pub unseen_notes_count: usize,
    pub cursors: HashMap<String, String>,
    pub last_run: Option<TrackerRunRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliRecheckLiveAsk {
    pub id: String,
    pub source: String,
    pub source_id: String,
    pub subject: String,
    pub topic: String,
    pub company: Option<String>,
    pub ask_date: String,
    pub state: String,
    pub owner: String,
    pub owner_group: String,
    pub last_activity: String,
    pub responses: Vec<(String, String)>,
    pub followups: Vec<String>,
    pub triage_state: Option<String>,
    pub triage_pinned: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerUnseenNote {
    pub key: String, // ask id OR "topic:<name>"
    pub note: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerRecheckReport {
    pub tracker_slug: String,
    pub identity: AskTrackerRecord,
    pub cursors: HashMap<String, String>,
    pub window: Value,
    pub live: Vec<OliRecheckLiveAsk>,
    pub unseen_notes: Vec<TrackerUnseenNote>,
    pub known_ids: Vec<String>,
    pub existing_topics: Vec<String>,
    pub unknown_people: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetTrackerAskTriageInput {
    #[serde(default)]
    pub tracker_slug: Option<String>,
    pub id: String,
    #[serde(default)]
    pub triage_state: Option<Option<String>>,
    #[serde(default)]
    pub triage_snooze_until: Option<Option<String>>,
    #[serde(default)]
    pub triage_pinned: Option<bool>,
    #[serde(default)]
    pub triage_note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetTrackerTopicTriageInput {
    #[serde(default)]
    pub tracker_slug: Option<String>,
    pub topic: String,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub muted: Option<bool>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetTrackerPeopleReport {
    pub saved: usize,
    pub asks_backfilled: usize,
}

#[derive(Debug, Clone, Default)]
pub struct ListTrackerAsksFilter {
    pub tracker_slug: String,
    pub include_closed: bool,
    pub only_missing_fields: bool,
    pub ids: Vec<String>,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerPersonInput {
    pub name: String,
    pub group: String,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub basis: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrackerMergeReport {
    pub tracker_slug: String,
    pub kind: String,
    pub added: usize,
    pub changed: usize,
    pub updates_added: usize,
    pub notes_marked_seen: usize,
    pub woken: usize,
    pub problems: Vec<String>,
    pub cursors: HashMap<String, String>,
}

// ── Tracker Slug & Registry CRUD ────────────────────────────────────────────

pub fn normalize_tracker_slug(raw: &str) -> Result<String> {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if (ch == '-' || ch == '_' || ch == ' ') && !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() || out == "all" {
        return Err(CoreError::Message(format!(
            "Invalid tracker slug '{raw}': use a non-empty alphanumeric slug (not 'all')"
        )));
    }
    Ok(out)
}

fn resolve_tracker_slug_opt(raw: Option<&str>) -> Result<String> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) => normalize_tracker_slug(s),
        None => Ok(DEFAULT_TRACKER_SLUG.to_string()),
    }
}

fn row_to_tracker(r: &rusqlite::Row<'_>) -> rusqlite::Result<AskTrackerRecord> {
    let aliases_raw: String = r.get(6)?;
    let excludes_raw: String = r.get(7)?;
    Ok(AskTrackerRecord {
        slug: r.get(0)?,
        display_name: r.get(1)?,
        person_name: r.get(2)?,
        role_label: r.get(3)?,
        email: r.get(4)?,
        slack_user_id: r.get(5)?,
        aliases: serde_json::from_str(&aliases_raw).unwrap_or_default(),
        exclude_names: serde_json::from_str(&excludes_raw).unwrap_or_default(),
        accent_color: r.get(8)?,
        show_on_home: r.get::<_, i64>(9)? != 0,
        sort_order: r.get(10)?,
        active: r.get::<_, i64>(11)? != 0,
        updated_at: r.get(12)?,
        ask_count: r.get(13)?,
        open_count: r.get(14)?,
    })
}

const TRACKER_SELECT: &str = "
    SELECT
        t.slug, t.display_name, t.person_name, t.role_label, t.email, t.slack_user_id,
        t.aliases_json, t.exclude_names_json, t.accent_color, t.show_on_home,
        t.sort_order, t.active, t.updated_at,
        (SELECT COUNT(*) FROM tracker_asks a WHERE a.tracker_slug = t.slug),
        (SELECT COUNT(*) FROM tracker_asks a WHERE a.tracker_slug = t.slug AND a.state IN ('open', 'in_progress'))
    FROM ask_trackers t
";

pub fn list_ask_trackers(conn: &Connection, active_only: bool) -> Result<Vec<AskTrackerRecord>> {
    let sql = if active_only {
        format!("{TRACKER_SELECT} WHERE t.active = 1 ORDER BY t.sort_order ASC, t.slug ASC")
    } else {
        format!("{TRACKER_SELECT} ORDER BY t.sort_order ASC, t.slug ASC")
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map([], row_to_tracker)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get_ask_tracker(conn: &Connection, slug: &str) -> Result<Option<AskTrackerRecord>> {
    let norm = normalize_tracker_slug(slug)?;
    let sql = format!("{TRACKER_SELECT} WHERE t.slug = ?1");
    conn.query_row(&sql, params![norm], row_to_tracker)
        .optional()
        .map_err(Into::into)
}

pub fn upsert_ask_tracker(
    conn: &Connection,
    input: &UpsertAskTrackerInput,
) -> Result<AskTrackerRecord> {
    let slug = normalize_tracker_slug(&input.slug)?;
    let display_name = input.display_name.trim();
    if display_name.is_empty() {
        return Err(CoreError::Message("display_name cannot be empty".into()));
    }
    let person_name = input.person_name.trim();
    if person_name.is_empty() {
        return Err(CoreError::Message("person_name cannot be empty".into()));
    }

    let existing = get_ask_tracker(conn, &slug)?;
    let role_label = input
        .role_label
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| existing.as_ref().map(|e| e.role_label.clone()).unwrap_or_default());
    let email = input
        .email
        .as_deref()
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_else(|| existing.as_ref().map(|e| e.email.clone()).unwrap_or_default());
    let slack_user_id = input
        .slack_user_id
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or_else(|| {
            existing
                .as_ref()
                .map(|e| e.slack_user_id.clone())
                .unwrap_or_default()
        });
    let aliases = input
        .aliases
        .clone()
        .unwrap_or_else(|| existing.as_ref().map(|e| e.aliases.clone()).unwrap_or_default());
    let exclude_names = input.exclude_names.clone().unwrap_or_else(|| {
        existing
            .as_ref()
            .map(|e| e.exclude_names.clone())
            .unwrap_or_default()
    });
    let accent_color = input
        .accent_color
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            existing
                .as_ref()
                .map(|e| e.accent_color.clone())
                .unwrap_or_else(|| "#8aadf4".into())
        });
    let show_on_home = input
        .show_on_home
        .unwrap_or_else(|| existing.as_ref().map(|e| e.show_on_home).unwrap_or(true));
    let active = input
        .active
        .unwrap_or_else(|| existing.as_ref().map(|e| e.active).unwrap_or(true));
    let sort_order = match input.sort_order {
        Some(o) => o,
        None => existing.as_ref().map(|e| e.sort_order).unwrap_or_else(|| {
            conn.query_row(
                "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM ask_trackers",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0)
        }),
    };

    let now = now_utc();
    conn.execute(
        "INSERT INTO ask_trackers
            (slug, display_name, person_name, role_label, email, slack_user_id, aliases_json, exclude_names_json, accent_color, show_on_home, sort_order, active, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)
         ON CONFLICT(slug) DO UPDATE SET
            display_name = excluded.display_name,
            person_name = excluded.person_name,
            role_label = excluded.role_label,
            email = excluded.email,
            slack_user_id = excluded.slack_user_id,
            aliases_json = excluded.aliases_json,
            exclude_names_json = excluded.exclude_names_json,
            accent_color = excluded.accent_color,
            show_on_home = excluded.show_on_home,
            sort_order = excluded.sort_order,
            active = excluded.active,
            updated_at = excluded.updated_at",
        params![
            slug,
            display_name,
            person_name,
            role_label,
            email,
            slack_user_id,
            serde_json::to_string(&aliases)?,
            serde_json::to_string(&exclude_names)?,
            accent_color,
            if show_on_home { 1 } else { 0 },
            sort_order,
            if active { 1 } else { 0 },
            now
        ],
    )?;

    get_ask_tracker(conn, &slug)?
        .ok_or_else(|| CoreError::Message(format!("ask_tracker '{slug}' missing after upsert")))
}

/// Update email and/or slack_user_id on an existing tracker (used by skills to auto-cache resolved IDs).
pub fn update_ask_tracker_identity(
    conn: &Connection,
    slug: &str,
    email: Option<&str>,
    slack_user_id: Option<&str>,
) -> Result<AskTrackerRecord> {
    let existing = get_ask_tracker(conn, slug)?
        .ok_or_else(|| CoreError::Message(format!("Tracker '{slug}' not found")))?;
    let next_email = email
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .unwrap_or(existing.email);
    let next_slack = slack_user_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(existing.slack_user_id);
    conn.execute(
        "UPDATE ask_trackers SET email = ?1, slack_user_id = ?2, updated_at = ?3 WHERE slug = ?4",
        params![next_email, next_slack, now_utc(), existing.slug],
    )?;
    get_ask_tracker(conn, &existing.slug)?
        .ok_or_else(|| CoreError::Message(format!("Tracker '{}' not found", existing.slug)))
}

pub fn delete_ask_tracker(conn: &Connection, slug: &str) -> Result<bool> {
    let norm = normalize_tracker_slug(slug)?;
    let ask_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracker_asks WHERE tracker_slug = ?1",
            params![norm],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if ask_count > 0 {
        return Err(CoreError::Message(format!(
            "Tracker '{norm}' still has {ask_count} ask(s). Reset its data first before deleting."
        )));
    }
    let deleted = conn.execute("DELETE FROM ask_trackers WHERE slug = ?1", params![norm])?;
    Ok(deleted > 0)
}

// ── Shared Parsing Helpers ──────────────────────────────────────────────────

fn str_field(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

fn str_field_any(v: &Value, keys: &[&str]) -> String {
    for k in keys {
        if let Some(s) = v.get(*k).and_then(Value::as_str).map(str::trim) {
            if !s.is_empty() {
                return s.to_string();
            }
        }
    }
    String::new()
}

fn opt_str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn opt_str_field_any(v: &Value, keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Some(s) = v
            .get(*k)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(s.to_string());
        }
    }
    None
}

fn get_any<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a Value> {
    for k in keys {
        if let Some(val) = v.get(*k) {
            if !val.is_null() {
                return Some(val);
            }
        }
    }
    None
}

/// Derive a UTC `YYYY-MM-DD` date from a Slack ID (`s:C123:1765123456.789` / `s:C123:1765123456789` / `p1765123456...`)
/// when the caller omitted `ask_date`.
fn derive_slack_date_from_id(id: &str, source_id: &str) -> Option<String> {
    for candidate in [source_id, id] {
        for part in candidate.split([':', '/', '_', '-', 'p', 'P']) {
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 10 {
                if let Ok(secs) = digits[..10].parse::<i64>() {
                    if (1_500_000_000..=2_200_000_000).contains(&secs) {
                        if let Some(dt) = chrono::DateTime::<chrono::Utc>::from_timestamp(secs, 0) {
                            return Some(dt.format("%Y-%m-%d").to_string());
                        }
                    }
                }
            }
        }
    }
    None
}

/// Auto-derive a canonical source permalink when the caller omits `source_link` / `url`:
/// - Slack (`s:<chan>:<ts>`): `https://dd.enterprise.slack.com/archives/<chan>/p<ts_nodot>`
/// - Gmail (`g:<thread_id>#...`): `https://mail.google.com/mail/u/0/#all/<thread_id>`
/// - Granola (`m:<meeting_id>#...`): `https://notes.granola.ai/d/<meeting_id>`
fn derive_source_link(source: &str, id: &str, source_id: &str) -> Option<String> {
    let src = source.trim().to_lowercase();
    if src == "slack" || id.starts_with("s:") {
        let raw = id.strip_prefix("s:").unwrap_or(source_id);
        let mut parts = raw.split(':');
        let chan = parts.next().map(str::trim).unwrap_or("");
        let ts_raw = parts.next().map(str::trim).unwrap_or("");
        let chan_ok = chan.len() >= 8
            && matches!(chan.chars().next(), Some('C' | 'G' | 'D'))
            && chan.chars().all(|c| c.is_ascii_alphanumeric());
        let ts_clean: String = ts_raw.chars().filter(|c| c.is_ascii_digit()).collect();
        if chan_ok && ts_clean.len() >= 10 {
            let p_val = if ts_clean.len() == 10 {
                format!("{ts_clean}000000")
            } else {
                ts_clean
            };
            return Some(format!(
                "https://dd.enterprise.slack.com/archives/{chan}/p{p_val}"
            ));
        }
    } else if src == "gmail" || id.starts_with("g:") {
        let raw = id
            .strip_prefix("g:")
            .unwrap_or(source_id)
            .split('#')
            .next()
            .map(str::trim)
            .unwrap_or("");
        if raw.len() >= 10 && raw.chars().all(|c| c.is_ascii_hexdigit()) {
            return Some(format!("https://mail.google.com/mail/u/0/#all/{raw}"));
        }
    } else if src == "granola" || id.starts_with("m:") {
        let raw = id
            .strip_prefix("m:")
            .unwrap_or(source_id)
            .split('#')
            .next()
            .map(str::trim)
            .unwrap_or("");
        if !raw.is_empty() && !raw.contains(' ') {
            return Some(format!("https://notes.granola.ai/d/{raw}"));
        }
    }
    None
}

fn lookup_person_group_and_title(conn: &Connection, owner: &str) -> Option<(String, Option<String>)> {
    let trimmed = owner.trim();
    if trimmed.is_empty() {
        return None;
    }
    conn.query_row(
        "SELECT owner_group, title FROM tracker_people WHERE LOWER(name) = LOWER(?1) LIMIT 1",
        params![trimmed],
        |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?)),
    )
    .optional()
    .ok()
    .flatten()
}

fn normalize_state(raw: &str) -> String {
    let l = raw.trim().to_lowercase();
    if VALID_TRACKER_STATES.contains(&l.as_str()) {
        l
    } else {
        "open".to_string()
    }
}

fn normalize_group(raw: &str) -> String {
    let l = raw.trim().to_lowercase();
    if VALID_TRACKER_GROUPS.contains(&l.as_str()) {
        l
    } else {
        "other".to_string()
    }
}

fn normalize_people_group(raw: &str) -> Result<String> {
    let l = raw.trim().to_lowercase();
    if VALID_TRACKER_PEOPLE_GROUPS.contains(&l.as_str()) {
        Ok(l)
    } else {
        Err(CoreError::Message(format!(
            "Invalid person group '{raw}': expected one of {}",
            VALID_TRACKER_PEOPLE_GROUPS.join(", ")
        )))
    }
}

fn compute_update_dedup_key(
    source: &str,
    date: &str,
    who: &str,
    topic: &str,
    url: Option<&str>,
    summary: &str,
) -> String {
    if let Some(u) = url.map(str::trim).filter(|s| !s.is_empty()) {
        format!("url:{u}|{}|{}", topic.to_lowercase(), who.to_lowercase())
    } else {
        let s_head: String = summary.trim().to_lowercase().chars().take(60).collect();
        format!(
            "{}|{}|{}|{}|{s_head}",
            source.to_lowercase(),
            date.trim(),
            who.trim().to_lowercase(),
            topic.trim().to_lowercase()
        )
    }
}

fn compute_first_response_days(ask_date: &str, responses: &[TrackerResponseItem]) -> Option<i64> {
    let start = chrono::NaiveDate::parse_from_str(ask_date.trim(), "%Y-%m-%d").ok()?;
    let earliest = responses
        .iter()
        .filter_map(|r| chrono::NaiveDate::parse_from_str(r.date.trim(), "%Y-%m-%d").ok())
        .min()?;
    Some((earliest - start).num_days().max(0))
}

fn extract_followup_dates(raw_followups: &str, followup_notes: &[String]) -> Vec<String> {
    let mut dates: Vec<String> = serde_json::from_str::<Vec<String>>(raw_followups)
        .unwrap_or_default()
        .into_iter()
        .filter(|s| chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").is_ok())
        .collect();
    for note in followup_notes {
        if let Some(prefix) = note.trim().get(0..10) {
            if chrono::NaiveDate::parse_from_str(prefix, "%Y-%m-%d").is_ok()
                && !dates.iter().any(|d| d == prefix)
            {
                dates.push(prefix.to_string());
            }
        }
    }
    dates.sort();
    dates
}

fn row_to_ask(r: &rusqlite::Row<'_>) -> rusqlite::Result<TrackerAskRecord> {
    let also_raw: Option<String> = r.get(6)?;
    let to_raw: String = r.get(15)?;
    let resp_raw: String = r.get(27)?;
    let fu_raw: String = r.get(28)?;
    let fun_raw: String = r.get(29)?;
    let al_raw: String = r.get(30)?;
    let hist_raw: String = r.get(31)?;
    let thr_raw: Option<String> = r.get(32)?;
    let followup_notes: Vec<String> = serde_json::from_str(&fun_raw).unwrap_or_default();
    let followups = extract_followup_dates(&fu_raw, &followup_notes);

    Ok(TrackerAskRecord {
        seq_id: r.get(0)?,
        tracker_slug: r.get(1)?,
        id: r.get(2)?,
        source: r.get(3)?,
        source_id: r.get(4)?,
        url: r.get(5)?,
        also: also_raw.and_then(|s| serde_json::from_str(&s).ok()),
        subject: r.get(7)?,
        topic: r.get(8)?,
        theme: r.get(9)?,
        company: r.get(10)?,
        ask_date: r.get(11)?,
        ask_type: r.get(12)?,
        summary: r.get(13)?,
        quote: r.get(14)?,
        to: serde_json::from_str(&to_raw).unwrap_or_default(),
        owner: r.get(16)?,
        owner_title: r.get(17)?,
        owner_group: r.get(18)?,
        state: r.get(19)?,
        interest: r.get(20)?,
        reaction: r.get(21)?,
        next_step: r.get(22)?,
        first_seen: r.get(23)?,
        last_activity: r.get(24)?,
        last_changed: r.get(25)?,
        principal_seen_at: r.get(26)?,
        first_response_days: r.get(39)?,
        responses: serde_json::from_str(&resp_raw).unwrap_or_default(),
        followups,
        followup_notes,
        aliases: serde_json::from_str(&al_raw).unwrap_or_default(),
        history: serde_json::from_str(&hist_raw).unwrap_or_default(),
        thread: thr_raw.and_then(|s| serde_json::from_str(&s).ok()),
        triage_state: r.get(33)?,
        triage_snooze_until: r.get(34)?,
        triage_pinned: r.get::<_, i64>(35)? != 0,
        triage_note: r.get(36)?,
        triage_note_seen_at: r.get(37)?,
        triage_updated_at: r.get(38)?,
        updated_at: r.get(40)?,
    })
}

const ASK_SELECT_COLS: &str = "
    seq_id, tracker_slug, id, source, source_id, url, also_json, subject, topic, theme, company,
    ask_date, ask_type, summary, quote, to_json, owner, owner_title, owner_group,
    state, interest, reaction, next_step, first_seen, last_activity, last_changed, principal_seen_at,
    responses_json, followups_json, followup_notes_json, aliases_json, history_json, thread_json,
    triage_state, triage_snooze_until, triage_pinned, triage_note, triage_note_seen_at, triage_updated_at,
    first_response_days, updated_at
";

pub fn load_tracker_cursors(conn: &Connection, tracker_slug: &str) -> HashMap<String, String> {
    let key = format!("cursors:{tracker_slug}");
    conn.query_row(
        "SELECT value_json FROM tracker_meta WHERE key = ?1",
        params![key],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .and_then(|raw| serde_json::from_str(&raw).ok())
    .unwrap_or_default()
}

pub fn load_tracker_window(conn: &Connection, tracker_slug: &str) -> Value {
    let key = format!("window:{tracker_slug}");
    conn.query_row(
        "SELECT value_json FROM tracker_meta WHERE key = ?1",
        params![key],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .and_then(|raw| serde_json::from_str(&raw).ok())
    .unwrap_or_else(|| json!({}))
}

fn save_tracker_meta(conn: &Connection, key: &str, value: &Value) -> Result<()> {
    conn.execute(
        "INSERT INTO tracker_meta (key, value_json, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        params![key, serde_json::to_string(value)?, now_utc()],
    )?;
    Ok(())
}

struct UpsertOutcome {
    inserted: bool,
    woken: bool,
    warnings: Vec<String>,
}

fn upsert_ask_value(conn: &Connection, tracker_slug: &str, v: &Value) -> Result<UpsertOutcome> {
    let id = str_field(v, "id");
    if id.is_empty() {
        return Err(CoreError::Message("Ask missing required 'id'".into()));
    }
    let existing_row: Option<(String, String, usize, usize, usize, Option<String>, Vec<Value>)> = conn
        .query_row(
            "SELECT state, last_activity, responses_json, followups_json, followup_notes_json, triage_state, history_json
             FROM tracker_asks WHERE tracker_slug = ?1 AND id = ?2",
            params![tracker_slug, id],
            |r| {
                let state: String = r.get(0)?;
                let last_act: String = r.get(1)?;
                let resp_raw: String = r.get(2)?;
                let fu_raw: String = r.get(3)?;
                let fun_raw: String = r.get(4)?;
                let triage_state: Option<String> = r.get(5)?;
                let hist_raw: String = r.get(6)?;
                let resp_n = serde_json::from_str::<Vec<Value>>(&resp_raw).map(|v| v.len()).unwrap_or(0);
                let fu_n = serde_json::from_str::<Vec<Value>>(&fu_raw).map(|v| v.len()).unwrap_or(0);
                let fun_n = serde_json::from_str::<Vec<Value>>(&fun_raw).map(|v| v.len()).unwrap_or(0);
                let hist = serde_json::from_str::<Vec<Value>>(&hist_raw).unwrap_or_default();
                Ok((state, last_act, resp_n, fu_n, fun_n, triage_state, hist))
            },
        )
        .optional()?;
    let existed = existing_row.is_some();

    let mut warnings = Vec::new();
    let now = now_utc();
    let source = {
        let s = str_field(v, "source");
        if s.is_empty() { "gmail".into() } else { s }
    };
    let source_id = str_field_any(v, &["source_id", "sourceId"]);
    let url = opt_str_field_any(v, &["source_link", "sourceLink", "url"])
        .or_else(|| derive_source_link(&source, &id, &source_id));
    let also_json = v
        .get("also")
        .filter(|x| !x.is_null())
        .map(|x| serde_json::to_string(x).unwrap_or_default());
    let subject = str_field(v, "subject");
    let topic = str_field(v, "topic");
    let explicit_theme = opt_str_field(v, "theme");
    let theme = explicit_theme.clone().unwrap_or_else(|| "Other".into());
    let company = opt_str_field(v, "company");
    let mut ask_date = str_field_any(v, &["ask_date", "date", "askDate"]);
    if ask_date.is_empty() && source.eq_ignore_ascii_case("slack") {
        if let Some(derived) = derive_slack_date_from_id(&id, &source_id) {
            ask_date = derived;
        }
    }
    if ask_date.is_empty() && !existed {
        warnings.push(format!("upsert '{id}': missing ask_date"));
    }
    let explicit_type = opt_str_field_any(v, &["ask_type", "type", "askType"]);
    let ask_type = explicit_type.clone().unwrap_or_else(|| "question".into());
    let summary = str_field(v, "summary");
    let quote = str_field(v, "quote");
    let to_json = serde_json::to_string(v.get("to").unwrap_or(&json!([])))?;
    let owner = str_field(v, "owner");
    let mut owner_title = opt_str_field_any(v, &["owner_title", "ownerTitle"]);
    let raw_group = opt_str_field_any(v, &["owner_group", "group", "ownerGroup"]);
    let mut owner_group = raw_group
        .as_deref()
        .map(normalize_group)
        .unwrap_or_else(|| "other".to_string());
    // Auto-fill owner_group & owner_title from shared tracker_people when omitted or 'other'
    if let Some((p_grp, p_title)) = lookup_person_group_and_title(conn, &owner) {
        if owner_group == "other" && VALID_TRACKER_GROUPS.contains(&p_grp.as_str()) && p_grp != "other" {
            owner_group = p_grp;
        }
        if owner_title.is_none() {
            owner_title = p_title;
        }
    }
    let group_was_explicit = raw_group.is_some();
    let explicit_state = opt_str_field(v, "state");
    let mut state = explicit_state
        .as_deref()
        .map(normalize_state)
        .unwrap_or_else(|| "open".to_string());
    let explicit_interest = opt_str_field(v, "interest");
    let interest = explicit_interest.clone().unwrap_or_else(|| "medium".into());
    let reaction = opt_str_field(v, "reaction");
    let next_step = opt_str_field_any(v, &["next_step", "next", "nextStep"]);
    let first_seen = {
        let fs = str_field_any(v, &["first_seen", "firstSeen"]);
        if fs.is_empty() { now.clone() } else { fs }
    };
    let last_activity = {
        let l = str_field_any(v, &["last_activity", "last", "lastActivity"]);
        if l.is_empty() { ask_date.clone() } else { l }
    };
    let last_changed = {
        let lc = str_field_any(v, &["last_changed", "lastChanged"]);
        if lc.is_empty() { now.clone() } else { lc }
    };
    let principal_seen_at = opt_str_field_any(v, &["principal_seen_at", "principalSeenAt", "oli_seen_at", "oliSeenAt"]);

    let responses: Vec<TrackerResponseItem> = v
        .get("responses")
        .and_then(|x| serde_json::from_value(x.clone()).ok())
        .unwrap_or_default();
    let first_response_days = get_any(v, &["first_response_days", "firstResponseDays"])
        .and_then(Value::as_i64)
        .or_else(|| compute_first_response_days(&ask_date, &responses));
    let responses_json = serde_json::to_string(&responses)?;
    let followup_notes_vec: Vec<String> = get_any(v, &["followup_notes", "followupNotes"])
        .and_then(|x| serde_json::from_value(x.clone()).ok())
        .unwrap_or_default();
    let raw_fu_str = serde_json::to_string(v.get("followups").unwrap_or(&json!([])))?;
    let followups_dates = extract_followup_dates(&raw_fu_str, &followup_notes_vec);
    let followups_json = serde_json::to_string(&followups_dates)?;
    let followup_notes_json = serde_json::to_string(&followup_notes_vec)?;
    let aliases_json = serde_json::to_string(v.get("aliases").unwrap_or(&json!([])))?;
    let mut history_vec: Vec<Value> = v
        .get("history")
        .and_then(|x| serde_json::from_value(x.clone()).ok())
        .unwrap_or_default();
    let thread_json = v
        .get("thread")
        .filter(|x| !x.is_null())
        .map(|x| serde_json::to_string(x).unwrap_or_default());

    // Detect new activity on an existing ask -> wake silenced/muted/snoozed/answered asks back to active!
    let mut woken = false;
    let mut wake_triage = false;
    let mut force_reopen_state = false;
    if let Some((prev_state, prev_last, prev_resp_n, prev_fu_n, prev_fun_n, prev_triage, prev_hist)) =
        existing_row
    {
        let has_new_activity = (!last_activity.is_empty()
            && !prev_last.is_empty()
            && last_activity > prev_last)
            || responses.len() > prev_resp_n
            || followups_dates.len() > prev_fu_n
            || followup_notes_vec.len() > prev_fun_n;

        if has_new_activity {
            if matches!(
                prev_triage.as_deref(),
                Some("answered") | Some("mute") | Some("snooze")
            ) {
                wake_triage = true;
                woken = true;
            }
            let explicit_closed = explicit_state
                .as_deref()
                .map(normalize_state)
                .map(|s| matches!(s.as_str(), "answered" | "passed" | "fyi"))
                .unwrap_or(false);
            if !explicit_closed && matches!(prev_state.as_str(), "answered" | "passed") {
                let reopened = if !responses.is_empty() || prev_resp_n > 0 {
                    "in_progress".to_string()
                } else {
                    "open".to_string()
                };
                if history_vec.is_empty() {
                    history_vec = prev_hist;
                }
                history_vec.push(json!({
                    "at": now,
                    "from": prev_state,
                    "to": reopened,
                    "reason": "new_activity"
                }));
                state = reopened;
                force_reopen_state = true;
                woken = true;
            }
        }
    }
    let history_json = serde_json::to_string(&history_vec)?;

    conn.execute(
        "INSERT INTO tracker_asks (
            tracker_slug, id, source, source_id, url, also_json, subject, topic, theme, company,
            ask_date, ask_type, summary, quote, to_json, owner, owner_title, owner_group,
            state, interest, reaction, next_step, first_seen, last_activity, last_changed, principal_seen_at,
            first_response_days, responses_json, followups_json, followup_notes_json, aliases_json,
            history_json, thread_json, updated_at
         ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
            ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
            ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26,
            ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34
         )
         ON CONFLICT(tracker_slug, id) DO UPDATE SET
            source = excluded.source,
            source_id = CASE WHEN excluded.source_id = '' THEN tracker_asks.source_id ELSE excluded.source_id END,
            url = COALESCE(excluded.url, tracker_asks.url),
            also_json = COALESCE(excluded.also_json, tracker_asks.also_json),
            subject = CASE WHEN excluded.subject = '' THEN tracker_asks.subject ELSE excluded.subject END,
            topic = CASE WHEN excluded.topic = '' THEN tracker_asks.topic ELSE excluded.topic END,
            theme = CASE WHEN ?35 = 1 THEN excluded.theme ELSE tracker_asks.theme END,
            company = COALESCE(excluded.company, tracker_asks.company),
            ask_date = CASE WHEN excluded.ask_date = '' THEN tracker_asks.ask_date ELSE excluded.ask_date END,
            ask_type = CASE WHEN ?36 = 1 THEN excluded.ask_type ELSE tracker_asks.ask_type END,
            summary = CASE WHEN excluded.summary = '' THEN tracker_asks.summary ELSE excluded.summary END,
            quote = CASE WHEN excluded.quote = '' THEN tracker_asks.quote ELSE excluded.quote END,
            to_json = CASE WHEN excluded.to_json = '[]' THEN tracker_asks.to_json ELSE excluded.to_json END,
            owner = CASE WHEN excluded.owner = '' THEN tracker_asks.owner ELSE excluded.owner END,
            owner_title = COALESCE(excluded.owner_title, tracker_asks.owner_title),
            owner_group = CASE
                WHEN excluded.owner_group != 'other' THEN excluded.owner_group
                WHEN ?37 = 1 THEN excluded.owner_group
                ELSE tracker_asks.owner_group
            END,
            state = CASE WHEN ?38 = 1 THEN excluded.state ELSE tracker_asks.state END,
            interest = CASE WHEN ?39 = 1 THEN excluded.interest ELSE tracker_asks.interest END,
            reaction = COALESCE(excluded.reaction, tracker_asks.reaction),
            next_step = COALESCE(excluded.next_step, tracker_asks.next_step),
            last_activity = CASE WHEN excluded.last_activity = '' THEN tracker_asks.last_activity ELSE excluded.last_activity END,
            last_changed = excluded.last_changed,
            principal_seen_at = COALESCE(excluded.principal_seen_at, tracker_asks.principal_seen_at),
            first_response_days = COALESCE(excluded.first_response_days, tracker_asks.first_response_days),
            responses_json = CASE WHEN excluded.responses_json = '[]' THEN tracker_asks.responses_json ELSE excluded.responses_json END,
            followups_json = CASE WHEN excluded.followups_json = '[]' THEN tracker_asks.followups_json ELSE excluded.followups_json END,
            followup_notes_json = CASE WHEN excluded.followup_notes_json = '[]' THEN tracker_asks.followup_notes_json ELSE excluded.followup_notes_json END,
            aliases_json = CASE WHEN excluded.aliases_json = '[]' THEN tracker_asks.aliases_json ELSE excluded.aliases_json END,
            history_json = CASE WHEN excluded.history_json = '[]' THEN tracker_asks.history_json ELSE excluded.history_json END,
            thread_json = COALESCE(excluded.thread_json, tracker_asks.thread_json),
            triage_state = CASE WHEN ?40 = 1 THEN NULL ELSE tracker_asks.triage_state END,
            triage_snooze_until = CASE WHEN ?40 = 1 THEN NULL ELSE tracker_asks.triage_snooze_until END,
            updated_at = excluded.updated_at",
        params![
            tracker_slug, id, source, source_id, url, also_json, subject, topic, theme, company,
            ask_date, ask_type, summary, quote, to_json, owner, owner_title, owner_group,
            state, interest, reaction, next_step, first_seen, last_activity, last_changed, principal_seen_at,
            first_response_days, responses_json, followups_json, followup_notes_json, aliases_json,
            history_json, thread_json, now,
            if explicit_theme.is_some() { 1 } else { 0 },
            if explicit_type.is_some() { 1 } else { 0 },
            if group_was_explicit { 1 } else { 0 },
            if explicit_state.is_some() || force_reopen_state { 1 } else { 0 },
            if explicit_interest.is_some() { 1 } else { 0 },
            if wake_triage { 1 } else { 0 },
        ],
    )?;

    Ok(UpsertOutcome {
        inserted: !existed,
        woken,
        warnings,
    })
}

// ── Import / Export ─────────────────────────────────────────────────────────

pub fn import_tracker_json_dir<P: AsRef<Path>>(
    conn: &Connection,
    tracker_slug: &str,
    dir: P,
) -> Result<TrackerImportReport> {
    let slug = normalize_tracker_slug(tracker_slug)?;
    let root = expand_tilde(&dir.as_ref().to_string_lossy());
    if !root.is_dir() {
        return Err(CoreError::Message(format!(
            "State directory not found: {}",
            root.display()
        )));
    }

    let now = now_utc();
    let mut asks_imported = 0usize;
    let mut updates_imported = 0usize;
    let mut people_imported = 0usize;
    let mut runs_imported = 0usize;
    let mut triage_imported = 0usize;

    let tx = conn.unchecked_transaction()?;

    let asks_path = root.join("asks.json");
    if asks_path.is_file() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(&asks_path)?)?;
        if let Some(arr) = raw.get("asks").and_then(Value::as_array) {
            for a in arr {
                upsert_ask_value(&tx, &slug, a)?;
                asks_imported += 1;
            }
        }
    }

    let updates_path = root.join("updates.json");
    if updates_path.is_file() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(&updates_path)?)?;
        if let Some(arr) = raw.get("updates").and_then(Value::as_array) {
            for u in arr {
                let topic = str_field(u, "topic");
                let company = opt_str_field(u, "company");
                let udate = str_field(u, "date");
                let who = str_field(u, "who");
                let grp = normalize_group(&str_field(u, "group"));
                let summary = str_field(u, "summary");
                let url = opt_str_field(u, "url");
                let source = {
                    let s = str_field(u, "source");
                    if s.is_empty() { "slack".into() } else { s }
                };
                let meeting = opt_str_field(u, "meeting");
                let first_seen = {
                    let f = str_field(u, "firstSeen");
                    if f.is_empty() { now.clone() } else { f }
                };
                let key = compute_update_dedup_key(&source, &udate, &who, &topic, url.as_deref(), &summary);
                tx.execute(
                    "INSERT INTO tracker_updates (tracker_slug, dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                     ON CONFLICT(tracker_slug, dedup_key) DO UPDATE SET
                        summary = excluded.summary,
                        company = COALESCE(excluded.company, tracker_updates.company)",
                    params![slug, key, topic, company, udate, who, grp, summary, url, source, meeting, first_seen],
                )?;
                updates_imported += 1;
            }
        }
    }

    let people_path = root.join("people.json");
    if people_path.is_file() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(&people_path)?)?;
        if let Some(obj) = raw.get("people").and_then(Value::as_object) {
            for (name, pval) in obj {
                let grp = normalize_people_group(&str_field(pval, "group")).unwrap_or_else(|_| "other".into());
                let title = opt_str_field(pval, "title");
                let basis = opt_str_field(pval, "basis");
                tx.execute(
                    "INSERT INTO tracker_people (name, owner_group, title, basis, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(name) DO UPDATE SET
                        owner_group = excluded.owner_group,
                        title = COALESCE(excluded.title, tracker_people.title),
                        basis = COALESCE(excluded.basis, tracker_people.basis),
                        updated_at = excluded.updated_at",
                    params![name.trim(), grp, title, basis, now],
                )?;
                people_imported += 1;
            }
        }
    }

    let meta_path = root.join("meta.json");
    if meta_path.is_file() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(&meta_path)?)?;
        if let Some(cursors) = raw.get("cursors") {
            save_tracker_meta(&tx, &format!("cursors:{slug}"), cursors)?;
        }
        if let Some(window) = raw.get("window") {
            save_tracker_meta(&tx, &format!("window:{slug}"), window)?;
        }
        if let Some(runs) = raw.get("runs").and_then(Value::as_array) {
            for r in runs {
                let run_at = str_field(r, "at");
                if run_at.is_empty() { continue; }
                let exists: i64 = tx
                    .query_row(
                        "SELECT COUNT(*) FROM tracker_runs WHERE tracker_slug = ?1 AND run_at = ?2",
                        params![slug, run_at],
                        |row| row.get(0),
                    )
                    .unwrap_or(0);
                if exists > 0 { continue; }
                let kind = {
                    let k = str_field(r, "kind");
                    if k.is_empty() { "incremental".into() } else { k }
                };
                let added = r.get("added").and_then(Value::as_i64).unwrap_or(0);
                let changed = r.get("changed").and_then(Value::as_i64).unwrap_or(0);
                let updates_added = r.get("updates").and_then(Value::as_i64).unwrap_or(0);
                let problems_json = serde_json::to_string(r.get("problems").unwrap_or(&json!([])))?;
                let cursors_json = serde_json::to_string(r.get("cursors").unwrap_or(&json!({})))?;
                tx.execute(
                    "INSERT INTO tracker_runs (tracker_slug, run_at, kind, added, changed, updates_added, problems_json, cursors_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![slug, run_at, kind, added, changed, updates_added, problems_json, cursors_json],
                )?;
                runs_imported += 1;
            }
        }
    }

    let triage_path = root.join("triage.json");
    if triage_path.is_file() {
        if let Ok(raw) = serde_json::from_str::<Value>(&fs::read_to_string(&triage_path)?) {
            if let Some(asks_t) = raw.get("asks").and_then(Value::as_object) {
                for (ask_id, tv) in asks_t {
                    let st = opt_str_field(tv, "state");
                    let snooze_until = opt_str_field(tv, "until");
                    let pinned = tv.get("pin").and_then(Value::as_bool).unwrap_or(false);
                    let note = str_field(tv, "note");
                    let seen_at = opt_str_field(tv, "noteSeen");
                    let upd = opt_str_field(tv, "at").unwrap_or_else(|| now.clone());
                    tx.execute(
                        "UPDATE tracker_asks
                         SET triage_state = ?1, triage_snooze_until = ?2, triage_pinned = ?3,
                             triage_note = ?4, triage_note_seen_at = ?5, triage_updated_at = ?6
                         WHERE tracker_slug = ?7 AND id = ?8",
                        params![st, snooze_until, if pinned { 1 } else { 0 }, note, seen_at, upd, slug, ask_id],
                    )?;
                    triage_imported += 1;
                }
            }
            if let Some(topics_t) = raw.get("topics").and_then(Value::as_object) {
                for (topic, tv) in topics_t {
                    let muted = tv.get("state").and_then(Value::as_str) == Some("mute")
                        || tv.get("muted").and_then(Value::as_bool).unwrap_or(false);
                    let note = str_field(tv, "note");
                    let seen_at = opt_str_field(tv, "noteSeen");
                    let upd = opt_str_field(tv, "at").unwrap_or_else(|| now.clone());
                    tx.execute(
                        "INSERT INTO tracker_topic_triage (tracker_slug, topic, pinned, muted, note, note_seen_at, updated_at)
                         VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6)
                         ON CONFLICT(tracker_slug, topic) DO UPDATE SET
                            muted = excluded.muted, note = excluded.note,
                            note_seen_at = excluded.note_seen_at, updated_at = excluded.updated_at",
                        params![slug, topic, if muted { 1 } else { 0 }, note, seen_at, upd],
                    )?;
                    triage_imported += 1;
                }
            }
        }
    }

    rebuild_search_index(&tx)?;
    tx.commit()?;

    Ok(TrackerImportReport {
        tracker_slug: slug,
        source_dir: root.to_string_lossy().to_string(),
        asks_imported,
        updates_imported,
        people_imported,
        runs_imported,
        triage_imported,
    })
}

pub fn export_tracker_json_file<P: AsRef<Path>>(
    conn: &Connection,
    tracker_slug: &str,
    dest: P,
) -> Result<TrackerExportReport> {
    let slug = normalize_tracker_slug(tracker_slug)?;
    let target = expand_tilde(&dest.as_ref().to_string_lossy());
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let state = get_tracker_dashboard_data(conn, Some(&slug))?;
    let bundle = TrackerExportBundle {
        version: 3,
        schema_version: crate::db::LATEST_SCHEMA_VERSION,
        domain_version: crate::db::DOMAIN_VERSION_TRACKERS.to_string(),
        app_version: crate::db::APP_VERSION.to_string(),
        tracker_slug: slug.clone(),
        exported_at: now_utc(),
        asks: state.asks,
        topic_triage: state.topic_triage,
        updates: state.updates,
        people: state.people,
        runs: state.runs,
        cursors: state.cursors,
        window: state.window,
    };
    let tmp = target.with_extension("json.tmp");
    fs::write(&tmp, serde_json::to_string_pretty(&bundle)?)?;
    fs::rename(&tmp, &target)?;

    Ok(TrackerExportReport {
        tracker_slug: slug,
        export_path: target.to_string_lossy().to_string(),
        asks_count: bundle.asks.len(),
        updates_count: bundle.updates.len(),
        people_count: bundle.people.len(),
        runs_count: bundle.runs.len(),
    })
}

pub fn import_tracker_from_path<P: AsRef<Path>>(
    conn: &Connection,
    tracker_slug: &str,
    path: P,
) -> Result<TrackerImportReport> {
    let slug = normalize_tracker_slug(tracker_slug)?;
    let resolved = expand_tilde(&path.as_ref().to_string_lossy());
    if resolved.is_dir() {
        return import_tracker_json_dir(conn, &slug, &resolved);
    }
    if !resolved.is_file() {
        return Err(CoreError::Message(format!(
            "Import path not found: {}",
            resolved.display()
        )));
    }

    let bundle: TrackerExportBundle = serde_json::from_str(&fs::read_to_string(&resolved)?)?;
    let now = now_utc();
    let tx = conn.unchecked_transaction()?;

    let mut asks_imported = 0usize;
    let mut updates_imported = 0usize;
    let mut people_imported = 0usize;
    let mut runs_imported = 0usize;
    let mut triage_imported = 0usize;

    for a in &bundle.asks {
        let also_json = a.also.as_ref().map(|v| serde_json::to_string(v).unwrap_or_default());
        let thread_json = a.thread.as_ref().map(|v| serde_json::to_string(v).unwrap_or_default());
        tx.execute(
            "INSERT INTO tracker_asks (
                tracker_slug, id, source, source_id, url, also_json, subject, topic, theme, company,
                ask_date, ask_type, summary, quote, to_json, owner, owner_title, owner_group,
                state, interest, reaction, next_step, first_seen, last_activity, last_changed, principal_seen_at,
                first_response_days, responses_json, followups_json, followup_notes_json, aliases_json,
                history_json, thread_json, triage_state, triage_snooze_until, triage_pinned,
                triage_note, triage_note_seen_at, triage_updated_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18,
                ?19, ?20, ?21, ?22, ?23, ?24, ?25, ?26,
                ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35, ?36,
                ?37, ?38, ?39, ?40
             )
             ON CONFLICT(tracker_slug, id) DO UPDATE SET
                source = excluded.source, source_id = excluded.source_id, url = excluded.url,
                also_json = excluded.also_json, subject = excluded.subject, topic = excluded.topic,
                theme = excluded.theme, company = excluded.company, ask_date = excluded.ask_date,
                ask_type = excluded.ask_type, summary = excluded.summary, quote = excluded.quote,
                to_json = excluded.to_json, owner = excluded.owner, owner_title = excluded.owner_title,
                owner_group = excluded.owner_group, state = excluded.state, interest = excluded.interest,
                reaction = excluded.reaction, next_step = excluded.next_step, last_activity = excluded.last_activity,
                last_changed = excluded.last_changed, principal_seen_at = excluded.principal_seen_at,
                first_response_days = excluded.first_response_days, responses_json = excluded.responses_json,
                followups_json = excluded.followups_json, followup_notes_json = excluded.followup_notes_json,
                aliases_json = excluded.aliases_json, history_json = excluded.history_json,
                thread_json = excluded.thread_json, triage_state = excluded.triage_state,
                triage_snooze_until = excluded.triage_snooze_until, triage_pinned = excluded.triage_pinned,
                triage_note = excluded.triage_note, triage_note_seen_at = excluded.triage_note_seen_at,
                triage_updated_at = excluded.triage_updated_at, updated_at = excluded.updated_at",
            params![
                slug, a.id, a.source, a.source_id, a.url, also_json, a.subject, a.topic, a.theme, a.company,
                a.ask_date, a.ask_type, a.summary, a.quote, serde_json::to_string(&a.to)?,
                a.owner, a.owner_title, a.owner_group, a.state, a.interest, a.reaction, a.next_step,
                a.first_seen, a.last_activity, a.last_changed, a.principal_seen_at, a.first_response_days,
                serde_json::to_string(&a.responses)?, serde_json::to_string(&a.followups)?,
                serde_json::to_string(&a.followup_notes)?, serde_json::to_string(&a.aliases)?,
                serde_json::to_string(&a.history)?, thread_json, a.triage_state, a.triage_snooze_until,
                if a.triage_pinned { 1 } else { 0 }, a.triage_note, a.triage_note_seen_at,
                a.triage_updated_at, now
            ],
        )?;
        asks_imported += 1;
        if a.triage_pinned || a.triage_state.is_some() || !a.triage_note.is_empty() {
            triage_imported += 1;
        }
    }

    for tt in &bundle.topic_triage {
        tx.execute(
            "INSERT INTO tracker_topic_triage (tracker_slug, topic, pinned, muted, note, note_seen_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(tracker_slug, topic) DO UPDATE SET
                pinned = excluded.pinned, muted = excluded.muted, note = excluded.note,
                note_seen_at = excluded.note_seen_at, updated_at = excluded.updated_at",
            params![
                slug, tt.topic, if tt.pinned { 1 } else { 0 }, if tt.muted { 1 } else { 0 },
                tt.note, tt.note_seen_at, tt.updated_at
            ],
        )?;
        triage_imported += 1;
    }

    for u in &bundle.updates {
        tx.execute(
            "INSERT INTO tracker_updates (tracker_slug, dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
             ON CONFLICT(tracker_slug, dedup_key) DO UPDATE SET summary = excluded.summary",
            params![
                slug, u.dedup_key, u.topic, u.company, u.update_date, u.who, u.owner_group,
                u.summary, u.url, u.source, u.meeting, u.first_seen
            ],
        )?;
        updates_imported += 1;
    }

    for p in &bundle.people {
        tx.execute(
            "INSERT INTO tracker_people (name, owner_group, title, basis, notes, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(name) DO UPDATE SET
                owner_group = excluded.owner_group, title = excluded.title,
                basis = excluded.basis, notes = excluded.notes, updated_at = excluded.updated_at",
            params![p.name, p.owner_group, p.title, p.basis, p.notes, p.updated_at],
        )?;
        people_imported += 1;
    }

    for r in &bundle.runs {
        let exists: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM tracker_runs WHERE tracker_slug = ?1 AND run_at = ?2",
                params![slug, r.run_at],
                |row| row.get(0),
            )
            .unwrap_or(0);
        if exists == 0 {
            tx.execute(
                "INSERT INTO tracker_runs (tracker_slug, run_at, kind, added, changed, updates_added, problems_json, cursors_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    slug, r.run_at, r.kind, r.added, r.changed, r.updates_added,
                    serde_json::to_string(&r.problems)?, serde_json::to_string(&r.cursors)?
                ],
            )?;
            runs_imported += 1;
        }
    }

    if !bundle.cursors.is_empty() {
        save_tracker_meta(&tx, &format!("cursors:{slug}"), &json!(bundle.cursors))?;
    }
    if !bundle.window.is_null() {
        save_tracker_meta(&tx, &format!("window:{slug}"), &bundle.window)?;
    }

    rebuild_search_index(&tx)?;
    tx.commit()?;

    Ok(TrackerImportReport {
        tracker_slug: slug,
        source_dir: resolved.to_string_lossy().to_string(),
        asks_imported,
        updates_imported,
        people_imported,
        runs_imported,
        triage_imported,
    })
}

// ── Queries, Triage, Recheck & Merge ────────────────────────────────────────

pub fn list_tracker_asks(conn: &Connection, tracker_slug: Option<&str>) -> Result<Vec<TrackerAskRecord>> {
    let filter = tracker_slug
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(normalize_tracker_slug)
        .transpose()?;

    let sql = if filter.is_some() {
        format!(
            "SELECT {ASK_SELECT_COLS} FROM tracker_asks
             WHERE tracker_slug = ?1
             ORDER BY triage_pinned DESC,
                      CASE state WHEN 'open' THEN 0 WHEN 'in_progress' THEN 1 WHEN 'fyi' THEN 2 WHEN 'answered' THEN 3 ELSE 4 END,
                      ask_date DESC, seq_id DESC"
        )
    } else {
        format!(
            "SELECT {ASK_SELECT_COLS} FROM tracker_asks
             ORDER BY triage_pinned DESC,
                      CASE state WHEN 'open' THEN 0 WHEN 'in_progress' THEN 1 WHEN 'fyi' THEN 2 WHEN 'answered' THEN 3 ELSE 4 END,
                      ask_date DESC, seq_id DESC"
        )
    };
    let mut stmt = conn.prepare(&sql)?;
    let rows = if let Some(slug) = filter {
        stmt.query_map(params![slug], row_to_ask)?
            .collect::<std::result::Result<Vec<_>, _>>()?
    } else {
        stmt.query_map([], row_to_ask)?
            .collect::<std::result::Result<Vec<_>, _>>()?
    };
    Ok(rows)
}

pub fn list_tracker_unknown_people(conn: &Connection) -> Result<Vec<String>> {
    let mut known: HashSet<String> = HashSet::new();
    let mut stmt = conn.prepare("SELECT name FROM tracker_people")?;
    for n in stmt.query_map([], |r| r.get::<_, String>(0))?.flatten() {
        known.insert(n.trim().to_lowercase());
    }

    let mut seen: BTreeSet<String> = BTreeSet::new();
    for ask in list_tracker_asks(conn, None)? {
        if !ask.owner.trim().is_empty() && !known.contains(&ask.owner.trim().to_lowercase()) {
            seen.insert(ask.owner.trim().to_string());
        }
        for r in &ask.responses {
            if !r.who.trim().is_empty() && !known.contains(&r.who.trim().to_lowercase()) {
                seen.insert(r.who.trim().to_string());
            }
        }
    }
    let mut u_stmt = conn.prepare("SELECT DISTINCT who FROM tracker_updates WHERE who != ''")?;
    for who in u_stmt.query_map([], |r| r.get::<_, String>(0))?.flatten() {
        if !known.contains(&who.trim().to_lowercase()) {
            seen.insert(who.trim().to_string());
        }
    }
    seen.retain(|n| {
        let l = n.to_lowercase();
        l != "olivier pomel" && l != "oli" && l != "corp dev team" && l != "unknown"
    });
    Ok(seen.into_iter().collect())
}

pub fn list_tracker_asks_filtered(
    conn: &Connection,
    filter: &ListTrackerAsksFilter,
) -> Result<Vec<TrackerAskRecord>> {
    let slug = normalize_tracker_slug(&filter.tracker_slug)?;
    let _ = get_ask_tracker(conn, &slug)?
        .ok_or_else(|| CoreError::Message(format!("Ask tracker '{slug}' not found")))?;
    let all = list_tracker_asks(conn, Some(&slug))?;
    let id_set: std::collections::HashSet<String> = filter
        .ids
        .iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let max_n = if filter.limit == 0 {
        100
    } else {
        filter.limit.min(500)
    };
    let out: Vec<TrackerAskRecord> = all
        .into_iter()
        .filter(|a| {
            if !id_set.is_empty() && !id_set.contains(&a.id) {
                return false;
            }
            if !filter.include_closed && !matches!(a.state.as_str(), "open" | "in_progress") {
                return false;
            }
            if filter.only_missing_fields {
                let missing_date = a.ask_date.trim().is_empty();
                let unresolved_group = a.owner_group == "other" && !a.owner.trim().is_empty();
                let missing_summary = a.summary.trim().is_empty();
                let replied_still_open = a.state == "open" && !a.responses.is_empty();
                return missing_date || unresolved_group || missing_summary || replied_still_open;
            }
            true
        })
        .take(max_n)
        .collect();
    Ok(out)
}

pub fn set_tracker_people_with_backfill(
    conn: &Connection,
    people: &[TrackerPersonInput],
) -> Result<SetTrackerPeopleReport> {
    let now = now_utc();
    let tx = conn.unchecked_transaction()?;
    let mut saved = 0usize;
    let mut asks_backfilled = 0usize;
    for p in people {
        let name = p.name.trim();
        if name.is_empty() { continue; }
        let grp = normalize_people_group(&p.group)?;
        let notes = p.notes.as_deref().map(str::trim);
        let title = p.title.as_deref().map(str::trim).filter(|s| !s.is_empty());
        tx.execute(
            "INSERT INTO tracker_people (name, owner_group, title, basis, notes, updated_at)
             VALUES (?1, ?2, ?3, ?4, COALESCE(?5, ''), ?6)
             ON CONFLICT(name) DO UPDATE SET
                owner_group = excluded.owner_group,
                title = COALESCE(excluded.title, tracker_people.title),
                basis = COALESCE(excluded.basis, tracker_people.basis),
                notes = CASE WHEN ?5 IS NULL THEN tracker_people.notes ELSE ?5 END,
                updated_at = excluded.updated_at",
            params![name, grp, title, p.basis.as_deref(), notes, now],
        )?;
        // Backfill existing asks owned by this person whose owner_group is still 'other'
        if VALID_TRACKER_GROUPS.contains(&grp.as_str()) && grp != "other" {
            let n = tx.execute(
                "UPDATE tracker_asks
                 SET owner_group = ?1,
                     owner_title = COALESCE(owner_title, ?2),
                     updated_at = ?3
                 WHERE LOWER(owner) = LOWER(?4) AND owner_group = 'other'",
                params![grp, title, now, name],
            )?;
            asks_backfilled += n;
        } else if let Some(t) = title {
            tx.execute(
                "UPDATE tracker_asks
                 SET owner_title = ?1, updated_at = ?2
                 WHERE LOWER(owner) = LOWER(?3) AND (owner_title IS NULL OR owner_title = '')",
                params![t, now, name],
            )?;
        }
        saved += 1;
    }
    tx.commit()?;
    Ok(SetTrackerPeopleReport {
        saved,
        asks_backfilled,
    })
}

pub fn set_tracker_people(conn: &Connection, people: &[TrackerPersonInput]) -> Result<usize> {
    Ok(set_tracker_people_with_backfill(conn, people)?.saved)
}

pub fn set_tracker_ask_triage(conn: &Connection, input: &SetTrackerAskTriageInput) -> Result<TrackerAskRecord> {
    let slug = resolve_tracker_slug_opt(input.tracker_slug.as_deref())?;
    let sql_get = format!("SELECT {ASK_SELECT_COLS} FROM tracker_asks WHERE tracker_slug = ?1 AND id = ?2");
    let existing = conn
        .query_row(&sql_get, params![slug, input.id.trim()], row_to_ask)
        .optional()?
        .ok_or_else(|| CoreError::Message(format!("Ask '{}' in tracker '{slug}' not found", input.id)))?;

    let next_state = match &input.triage_state {
        Some(Some(raw)) => {
            let s = raw.trim().to_lowercase();
            if !VALID_TRACKER_TRIAGE_STATES.contains(&s.as_str()) {
                return Err(CoreError::Message(format!(
                    "Invalid triage_state '{raw}': expected one of {}",
                    VALID_TRACKER_TRIAGE_STATES.join(", ")
                )));
            }
            Some(s)
        }
        Some(None) => None,
        None => existing.triage_state,
    };
    let next_until = match &input.triage_snooze_until {
        Some(v) => v.clone(),
        None => existing.triage_snooze_until,
    };
    let next_pinned = input.triage_pinned.unwrap_or(existing.triage_pinned);
    let (next_note, next_seen_at) = match &input.triage_note {
        Some(n) => {
            let trimmed = n.trim().to_string();
            let seen = if trimmed != existing.triage_note { None } else { existing.triage_note_seen_at };
            (trimmed, seen)
        }
        None => (existing.triage_note, existing.triage_note_seen_at),
    };

    let now = now_utc();
    conn.execute(
        "UPDATE tracker_asks
         SET triage_state = ?1, triage_snooze_until = ?2, triage_pinned = ?3,
             triage_note = ?4, triage_note_seen_at = ?5, triage_updated_at = ?6, updated_at = ?6
         WHERE tracker_slug = ?7 AND id = ?8",
        params![
            next_state,
            next_until,
            if next_pinned { 1 } else { 0 },
            next_note,
            next_seen_at,
            now,
            slug,
            existing.id
        ],
    )?;

    conn.query_row(&sql_get, params![slug, existing.id], row_to_ask)
        .map_err(Into::into)
}

pub fn set_tracker_topic_triage(
    conn: &Connection,
    input: &SetTrackerTopicTriageInput,
) -> Result<TrackerTopicTriageRecord> {
    let slug = resolve_tracker_slug_opt(input.tracker_slug.as_deref())?;
    let topic = input.topic.trim();
    if topic.is_empty() {
        return Err(CoreError::Message("Topic cannot be empty".into()));
    }
    let existing: Option<TrackerTopicTriageRecord> = conn
        .query_row(
            "SELECT tracker_slug, topic, pinned, muted, note, note_seen_at, updated_at
             FROM tracker_topic_triage WHERE tracker_slug = ?1 AND topic = ?2",
            params![slug, topic],
            |r| {
                Ok(TrackerTopicTriageRecord {
                    tracker_slug: r.get(0)?,
                    topic: r.get(1)?,
                    pinned: r.get::<_, i64>(2)? != 0,
                    muted: r.get::<_, i64>(3)? != 0,
                    note: r.get(4)?,
                    note_seen_at: r.get(5)?,
                    updated_at: r.get(6)?,
                })
            },
        )
        .optional()?;

    let pinned = input
        .pinned
        .unwrap_or_else(|| existing.as_ref().map(|e| e.pinned).unwrap_or(false));
    let muted = input
        .muted
        .unwrap_or_else(|| existing.as_ref().map(|e| e.muted).unwrap_or(false));
    let (note, seen_at) = match &input.note {
        Some(n) => {
            let t = n.trim().to_string();
            let prev_note = existing.as_ref().map(|e| e.note.as_str()).unwrap_or("");
            let s = if t != prev_note {
                None
            } else {
                existing.as_ref().and_then(|e| e.note_seen_at.clone())
            };
            (t, s)
        }
        None => (
            existing.as_ref().map(|e| e.note.clone()).unwrap_or_default(),
            existing.as_ref().and_then(|e| e.note_seen_at.clone()),
        ),
    };
    let now = now_utc();
    conn.execute(
        "INSERT INTO tracker_topic_triage (tracker_slug, topic, pinned, muted, note, note_seen_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(tracker_slug, topic) DO UPDATE SET
            pinned = excluded.pinned, muted = excluded.muted, note = excluded.note,
            note_seen_at = excluded.note_seen_at, updated_at = excluded.updated_at",
        params![
            slug,
            topic,
            if pinned { 1 } else { 0 },
            if muted { 1 } else { 0 },
            note,
            seen_at,
            now
        ],
    )?;

    Ok(TrackerTopicTriageRecord {
        tracker_slug: slug,
        topic: topic.to_string(),
        pinned,
        muted,
        note,
        note_seen_at: seen_at,
        updated_at: now,
    })
}

pub fn get_tracker_recheck(
    conn: &Connection,
    tracker_slug: &str,
    include_stale: bool,
) -> Result<TrackerRecheckReport> {
    let slug = normalize_tracker_slug(tracker_slug)?;
    let identity = get_ask_tracker(conn, &slug)?
        .ok_or_else(|| CoreError::Message(format!("Ask tracker '{slug}' not found")))?;
    let asks = list_tracker_asks(conn, Some(&slug))?;
    let cutoff_14d = (chrono::Utc::now() - chrono::Duration::days(14))
        .format("%Y-%m-%d")
        .to_string();

    let mut live = Vec::new();
    let mut unseen_notes = Vec::new();
    let mut known_ids = Vec::new();
    let mut topics: BTreeSet<String> = BTreeSet::new();

    for a in &asks {
        known_ids.push(a.id.clone());
        for al in &a.aliases {
            if !known_ids.contains(al) {
                known_ids.push(al.clone());
            }
        }
        if !a.topic.trim().is_empty() {
            topics.insert(a.topic.clone());
        }
        if !a.triage_note.trim().is_empty() && a.triage_note_seen_at.is_none() {
            unseen_notes.push(TrackerUnseenNote {
                key: a.id.clone(),
                note: a.triage_note.clone(),
                updated_at: a.triage_updated_at.clone(),
            });
        }

        let is_open_or_ip = a.state == "open" || a.state == "in_progress";
        let is_recent_fyi = a.state == "fyi" && a.ask_date >= cutoff_14d;
        let include = if include_stale {
            is_open_or_ip || is_recent_fyi
        } else {
            (is_open_or_ip && a.triage_state.as_deref() != Some("mute")) || is_recent_fyi
        };
        if include {
            live.push(OliRecheckLiveAsk {
                id: a.id.clone(),
                source: a.source.clone(),
                source_id: a.source_id.clone(),
                subject: a.subject.clone(),
                topic: a.topic.clone(),
                company: a.company.clone(),
                ask_date: a.ask_date.clone(),
                state: a.state.clone(),
                owner: a.owner.clone(),
                owner_group: a.owner_group.clone(),
                last_activity: a.last_activity.clone(),
                responses: a.responses.iter().map(|r| (r.who.clone(), r.date.clone())).collect(),
                followups: a.followups.clone(),
                triage_state: a.triage_state.clone(),
                triage_pinned: a.triage_pinned,
            });
        }
    }

    let mut t_stmt = conn.prepare(
        "SELECT topic, note, updated_at FROM tracker_topic_triage
         WHERE tracker_slug = ?1 AND note != '' AND note_seen_at IS NULL",
    )?;
    for row in t_stmt
        .query_map(params![slug], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .flatten()
    {
        unseen_notes.push(TrackerUnseenNote {
            key: format!("topic:{}", row.0),
            note: row.1,
            updated_at: Some(row.2),
        });
    }

    let unknown_people = list_tracker_unknown_people(conn)?;

    Ok(TrackerRecheckReport {
        tracker_slug: slug.clone(),
        identity,
        cursors: load_tracker_cursors(conn, &slug),
        window: load_tracker_window(conn, &slug),
        live,
        unseen_notes,
        known_ids,
        existing_topics: topics.into_iter().collect(),
        unknown_people,
    })
}

pub fn merge_tracker_delta(
    conn: &Connection,
    tracker_slug: &str,
    delta: &Value,
) -> Result<TrackerMergeReport> {
    let slug = normalize_tracker_slug(tracker_slug)?;
    if get_ask_tracker(conn, &slug)?.is_none() {
        return Err(CoreError::Message(format!(
            "Ask tracker '{slug}' does not exist in ask_trackers"
        )));
    }

    let kind = {
        let k = str_field(delta, "kind");
        if k.is_empty() { "incremental".into() } else { k }
    };
    let now = now_utc();
    let mut added = 0usize;
    let mut changed = 0usize;
    let mut updates_added = 0usize;
    let mut notes_marked_seen = 0usize;
    let mut woken = 0usize;
    let mut problems: Vec<String> = delta
        .get("problems")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let tx = conn.unchecked_transaction()?;

    if let Some(upserts) = delta.get("upserts").and_then(Value::as_array) {
        for u in upserts {
            match upsert_ask_value(&tx, &slug, u) {
                Ok(out) => {
                    if out.inserted {
                        added += 1;
                    } else {
                        changed += 1;
                    }
                    if out.woken {
                        woken += 1;
                    }
                    problems.extend(out.warnings);
                }
                Err(e) => problems.push(format!("upsert error: {e}")),
            }
        }
    }

    if let Some(patches) = delta.get("patches").and_then(Value::as_array) {
        let sql_get = format!("SELECT {ASK_SELECT_COLS} FROM tracker_asks WHERE tracker_slug = ?1 AND id = ?2");
        for p in patches {
            let id = str_field(p, "id");
            if id.is_empty() {
                problems.push("patch missing id".into());
                continue;
            }
            let Ok(Some(mut ask)) = tx.query_row(&sql_get, params![slug, id], row_to_ask).optional() else {
                problems.push(format!("patch target '{id}' not found in tracker '{slug}'"));
                continue;
            };

            let prev_last_activity = ask.last_activity.clone();
            let mut touched = false;
            let mut has_new_activity = false;
            let mut explicit_state_set: Option<String> = None;

            if let Some(set_obj) = p.get("set").and_then(Value::as_object) {
                for (k, val) in set_obj {
                    let s = val.as_str().map(str::trim);
                    match k.as_str() {
                        "state" => {
                            if let Some(st) = s {
                                let ns = normalize_state(st);
                                explicit_state_set = Some(ns.clone());
                                if ns != ask.state {
                                    ask.history.push(json!({ "at": now, "from": ask.state, "to": ns }));
                                    ask.state = ns;
                                    touched = true;
                                }
                            }
                        }
                        "ask_date" | "date" | "askDate" => {
                            if let Some(v) = s.filter(|x| !x.is_empty()) {
                                ask.ask_date = v.into();
                                if ask.last_activity.is_empty() || v > ask.last_activity.as_str() {
                                    ask.last_activity = v.into();
                                }
                                touched = true;
                            }
                        }
                        "subject" => if let Some(v) = s.filter(|x| !x.is_empty()) { ask.subject = v.into(); touched = true; },
                        "quote" => if let Some(v) = s { ask.quote = v.into(); touched = true; },
                        "ask_type" | "type" | "askType" => if let Some(v) = s.filter(|x| !x.is_empty()) { ask.ask_type = v.into(); touched = true; },
                        "topic" => if let Some(v) = s { ask.topic = v.into(); touched = true; },
                        "theme" => if let Some(v) = s { ask.theme = v.into(); touched = true; },
                        "company" => { ask.company = s.filter(|x| !x.is_empty()).map(str::to_string); touched = true; }
                        "summary" => if let Some(v) = s { ask.summary = v.into(); touched = true; },
                        "owner" => {
                            if let Some(v) = s {
                                ask.owner = v.into();
                                if ask.owner_group == "other" {
                                    if let Some((pg, pt)) = lookup_person_group_and_title(&tx, v) {
                                        if VALID_TRACKER_GROUPS.contains(&pg.as_str()) && pg != "other" {
                                            ask.owner_group = pg;
                                        }
                                        if ask.owner_title.is_none() {
                                            ask.owner_title = pt;
                                        }
                                    }
                                }
                                touched = true;
                            }
                        }
                        "owner_title" | "ownerTitle" => { ask.owner_title = s.filter(|x| !x.is_empty()).map(str::to_string); touched = true; }
                        "owner_group" | "group" | "ownerGroup" => if let Some(v) = s { ask.owner_group = normalize_group(v); touched = true; },
                        "interest" => if let Some(v) = s { ask.interest = v.into(); touched = true; },
                        "last_activity" | "last" | "lastActivity" => {
                            if let Some(v) = s.filter(|x| !x.is_empty()) {
                                if !prev_last_activity.is_empty() && v > prev_last_activity.as_str() {
                                    has_new_activity = true;
                                }
                                ask.last_activity = v.into();
                                touched = true;
                            }
                        }
                        "next_step" | "next" | "nextStep" => { ask.next_step = s.filter(|x| !x.is_empty()).map(str::to_string); touched = true; }
                        "reaction" => { ask.reaction = s.filter(|x| !x.is_empty()).map(str::to_string); touched = true; }
                        "source_link" | "sourceLink" | "url" => { ask.url = s.filter(|x| !x.is_empty()).map(str::to_string); touched = true; }
                        other => {
                            problems.push(format!("patch '{id}': ignored unknown field '{other}'"));
                        }
                    }
                }
            }

            if let Some(add_resp) = p.get("add_responses").and_then(Value::as_array) {
                for rv in add_resp {
                    if let Ok(item) = serde_json::from_value::<TrackerResponseItem>(rv.clone()) {
                        let dup = ask.responses.iter().any(|r| {
                            r.who.eq_ignore_ascii_case(&item.who)
                                && r.date == item.date
                                && r.summary == item.summary
                        });
                        if !dup {
                            if item.date > ask.last_activity {
                                ask.last_activity = item.date.clone();
                            }
                            ask.responses.push(item);
                            has_new_activity = true;
                            touched = true;
                        }
                    }
                }
            }

            if let Some(fu_notes) = p.get("add_followup_notes").and_then(Value::as_array) {
                for nv in fu_notes {
                    if let Some(note_str) = nv.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        if !ask.followup_notes.iter().any(|x| x == note_str) {
                            ask.followup_notes.push(note_str.to_string());
                            if let Some(d_prefix) = note_str.get(0..10) {
                                if chrono::NaiveDate::parse_from_str(d_prefix, "%Y-%m-%d").is_ok() {
                                    if !ask.followups.iter().any(|x| x == d_prefix) {
                                        ask.followups.push(d_prefix.to_string());
                                    }
                                    if d_prefix > ask.last_activity.as_str() {
                                        ask.last_activity = d_prefix.to_string();
                                    }
                                }
                            }
                            has_new_activity = true;
                            touched = true;
                        }
                    }
                }
            }

            if let Some(add_aliases) = p.get("add_aliases").and_then(Value::as_array) {
                for av in add_aliases {
                    if let Some(al) = av.as_str().map(str::trim).filter(|s| !s.is_empty()) {
                        if !ask.aliases.iter().any(|x| x == al) {
                            ask.aliases.push(al.to_string());
                            touched = true;
                        }
                    }
                }
            }

            if touched {
                let mut ask_woken = false;
                if has_new_activity {
                    if matches!(
                        ask.triage_state.as_deref(),
                        Some("answered") | Some("mute") | Some("snooze")
                    ) {
                        ask.triage_state = None;
                        ask.triage_snooze_until = None;
                        ask_woken = true;
                    }
                    let explicit_closed = explicit_state_set
                        .as_deref()
                        .map(|s| matches!(s, "answered" | "passed" | "fyi"))
                        .unwrap_or(false);
                    if !explicit_closed && matches!(ask.state.as_str(), "answered" | "passed") {
                        let reopened = if !ask.responses.is_empty() {
                            "in_progress".to_string()
                        } else {
                            "open".to_string()
                        };
                        ask.history.push(json!({
                            "at": now,
                            "from": ask.state,
                            "to": reopened,
                            "reason": "new_activity"
                        }));
                        ask.state = reopened;
                        ask_woken = true;
                    }
                }
                if ask_woken {
                    woken += 1;
                }
                let frd = compute_first_response_days(&ask.ask_date, &ask.responses)
                    .or(ask.first_response_days);
                tx.execute(
                    "UPDATE tracker_asks SET
                        state = ?1, topic = ?2, theme = ?3, company = ?4, summary = ?5,
                        owner = ?6, owner_title = ?7, owner_group = ?8, interest = ?9,
                        last_activity = ?10, last_changed = ?11, next_step = ?12, reaction = ?13,
                        url = ?14, first_response_days = ?15, responses_json = ?16,
                        followups_json = ?17, followup_notes_json = ?18, aliases_json = ?19,
                        history_json = ?20, triage_state = ?21, triage_snooze_until = ?22,
                        updated_at = ?23, ask_date = ?24, subject = ?25, quote = ?26, ask_type = ?27
                     WHERE tracker_slug = ?28 AND id = ?29",
                    params![
                        ask.state, ask.topic, ask.theme, ask.company, ask.summary,
                        ask.owner, ask.owner_title, ask.owner_group, ask.interest,
                        ask.last_activity, now, ask.next_step, ask.reaction,
                        ask.url, frd, serde_json::to_string(&ask.responses)?,
                        serde_json::to_string(&ask.followups)?, serde_json::to_string(&ask.followup_notes)?,
                        serde_json::to_string(&ask.aliases)?, serde_json::to_string(&ask.history)?,
                        ask.triage_state, ask.triage_snooze_until, now,
                        ask.ask_date, ask.subject, ask.quote, ask.ask_type,
                        slug, ask.id
                    ],
                )?;
                changed += 1;
            }
        }
    }

    if let Some(upds) = delta.get("updates").and_then(Value::as_array) {
        for u in upds {
            let topic = str_field(u, "topic");
            let company = opt_str_field(u, "company");
            let udate = str_field_any(u, &["update_date", "date", "updateDate"]);
            let who = str_field(u, "who");
            let mut grp = normalize_group(&str_field_any(u, &["owner_group", "group", "ownerGroup"]));
            if grp == "other" {
                if let Some((pg, _)) = lookup_person_group_and_title(&tx, &who) {
                    if VALID_TRACKER_GROUPS.contains(&pg.as_str()) && pg != "other" {
                        grp = pg;
                    }
                }
            }
            let summary = str_field(u, "summary");
            if summary.is_empty() { continue; }
            let url = opt_str_field_any(u, &["source_link", "sourceLink", "url"]);
            let source = {
                let s = str_field(u, "source");
                if s.is_empty() { "slack".into() } else { s }
            };
            let meeting = opt_str_field(u, "meeting");
            let key = compute_update_dedup_key(&source, &udate, &who, &topic, url.as_deref(), &summary);
            let n = tx.execute(
                "INSERT OR IGNORE INTO tracker_updates
                    (tracker_slug, dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
                params![slug, key, topic, company, udate, who, grp, summary, url, source, meeting, now],
            )?;
            if n > 0 {
                updates_added += 1;
            }
        }
    }

    if let Some(seen_arr) = delta.get("notes_seen").and_then(Value::as_array) {
        for sv in seen_arr {
            let Some(k) = sv.as_str().map(str::trim).filter(|s| !s.is_empty()) else { continue };
            if let Some(topic) = k.strip_prefix("topic:") {
                let n = tx.execute(
                    "UPDATE tracker_topic_triage SET note_seen_at = ?1, updated_at = ?1 WHERE tracker_slug = ?2 AND topic = ?3",
                    params![now, slug, topic],
                )?;
                notes_marked_seen += n;
            } else {
                let n = tx.execute(
                    "UPDATE tracker_asks SET triage_note_seen_at = ?1, updated_at = ?1 WHERE tracker_slug = ?2 AND id = ?3",
                    params![now, slug, k],
                )?;
                notes_marked_seen += n;
            }
        }
    }

    let reset_cursors = delta
        .get("reset_cursors")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut cursors = load_tracker_cursors(&tx, &slug);
    if let Some(c_obj) = delta.get("cursors").and_then(Value::as_object) {
        for (k, v) in c_obj {
            if let Some(s) = v.as_str().map(str::trim).filter(|x| !x.is_empty()) {
                let allow = reset_cursors
                    || cursors.get(k).map(|prev| s >= prev.as_str()).unwrap_or(true);
                if allow {
                    cursors.insert(k.clone(), s.to_string());
                } else if let Some(prev) = cursors.get(k) {
                    problems.push(format!(
                        "cursor '{k}': ignored backwards date '{s}' (current '{prev}'); set reset_cursors=true to rewind intentionally"
                    ));
                }
            }
        }
        save_tracker_meta(&tx, &format!("cursors:{slug}"), &json!(cursors))?;
    }

    tx.execute(
        "INSERT INTO tracker_runs (tracker_slug, run_at, kind, added, changed, updates_added, problems_json, cursors_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            slug,
            now,
            kind,
            added as i64,
            changed as i64,
            updates_added as i64,
            serde_json::to_string(&problems)?,
            serde_json::to_string(&cursors)?
        ],
    )?;

    rebuild_search_index(&tx)?;
    tx.commit()?;

    Ok(TrackerMergeReport {
        tracker_slug: slug,
        kind,
        added,
        changed,
        updates_added,
        notes_marked_seen,
        woken,
        problems,
        cursors,
    })
}

pub fn get_tracker_status(conn: &Connection, tracker_slug: Option<&str>) -> Result<TrackerStatusReport> {
    let slug = resolve_tracker_slug_opt(tracker_slug)?;
    let mut by_state = BTreeMap::new();
    let mut total_asks = 0i64;
    let mut stmt = conn.prepare(
        "SELECT state, COUNT(*) FROM tracker_asks WHERE tracker_slug = ?1 GROUP BY state",
    )?;
    for row in stmt
        .query_map(params![slug], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
        .flatten()
    {
        total_asks += row.1;
        by_state.insert(row.0, row.1);
    }

    let total_updates: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracker_updates WHERE tracker_slug = ?1",
            params![slug],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let total_people: i64 = conn
        .query_row("SELECT COUNT(*) FROM tracker_people", [], |r| r.get(0))
        .unwrap_or(0);
    let unseen_notes_asks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracker_asks WHERE tracker_slug = ?1 AND triage_note != '' AND triage_note_seen_at IS NULL",
            params![slug],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let unseen_notes_topics: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracker_topic_triage WHERE tracker_slug = ?1 AND note != '' AND note_seen_at IS NULL",
            params![slug],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let last_run: Option<TrackerRunRecord> = conn
        .query_row(
            "SELECT id, tracker_slug, run_at, kind, added, changed, updates_added, problems_json, cursors_json
             FROM tracker_runs WHERE tracker_slug = ?1 ORDER BY run_at DESC, id DESC LIMIT 1",
            params![slug],
            |r| {
                let pr: String = r.get(7)?;
                let cr: String = r.get(8)?;
                Ok(TrackerRunRecord {
                    id: r.get(0)?,
                    tracker_slug: r.get(1)?,
                    run_at: r.get(2)?,
                    kind: r.get(3)?,
                    added: r.get(4)?,
                    changed: r.get(5)?,
                    updates_added: r.get(6)?,
                    problems: serde_json::from_str(&pr).unwrap_or_default(),
                    cursors: serde_json::from_str(&cr).unwrap_or_default(),
                })
            },
        )
        .optional()?;

    let unknown_people = list_tracker_unknown_people(conn)?;

    Ok(TrackerStatusReport {
        tracker_slug: slug.clone(),
        total_asks,
        by_state,
        total_updates,
        total_people,
        unknown_people_count: unknown_people.len(),
        unseen_notes_count: (unseen_notes_asks + unseen_notes_topics) as usize,
        cursors: load_tracker_cursors(conn, &slug),
        last_run,
    })
}

pub fn get_tracker_dashboard_data(
    conn: &Connection,
    tracker_slug: Option<&str>,
) -> Result<TrackerDashboardState> {
    let filter = tracker_slug
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(normalize_tracker_slug)
        .transpose()?;

    let trackers = list_ask_trackers(conn, false)?;
    let asks = list_tracker_asks(conn, filter.as_deref())?;

    let topic_triage = if let Some(ref slug) = filter {
        let mut s = conn.prepare(
            "SELECT tracker_slug, topic, pinned, muted, note, note_seen_at, updated_at
             FROM tracker_topic_triage WHERE tracker_slug = ?1 ORDER BY topic ASC",
        )?;
        let rows = s
            .query_map(params![slug], |r| {
                Ok(TrackerTopicTriageRecord {
                    tracker_slug: r.get(0)?,
                    topic: r.get(1)?,
                    pinned: r.get::<_, i64>(2)? != 0,
                    muted: r.get::<_, i64>(3)? != 0,
                    note: r.get(4)?,
                    note_seen_at: r.get(5)?,
                    updated_at: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows
    } else {
        let mut s = conn.prepare(
            "SELECT tracker_slug, topic, pinned, muted, note, note_seen_at, updated_at
             FROM tracker_topic_triage ORDER BY topic ASC",
        )?;
        let rows = s
            .query_map([], |r| {
                Ok(TrackerTopicTriageRecord {
                    tracker_slug: r.get(0)?,
                    topic: r.get(1)?,
                    pinned: r.get::<_, i64>(2)? != 0,
                    muted: r.get::<_, i64>(3)? != 0,
                    note: r.get(4)?,
                    note_seen_at: r.get(5)?,
                    updated_at: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows
    };

    let updates = if let Some(ref slug) = filter {
        let mut s = conn.prepare(
            "SELECT id, tracker_slug, dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen
             FROM tracker_updates WHERE tracker_slug = ?1 ORDER BY update_date DESC, id DESC",
        )?;
        let rows = s
            .query_map(params![slug], |r| {
                Ok(TrackerUpdateRecord {
                    id: r.get(0)?,
                    tracker_slug: r.get(1)?,
                    dedup_key: r.get(2)?,
                    topic: r.get(3)?,
                    company: r.get(4)?,
                    update_date: r.get(5)?,
                    who: r.get(6)?,
                    owner_group: r.get(7)?,
                    summary: r.get(8)?,
                    url: r.get(9)?,
                    source: r.get(10)?,
                    meeting: r.get(11)?,
                    first_seen: r.get(12)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows
    } else {
        let mut s = conn.prepare(
            "SELECT id, tracker_slug, dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen
             FROM tracker_updates ORDER BY update_date DESC, id DESC",
        )?;
        let rows = s
            .query_map([], |r| {
                Ok(TrackerUpdateRecord {
                    id: r.get(0)?,
                    tracker_slug: r.get(1)?,
                    dedup_key: r.get(2)?,
                    topic: r.get(3)?,
                    company: r.get(4)?,
                    update_date: r.get(5)?,
                    who: r.get(6)?,
                    owner_group: r.get(7)?,
                    summary: r.get(8)?,
                    url: r.get(9)?,
                    source: r.get(10)?,
                    meeting: r.get(11)?,
                    first_seen: r.get(12)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows
    };

    let mut p_stmt = conn.prepare(
        "SELECT name, owner_group, title, basis, notes, updated_at FROM tracker_people ORDER BY name ASC",
    )?;
    let people = p_stmt
        .query_map([], |r| {
            Ok(TrackerPersonRecord {
                name: r.get(0)?,
                owner_group: r.get(1)?,
                title: r.get(2)?,
                basis: r.get(3)?,
                notes: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let runs = if let Some(ref slug) = filter {
        let mut s = conn.prepare(
            "SELECT id, tracker_slug, run_at, kind, added, changed, updates_added, problems_json, cursors_json
             FROM tracker_runs WHERE tracker_slug = ?1 ORDER BY run_at DESC, id DESC LIMIT 30",
        )?;
        let rows = s
            .query_map(params![slug], |r| {
                let pr: String = r.get(7)?;
                let cr: String = r.get(8)?;
                Ok(TrackerRunRecord {
                    id: r.get(0)?,
                    tracker_slug: r.get(1)?,
                    run_at: r.get(2)?,
                    kind: r.get(3)?,
                    added: r.get(4)?,
                    changed: r.get(5)?,
                    updates_added: r.get(6)?,
                    problems: serde_json::from_str(&pr).unwrap_or_default(),
                    cursors: serde_json::from_str(&cr).unwrap_or_default(),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows
    } else {
        let mut s = conn.prepare(
            "SELECT id, tracker_slug, run_at, kind, added, changed, updates_added, problems_json, cursors_json
             FROM tracker_runs ORDER BY run_at DESC, id DESC LIMIT 30",
        )?;
        let rows = s
            .query_map([], |r| {
                let pr: String = r.get(7)?;
                let cr: String = r.get(8)?;
                Ok(TrackerRunRecord {
                    id: r.get(0)?,
                    tracker_slug: r.get(1)?,
                    run_at: r.get(2)?,
                    kind: r.get(3)?,
                    added: r.get(4)?,
                    changed: r.get(5)?,
                    updates_added: r.get(6)?,
                    problems: serde_json::from_str(&pr).unwrap_or_default(),
                    cursors: serde_json::from_str(&cr).unwrap_or_default(),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        rows
    };

    let cursor_slug = filter.as_deref().unwrap_or(DEFAULT_TRACKER_SLUG);
    let cursors = load_tracker_cursors(conn, cursor_slug);
    let window = load_tracker_window(conn, cursor_slug);
    let unknown_people = list_tracker_unknown_people(conn)?;

    Ok(TrackerDashboardState {
        tracker_slug: filter,
        trackers,
        asks,
        topic_triage,
        updates,
        people,
        runs,
        cursors,
        window,
        unknown_people,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};
    use crate::maintenance::{reset_briefing_data, reset_tracker_data};
    use crate::search::search_fts;

    #[test]
    fn multi_tracker_isolation_collision_safety_and_scoped_reset() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        let trackers = list_ask_trackers(&conn, true).unwrap();
        assert!(trackers.iter().any(|t| t.slug == "oli"));
        assert!(trackers.iter().any(|t| t.slug == "bharat"));
        assert!(trackers.iter().any(|t| t.slug == "alexis"));
        assert!(trackers.iter().any(|t| t.slug == "sesh"));

        // Insert SAME Gmail ask id under BOTH oli AND bharat -> must NOT collide!
        let ask_payload = json!({
            "kind": "incremental",
            "cursors": { "gmail": "2026-12-08" },
            "upserts": [
                {
                    "id": "g:shared123#1",
                    "source": "gmail",
                    "source_id": "thr-1",
                    "subject": "Fwd: Rippletide",
                    "topic": "Rippletide",
                    "theme": "M&A deal",
                    "company": "Rippletide",
                    "date": "2026-12-01",
                    "type": "request",
                    "summary": "Review Rippletide terms.",
                    "quote": "Can you take a look?",
                    "owner": "Othmane Abou-Amal",
                    "group": "product",
                    "state": "open",
                    "interest": "high"
                }
            ]
        });
        assert_eq!(merge_tracker_delta(&conn, "oli", &ask_payload).unwrap().added, 1);
        assert_eq!(merge_tracker_delta(&conn, "bharat", &ask_payload).unwrap().added, 1);

        // Shared people directory
        set_tracker_people(
            &conn,
            &[TrackerPersonInput {
                name: "Othmane Abou-Amal".into(),
                group: "product".into(),
                title: Some("VP".into()),
                basis: None,
                notes: Some("Key sponsor".into()),
            }],
        )
        .unwrap();

        // Triage on oli does NOT leak to bharat
        set_tracker_ask_triage(
            &conn,
            &SetTrackerAskTriageInput {
                tracker_slug: Some("oli".into()),
                id: "g:shared123#1".into(),
                triage_state: Some(Some("snooze".into())),
                triage_snooze_until: Some(Some("2026-12-15".into())),
                triage_pinned: Some(true),
                triage_note: Some("Answered Oli live".into()),
            },
        )
        .unwrap();

        let tracker_asks = list_tracker_asks(&conn, Some("oli")).unwrap();
        let bharat_asks = list_tracker_asks(&conn, Some("bharat")).unwrap();
        assert_eq!(tracker_asks.len(), 1);
        assert_eq!(bharat_asks.len(), 1);
        assert!(tracker_asks[0].triage_pinned);
        assert!(!bharat_asks[0].triage_pinned);

        // FTS5 routes each tracker hit cleanly to trackers/<slug>
        let hits = search_fts(&conn, "Rippletide", None, 10).unwrap();
        assert!(hits.iter().any(|h| h.tab == "trackers/oli"));
        assert!(hits.iter().any(|h| h.tab == "trackers/bharat"));

        // Scoped reset of bharat leaves oli + shared people intact!
        let rb = reset_tracker_data(&conn, "bharat").unwrap();
        assert_eq!(rb.asks_deleted, 1);
        assert_eq!(list_tracker_asks(&conn, Some("bharat")).unwrap().len(), 0);
        assert_eq!(list_tracker_asks(&conn, Some("oli")).unwrap().len(), 1);

        // Briefing reset leaves oli intact
        reset_briefing_data(&conn).unwrap();
        assert_eq!(list_tracker_asks(&conn, Some("oli")).unwrap().len(), 1);

        // Per-tracker export -> reset -> import round-trip
        let exp_file = std::env::temp_dir().join(format!("yarvis_multi_exp_{}.json", std::process::id()));
        let exp = export_tracker_json_file(&conn, "oli", &exp_file).unwrap();
        assert_eq!(exp.asks_count, 1);
        reset_tracker_data(&conn, "oli").unwrap();
        assert_eq!(list_tracker_asks(&conn, Some("oli")).unwrap().len(), 0);
        let imp = import_tracker_from_path(&conn, "oli", &exp_file).unwrap();
        assert_eq!(imp.asks_imported, 1);
        let restored = list_tracker_asks(&conn, Some("oli")).unwrap();
        assert!(restored[0].triage_pinned);
        assert_eq!(restored[0].triage_note, "Answered Oli live");
        let _ = fs::remove_file(&exp_file);
    }

    #[test]
    fn merge_alias_normalization_non_destructive_upsert_backfill_and_audit() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        // 1. Upsert using canonical snake_case (ask_date, owner_group, last_activity, next_step, followup_notes)
        //    plus a Slack ask with omitted ask_date that auto-derives UTC date from its ts (1765152000 = 2025-12-08)
        let rep1 = merge_tracker_delta(
            &conn,
            "bharat",
            &json!({
                "kind": "incremental",
                "cursors": { "gmail": "2026-12-08", "slack": "2026-12-08" },
                "upserts": [
                    {
                        "id": "g:t1#1",
                        "source": "gmail",
                        "subject": "Valuation check",
                        "topic": "Meticulous",
                        "theme": "M&A deal",
                        "ask_date": "2026-12-01",
                        "ask_type": "request",
                        "summary": "Detailed original summary that must not be wiped.",
                        "quote": "Can you refresh comps?",
                        "owner": "Kelly Jablonicky",
                        "owner_group": "other",
                        "state": "open",
                        "last_activity": "2026-12-05",
                        "next_step": "Send deck",
                        "responses": [
                            { "who": "Kelly Jablonicky", "group": "other", "date": "2026-12-03", "summary": "Working on it." }
                        ],
                        "followup_notes": ["2026-12-05: Bharat nudged."]
                    },
                    {
                        "id": "s:C01ABC:1765152000.123456",
                        "source": "slack",
                        "subject": "Slack ping",
                        "topic": "LinearB",
                        "summary": "Quick Slack check.",
                        "owner": "Henry Wang",
                        "state": "answered"
                    }
                ]
            }),
        )
        .unwrap();
        assert_eq!(rep1.added, 2);
        assert!(rep1.problems.is_empty(), "unexpected problems: {:?}", rep1.problems);

        let asks1 = list_tracker_asks(&conn, Some("bharat")).unwrap();
        let g1 = asks1.iter().find(|a| a.id == "g:t1#1").unwrap();
        assert_eq!(g1.ask_date, "2026-12-01");
        assert_eq!(g1.last_activity, "2026-12-05");
        assert_eq!(g1.next_step.as_deref(), Some("Send deck"));
        assert_eq!(g1.first_response_days, Some(2));
        assert_eq!(g1.responses.len(), 1);
        assert_eq!(g1.followup_notes.len(), 1);

        let s1 = asks1.iter().find(|a| a.id == "s:C01ABC:1765152000.123456").unwrap();
        assert_eq!(s1.ask_date, "2025-12-08", "Slack ts should auto-derive ask_date");

        // 2. Partial re-upsert must NOT wipe existing summary, quote, responses, or followup_notes
        merge_tracker_delta(
            &conn,
            "bharat",
            &json!({
                "upserts": [
                    {
                        "id": "g:t1#1",
                        "source": "gmail",
                        "topic": "Meticulous",
                        "owner_group": "product"
                    }
                ]
            }),
        )
        .unwrap();
        let g1_after = list_tracker_asks(&conn, Some("bharat"))
            .unwrap()
            .into_iter()
            .find(|a| a.id == "g:t1#1")
            .unwrap();
        assert_eq!(g1_after.summary, "Detailed original summary that must not be wiped.");
        assert_eq!(g1_after.quote, "Can you refresh comps?");
        assert_eq!(g1_after.responses.len(), 1);
        assert_eq!(g1_after.followup_notes.len(), 1);
        assert_eq!(g1_after.owner_group, "product");
        assert_eq!(g1_after.theme, "M&A deal");

        // 3. Patch accepts askDate/ask_date, ownerGroup/owner_group, nextStep, lastActivity & flags unknown keys
        let rep3 = merge_tracker_delta(
            &conn,
            "bharat",
            &json!({
                "cursors": { "gmail": "2026-10-09" },
                "patches": [
                    {
                        "id": "s:C01ABC:1765152000.123456",
                        "set": {
                            "askDate": "2026-11-15",
                            "ownerGroup": "eng",
                            "nextStep": "Done",
                            "bogusField": "nope"
                        }
                    }
                ]
            }),
        )
        .unwrap();
        assert!(rep3.problems.iter().any(|p| p.contains("bogusField")));
        assert!(rep3.problems.iter().any(|p| p.contains("ignored backwards date")));
        // Monotonic cursor preserved!
        assert_eq!(rep3.cursors.get("gmail").map(String::as_str), Some("2026-12-08"));

        // 4. Explicit reset_cursors=true allows rewinding a cursor intentionally
        let rep4 = merge_tracker_delta(
            &conn,
            "bharat",
            &json!({
                "reset_cursors": true,
                "cursors": { "gmail": "2026-10-09" }
            }),
        )
        .unwrap();
        assert_eq!(rep4.cursors.get("gmail").map(String::as_str), Some("2026-10-09"));

        // 5. list_tracker_asks_filtered sees closed asks + flags replied-but-open ask
        let closed_all = list_tracker_asks_filtered(
            &conn,
            &ListTrackerAsksFilter {
                tracker_slug: "bharat".into(),
                include_closed: true,
                only_missing_fields: false,
                ids: vec![],
                limit: 50,
            },
        )
        .unwrap();
        assert_eq!(closed_all.len(), 2);
        let audited = list_tracker_asks_filtered(
            &conn,
            &ListTrackerAsksFilter {
                tracker_slug: "bharat".into(),
                include_closed: true,
                only_missing_fields: true,
                ids: vec![],
                limit: 50,
            },
        )
        .unwrap();
        // g:t1#1 has state=open with 1 response -> flagged!
        assert_eq!(audited.len(), 1);
        assert_eq!(audited[0].id, "g:t1#1");

        // 6. set_tracker_people_with_backfill updates existing owner_group='other' asks automatically
        merge_tracker_delta(
            &conn,
            "bharat",
            &json!({
                "upserts": [
                    {
                        "id": "g:backfill#1",
                        "source": "gmail",
                        "subject": "Backfill test",
                        "topic": "Test",
                        "ask_date": "2026-12-07",
                        "summary": "Check backfill.",
                        "owner": "Ali Benabdallah",
                        "state": "answered"
                    }
                ]
            }),
        )
        .unwrap();
        let bf = set_tracker_people_with_backfill(
            &conn,
            &[TrackerPersonInput {
                name: "Ali Benabdallah".into(),
                group: "eng".into(),
                title: Some("Staff Engineer".into()),
                basis: Some("Slack profile".into()),
                notes: None,
            }],
        )
        .unwrap();
        assert_eq!(bf.saved, 1);
        assert_eq!(bf.asks_backfilled, 1);
        let bf_ask = list_tracker_asks(&conn, Some("bharat"))
            .unwrap()
            .into_iter()
            .find(|a| a.id == "g:backfill#1")
            .unwrap();
        assert_eq!(bf_ask.owner_group, "eng");
        assert_eq!(bf_ask.owner_title.as_deref(), Some("Staff Engineer"));
    }

    #[test]
    fn source_link_auto_derivation_and_wake_on_new_activity() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        // 1. Upsert with explicit source_link + auto-derived Slack/Gmail/Granola links
        let rep = merge_tracker_delta(
            &conn,
            "bharat",
            &json!({
                "upserts": [
                    {
                        "id": "s:G010P3AFD2M:1795533409.961059",
                        "source": "slack",
                        "subject": "Slack auto link",
                        "topic": "Alpha",
                        "ask_date": "2026-12-01",
                        "summary": "Slack ask without explicit link.",
                        "owner": "Stefan Marx",
                        "owner_group": "corpdev",
                        "state": "in_progress"
                    },
                    {
                        "id": "g:1a2513cfd8522a70#1",
                        "source": "gmail",
                        "subject": "Gmail explicit source_link",
                        "topic": "Beta",
                        "ask_date": "2026-12-02",
                        "summary": "Gmail ask with explicit source_link.",
                        "source_link": "https://mail.google.com/mail/u/0/#all/1a2513cfd8522a70",
                        "owner": "Stefan Marx",
                        "owner_group": "corpdev",
                        "state": "open"
                    },
                    {
                        "id": "m:not_ea0yw2l8tk5hln#1",
                        "source": "granola",
                        "subject": "Granola auto link",
                        "topic": "Gamma",
                        "ask_date": "2026-12-03",
                        "summary": "Meeting ask without explicit link.",
                        "owner": "Stefan Marx",
                        "owner_group": "corpdev",
                        "state": "answered"
                    }
                ]
            }),
        )
        .unwrap();
        assert_eq!(rep.added, 3);

        let asks = list_tracker_asks(&conn, Some("bharat")).unwrap();
        assert_eq!(
            asks.iter().find(|a| a.id == "s:G010P3AFD2M:1795533409.961059").unwrap().url.as_deref(),
            Some("https://dd.enterprise.slack.com/archives/G010P3AFD2M/p1795533409961059")
        );
        assert_eq!(
            asks.iter().find(|a| a.id == "g:1a2513cfd8522a70#1").unwrap().url.as_deref(),
            Some("https://mail.google.com/mail/u/0/#all/1a2513cfd8522a70")
        );
        assert_eq!(
            asks.iter().find(|a| a.id == "m:not_ea0yw2l8tk5hln#1").unwrap().url.as_deref(),
            Some("https://notes.granola.ai/d/not_ea0yw2l8tk5hln")
        );

        // 2. Manually mark ask #1 as 'answered', ask #2 as 'mute', and ask #3 as 'snooze'
        set_tracker_ask_triage(
            &conn,
            &SetTrackerAskTriageInput {
                tracker_slug: Some("bharat".into()),
                id: "s:G010P3AFD2M:1795533409.961059".into(),
                triage_state: Some(Some("answered".into())),
                triage_snooze_until: None,
                triage_pinned: None,
                triage_note: None,
            },
        )
        .unwrap();
        set_tracker_ask_triage(
            &conn,
            &SetTrackerAskTriageInput {
                tracker_slug: Some("bharat".into()),
                id: "g:1a2513cfd8522a70#1".into(),
                triage_state: Some(Some("mute".into())),
                triage_snooze_until: None,
                triage_pinned: None,
                triage_note: None,
            },
        )
        .unwrap();
        set_tracker_ask_triage(
            &conn,
            &SetTrackerAskTriageInput {
                tracker_slug: Some("bharat".into()),
                id: "m:not_ea0yw2l8tk5hln#1".into(),
                triage_state: Some(Some("snooze".into())),
                triage_snooze_until: Some(Some("2027-01-01".into())),
                triage_pinned: None,
                triage_note: None,
            },
        )
        .unwrap();

        // 3. New activity via patches (response on #1, newer last_activity on #2) AND upsert (new followup on #3)
        //    must wake ALL THREE back to active!
        let wake_rep = merge_tracker_delta(
            &conn,
            "bharat",
            &json!({
                "patches": [
                    {
                        "id": "s:G010P3AFD2M:1795533409.961059",
                        "add_responses": [{ "who": "Jane", "group": "product", "date": "2026-12-08", "summary": "New reply arrived." }]
                    },
                    {
                        "id": "g:1a2513cfd8522a70#1",
                        "set": { "last_activity": "2026-12-08" }
                    }
                ],
                "upserts": [
                    {
                        "id": "m:not_ea0yw2l8tk5hln#1",
                        "source": "granola",
                        "last_activity": "2026-12-08",
                        "followup_notes": ["2026-12-08: Bharat asked again in sync."]
                    }
                ]
            }),
        )
        .unwrap();
        assert_eq!(wake_rep.woken, 3, "all 3 silenced/answered asks must wake on new activity");

        let after = list_tracker_asks(&conn, Some("bharat")).unwrap();
        let a1 = after.iter().find(|a| a.id == "s:G010P3AFD2M:1795533409.961059").unwrap();
        let a2 = after.iter().find(|a| a.id == "g:1a2513cfd8522a70#1").unwrap();
        let a3 = after.iter().find(|a| a.id == "m:not_ea0yw2l8tk5hln#1").unwrap();
        assert_eq!(a1.triage_state, None);
        assert_eq!(a2.triage_state, None);
        assert_eq!(a3.triage_state, None);
        assert_eq!(a3.triage_snooze_until, None);
        assert_eq!(a3.state, "open", "previously answered ask reopens on new activity");
    }
}
