use crate::db::expand_tilde;
use crate::tags::{normalize_slug, upsert_tag, UpsertTagInput};
use crate::time::now_utc;
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_yaml::Value as YamlValue;
use std::fs;
use std::path::Path;

const VALID_PROJECT_KINDS: &[&str] = &["deal", "project", "initiative"];
const VALID_MATCHER_TYPES: &[&str] = &["name", "pattern", "id"];
const VALID_PRIORITIES: &[&str] = &["critical", "high", "normal", "low"];

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SlackMatcher {
    /// "name" | "pattern" | "id"
    pub matcher_type: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessProject {
    pub id: i64,
    pub slug: String,
    pub name: String,
    pub kind: String,
    pub stage: Option<String>,
    pub keywords: Vec<String>,
    pub slack_channels: Vec<SlackMatcher>,
    pub key_contacts: Vec<String>,
    pub internal_leads: Vec<String>,
    pub tag_id: Option<i64>,
    pub show_in_lens: bool,
    pub active: bool,
    pub sort_order: i64,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertProjectInput {
    pub id: Option<i64>,
    pub slug: Option<String>,
    pub name: String,
    pub kind: Option<String>,
    pub stage: Option<String>,
    pub keywords: Option<Vec<String>>,
    pub slack_channels: Option<Vec<SlackMatcher>>,
    pub key_contacts: Option<Vec<String>>,
    pub internal_leads: Option<Vec<String>>,
    pub show_in_lens: Option<bool>,
    pub active: Option<bool>,
    pub sort_order: Option<i64>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VipSlackChannel {
    pub id: i64,
    pub matcher_type: String,
    pub matcher_value: String,
    pub priority: String,
    pub description: String,
    pub project_slug: Option<String>,
    pub active: bool,
    pub sort_order: i64,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertVipChannelInput {
    pub id: Option<i64>,
    pub matcher_type: String,
    pub matcher_value: String,
    pub priority: Option<String>,
    pub description: Option<String>,
    pub project_slug: Option<String>,
    pub active: Option<bool>,
    pub sort_order: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UserProfileConfig {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub timezone: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BriefingScheduleConfig {
    #[serde(default = "default_morning_time")]
    pub morning_generation_time: String,
    #[serde(default = "default_true")]
    pub intraday_updates: bool,
    #[serde(default = "default_email_lookback")]
    pub email_lookback_hours: u32,
    #[serde(default = "default_slack_lookback")]
    pub slack_lookback_hours: u32,
    #[serde(default = "default_intel_lookback")]
    pub intelligence_lookback_days: u32,
}

fn default_morning_time() -> String {
    "07:00".to_string()
}
fn default_true() -> bool {
    true
}
fn default_email_lookback() -> u32 {
    24
}
fn default_slack_lookback() -> u32 {
    24
}
fn default_intel_lookback() -> u32 {
    3
}

impl Default for BriefingScheduleConfig {
    fn default() -> Self {
        Self {
            morning_generation_time: default_morning_time(),
            intraday_updates: true,
            email_lookback_hours: default_email_lookback(),
            slack_lookback_hours: default_slack_lookback(),
            intelligence_lookback_days: default_intel_lookback(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailAutoFilePattern {
    pub pattern: String,
    pub category: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CalendarClassificationConfig {
    #[serde(default)]
    pub personal_block_keywords: Vec<String>,
    #[serde(default)]
    pub external_indicator_domains: Vec<String>,
    #[serde(default)]
    pub high_priority_attendees: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IntelSearchCategoryConfig {
    pub slug: String,
    pub label: String,
    pub sort_order: i64,
    pub search_terms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessRulesInput {
    pub user_profile: Option<UserProfileConfig>,
    pub briefing_schedule: Option<BriefingScheduleConfig>,
    pub email_auto_file_patterns: Option<Vec<EmailAutoFilePattern>>,
    pub calendar_classification: Option<CalendarClassificationConfig>,
    pub intel_search_categories: Option<Vec<IntelSearchCategoryConfig>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HarnessConfig {
    pub user_profile: UserProfileConfig,
    pub briefing_schedule: BriefingScheduleConfig,
    pub projects: Vec<HarnessProject>,
    pub vip_slack_channels: Vec<VipSlackChannel>,
    pub email_auto_file_patterns: Vec<EmailAutoFilePattern>,
    pub calendar_classification: CalendarClassificationConfig,
    pub intel_search_categories: Vec<IntelSearchCategoryConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YamlImportReport {
    pub source_path: String,
    pub projects_imported: usize,
    pub vip_channels_imported: usize,
    pub intel_categories_imported: usize,
    pub email_patterns_imported: usize,
}

fn validate_kind(raw: Option<&str>) -> Result<String> {
    let k = raw.unwrap_or("project").trim().to_lowercase();
    if VALID_PROJECT_KINDS.contains(&k.as_str()) {
        Ok(k)
    } else {
        Err(CoreError::Message(format!(
            "Invalid project kind '{k}': expected one of {}",
            VALID_PROJECT_KINDS.join(", ")
        )))
    }
}

fn validate_matcher_type(raw: &str) -> Result<String> {
    let m = raw.trim().to_lowercase();
    if VALID_MATCHER_TYPES.contains(&m.as_str()) {
        Ok(m)
    } else {
        Err(CoreError::Message(format!(
            "Invalid matcher_type '{m}': expected one of {}",
            VALID_MATCHER_TYPES.join(", ")
        )))
    }
}

fn validate_priority(raw: Option<&str>) -> Result<String> {
    let p = raw.unwrap_or("normal").trim().to_lowercase();
    let mapped = match p.as_str() {
        "medium" => "normal".to_string(),
        other => other.to_string(),
    };
    if VALID_PRIORITIES.contains(&mapped.as_str()) {
        Ok(mapped)
    } else {
        Err(CoreError::Message(format!(
            "Invalid priority '{p}': expected one of {}",
            VALID_PRIORITIES.join(", ")
        )))
    }
}

fn clean_strings(items: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let trimmed = item.trim();
        if !trimmed.is_empty() && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(trimmed)) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn clean_matchers(items: Vec<SlackMatcher>) -> Result<Vec<SlackMatcher>> {
    let mut out = Vec::new();
    for m in items {
        let mt = validate_matcher_type(&m.matcher_type)?;
        let val = m.value.trim().to_string();
        if val.is_empty() {
            continue;
        }
        let item = SlackMatcher {
            matcher_type: mt,
            value: val,
        };
        if !out.contains(&item) {
            out.push(item);
        }
    }
    Ok(out)
}

fn row_to_project(r: &rusqlite::Row<'_>) -> rusqlite::Result<HarnessProject> {
    let kw_raw: String = r.get(5)?;
    let sc_raw: String = r.get(6)?;
    let kc_raw: String = r.get(7)?;
    let il_raw: String = r.get(8)?;
    Ok(HarnessProject {
        id: r.get(0)?,
        slug: r.get(1)?,
        name: r.get(2)?,
        kind: r.get(3)?,
        stage: r.get(4)?,
        keywords: serde_json::from_str(&kw_raw).unwrap_or_default(),
        slack_channels: serde_json::from_str(&sc_raw).unwrap_or_default(),
        key_contacts: serde_json::from_str(&kc_raw).unwrap_or_default(),
        internal_leads: serde_json::from_str(&il_raw).unwrap_or_default(),
        tag_id: r.get(9)?,
        show_in_lens: r.get::<_, i64>(10)? != 0,
        active: r.get::<_, i64>(11)? != 0,
        sort_order: r.get(12)?,
        notes: r.get(13)?,
        created_at: r.get(14)?,
        updated_at: r.get(15)?,
    })
}

fn row_to_vip(r: &rusqlite::Row<'_>) -> rusqlite::Result<VipSlackChannel> {
    Ok(VipSlackChannel {
        id: r.get(0)?,
        matcher_type: r.get(1)?,
        matcher_value: r.get(2)?,
        priority: r.get(3)?,
        description: r.get(4)?,
        project_slug: r.get(5)?,
        active: r.get::<_, i64>(6)? != 0,
        sort_order: r.get(7)?,
        updated_at: r.get(8)?,
    })
}

pub fn list_projects(conn: &Connection, active_only: bool) -> Result<Vec<HarnessProject>> {
    let mut stmt = conn.prepare(
        "SELECT id, slug, name, kind, stage, keywords_json, slack_channels_json,
                key_contacts_json, internal_leads_json, tag_id, show_in_lens, active,
                sort_order, notes, created_at, updated_at
         FROM harness_projects
         WHERE (?1 = 0 OR active = 1)
         ORDER BY
            active DESC,
            CASE kind WHEN 'deal' THEN 0 WHEN 'project' THEN 1 ELSE 2 END,
            sort_order ASC,
            name ASC",
    )?;
    let rows = stmt
        .query_map(params![if active_only { 1 } else { 0 }], row_to_project)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn get_project_by_id(conn: &Connection, id: i64) -> Result<Option<HarnessProject>> {
    conn.query_row(
        "SELECT id, slug, name, kind, stage, keywords_json, slack_channels_json,
                key_contacts_json, internal_leads_json, tag_id, show_in_lens, active,
                sort_order, notes, created_at, updated_at
         FROM harness_projects WHERE id = ?1",
        params![id],
        row_to_project,
    )
    .optional()
    .map_err(Into::into)
}

/// Upsert a Deal, Project, or Initiative and auto-link its matching `deal:` or `topic:` tag.
pub fn upsert_project(conn: &Connection, input: &UpsertProjectInput) -> Result<HarnessProject> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(CoreError::Message("Project name cannot be empty".into()));
    }
    let slug = match &input.slug {
        Some(s) if !s.trim().is_empty() => normalize_slug(s)?,
        _ => normalize_slug(name)?,
    };
    let kind = validate_kind(input.kind.as_deref())?;
    let stage = input
        .stage
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let keywords = clean_strings(input.keywords.clone().unwrap_or_default());
    let slack_channels = clean_matchers(input.slack_channels.clone().unwrap_or_default())?;
    let key_contacts = clean_strings(input.key_contacts.clone().unwrap_or_default());
    let internal_leads = clean_strings(input.internal_leads.clone().unwrap_or_default());
    let show_in_lens = if input.show_in_lens.unwrap_or(true) { 1 } else { 0 };
    let active = if input.active.unwrap_or(true) { 1 } else { 0 };
    let notes = input.notes.as_deref().unwrap_or("").trim();
    let now = now_utc();

    // Ensure matching tag exists in `tags` (deal -> deal:<slug>, project/initiative -> topic:<slug>)
    let tag_ns = if kind == "deal" { "deal" } else { "topic" };
    let tag_meta = stage
        .as_ref()
        .map(|s| serde_json::json!({ "stage": s }).to_string());
    let tag = upsert_tag(
        conn,
        &UpsertTagInput {
            namespace: tag_ns.to_string(),
            slug: slug.clone(),
            label: name.to_string(),
            color: None,
            metadata_json: tag_meta,
            pinned: None,
        },
    )?;

    let kw_json = serde_json::to_string(&keywords)?;
    let sc_json = serde_json::to_string(&slack_channels)?;
    let kc_json = serde_json::to_string(&key_contacts)?;
    let il_json = serde_json::to_string(&internal_leads)?;

    let id: i64 = if let Some(existing_id) = input.id {
        let sort_order = match input.sort_order {
            Some(so) => so,
            None => conn
                .query_row(
                    "SELECT sort_order FROM harness_projects WHERE id = ?1",
                    params![existing_id],
                    |r| r.get(0),
                )
                .unwrap_or(0),
        };
        conn.execute(
            "UPDATE harness_projects
             SET slug = ?1, name = ?2, kind = ?3, stage = ?4, keywords_json = ?5,
                 slack_channels_json = ?6, key_contacts_json = ?7, internal_leads_json = ?8,
                 tag_id = ?9, show_in_lens = ?10, active = ?11, sort_order = ?12,
                 notes = ?13, updated_at = ?14
             WHERE id = ?15",
            params![
                slug,
                name,
                kind,
                stage,
                kw_json,
                sc_json,
                kc_json,
                il_json,
                tag.id,
                show_in_lens,
                active,
                sort_order,
                notes,
                now,
                existing_id
            ],
        )?;
        existing_id
    } else {
        let next_order: i64 = match input.sort_order {
            Some(so) => so,
            None => conn
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM harness_projects",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0),
        };
        conn.execute(
            "INSERT INTO harness_projects (
                slug, name, kind, stage, keywords_json, slack_channels_json,
                key_contacts_json, internal_leads_json, tag_id, show_in_lens,
                active, sort_order, notes, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?14)
             ON CONFLICT(slug) DO UPDATE SET
                name = excluded.name,
                kind = excluded.kind,
                stage = COALESCE(excluded.stage, harness_projects.stage),
                keywords_json = CASE WHEN excluded.keywords_json = '[]' THEN harness_projects.keywords_json ELSE excluded.keywords_json END,
                slack_channels_json = CASE WHEN excluded.slack_channels_json = '[]' THEN harness_projects.slack_channels_json ELSE excluded.slack_channels_json END,
                key_contacts_json = CASE WHEN excluded.key_contacts_json = '[]' THEN harness_projects.key_contacts_json ELSE excluded.key_contacts_json END,
                internal_leads_json = CASE WHEN excluded.internal_leads_json = '[]' THEN harness_projects.internal_leads_json ELSE excluded.internal_leads_json END,
                tag_id = excluded.tag_id,
                show_in_lens = excluded.show_in_lens,
                active = excluded.active,
                notes = CASE WHEN excluded.notes = '' THEN harness_projects.notes ELSE excluded.notes END,
                updated_at = excluded.updated_at",
            params![
                slug,
                name,
                kind,
                stage,
                kw_json,
                sc_json,
                kc_json,
                il_json,
                tag.id,
                show_in_lens,
                active,
                next_order,
                notes,
                now
            ],
        )?;
        conn.query_row(
            "SELECT id FROM harness_projects WHERE slug = ?1",
            params![slug],
            |r| r.get(0),
        )?
    };

    get_project_by_id(conn, id)?.ok_or_else(|| CoreError::Message("Upserted project missing".into()))
}

pub fn set_project_active(conn: &Connection, id: i64, active: bool) -> Result<HarnessProject> {
    let updated = conn.execute(
        "UPDATE harness_projects SET active = ?1, updated_at = ?2 WHERE id = ?3",
        params![if active { 1 } else { 0 }, now_utc(), id],
    )?;
    if updated == 0 {
        return Err(CoreError::Message(format!("Project id {id} not found")));
    }
    get_project_by_id(conn, id)?.ok_or_else(|| CoreError::Message(format!("Project id {id} not found")))
}

pub fn delete_project(conn: &Connection, id: i64) -> Result<()> {
    let deleted = conn.execute("DELETE FROM harness_projects WHERE id = ?1", params![id])?;
    if deleted == 0 {
        return Err(CoreError::Message(format!("Project id {id} not found")));
    }
    Ok(())
}

pub fn list_vip_channels(conn: &Connection, active_only: bool) -> Result<Vec<VipSlackChannel>> {
    let mut stmt = conn.prepare(
        "SELECT id, matcher_type, matcher_value, priority, description, project_slug, active, sort_order, updated_at
         FROM vip_slack_channels
         WHERE (?1 = 0 OR active = 1)
         ORDER BY
            active DESC,
            CASE priority WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            sort_order ASC,
            matcher_value ASC",
    )?;
    let rows = stmt
        .query_map(params![if active_only { 1 } else { 0 }], row_to_vip)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn upsert_vip_channel(
    conn: &Connection,
    input: &UpsertVipChannelInput,
) -> Result<VipSlackChannel> {
    let matcher_type = validate_matcher_type(&input.matcher_type)?;
    let matcher_value = input.matcher_value.trim();
    if matcher_value.is_empty() {
        return Err(CoreError::Message(
            "VIP channel matcher_value cannot be empty".into(),
        ));
    }
    let priority = validate_priority(input.priority.as_deref())?;
    let description = input.description.as_deref().unwrap_or("").trim();
    let project_slug = match &input.project_slug {
        Some(s) if !s.trim().is_empty() => Some(normalize_slug(s)?),
        _ => None,
    };
    let active = if input.active.unwrap_or(true) { 1 } else { 0 };
    let now = now_utc();

    let id: i64 = if let Some(existing_id) = input.id {
        let sort_order = match input.sort_order {
            Some(so) => so,
            None => conn
                .query_row(
                    "SELECT sort_order FROM vip_slack_channels WHERE id = ?1",
                    params![existing_id],
                    |r| r.get(0),
                )
                .unwrap_or(0),
        };
        conn.execute(
            "UPDATE vip_slack_channels
             SET matcher_type = ?1, matcher_value = ?2, priority = ?3, description = ?4,
                 project_slug = ?5, active = ?6, sort_order = ?7, updated_at = ?8
             WHERE id = ?9",
            params![
                matcher_type,
                matcher_value,
                priority,
                description,
                project_slug,
                active,
                sort_order,
                now,
                existing_id
            ],
        )?;
        existing_id
    } else {
        let next_order: i64 = match input.sort_order {
            Some(so) => so,
            None => conn
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM vip_slack_channels",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0),
        };
        conn.execute(
            "INSERT INTO vip_slack_channels (
                matcher_type, matcher_value, priority, description, project_slug, active, sort_order, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(matcher_type, matcher_value) DO UPDATE SET
                priority = excluded.priority,
                description = CASE WHEN excluded.description = '' THEN vip_slack_channels.description ELSE excluded.description END,
                project_slug = COALESCE(excluded.project_slug, vip_slack_channels.project_slug),
                active = excluded.active,
                updated_at = excluded.updated_at",
            params![
                matcher_type,
                matcher_value,
                priority,
                description,
                project_slug,
                active,
                next_order,
                now
            ],
        )?;
        conn.query_row(
            "SELECT id FROM vip_slack_channels WHERE matcher_type = ?1 AND matcher_value = ?2",
            params![matcher_type, matcher_value],
            |r| r.get(0),
        )?
    };

    conn.query_row(
        "SELECT id, matcher_type, matcher_value, priority, description, project_slug, active, sort_order, updated_at
         FROM vip_slack_channels WHERE id = ?1",
        params![id],
        row_to_vip,
    )
    .map_err(Into::into)
}

pub fn set_vip_channel_active(
    conn: &Connection,
    id: i64,
    active: bool,
) -> Result<VipSlackChannel> {
    let updated = conn.execute(
        "UPDATE vip_slack_channels SET active = ?1, updated_at = ?2 WHERE id = ?3",
        params![if active { 1 } else { 0 }, now_utc(), id],
    )?;
    if updated == 0 {
        return Err(CoreError::Message(format!("VIP channel id {id} not found")));
    }
    conn.query_row(
        "SELECT id, matcher_type, matcher_value, priority, description, project_slug, active, sort_order, updated_at
         FROM vip_slack_channels WHERE id = ?1",
        params![id],
        row_to_vip,
    )
    .map_err(Into::into)
}

pub fn delete_vip_channel(conn: &Connection, id: i64) -> Result<()> {
    let deleted = conn.execute("DELETE FROM vip_slack_channels WHERE id = ?1", params![id])?;
    if deleted == 0 {
        return Err(CoreError::Message(format!("VIP channel id {id} not found")));
    }
    Ok(())
}

fn read_rule<T: serde::de::DeserializeOwned + Default>(conn: &Connection, key: &str) -> Result<T> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value_json FROM harness_rules WHERE key = ?1",
            params![key],
            |r| r.get(0),
        )
        .optional()?;
    match raw {
        Some(json_str) => Ok(serde_json::from_str(&json_str).unwrap_or_default()),
        None => Ok(T::default()),
    }
}

fn write_rule<T: Serialize>(conn: &Connection, key: &str, val: &T, now: &str) -> Result<()> {
    let json_str = serde_json::to_string(val)?;
    conn.execute(
        "INSERT INTO harness_rules (key, value_json, updated_at)
         VALUES (?1, ?2, ?3)
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_at = excluded.updated_at",
        params![key, json_str, now],
    )?;
    Ok(())
}

pub fn save_harness_rules(conn: &Connection, input: &HarnessRulesInput) -> Result<HarnessConfig> {
    let now = now_utc();
    if let Some(ref p) = input.user_profile {
        write_rule(conn, "user_profile", p, &now)?;
    }
    if let Some(ref b) = input.briefing_schedule {
        write_rule(conn, "briefing_schedule", b, &now)?;
    }
    if let Some(ref e) = input.email_auto_file_patterns {
        write_rule(conn, "email_auto_file_patterns", e, &now)?;
    }
    if let Some(ref c) = input.calendar_classification {
        write_rule(conn, "calendar_classification", c, &now)?;
    }
    if let Some(ref cats) = input.intel_search_categories {
        write_rule(conn, "intel_search_categories", cats, &now)?;
        for cat in cats {
            conn.execute(
                "INSERT INTO intel_categories (slug, label, sort_order, description)
                 VALUES (?1, ?2, ?3, '')
                 ON CONFLICT(slug) DO UPDATE SET label = excluded.label, sort_order = excluded.sort_order",
                params![cat.slug, cat.label, cat.sort_order],
            )?;
        }
    }
    get_harness_config(conn, false)
}

pub fn get_harness_config(conn: &Connection, active_only: bool) -> Result<HarnessConfig> {
    let user_profile: UserProfileConfig = read_rule(conn, "user_profile")?;
    let briefing_schedule: BriefingScheduleConfig = read_rule(conn, "briefing_schedule")?;
    let email_auto_file_patterns: Vec<EmailAutoFilePattern> =
        read_rule(conn, "email_auto_file_patterns")?;
    let calendar_classification: CalendarClassificationConfig =
        read_rule(conn, "calendar_classification")?;
    let intel_search_categories: Vec<IntelSearchCategoryConfig> =
        read_rule(conn, "intel_search_categories")?;
    let projects = list_projects(conn, active_only)?;
    let vip_slack_channels = list_vip_channels(conn, active_only)?;

    Ok(HarnessConfig {
        user_profile,
        briefing_schedule,
        projects,
        vip_slack_channels,
        email_auto_file_patterns,
        calendar_classification,
        intel_search_categories,
    })
}

// ── Flexible One-Shot YAML Importer for legacy briefing_config.yaml ──────────

fn yaml_str(v: &YamlValue, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn yaml_str_list(v: Option<&YamlValue>) -> Vec<String> {
    let Some(YamlValue::Sequence(seq)) = v else {
        return Vec::new();
    };
    seq.iter()
        .filter_map(|item| item.as_str().map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse_slack_matcher(item: &YamlValue) -> Option<SlackMatcher> {
    match item {
        YamlValue::String(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return None;
            }
            let mt = if trimmed.contains('*') {
                "pattern"
            } else if trimmed.starts_with('C') && trimmed.len() >= 9 && !trimmed.contains('#') {
                "id"
            } else {
                "name"
            };
            Some(SlackMatcher {
                matcher_type: mt.to_string(),
                value: trimmed.to_string(),
            })
        }
        YamlValue::Mapping(_) => {
            if let Some(p) = yaml_str(item, "pattern") {
                Some(SlackMatcher {
                    matcher_type: "pattern".into(),
                    value: p,
                })
            } else if let Some(n) = yaml_str(item, "name") {
                Some(SlackMatcher {
                    matcher_type: "name".into(),
                    value: n,
                })
            } else if let Some(id) = yaml_str(item, "id") {
                Some(SlackMatcher {
                    matcher_type: "id".into(),
                    value: id,
                })
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Import a legacy `briefing_config.yaml` file cleanly into SQLite (`harness_projects`, `vip_slack_channels`, `harness_rules`).
/// Idempotent — safe to re-run without duplicating rows.
pub fn import_briefing_config_yaml<P: AsRef<Path>>(
    conn: &Connection,
    yaml_path: P,
) -> Result<YamlImportReport> {
    let expanded = expand_tilde(&yaml_path.as_ref().to_string_lossy());
    if !expanded.is_file() {
        return Err(CoreError::Message(format!(
            "briefing_config.yaml not found at {}",
            expanded.display()
        )));
    }
    let raw = fs::read_to_string(&expanded)?;
    let doc: YamlValue = serde_yaml::from_str(&raw)
        .map_err(|e| CoreError::Message(format!("YAML parse error: {e}")))?;

    let mut projects_imported = 0usize;
    let mut vip_channels_imported = 0usize;
    let mut intel_categories_imported = 0usize;
    let mut email_patterns_imported = 0usize;
    let now = now_utc();

    // 1. User profile
    if let Some(u) = doc.get("user") {
        let profile = UserProfileConfig {
            name: yaml_str(u, "name").unwrap_or_default(),
            email: yaml_str(u, "email").unwrap_or_default(),
            role: yaml_str(u, "role").unwrap_or_default(),
            company: yaml_str(u, "company").unwrap_or_default(),
            timezone: yaml_str(u, "timezone").unwrap_or_default(),
        };
        write_rule(conn, "user_profile", &profile, &now)?;
    }

    // 2. Briefing schedule & lookbacks
    if let Some(b) = doc.get("briefing") {
        let sched = BriefingScheduleConfig {
            morning_generation_time: yaml_str(b, "morning_generation_time")
                .unwrap_or_else(default_morning_time),
            intraday_updates: b
                .get("intraday_updates")
                .and_then(|x| x.as_bool())
                .unwrap_or(true),
            email_lookback_hours: b
                .get("email_lookback_hours")
                .and_then(|x| x.as_u64())
                .unwrap_or(24) as u32,
            slack_lookback_hours: b
                .get("slack_lookback_hours")
                .and_then(|x| x.as_u64())
                .unwrap_or(24) as u32,
            intelligence_lookback_days: b
                .get("intelligence_lookback_days")
                .and_then(|x| x.as_u64())
                .unwrap_or(3) as u32,
        };
        write_rule(conn, "briefing_schedule", &sched, &now)?;
    }

    // 3. Active deals (handles BOTH sequence of objects AND mapping keyed by slug)
    if let Some(deals) = doc.get("active_deals") {
        let mut import_deal = |slug_hint: Option<String>, item: &YamlValue| -> Result<()> {
            let slug = yaml_str(item, "id").or(slug_hint);
            let name = yaml_str(item, "name")
                .or_else(|| slug.clone())
                .unwrap_or_default();
            if name.is_empty() {
                return Ok(());
            }
            let slack_channels: Vec<SlackMatcher> = match item.get("slack_channels") {
                Some(YamlValue::Sequence(seq)) => {
                    seq.iter().filter_map(parse_slack_matcher).collect()
                }
                _ => Vec::new(),
            };
            upsert_project(
                conn,
                &UpsertProjectInput {
                    id: None,
                    slug,
                    name,
                    kind: Some("deal".into()),
                    stage: yaml_str(item, "stage"),
                    keywords: Some(yaml_str_list(item.get("keywords"))),
                    slack_channels: Some(slack_channels),
                    key_contacts: Some(yaml_str_list(item.get("key_contacts"))),
                    internal_leads: Some(yaml_str_list(item.get("internal_leads"))),
                    show_in_lens: Some(true),
                    active: Some(true),
                    sort_order: None,
                    notes: None,
                },
            )?;
            projects_imported += 1;
            Ok(())
        };

        match deals {
            YamlValue::Sequence(seq) => {
                for item in seq {
                    import_deal(None, item)?;
                }
            }
            YamlValue::Mapping(map) => {
                for (k, item) in map {
                    let key_str = k.as_str().map(String::from);
                    import_deal(key_str, item)?;
                }
            }
            _ => {}
        }
    }

    // 4. Initiatives / Projects (handles BOTH sequence AND mapping keyed by slug)
    if let Some(inits) = doc.get("initiatives") {
        let mut import_init = |slug_hint: Option<String>, item: &YamlValue| -> Result<()> {
            let slug = yaml_str(item, "id").or(slug_hint);
            let name = yaml_str(item, "label")
                .or_else(|| yaml_str(item, "name"))
                .or_else(|| slug.clone())
                .unwrap_or_default();
            if name.is_empty() {
                return Ok(());
            }
            let show_in_lens = item
                .get("show_in_lens")
                .and_then(|x| x.as_bool())
                .unwrap_or(true);
            let keywords = yaml_str_list(item.get("keywords"));
            let deal_hint = yaml_str(item, "deal_tag");
            // If this initiative is linked to an existing deal with the same slug, enrich it rather than duplicating
            let kind = if deal_hint.as_deref() == slug.as_deref() && deal_hint.is_some() {
                "deal"
            } else {
                "initiative"
            };
            let notes = match deal_hint {
                Some(ref dt) if kind != "deal" => format!("Linked deal: {dt}"),
                _ => String::new(),
            };
            upsert_project(
                conn,
                &UpsertProjectInput {
                    id: None,
                    slug,
                    name,
                    kind: Some(kind.into()),
                    stage: None,
                    keywords: Some(keywords),
                    slack_channels: None,
                    key_contacts: None,
                    internal_leads: None,
                    show_in_lens: Some(show_in_lens),
                    active: Some(true),
                    sort_order: None,
                    notes: Some(notes),
                },
            )?;
            projects_imported += 1;
            Ok(())
        };

        match inits {
            YamlValue::Sequence(seq) => {
                for item in seq {
                    import_init(None, item)?;
                }
            }
            YamlValue::Mapping(map) => {
                for (k, item) in map {
                    let key_str = k.as_str().map(String::from);
                    import_init(key_str, item)?;
                }
            }
            _ => {}
        }
    }

    // 5. VIP Slack channels
    if let Some(YamlValue::Sequence(seq)) = doc.get("vip_slack_channels") {
        for (idx, item) in seq.iter().enumerate() {
            let Some(matcher) = parse_slack_matcher(item) else {
                continue;
            };
            let project_slug = yaml_str(item, "deal_tag").or_else(|| yaml_str(item, "initiative"));
            upsert_vip_channel(
                conn,
                &UpsertVipChannelInput {
                    id: None,
                    matcher_type: matcher.matcher_type,
                    matcher_value: matcher.value,
                    priority: yaml_str(item, "priority"),
                    description: yaml_str(item, "description"),
                    project_slug,
                    active: Some(true),
                    sort_order: Some(idx as i64),
                },
            )?;
            vip_channels_imported += 1;
        }
    }

    // 6. Intelligence categories + search terms
    if let Some(YamlValue::Sequence(seq)) = doc.get("intelligence_categories") {
        let mut cats = Vec::new();
        for (idx, item) in seq.iter().enumerate() {
            let Some(slug) = yaml_str(item, "id") else {
                continue;
            };
            let label = yaml_str(item, "label").unwrap_or_else(|| slug.clone());
            let order = item
                .get("order")
                .and_then(|x| x.as_i64())
                .unwrap_or(idx as i64);
            let search_terms = yaml_str_list(item.get("search_terms"));
            conn.execute(
                "INSERT INTO intel_categories (slug, label, sort_order, description)
                 VALUES (?1, ?2, ?3, '')
                 ON CONFLICT(slug) DO UPDATE SET label = excluded.label, sort_order = excluded.sort_order",
                params![slug, label, order],
            )?;
            cats.push(IntelSearchCategoryConfig {
                slug,
                label,
                sort_order: order,
                search_terms,
            });
            intel_categories_imported += 1;
        }
        write_rule(conn, "intel_search_categories", &cats, &now)?;
    }

    // 7. Email auto-file patterns
    if let Some(YamlValue::Sequence(seq)) = doc.get("email_auto_file_patterns") {
        let mut patterns = Vec::new();
        for item in seq {
            if let Some(pat) = yaml_str(item, "pattern") {
                patterns.push(EmailAutoFilePattern {
                    pattern: pat,
                    category: yaml_str(item, "category").unwrap_or_else(|| "noise".into()),
                });
                email_patterns_imported += 1;
            }
        }
        write_rule(conn, "email_auto_file_patterns", &patterns, &now)?;
    }

    // 8. Calendar classification
    if let Some(cc) = doc.get("calendar_classification") {
        let cal_cfg = CalendarClassificationConfig {
            personal_block_keywords: yaml_str_list(cc.get("personal_block_keywords")),
            external_indicator_domains: yaml_str_list(cc.get("external_indicator_domains")),
            high_priority_attendees: yaml_str_list(cc.get("high_priority_attendees")),
        };
        write_rule(conn, "calendar_classification", &cal_cfg, &now)?;
    }

    Ok(YamlImportReport {
        source_path: expanded.to_string_lossy().to_string(),
        projects_imported,
        vip_channels_imported,
        intel_categories_imported,
        email_patterns_imported,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};
    use tempfile::tempdir;

    #[test]
    fn yaml_import_and_crud_roundtrip() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let dir = tempdir().unwrap();
        let yaml_file = dir.path().join("briefing_config.yaml");

        fs::write(
            &yaml_file,
            r##"
user:
  name: "Test User"
  email: "test@example.com"
  role: "VP CorpDev"
  company: "ExampleCo"
  timezone: "Europe/Berlin"
briefing:
  morning_generation_time: "07:00"
  intraday_updates: true
  email_lookback_hours: 18
  slack_lookback_hours: 12
  intelligence_lookback_days: 4
active_deals:
  acme-corp:
    name: "Acme Corp"
    stage: "Diligence"
    slack_channels:
      - pattern: "#*acme*"
      - "#deal-acme-exec"
    key_contacts:
      - "Elena Rostova"
initiatives:
  reinvent:
    label: "AWS re:Invent"
    keywords: ["reinvent", "re:invent", "las vegas"]
    show_in_lens: true
vip_slack_channels:
  - pattern: "#*corpdev*"
    priority: critical
    description: "Core team channel"
  - name: "#exec-alerts"
    priority: high
    initiative: "reinvent"
intelligence_categories:
  - id: "ai_llms"
    label: "AI & LLMs"
    order: 1
    search_terms: ["LLM", "foundation model"]
email_auto_file_patterns:
  - pattern: "noreply@notifications.example"
    category: "automated"
calendar_classification:
  personal_block_keywords: ["Focus", "Gym"]
  external_indicator_domains: ["acmecorp.example"]
  high_priority_attendees: ["ceo@example.com"]
"##,
        )
        .unwrap();

        let rep = import_briefing_config_yaml(&conn, &yaml_file).unwrap();
        assert_eq!(rep.projects_imported, 2);
        assert_eq!(rep.vip_channels_imported, 2);
        assert_eq!(rep.intel_categories_imported, 1);
        assert_eq!(rep.email_patterns_imported, 1);

        let cfg = get_harness_config(&conn, true).unwrap();
        assert_eq!(cfg.user_profile.name, "Test User");
        assert_eq!(cfg.briefing_schedule.email_lookback_hours, 18);
        assert_eq!(cfg.projects.len(), 2);
        assert_eq!(cfg.projects[0].kind, "deal");
        assert_eq!(cfg.projects[0].slack_channels.len(), 2);
        assert_eq!(cfg.projects[1].slug, "reinvent");
        assert_eq!(cfg.projects[1].keywords.len(), 3);
        assert_eq!(cfg.vip_slack_channels.len(), 2);
        assert_eq!(cfg.email_auto_file_patterns.len(), 1);
        assert_eq!(cfg.calendar_classification.personal_block_keywords.len(), 2);

        // Re-importing must be idempotent
        let rep2 = import_briefing_config_yaml(&conn, &yaml_file).unwrap();
        assert_eq!(rep2.projects_imported, 2);
        assert_eq!(get_harness_config(&conn, false).unwrap().projects.len(), 2);
    }
}
