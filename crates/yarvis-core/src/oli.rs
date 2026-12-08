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

pub const VALID_OLI_STATES: &[&str] = &["open", "in_progress", "answered", "passed", "fyi"];
pub const VALID_OLI_GROUPS: &[&str] = &["corpdev", "product", "eng", "sales", "other"];
pub const VALID_OLI_PEOPLE_GROUPS: &[&str] = &["corpdev", "product", "eng", "sales", "other", "exec"];
pub const VALID_OLI_TRIAGE_STATES: &[&str] = &["snooze", "mute", "answered"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliResponseItem {
    pub who: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliAskRecord {
    pub seq_id: i64,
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
    pub oli_seen_at: Option<String>,
    pub first_response_days: Option<i64>,
    pub responses: Vec<OliResponseItem>,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliTopicTriageRecord {
    pub topic: String,
    #[serde(default)]
    pub pinned: bool,
    pub muted: bool,
    pub note: String,
    pub note_seen_at: Option<String>,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliUpdateRecord {
    pub id: i64,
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
pub struct OliPersonRecord {
    pub name: String,
    pub owner_group: String,
    pub title: Option<String>,
    pub basis: Option<String>,
    #[serde(default)]
    pub notes: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliRunRecord {
    pub id: i64,
    pub run_at: String,
    pub kind: String,
    pub added: i64,
    pub changed: i64,
    pub updates_added: i64,
    pub problems: Vec<String>,
    pub cursors: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliDashboardState {
    pub asks: Vec<OliAskRecord>,
    pub topic_triage: Vec<OliTopicTriageRecord>,
    pub updates: Vec<OliUpdateRecord>,
    pub people: Vec<OliPersonRecord>,
    pub runs: Vec<OliRunRecord>,
    pub cursors: HashMap<String, String>,
    pub window: Value,
    pub unknown_people: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliImportReport {
    pub source_dir: String,
    pub asks_imported: usize,
    pub updates_imported: usize,
    pub people_imported: usize,
    pub runs_imported: usize,
    pub triage_imported: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliExportBundle {
    pub version: u32,
    pub exported_at: String,
    pub asks: Vec<OliAskRecord>,
    pub topic_triage: Vec<OliTopicTriageRecord>,
    pub updates: Vec<OliUpdateRecord>,
    pub people: Vec<OliPersonRecord>,
    pub runs: Vec<OliRunRecord>,
    pub cursors: HashMap<String, String>,
    pub window: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliExportReport {
    pub export_path: String,
    pub asks_count: usize,
    pub updates_count: usize,
    pub people_count: usize,
    pub runs_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliStatusReport {
    pub total_asks: i64,
    pub by_state: BTreeMap<String, i64>,
    pub total_updates: i64,
    pub total_people: i64,
    pub unknown_people_count: usize,
    pub unseen_notes_count: usize,
    pub cursors: HashMap<String, String>,
    pub last_run: Option<OliRunRecord>,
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
pub struct OliUnseenNote {
    pub key: String, // ask id OR "topic:<name>"
    pub note: String,
    pub updated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliRecheckReport {
    pub cursors: HashMap<String, String>,
    pub window: Value,
    pub live: Vec<OliRecheckLiveAsk>,
    pub unseen_notes: Vec<OliUnseenNote>,
    pub known_ids: Vec<String>,
    pub existing_topics: Vec<String>,
    pub unknown_people: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliSetAskTriageInput {
    pub id: String,
    /// Pass `Some(Some("snooze"|"mute"|"answered"))`, `Some(None)` to clear, or `None` to leave unchanged.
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
pub struct OliSetTopicTriageInput {
    pub topic: String,
    #[serde(default)]
    pub pinned: Option<bool>,
    #[serde(default)]
    pub muted: Option<bool>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OliPersonInput {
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
pub struct OliMergeReport {
    pub kind: String,
    pub added: usize,
    pub changed: usize,
    pub updates_added: usize,
    pub notes_marked_seen: usize,
    pub problems: Vec<String>,
    pub cursors: HashMap<String, String>,
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string()
}

fn opt_str_field(v: &Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn normalize_state(raw: &str) -> String {
    let l = raw.trim().to_lowercase();
    if VALID_OLI_STATES.contains(&l.as_str()) {
        l
    } else {
        "open".to_string()
    }
}

fn normalize_group(raw: &str) -> String {
    let l = raw.trim().to_lowercase();
    if VALID_OLI_GROUPS.contains(&l.as_str()) {
        l
    } else {
        "other".to_string()
    }
}

fn normalize_people_group(raw: &str) -> Result<String> {
    let l = raw.trim().to_lowercase();
    if VALID_OLI_PEOPLE_GROUPS.contains(&l.as_str()) {
        Ok(l)
    } else {
        Err(CoreError::Message(format!(
            "Invalid person group '{raw}': expected one of {}",
            VALID_OLI_PEOPLE_GROUPS.join(", ")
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

fn compute_first_response_days(ask_date: &str, responses: &[OliResponseItem]) -> Option<i64> {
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

fn row_to_ask(r: &rusqlite::Row<'_>) -> rusqlite::Result<OliAskRecord> {
    let also_raw: Option<String> = r.get(5)?;
    let to_raw: String = r.get(14)?;
    let resp_raw: String = r.get(26)?;
    let fu_raw: String = r.get(27)?;
    let fun_raw: String = r.get(28)?;
    let al_raw: String = r.get(29)?;
    let hist_raw: String = r.get(30)?;
    let thr_raw: Option<String> = r.get(31)?;
    let followup_notes: Vec<String> = serde_json::from_str(&fun_raw).unwrap_or_default();
    let followups = extract_followup_dates(&fu_raw, &followup_notes);

    Ok(OliAskRecord {
        seq_id: r.get(0)?,
        id: r.get(1)?,
        source: r.get(2)?,
        source_id: r.get(3)?,
        url: r.get(4)?,
        also: also_raw.and_then(|s| serde_json::from_str(&s).ok()),
        subject: r.get(6)?,
        topic: r.get(7)?,
        theme: r.get(8)?,
        company: r.get(9)?,
        ask_date: r.get(10)?,
        ask_type: r.get(11)?,
        summary: r.get(12)?,
        quote: r.get(13)?,
        to: serde_json::from_str(&to_raw).unwrap_or_default(),
        owner: r.get(15)?,
        owner_title: r.get(16)?,
        owner_group: r.get(17)?,
        state: r.get(18)?,
        interest: r.get(19)?,
        reaction: r.get(20)?,
        next_step: r.get(21)?,
        first_seen: r.get(22)?,
        last_activity: r.get(23)?,
        last_changed: r.get(24)?,
        oli_seen_at: r.get(25)?,
        first_response_days: r.get(38)?,
        responses: serde_json::from_str(&resp_raw).unwrap_or_default(),
        followups,
        followup_notes,
        aliases: serde_json::from_str(&al_raw).unwrap_or_default(),
        history: serde_json::from_str(&hist_raw).unwrap_or_default(),
        thread: thr_raw.and_then(|s| serde_json::from_str(&s).ok()),
        triage_state: r.get(32)?,
        triage_snooze_until: r.get(33)?,
        triage_pinned: r.get::<_, i64>(34)? != 0,
        triage_note: r.get(35)?,
        triage_note_seen_at: r.get(36)?,
        triage_updated_at: r.get(37)?,
        updated_at: r.get(39)?,
    })
}

const ASK_SELECT_COLS: &str = "
    seq_id, id, source, source_id, url, also_json, subject, topic, theme, company,
    ask_date, ask_type, summary, quote, to_json, owner, owner_title, owner_group,
    state, interest, reaction, next_step, first_seen, last_activity, last_changed, oli_seen_at,
    responses_json, followups_json, followup_notes_json, aliases_json, history_json, thread_json,
    triage_state, triage_snooze_until, triage_pinned, triage_note, triage_note_seen_at, triage_updated_at,
    first_response_days, updated_at
";

pub fn load_oli_cursors(conn: &Connection) -> HashMap<String, String> {
    conn.query_row(
        "SELECT value_json FROM oli_meta WHERE key = 'cursors'",
        [],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .and_then(|raw| serde_json::from_str(&raw).ok())
    .unwrap_or_default()
}

pub fn load_oli_window(conn: &Connection) -> Value {
    conn.query_row(
        "SELECT value_json FROM oli_meta WHERE key = 'window'",
        [],
        |r| r.get::<_, String>(0),
    )
    .ok()
    .and_then(|raw| serde_json::from_str(&raw).ok())
    .unwrap_or_else(|| json!({}))
}

fn save_oli_meta(conn: &Connection, key: &str, value: &Value) -> Result<()> {
    conn.execute(
        "INSERT INTO oli_meta (key, value_json, updated_at) VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        params![key, serde_json::to_string(value)?, now_utc()],
    )?;
    Ok(())
}

fn upsert_ask_value(conn: &Connection, v: &Value, preserve_triage: bool) -> Result<bool> {
    let id = str_field(v, "id");
    if id.is_empty() {
        return Err(CoreError::Message("Oli ask missing required 'id'".into()));
    }
    let existed: bool = conn
        .query_row("SELECT EXISTS(SELECT 1 FROM oli_asks WHERE id = ?1)", params![id], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap_or(0)
        != 0;

    let now = now_utc();
    let source = {
        let s = str_field(v, "source");
        if s.is_empty() { "gmail".into() } else { s }
    };
    let source_id = str_field(v, "source_id");
    let url = opt_str_field(v, "url");
    let also_json = v
        .get("also")
        .filter(|x| !x.is_null())
        .map(|x| serde_json::to_string(x).unwrap_or_default());
    let subject = str_field(v, "subject");
    let topic = str_field(v, "topic");
    let theme = {
        let t = str_field(v, "theme");
        if t.is_empty() { "Other".into() } else { t }
    };
    let company = opt_str_field(v, "company");
    let ask_date = str_field(v, "date");
    let ask_type = {
        let t = str_field(v, "type");
        if t.is_empty() { "question".into() } else { t }
    };
    let summary = str_field(v, "summary");
    let quote = str_field(v, "quote");
    let to_json = serde_json::to_string(v.get("to").unwrap_or(&json!([])))?;
    let owner = str_field(v, "owner");
    let owner_title = opt_str_field(v, "ownerTitle");
    let owner_group = normalize_group(&str_field(v, "group"));
    let state = normalize_state(&str_field(v, "state"));
    let interest = {
        let i = str_field(v, "interest");
        if i.is_empty() { "medium".into() } else { i }
    };
    let reaction = opt_str_field(v, "reaction");
    let next_step = opt_str_field(v, "next");
    let first_seen = {
        let fs = str_field(v, "firstSeen");
        if fs.is_empty() { now.clone() } else { fs }
    };
    let last_activity = {
        let l = str_field(v, "last");
        if l.is_empty() { ask_date.clone() } else { l }
    };
    let last_changed = {
        let lc = str_field(v, "lastChanged");
        if lc.is_empty() { now.clone() } else { lc }
    };
    let oli_seen_at = opt_str_field(v, "oliSeenAt");

    let responses: Vec<OliResponseItem> = v
        .get("responses")
        .and_then(|x| serde_json::from_value(x.clone()).ok())
        .unwrap_or_default();
    let first_response_days = v
        .get("firstResponseDays")
        .and_then(Value::as_i64)
        .or_else(|| compute_first_response_days(&ask_date, &responses));
    let responses_json = serde_json::to_string(&responses)?;
    let followup_notes_vec: Vec<String> = v
        .get("followupNotes")
        .and_then(|x| serde_json::from_value(x.clone()).ok())
        .unwrap_or_default();
    let raw_fu_str = serde_json::to_string(v.get("followups").unwrap_or(&json!([])))?;
    let followups_dates = extract_followup_dates(&raw_fu_str, &followup_notes_vec);
    let followups_json = serde_json::to_string(&followups_dates)?;
    let followup_notes_json = serde_json::to_string(&followup_notes_vec)?;
    let aliases_json = serde_json::to_string(v.get("aliases").unwrap_or(&json!([])))?;
    let history_json = serde_json::to_string(v.get("history").unwrap_or(&json!([])))?;
    let thread_json = v
        .get("thread")
        .filter(|x| !x.is_null())
        .map(|x| serde_json::to_string(x).unwrap_or_default());

    if preserve_triage {
        conn.execute(
            "INSERT INTO oli_asks (
                id, source, source_id, url, also_json, subject, topic, theme, company,
                ask_date, ask_type, summary, quote, to_json, owner, owner_title, owner_group,
                state, interest, reaction, next_step, first_seen, last_activity, last_changed, oli_seen_at,
                first_response_days, responses_json, followups_json, followup_notes_json, aliases_json,
                history_json, thread_json, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25,
                ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33
             )
             ON CONFLICT(id) DO UPDATE SET
                source = excluded.source,
                source_id = CASE WHEN excluded.source_id = '' THEN oli_asks.source_id ELSE excluded.source_id END,
                url = COALESCE(excluded.url, oli_asks.url),
                also_json = COALESCE(excluded.also_json, oli_asks.also_json),
                subject = CASE WHEN excluded.subject = '' THEN oli_asks.subject ELSE excluded.subject END,
                topic = CASE WHEN excluded.topic = '' THEN oli_asks.topic ELSE excluded.topic END,
                theme = excluded.theme,
                company = COALESCE(excluded.company, oli_asks.company),
                ask_date = CASE WHEN excluded.ask_date = '' THEN oli_asks.ask_date ELSE excluded.ask_date END,
                ask_type = excluded.ask_type,
                summary = CASE WHEN excluded.summary = '' THEN oli_asks.summary ELSE excluded.summary END,
                quote = CASE WHEN excluded.quote = '' THEN oli_asks.quote ELSE excluded.quote END,
                to_json = excluded.to_json,
                owner = CASE WHEN excluded.owner = '' THEN oli_asks.owner ELSE excluded.owner END,
                owner_title = COALESCE(excluded.owner_title, oli_asks.owner_title),
                owner_group = excluded.owner_group,
                state = excluded.state,
                interest = excluded.interest,
                reaction = COALESCE(excluded.reaction, oli_asks.reaction),
                next_step = COALESCE(excluded.next_step, oli_asks.next_step),
                last_activity = excluded.last_activity,
                last_changed = excluded.last_changed,
                oli_seen_at = COALESCE(excluded.oli_seen_at, oli_asks.oli_seen_at),
                first_response_days = COALESCE(excluded.first_response_days, oli_asks.first_response_days),
                responses_json = excluded.responses_json,
                followups_json = excluded.followups_json,
                followup_notes_json = excluded.followup_notes_json,
                aliases_json = excluded.aliases_json,
                history_json = excluded.history_json,
                thread_json = COALESCE(excluded.thread_json, oli_asks.thread_json),
                updated_at = excluded.updated_at",
            params![
                id, source, source_id, url, also_json, subject, topic, theme, company,
                ask_date, ask_type, summary, quote, to_json, owner, owner_title, owner_group,
                state, interest, reaction, next_step, first_seen, last_activity, last_changed, oli_seen_at,
                first_response_days, responses_json, followups_json, followup_notes_json, aliases_json,
                history_json, thread_json, now
            ],
        )?;
    }

    Ok(!existed)
}

/// One-shot idempotent importer migrating ~/claude-chats/apps/oli-ask-tracker/state/*.json into SQLite.
pub fn import_oli_json_dir<P: AsRef<Path>>(conn: &Connection, dir: P) -> Result<OliImportReport> {
    let root = expand_tilde(&dir.as_ref().to_string_lossy());
    if !root.is_dir() {
        return Err(CoreError::Message(format!(
            "Oli state directory not found: {}",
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

    // 1. asks.json
    let asks_path = root.join("asks.json");
    if asks_path.is_file() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(&asks_path)?)?;
        if let Some(arr) = raw.get("asks").and_then(Value::as_array) {
            for a in arr {
                upsert_ask_value(&tx, a, true)?;
                asks_imported += 1;
            }
        }
    }

    // 2. updates.json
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
                    "INSERT INTO oli_updates (dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                     ON CONFLICT(dedup_key) DO UPDATE SET
                        summary = excluded.summary,
                        company = COALESCE(excluded.company, oli_updates.company)",
                    params![key, topic, company, udate, who, grp, summary, url, source, meeting, first_seen],
                )?;
                updates_imported += 1;
            }
        }
    }

    // 3. people.json
    let people_path = root.join("people.json");
    if people_path.is_file() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(&people_path)?)?;
        if let Some(obj) = raw.get("people").and_then(Value::as_object) {
            for (name, pval) in obj {
                let grp = normalize_people_group(&str_field(pval, "group")).unwrap_or_else(|_| "other".into());
                let title = opt_str_field(pval, "title");
                let basis = opt_str_field(pval, "basis");
                tx.execute(
                    "INSERT INTO oli_people (name, owner_group, title, basis, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5)
                     ON CONFLICT(name) DO UPDATE SET
                        owner_group = excluded.owner_group,
                        title = COALESCE(excluded.title, oli_people.title),
                        basis = COALESCE(excluded.basis, oli_people.basis),
                        updated_at = excluded.updated_at",
                    params![name.trim(), grp, title, basis, now],
                )?;
                people_imported += 1;
            }
        }
    }

    // 4. meta.json (runs + cursors + window)
    let meta_path = root.join("meta.json");
    if meta_path.is_file() {
        let raw: Value = serde_json::from_str(&fs::read_to_string(&meta_path)?)?;
        if let Some(cursors) = raw.get("cursors") {
            save_oli_meta(&tx, "cursors", cursors)?;
        }
        if let Some(window) = raw.get("window") {
            save_oli_meta(&tx, "window", window)?;
        }
        if let Some(runs) = raw.get("runs").and_then(Value::as_array) {
            // Avoid duplicating runs on repeat import by checking run_at
            for r in runs {
                let run_at = str_field(r, "at");
                if run_at.is_empty() { continue; }
                let exists: i64 = tx
                    .query_row("SELECT COUNT(*) FROM oli_runs WHERE run_at = ?1", params![run_at], |row| row.get(0))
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
                    "INSERT INTO oli_runs (run_at, kind, added, changed, updates_added, problems_json, cursors_json)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![run_at, kind, added, changed, updates_added, problems_json, cursors_json],
                )?;
                runs_imported += 1;
            }
        }
    }

    // 5. Optional triage.json (user-owned flags & notes)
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
                        "UPDATE oli_asks
                         SET triage_state = ?1, triage_snooze_until = ?2, triage_pinned = ?3,
                             triage_note = ?4, triage_note_seen_at = ?5, triage_updated_at = ?6
                         WHERE id = ?7",
                        params![st, snooze_until, if pinned { 1 } else { 0 }, note, seen_at, upd, ask_id],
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
                        "INSERT INTO oli_topic_triage (topic, muted, note, note_seen_at, updated_at)
                         VALUES (?1, ?2, ?3, ?4, ?5)
                         ON CONFLICT(topic) DO UPDATE SET
                            muted = excluded.muted, note = excluded.note,
                            note_seen_at = excluded.note_seen_at, updated_at = excluded.updated_at",
                        params![topic, if muted { 1 } else { 0 }, note, seen_at, upd],
                    )?;
                    triage_imported += 1;
                }
            }
        }
    }

    rebuild_search_index(&tx)?;
    tx.commit()?;

    Ok(OliImportReport {
        source_dir: root.to_string_lossy().to_string(),
        asks_imported,
        updates_imported,
        people_imported,
        runs_imported,
        triage_imported,
    })
}

/// Atomically export all Oli Ask Tracker tables (asks incl. user triage, topic triage, updates,
/// people, runs, cursors & window) to a single portable JSON backup file.
pub fn export_oli_json_file<P: AsRef<Path>>(conn: &Connection, dest: P) -> Result<OliExportReport> {
    let target = expand_tilde(&dest.as_ref().to_string_lossy());
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    let state = get_oli_dashboard_data(conn)?;
    let bundle = OliExportBundle {
        version: 1,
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

    Ok(OliExportReport {
        export_path: target.to_string_lossy().to_string(),
        asks_count: bundle.asks.len(),
        updates_count: bundle.updates.len(),
        people_count: bundle.people.len(),
        runs_count: bundle.runs.len(),
    })
}

/// Import Oli Ask Tracker data from EITHER an exported JSON bundle file (`~/.yarvis/oli-backup.json`)
/// OR a legacy `oli-ask-tracker/state/` directory.
pub fn import_oli_from_path<P: AsRef<Path>>(conn: &Connection, path: P) -> Result<OliImportReport> {
    let resolved = expand_tilde(&path.as_ref().to_string_lossy());
    if resolved.is_dir() {
        return import_oli_json_dir(conn, &resolved);
    }
    if !resolved.is_file() {
        return Err(CoreError::Message(format!(
            "Oli import path not found: {}",
            resolved.display()
        )));
    }

    let bundle: OliExportBundle = serde_json::from_str(&fs::read_to_string(&resolved)?)?;
    let now = now_utc();
    let tx = conn.unchecked_transaction()?;

    let mut asks_imported = 0usize;
    let mut updates_imported = 0usize;
    let mut people_imported = 0usize;
    let mut runs_imported = 0usize;
    let mut triage_imported = 0usize;

    for a in &bundle.asks {
        let also_json = a
            .also
            .as_ref()
            .map(|v| serde_json::to_string(v).unwrap_or_default());
        let thread_json = a
            .thread
            .as_ref()
            .map(|v| serde_json::to_string(v).unwrap_or_default());
        tx.execute(
            "INSERT INTO oli_asks (
                id, source, source_id, url, also_json, subject, topic, theme, company,
                ask_date, ask_type, summary, quote, to_json, owner, owner_title, owner_group,
                state, interest, reaction, next_step, first_seen, last_activity, last_changed, oli_seen_at,
                first_response_days, responses_json, followups_json, followup_notes_json, aliases_json,
                history_json, thread_json, triage_state, triage_snooze_until, triage_pinned,
                triage_note, triage_note_seen_at, triage_updated_at, updated_at
             ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17,
                ?18, ?19, ?20, ?21, ?22, ?23, ?24, ?25,
                ?26, ?27, ?28, ?29, ?30, ?31, ?32, ?33, ?34, ?35,
                ?36, ?37, ?38, ?39
             )
             ON CONFLICT(id) DO UPDATE SET
                source = excluded.source, source_id = excluded.source_id, url = excluded.url,
                also_json = excluded.also_json, subject = excluded.subject, topic = excluded.topic,
                theme = excluded.theme, company = excluded.company, ask_date = excluded.ask_date,
                ask_type = excluded.ask_type, summary = excluded.summary, quote = excluded.quote,
                to_json = excluded.to_json, owner = excluded.owner, owner_title = excluded.owner_title,
                owner_group = excluded.owner_group, state = excluded.state, interest = excluded.interest,
                reaction = excluded.reaction, next_step = excluded.next_step, last_activity = excluded.last_activity,
                last_changed = excluded.last_changed, oli_seen_at = excluded.oli_seen_at,
                first_response_days = excluded.first_response_days, responses_json = excluded.responses_json,
                followups_json = excluded.followups_json, followup_notes_json = excluded.followup_notes_json,
                aliases_json = excluded.aliases_json, history_json = excluded.history_json,
                thread_json = excluded.thread_json, triage_state = excluded.triage_state,
                triage_snooze_until = excluded.triage_snooze_until, triage_pinned = excluded.triage_pinned,
                triage_note = excluded.triage_note, triage_note_seen_at = excluded.triage_note_seen_at,
                triage_updated_at = excluded.triage_updated_at, updated_at = excluded.updated_at",
            params![
                a.id, a.source, a.source_id, a.url, also_json, a.subject, a.topic, a.theme, a.company,
                a.ask_date, a.ask_type, a.summary, a.quote, serde_json::to_string(&a.to)?,
                a.owner, a.owner_title, a.owner_group, a.state, a.interest, a.reaction, a.next_step,
                a.first_seen, a.last_activity, a.last_changed, a.oli_seen_at, a.first_response_days,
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
            "INSERT INTO oli_topic_triage (topic, pinned, muted, note, note_seen_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(topic) DO UPDATE SET
                pinned = excluded.pinned, muted = excluded.muted, note = excluded.note,
                note_seen_at = excluded.note_seen_at, updated_at = excluded.updated_at",
            params![
                tt.topic,
                if tt.pinned { 1 } else { 0 },
                if tt.muted { 1 } else { 0 },
                tt.note,
                tt.note_seen_at,
                tt.updated_at
            ],
        )?;
        triage_imported += 1;
    }

    for u in &bundle.updates {
        tx.execute(
            "INSERT INTO oli_updates (dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(dedup_key) DO UPDATE SET summary = excluded.summary",
            params![
                u.dedup_key, u.topic, u.company, u.update_date, u.who, u.owner_group,
                u.summary, u.url, u.source, u.meeting, u.first_seen
            ],
        )?;
        updates_imported += 1;
    }

    for p in &bundle.people {
        tx.execute(
            "INSERT INTO oli_people (name, owner_group, title, basis, notes, updated_at)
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
            .query_row("SELECT COUNT(*) FROM oli_runs WHERE run_at = ?1", params![r.run_at], |row| row.get(0))
            .unwrap_or(0);
        if exists == 0 {
            tx.execute(
                "INSERT INTO oli_runs (run_at, kind, added, changed, updates_added, problems_json, cursors_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    r.run_at, r.kind, r.added, r.changed, r.updates_added,
                    serde_json::to_string(&r.problems)?, serde_json::to_string(&r.cursors)?
                ],
            )?;
            runs_imported += 1;
        }
    }

    if !bundle.cursors.is_empty() {
        save_oli_meta(&tx, "cursors", &json!(bundle.cursors))?;
    }
    if !bundle.window.is_null() {
        save_oli_meta(&tx, "window", &bundle.window)?;
    }

    rebuild_search_index(&tx)?;
    tx.commit()?;

    Ok(OliImportReport {
        source_dir: resolved.to_string_lossy().to_string(),
        asks_imported,
        updates_imported,
        people_imported,
        runs_imported,
        triage_imported,
    })
}

pub fn list_oli_asks(conn: &Connection) -> Result<Vec<OliAskRecord>> {
    let sql = format!(
        "SELECT {ASK_SELECT_COLS} FROM oli_asks
         ORDER BY triage_pinned DESC,
                  CASE state WHEN 'open' THEN 0 WHEN 'in_progress' THEN 1 WHEN 'fyi' THEN 2 WHEN 'answered' THEN 3 ELSE 4 END,
                  ask_date DESC, seq_id DESC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map([], row_to_ask)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn list_oli_unknown_people(conn: &Connection) -> Result<Vec<String>> {
    let mut known: HashSet<String> = HashSet::new();
    let mut stmt = conn.prepare("SELECT name FROM oli_people")?;
    for n in stmt.query_map([], |r| r.get::<_, String>(0))?.flatten() {
        known.insert(n.trim().to_lowercase());
    }

    let mut seen: BTreeSet<String> = BTreeSet::new();
    for ask in list_oli_asks(conn)? {
        if !ask.owner.trim().is_empty() && !known.contains(&ask.owner.trim().to_lowercase()) {
            seen.insert(ask.owner.trim().to_string());
        }
        for r in &ask.responses {
            if !r.who.trim().is_empty() && !known.contains(&r.who.trim().to_lowercase()) {
                seen.insert(r.who.trim().to_string());
            }
        }
    }
    let mut u_stmt = conn.prepare("SELECT DISTINCT who FROM oli_updates WHERE who != ''")?;
    for who in u_stmt.query_map([], |r| r.get::<_, String>(0))?.flatten() {
        if !known.contains(&who.trim().to_lowercase()) {
            seen.insert(who.trim().to_string());
        }
    }
    // Filter out Oli himself & generic group labels
    seen.retain(|n| {
        let l = n.to_lowercase();
        l != "olivier pomel" && l != "oli" && l != "corp dev team" && l != "unknown"
    });
    Ok(seen.into_iter().collect())
}

pub fn set_oli_people(conn: &Connection, people: &[OliPersonInput]) -> Result<usize> {
    let now = now_utc();
    let tx = conn.unchecked_transaction()?;
    let mut saved = 0usize;
    for p in people {
        let name = p.name.trim();
        if name.is_empty() { continue; }
        let grp = normalize_people_group(&p.group)?;
        let notes = p.notes.as_deref().map(str::trim);
        tx.execute(
            "INSERT INTO oli_people (name, owner_group, title, basis, notes, updated_at)
             VALUES (?1, ?2, ?3, ?4, COALESCE(?5, ''), ?6)
             ON CONFLICT(name) DO UPDATE SET
                owner_group = excluded.owner_group,
                title = COALESCE(excluded.title, oli_people.title),
                basis = COALESCE(excluded.basis, oli_people.basis),
                notes = CASE WHEN ?5 IS NULL THEN oli_people.notes ELSE ?5 END,
                updated_at = excluded.updated_at",
            params![name, grp, p.title.as_deref(), p.basis.as_deref(), notes, now],
        )?;
        saved += 1;
    }
    tx.commit()?;
    Ok(saved)
}

pub fn set_oli_ask_triage(conn: &Connection, input: &OliSetAskTriageInput) -> Result<OliAskRecord> {
    let sql_get = format!("SELECT {ASK_SELECT_COLS} FROM oli_asks WHERE id = ?1");
    let existing = conn
        .query_row(&sql_get, params![input.id.trim()], row_to_ask)
        .optional()?
        .ok_or_else(|| CoreError::Message(format!("Oli ask '{}' not found", input.id)))?;

    let next_state = match &input.triage_state {
        Some(Some(raw)) => {
            let s = raw.trim().to_lowercase();
            if !VALID_OLI_TRIAGE_STATES.contains(&s.as_str()) {
                return Err(CoreError::Message(format!(
                    "Invalid triage_state '{raw}': expected one of {}",
                    VALID_OLI_TRIAGE_STATES.join(", ")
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
            // Reset seen_at whenever Stefan edits the note so the next refresh picks it up!
            let seen = if trimmed != existing.triage_note { None } else { existing.triage_note_seen_at };
            (trimmed, seen)
        }
        None => (existing.triage_note, existing.triage_note_seen_at),
    };

    let now = now_utc();
    conn.execute(
        "UPDATE oli_asks
         SET triage_state = ?1, triage_snooze_until = ?2, triage_pinned = ?3,
             triage_note = ?4, triage_note_seen_at = ?5, triage_updated_at = ?6, updated_at = ?6
         WHERE id = ?7",
        params![
            next_state,
            next_until,
            if next_pinned { 1 } else { 0 },
            next_note,
            next_seen_at,
            now,
            existing.id
        ],
    )?;

    conn.query_row(&sql_get, params![existing.id], row_to_ask)
        .map_err(Into::into)
}

pub fn set_oli_topic_triage(
    conn: &Connection,
    input: &OliSetTopicTriageInput,
) -> Result<OliTopicTriageRecord> {
    let topic = input.topic.trim();
    if topic.is_empty() {
        return Err(CoreError::Message("Topic cannot be empty".into()));
    }
    let existing: Option<OliTopicTriageRecord> = conn
        .query_row(
            "SELECT topic, pinned, muted, note, note_seen_at, updated_at FROM oli_topic_triage WHERE topic = ?1",
            params![topic],
            |r| {
                Ok(OliTopicTriageRecord {
                    topic: r.get(0)?,
                    pinned: r.get::<_, i64>(1)? != 0,
                    muted: r.get::<_, i64>(2)? != 0,
                    note: r.get(3)?,
                    note_seen_at: r.get(4)?,
                    updated_at: r.get(5)?,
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
        "INSERT INTO oli_topic_triage (topic, pinned, muted, note, note_seen_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(topic) DO UPDATE SET
            pinned = excluded.pinned, muted = excluded.muted, note = excluded.note,
            note_seen_at = excluded.note_seen_at, updated_at = excluded.updated_at",
        params![
            topic,
            if pinned { 1 } else { 0 },
            if muted { 1 } else { 0 },
            note,
            seen_at,
            now
        ],
    )?;

    Ok(OliTopicTriageRecord {
        topic: topic.to_string(),
        pinned,
        muted,
        note,
        note_seen_at: seen_at,
        updated_at: now,
    })
}

pub fn get_oli_recheck(conn: &Connection, include_stale: bool) -> Result<OliRecheckReport> {
    let asks = list_oli_asks(conn)?;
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
            unseen_notes.push(OliUnseenNote {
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
                responses: a
                    .responses
                    .iter()
                    .map(|r| (r.who.clone(), r.date.clone()))
                    .collect(),
                followups: a.followups.clone(),
                triage_state: a.triage_state.clone(),
                triage_pinned: a.triage_pinned,
            });
        }
    }

    let mut t_stmt = conn.prepare(
        "SELECT topic, note, updated_at FROM oli_topic_triage WHERE note != '' AND note_seen_at IS NULL",
    )?;
    for row in t_stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .flatten()
    {
        unseen_notes.push(OliUnseenNote {
            key: format!("topic:{}", row.0),
            note: row.1,
            updated_at: Some(row.2),
        });
    }

    let unknown_people = list_oli_unknown_people(conn)?;

    Ok(OliRecheckReport {
        cursors: load_oli_cursors(conn),
        window: load_oli_window(conn),
        live,
        unseen_notes,
        known_ids,
        existing_topics: topics.into_iter().collect(),
        unknown_people,
    })
}

/// Apply an incremental or sweep refresh delta cleanly to SQLite, preserving user triage state
/// (while waking snoozed/muted asks when Oli adds a fresh follow-up note).
pub fn merge_oli_delta(conn: &Connection, delta: &Value) -> Result<OliMergeReport> {
    let kind = {
        let k = str_field(delta, "kind");
        if k.is_empty() { "incremental".into() } else { k }
    };
    let now = now_utc();
    let mut added = 0usize;
    let mut changed = 0usize;
    let mut updates_added = 0usize;
    let mut notes_marked_seen = 0usize;
    let mut problems: Vec<String> = Vec::new();

    let tx = conn.unchecked_transaction()?;

    // 1. Upserts (new asks)
    if let Some(upserts) = delta.get("upserts").and_then(Value::as_array) {
        for u in upserts {
            match upsert_ask_value(&tx, u, true) {
                Ok(true) => added += 1,
                Ok(false) => changed += 1,
                Err(e) => problems.push(format!("upsert error: {e}")),
            }
        }
    }

    // 2. Patches (existing asks)
    if let Some(patches) = delta.get("patches").and_then(Value::as_array) {
        let sql_get = format!("SELECT {ASK_SELECT_COLS} FROM oli_asks WHERE id = ?1");
        for p in patches {
            let id = str_field(p, "id");
            if id.is_empty() {
                problems.push("patch missing id".into());
                continue;
            }
            let Ok(Some(mut ask)) = tx.query_row(&sql_get, params![id], row_to_ask).optional() else {
                problems.push(format!("patch target '{id}' not found"));
                continue;
            };

            let mut touched = false;
            let mut oli_pushed = false;

            if let Some(set_obj) = p.get("set").and_then(Value::as_object) {
                for (k, val) in set_obj {
                    let s = val.as_str().map(str::trim);
                    match k.as_str() {
                        "state" => {
                            if let Some(st) = s {
                                let ns = normalize_state(st);
                                if ns != ask.state {
                                    ask.history.push(json!({ "at": now, "from": ask.state, "to": ns }));
                                    ask.state = ns;
                                    touched = true;
                                }
                            }
                        }
                        "topic" => if let Some(v) = s { ask.topic = v.into(); touched = true; },
                        "theme" => if let Some(v) = s { ask.theme = v.into(); touched = true; },
                        "company" => { ask.company = s.filter(|x| !x.is_empty()).map(str::to_string); touched = true; }
                        "summary" => if let Some(v) = s { ask.summary = v.into(); touched = true; },
                        "owner" => if let Some(v) = s { ask.owner = v.into(); touched = true; },
                        "ownerTitle" => { ask.owner_title = s.filter(|x| !x.is_empty()).map(str::to_string); touched = true; }
                        "group" => if let Some(v) = s { ask.owner_group = normalize_group(v); touched = true; },
                        "interest" => if let Some(v) = s { ask.interest = v.into(); touched = true; },
                        "last" => if let Some(v) = s { ask.last_activity = v.into(); touched = true; },
                        "next" => { ask.next_step = s.filter(|x| !x.is_empty()).map(str::to_string); touched = true; }
                        "reaction" => { ask.reaction = s.filter(|x| !x.is_empty()).map(str::to_string); touched = true; }
                        "url" => { ask.url = s.filter(|x| !x.is_empty()).map(str::to_string); touched = true; }
                        _ => {}
                    }
                }
            }

            if let Some(add_resp) = p.get("add_responses").and_then(Value::as_array) {
                for rv in add_resp {
                    if let Ok(item) = serde_json::from_value::<OliResponseItem>(rv.clone()) {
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
                            // Extract leading YYYY-MM-DD into followups[] if present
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
                            oli_pushed = true;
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
                // Oli follow-up wakes up a snoozed or muted ask (matches REFRESH.md!)
                if oli_pushed
                    && matches!(ask.triage_state.as_deref(), Some("snooze") | Some("mute"))
                {
                    ask.triage_state = None;
                    ask.triage_snooze_until = None;
                }
                let frd = compute_first_response_days(&ask.ask_date, &ask.responses)
                    .or(ask.first_response_days);
                tx.execute(
                    "UPDATE oli_asks SET
                        state = ?1, topic = ?2, theme = ?3, company = ?4, summary = ?5,
                        owner = ?6, owner_title = ?7, owner_group = ?8, interest = ?9,
                        last_activity = ?10, last_changed = ?11, next_step = ?12, reaction = ?13,
                        url = ?14, first_response_days = ?15, responses_json = ?16,
                        followups_json = ?17, followup_notes_json = ?18, aliases_json = ?19,
                        history_json = ?20, triage_state = ?21, triage_snooze_until = ?22,
                        updated_at = ?23
                     WHERE id = ?24",
                    params![
                        ask.state,
                        ask.topic,
                        ask.theme,
                        ask.company,
                        ask.summary,
                        ask.owner,
                        ask.owner_title,
                        ask.owner_group,
                        ask.interest,
                        ask.last_activity,
                        now,
                        ask.next_step,
                        ask.reaction,
                        ask.url,
                        frd,
                        serde_json::to_string(&ask.responses)?,
                        serde_json::to_string(&ask.followups)?,
                        serde_json::to_string(&ask.followup_notes)?,
                        serde_json::to_string(&ask.aliases)?,
                        serde_json::to_string(&ask.history)?,
                        ask.triage_state,
                        ask.triage_snooze_until,
                        now,
                        ask.id
                    ],
                )?;
                changed += 1;
            }
        }
    }

    // 3. Progress updates
    if let Some(upds) = delta.get("updates").and_then(Value::as_array) {
        for u in upds {
            let topic = str_field(u, "topic");
            let company = opt_str_field(u, "company");
            let udate = str_field(u, "date");
            let who = str_field(u, "who");
            let grp = normalize_group(&str_field(u, "group"));
            let summary = str_field(u, "summary");
            if summary.is_empty() { continue; }
            let url = opt_str_field(u, "url");
            let source = {
                let s = str_field(u, "source");
                if s.is_empty() { "slack".into() } else { s }
            };
            let meeting = opt_str_field(u, "meeting");
            let key = compute_update_dedup_key(&source, &udate, &who, &topic, url.as_deref(), &summary);
            let n = tx.execute(
                "INSERT OR IGNORE INTO oli_updates
                    (dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![key, topic, company, udate, who, grp, summary, url, source, meeting, now],
            )?;
            if n > 0 {
                updates_added += 1;
            }
        }
    }

    // 4. Mark Stefan's triage notes seen
    if let Some(seen_arr) = delta.get("notes_seen").and_then(Value::as_array) {
        for sv in seen_arr {
            let Some(k) = sv.as_str().map(str::trim).filter(|s| !s.is_empty()) else { continue };
            if let Some(topic) = k.strip_prefix("topic:") {
                let n = tx.execute(
                    "UPDATE oli_topic_triage SET note_seen_at = ?1, updated_at = ?1 WHERE topic = ?2",
                    params![now, topic],
                )?;
                notes_marked_seen += n;
            } else {
                let n = tx.execute(
                    "UPDATE oli_asks SET triage_note_seen_at = ?1, updated_at = ?1 WHERE id = ?2",
                    params![now, k],
                )?;
                notes_marked_seen += n;
            }
        }
    }

    // 5. Update cursors & record run
    let mut cursors = load_oli_cursors(&tx);
    if let Some(c_obj) = delta.get("cursors").and_then(Value::as_object) {
        for (k, v) in c_obj {
            if let Some(s) = v.as_str().map(str::trim).filter(|x| !x.is_empty()) {
                cursors.insert(k.clone(), s.to_string());
            }
        }
        save_oli_meta(&tx, "cursors", &json!(cursors))?;
    }

    tx.execute(
        "INSERT INTO oli_runs (run_at, kind, added, changed, updates_added, problems_json, cursors_json)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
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

    Ok(OliMergeReport {
        kind,
        added,
        changed,
        updates_added,
        notes_marked_seen,
        problems,
        cursors,
    })
}

pub fn get_oli_status(conn: &Connection) -> Result<OliStatusReport> {
    let mut by_state = BTreeMap::new();
    let mut total_asks = 0i64;
    let mut stmt = conn.prepare("SELECT state, COUNT(*) FROM oli_asks GROUP BY state")?;
    for row in stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
        .flatten()
    {
        total_asks += row.1;
        by_state.insert(row.0, row.1);
    }

    let total_updates: i64 = conn
        .query_row("SELECT COUNT(*) FROM oli_updates", [], |r| r.get(0))
        .unwrap_or(0);
    let total_people: i64 = conn
        .query_row("SELECT COUNT(*) FROM oli_people", [], |r| r.get(0))
        .unwrap_or(0);
    let unseen_notes_asks: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM oli_asks WHERE triage_note != '' AND triage_note_seen_at IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let unseen_notes_topics: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM oli_topic_triage WHERE note != '' AND note_seen_at IS NULL",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let last_run: Option<OliRunRecord> = conn
        .query_row(
            "SELECT id, run_at, kind, added, changed, updates_added, problems_json, cursors_json
             FROM oli_runs ORDER BY run_at DESC, id DESC LIMIT 1",
            [],
            |r| {
                let pr: String = r.get(6)?;
                let cr: String = r.get(7)?;
                Ok(OliRunRecord {
                    id: r.get(0)?,
                    run_at: r.get(1)?,
                    kind: r.get(2)?,
                    added: r.get(3)?,
                    changed: r.get(4)?,
                    updates_added: r.get(5)?,
                    problems: serde_json::from_str(&pr).unwrap_or_default(),
                    cursors: serde_json::from_str(&cr).unwrap_or_default(),
                })
            },
        )
        .optional()?;

    let unknown_people = list_oli_unknown_people(conn)?;

    Ok(OliStatusReport {
        total_asks,
        by_state,
        total_updates,
        total_people,
        unknown_people_count: unknown_people.len(),
        unseen_notes_count: (unseen_notes_asks + unseen_notes_topics) as usize,
        cursors: load_oli_cursors(conn),
        last_run,
    })
}

pub fn get_oli_dashboard_data(conn: &Connection) -> Result<OliDashboardState> {
    let asks = list_oli_asks(conn)?;

    let mut tt_stmt = conn.prepare(
        "SELECT topic, pinned, muted, note, note_seen_at, updated_at FROM oli_topic_triage ORDER BY topic ASC",
    )?;
    let topic_triage = tt_stmt
        .query_map([], |r| {
            Ok(OliTopicTriageRecord {
                topic: r.get(0)?,
                pinned: r.get::<_, i64>(1)? != 0,
                muted: r.get::<_, i64>(2)? != 0,
                note: r.get(3)?,
                note_seen_at: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut u_stmt = conn.prepare(
        "SELECT id, dedup_key, topic, company, update_date, who, owner_group, summary, url, source, meeting, first_seen
         FROM oli_updates
         ORDER BY update_date DESC, id DESC",
    )?;
    let updates = u_stmt
        .query_map([], |r| {
            Ok(OliUpdateRecord {
                id: r.get(0)?,
                dedup_key: r.get(1)?,
                topic: r.get(2)?,
                company: r.get(3)?,
                update_date: r.get(4)?,
                who: r.get(5)?,
                owner_group: r.get(6)?,
                summary: r.get(7)?,
                url: r.get(8)?,
                source: r.get(9)?,
                meeting: r.get(10)?,
                first_seen: r.get(11)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut p_stmt = conn.prepare(
        "SELECT name, owner_group, title, basis, notes, updated_at FROM oli_people ORDER BY name ASC",
    )?;
    let people = p_stmt
        .query_map([], |r| {
            Ok(OliPersonRecord {
                name: r.get(0)?,
                owner_group: r.get(1)?,
                title: r.get(2)?,
                basis: r.get(3)?,
                notes: r.get(4)?,
                updated_at: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut r_stmt = conn.prepare(
        "SELECT id, run_at, kind, added, changed, updates_added, problems_json, cursors_json
         FROM oli_runs ORDER BY run_at DESC, id DESC LIMIT 30",
    )?;
    let runs = r_stmt
        .query_map([], |r| {
            let pr: String = r.get(6)?;
            let cr: String = r.get(7)?;
            Ok(OliRunRecord {
                id: r.get(0)?,
                run_at: r.get(1)?,
                kind: r.get(2)?,
                added: r.get(3)?,
                changed: r.get(4)?,
                updates_added: r.get(5)?,
                problems: serde_json::from_str(&pr).unwrap_or_default(),
                cursors: serde_json::from_str(&cr).unwrap_or_default(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let unknown_people = list_oli_unknown_people(conn)?;

    Ok(OliDashboardState {
        asks,
        topic_triage,
        updates,
        people,
        runs,
        cursors: load_oli_cursors(conn),
        window: load_oli_window(conn),
        unknown_people,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};
    use crate::maintenance::{reset_briefing_data, reset_oli_data};

    #[test]
    fn oli_merge_triage_wakeup_and_scoped_resets() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        // 1. Merge initial ask + update
        let m1 = merge_oli_delta(
            &conn,
            &json!({
                "kind": "incremental",
                "cursors": { "gmail": "2026-12-07", "slack": "2026-12-07" },
                "upserts": [
                    {
                        "id": "g:abc123#1",
                        "source": "gmail",
                        "source_id": "thr-1",
                        "subject": "Fwd: Rippletide",
                        "topic": "Rippletide",
                        "theme": "Intro/Partnership",
                        "company": "Rippletide",
                        "date": "2026-12-01",
                        "type": "request",
                        "summary": "Oli asks who wants to take Rippletide.",
                        "quote": "Who wants to take this one?",
                        "owner": "Othmane Abou-Amal",
                        "group": "product",
                        "state": "open",
                        "interest": "high"
                    }
                ],
                "updates": [
                    {
                        "topic": "Rippletide",
                        "date": "2026-12-05",
                        "who": "Gabriel Levy",
                        "group": "corpdev",
                        "summary": "Shared PoC scope.",
                        "source": "slack"
                    }
                ]
            }),
        )
        .unwrap();
        assert_eq!(m1.added, 1);
        assert_eq!(m1.updates_added, 1);

        // 2. User snoozes & adds a note -> appears in recheck.unseen_notes
        set_oli_ask_triage(
            &conn,
            &OliSetAskTriageInput {
                id: "g:abc123#1".into(),
                triage_state: Some(Some("snooze".into())),
                triage_snooze_until: Some(Some("2026-12-14".into())),
                triage_pinned: Some(true),
                triage_note: Some("Answered live by Othmane".into()),
            },
        )
        .unwrap();
        let rec = get_oli_recheck(&conn, false).unwrap();
        assert_eq!(rec.unseen_notes.len(), 1);
        assert_eq!(rec.unseen_notes[0].key, "g:abc123#1");

        // 3. Patch with Oli follow-up wakes snooze + marks note seen + preserves pin!
        let m2 = merge_oli_delta(
            &conn,
            &json!({
                "kind": "incremental",
                "patches": [
                    {
                        "id": "g:abc123#1",
                        "set": { "state": "in_progress" },
                        "add_followup_notes": ["2026-12-07: Oli asked for status update"],
                        "add_aliases": ["g:def456#fu"]
                    }
                ],
                "notes_seen": ["g:abc123#1"]
            }),
        )
        .unwrap();
        assert_eq!(m2.changed, 1);
        assert_eq!(m2.notes_marked_seen, 1);

        let after = list_oli_asks(&conn).unwrap();
        assert_eq!(after[0].state, "in_progress");
        assert!(after[0].triage_state.is_none()); // woken by Oli follow-up!
        assert!(after[0].triage_pinned); // user pin preserved!
        assert!(after[0].triage_note_seen_at.is_some());

        // 4. Scoped reset_briefing_data MUST preserve Oli asks!
        reset_briefing_data(&conn).unwrap();
        assert_eq!(list_oli_asks(&conn).unwrap().len(), 1);

        // 5. Export -> Reset -> Import round-trip preserves asks + triage + cursors!
        let export_file =
            std::env::temp_dir().join(format!("yarvis_oli_export_{}.json", std::process::id()));
        let exp = export_oli_json_file(&conn, &export_file).unwrap();
        assert_eq!(exp.asks_count, 1);

        let ro = reset_oli_data(&conn).unwrap();
        assert_eq!(ro.asks_deleted, 1);
        assert_eq!(list_oli_asks(&conn).unwrap().len(), 0);

        let imp = import_oli_from_path(&conn, &export_file).unwrap();
        assert_eq!(imp.asks_imported, 1);
        let restored = list_oli_asks(&conn).unwrap();
        assert_eq!(restored.len(), 1);
        assert!(restored[0].triage_pinned);
        assert_eq!(restored[0].triage_note, "Answered live by Othmane");
        let _ = fs::remove_file(&export_file);
    }
}
