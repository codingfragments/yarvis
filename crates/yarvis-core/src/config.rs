use crate::db::{default_managed_docs_dir, expand_tilde};
use crate::models::{SlackMatcher, TrackedTopicRecord};
use crate::tags::normalize_slug;
use crate::time::now_utc;
use crate::topics::{list_tracked_topics, upsert_tracked_topic, UpsertTrackedTopicInput};
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_yaml::Value as YamlValue;
use std::fs;
use std::path::Path;

const VALID_MATCHER_TYPES: &[&str] = &["name", "pattern", "id"];
const VALID_PRIORITIES: &[&str] = &["critical", "high", "normal", "low"];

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
    /// Unified Watchlist: Deals, Projects & Topics (with optional living brief generation)
    pub watchlist: Vec<TrackedTopicRecord>,
    pub vip_slack_channels: Vec<VipSlackChannel>,
    pub email_auto_file_patterns: Vec<EmailAutoFilePattern>,
    pub calendar_classification: CalendarClassificationConfig,
    pub intel_search_categories: Vec<IntelSearchCategoryConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct YamlImportReport {
    pub source_path: String,
    pub watchlist_imported: usize,
    pub vip_channels_imported: usize,
    pub intel_categories_imported: usize,
    pub email_patterns_imported: usize,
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

pub fn save_harness_rules(
    conn: &Connection,
    managed_docs_dir: &Path,
    input: &HarnessRulesInput,
) -> Result<HarnessConfig> {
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
    get_harness_config(conn, managed_docs_dir, false)
}

pub fn get_harness_config(
    conn: &Connection,
    managed_docs_dir: &Path,
    active_only: bool,
) -> Result<HarnessConfig> {
    let user_profile: UserProfileConfig = read_rule(conn, "user_profile")?;
    let briefing_schedule: BriefingScheduleConfig = read_rule(conn, "briefing_schedule")?;
    let email_auto_file_patterns: Vec<EmailAutoFilePattern> =
        read_rule(conn, "email_auto_file_patterns")?;
    let calendar_classification: CalendarClassificationConfig =
        read_rule(conn, "calendar_classification")?;
    let intel_search_categories: Vec<IntelSearchCategoryConfig> =
        read_rule(conn, "intel_search_categories")?;
    let watchlist = list_tracked_topics(conn, managed_docs_dir, active_only, false, None, &[])?;
    let vip_slack_channels = list_vip_channels(conn, active_only)?;

    Ok(HarnessConfig {
        user_profile,
        briefing_schedule,
        watchlist,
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

/// Import a legacy `briefing_config.yaml` file cleanly into the unified SQLite Watchlist (`tracked_topics`),
/// `vip_slack_channels`, and `harness_rules`. Idempotent and preserves any user-enabled living briefs.
pub fn import_briefing_config_yaml<P: AsRef<Path>>(
    conn: &Connection,
    managed_docs_dir: Option<&Path>,
    yaml_path: P,
) -> Result<YamlImportReport> {
    let default_docs = default_managed_docs_dir();
    let docs_dir = managed_docs_dir.unwrap_or(&default_docs);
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

    let mut watchlist_imported = 0usize;
    let mut vip_channels_imported = 0usize;
    let mut intel_categories_imported = 0usize;
    let mut email_patterns_imported = 0usize;
    let now = now_utc();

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

    // Active deals -> unified tracked_topics with kind='deal', generate_brief=false (opt-in)
    if let Some(deals) = doc.get("active_deals") {
        let mut import_deal = |slug_hint: Option<String>, item: &YamlValue| -> Result<()> {
            let slug = yaml_str(item, "id").or(slug_hint);
            let title = yaml_str(item, "name")
                .or_else(|| slug.clone())
                .unwrap_or_default();
            if title.is_empty() {
                return Ok(());
            }
            let slack_channels: Vec<SlackMatcher> = match item.get("slack_channels") {
                Some(YamlValue::Sequence(seq)) => {
                    seq.iter().filter_map(parse_slack_matcher).collect()
                }
                _ => Vec::new(),
            };
            upsert_tracked_topic(
                conn,
                docs_dir,
                &UpsertTrackedTopicInput {
                    slug,
                    title,
                    kind: Some("deal".into()),
                    stage: yaml_str(item, "stage"),
                    keywords: Some(yaml_str_list(item.get("keywords"))),
                    slack_channels: Some(slack_channels),
                    key_contacts: Some(yaml_str_list(item.get("key_contacts"))),
                    internal_leads: Some(yaml_str_list(item.get("internal_leads"))),
                    show_in_lens: Some(true),
                    generate_brief: Some(false),
                    active: Some(true),
                    ..Default::default()
                },
            )?;
            watchlist_imported += 1;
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
                    import_deal(k.as_str().map(String::from), item)?;
                }
            }
            _ => {}
        }
    }

    // Initiatives -> unified tracked_topics with kind='project', generate_brief=false (preserves deal kind on slug match)
    if let Some(inits) = doc.get("initiatives") {
        let mut import_init = |slug_hint: Option<String>, item: &YamlValue| -> Result<()> {
            let slug = yaml_str(item, "id").or(slug_hint);
            let title = yaml_str(item, "label")
                .or_else(|| yaml_str(item, "name"))
                .or_else(|| slug.clone())
                .unwrap_or_default();
            if title.is_empty() {
                return Ok(());
            }
            let show_in_lens = item
                .get("show_in_lens")
                .and_then(|x| x.as_bool())
                .unwrap_or(true);
            let deal_hint = yaml_str(item, "deal_tag");
            let description = match deal_hint {
                Some(ref dt) if slug.as_deref() != Some(dt.as_str()) => {
                    format!("Linked deal: {dt}")
                }
                _ => String::new(),
            };
            upsert_tracked_topic(
                conn,
                docs_dir,
                &UpsertTrackedTopicInput {
                    slug,
                    title,
                    kind: Some("project".into()),
                    description: Some(description),
                    keywords: Some(yaml_str_list(item.get("keywords"))),
                    show_in_lens: Some(show_in_lens),
                    generate_brief: Some(false),
                    active: Some(true),
                    ..Default::default()
                },
            )?;
            watchlist_imported += 1;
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
                    import_init(k.as_str().map(String::from), item)?;
                }
            }
            _ => {}
        }
    }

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
        watchlist_imported,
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
    fn yaml_import_merges_into_unified_watchlist_and_preserves_brief_opt_in() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let dir = tempdir().unwrap();
        let yaml_file = dir.path().join("briefing_config.yaml");

        // Pre-enable a living brief for acme-corp before YAML import
        upsert_tracked_topic(
            &conn,
            dir.path(),
            &UpsertTrackedTopicInput {
                slug: Some("acme-corp".into()),
                title: "Acme Corp".into(),
                kind: Some("deal".into()),
                generate_brief: Some(true),
                tracking_prompt: Some("Watch Acme InfoSec blockers".into()),
                ..Default::default()
            },
        )
        .unwrap();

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
  acme-corp:
    label: "Acme Corp"
    keywords: ["acme", "vpc peering"]
    deal_tag: "acme-corp"
    show_in_lens: true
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

        let rep = import_briefing_config_yaml(&conn, Some(dir.path()), &yaml_file).unwrap();
        assert_eq!(rep.watchlist_imported, 3);
        assert_eq!(rep.vip_channels_imported, 2);

        let cfg = get_harness_config(&conn, dir.path(), true).unwrap();
        assert_eq!(cfg.watchlist.len(), 2);

        let acme = cfg.watchlist.iter().find(|w| w.slug == "acme-corp").unwrap();
        assert_eq!(acme.kind, "deal");
        assert!(acme.generate_brief); // Preserved!
        assert_eq!(acme.slack_channels.len(), 2);
        assert_eq!(acme.keywords.len(), 2); // Keywords merged from initiative!
        assert_eq!(acme.stage.as_deref(), Some("Diligence"));

        // Regression: importing an initiative with the same slug as a deal MUST NOT create a duplicate topic:<slug> tag
        let dup_topic_cnt: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tags WHERE namespace = 'topic' AND slug = 'acme-corp'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(dup_topic_cnt, 0);
        assert_eq!(acme.tag.as_ref().unwrap().namespace, "deal");

        let reinvent = cfg.watchlist.iter().find(|w| w.slug == "reinvent").unwrap();
        assert_eq!(reinvent.kind, "project");
        assert!(!reinvent.generate_brief); // Lightweight routing item until toggled on
        assert_eq!(reinvent.keywords.len(), 3);

        // Briefs-only list returns ONLY acme-corp
        let briefs_only =
            list_tracked_topics(&conn, dir.path(), true, true, None, &[]).unwrap();
        assert_eq!(briefs_only.len(), 1);
        assert_eq!(briefs_only[0].slug, "acme-corp");
    }
}
