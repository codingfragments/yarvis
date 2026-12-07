use crate::actions::{list_answered_questions, list_open_actions};
use crate::config::{
    get_harness_config, CalendarClassificationConfig, EmailAutoFilePattern, UserProfileConfig,
};
use crate::tags::list_tags;
use crate::time::{now_utc, today_utc_date, validate_date};
use crate::Result;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackChannelCacheInput {
    pub channel_name: String,
    pub channel_id: String,
    #[serde(default)]
    pub is_private: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactLookbackWindows {
    pub email_since: String,
    pub slack_since: String,
    pub intel_since: String,
    pub full_email_since: String,
    pub full_slack_since: String,
    pub clamped: bool,
    pub clamp_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactVipChannel {
    pub matcher_type: String,
    pub matcher_value: String,
    pub priority: String,
    pub project_slug: Option<String>,
    pub resolved_channel_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactDueTopic {
    pub slug: String,
    pub title: String,
    pub kind: String,
    pub stage: Option<String>,
    pub cadence: String,
    pub generate_brief: bool,
    pub doc_ownership: String,
    pub keywords: Vec<String>,
    pub search_guidance: String,
    pub slack_channels: Vec<serde_json::Value>,
    pub last_updated_at: Option<String>,
    pub use_full_lookback: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactOpenAction {
    pub id: i64,
    pub source: String,
    pub title: String,
    pub urgency: String,
    pub due_date: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactAnsweredQuestion {
    pub id: i64,
    pub status: String,
    pub title: String,
    pub answer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunBootstrap {
    pub date: String,
    pub tomorrow: String,
    pub run_type: String,
    pub active_timezone: String,
    pub lookback_windows: CompactLookbackWindows,
    pub config_fingerprint: String,
    pub user_profile: UserProfileConfig,
    pub calendar_classification: CalendarClassificationConfig,
    pub email_auto_file_patterns: Vec<EmailAutoFilePattern>,
    pub intel_search_categories: Vec<serde_json::Value>,
    pub vip_slack_channels: Vec<CompactVipChannel>,
    pub slack_channel_cache: HashMap<String, String>,
    pub due_topics: Vec<CompactDueTopic>,
    pub quiet_not_due_topics: Vec<String>,
    pub valid_tags: Vec<String>,
    pub open_actions: Vec<CompactOpenAction>,
    pub answered_questions: Vec<CompactAnsweredQuestion>,
    pub existing_today_event_count: i64,
    pub existing_tomorrow_event_count: i64,
}

fn normalize_channel_name(raw: &str) -> String {
    let trimmed = raw.trim().to_lowercase();
    if trimmed.starts_with('#') {
        trimmed
    } else {
        format!("#{trimmed}")
    }
}

/// Upsert resolved Slack channel IDs into `slack_channel_cache` and backfill matching
/// `vip_slack_channels.resolved_channel_id` rows so future runs skip `slack_search_channels`.
pub fn cache_slack_channels(
    conn: &Connection,
    entries: &[SlackChannelCacheInput],
) -> Result<usize> {
    let now = now_utc();
    let tx = conn.unchecked_transaction()?;
    let mut saved = 0usize;
    for entry in entries {
        let name = normalize_channel_name(&entry.channel_name);
        let cid = entry.channel_id.trim();
        if name.len() < 2 || cid.is_empty() {
            continue;
        }
        tx.execute(
            "INSERT INTO slack_channel_cache (channel_name, channel_id, is_private, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(channel_name) DO UPDATE SET
                channel_id = excluded.channel_id,
                is_private = excluded.is_private,
                updated_at = excluded.updated_at",
            params![name, cid, if entry.is_private { 1 } else { 0 }, now],
        )?;
        tx.execute(
            "UPDATE vip_slack_channels
             SET resolved_channel_id = ?1, updated_at = ?2
             WHERE LOWER(matcher_value) = LOWER(?3)",
            params![cid, now, name],
        )?;
        saved += 1;
    }
    tx.commit()?;
    Ok(saved)
}

pub fn load_slack_channel_cache(conn: &Connection) -> Result<HashMap<String, String>> {
    let mut map = HashMap::new();
    let mut stmt = conn.prepare("SELECT channel_name, channel_id FROM slack_channel_cache")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    for (name, cid) in rows {
        map.insert(normalize_channel_name(&name), cid);
    }
    // Also merge any resolved_channel_id directly on vip_slack_channels
    let mut stmt2 = conn.prepare(
        "SELECT matcher_value, resolved_channel_id
         FROM vip_slack_channels
         WHERE resolved_channel_id IS NOT NULL AND resolved_channel_id != ''",
    )?;
    let rows2 = stmt2
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    for (name, cid) in rows2 {
        map.entry(normalize_channel_name(&name)).or_insert(cid);
    }
    Ok(map)
}

fn parse_utc_rfc3339(raw: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(raw)
        .ok()
        .map(|dt| dt.with_timezone(&Utc))
}

fn is_topic_due(cadence: &str, run_type: &str, today: &str, last_updated_at: Option<&str>) -> bool {
    match cadence {
        "every_run" => true,
        "on_demand" => false,
        "daily" => {
            if run_type == "update" {
                return false;
            }
            match last_updated_at {
                None => true,
                Some(ts) => &ts[..ts.len().min(10)] < today,
            }
        }
        "weekly" => {
            if run_type == "update" {
                return false;
            }
            match last_updated_at.and_then(parse_utc_rfc3339) {
                None => true,
                Some(dt) => (Utc::now() - dt) >= Duration::days(7),
            }
        }
        _ => run_type == "morning",
    }
}

/// Build a single compact startup payload replacing 6-7 verbose Phase 0 MCP calls.
/// Deterministically computes run_type, lookback windows (with Smart Weekday Lookback Clamp),
/// cadence-filtered due_topics, compact valid_tags, cached Slack IDs, open actions, and answers.
pub fn get_run_bootstrap(
    conn: &Connection,
    managed_docs_dir: &Path,
    date_override: Option<&str>,
    tz_override: Option<&str>,
    force_run_type: Option<&str>,
) -> Result<RunBootstrap> {
    let cfg = get_harness_config(conn, managed_docs_dir, true)?;
    let today = match date_override.map(str::trim).filter(|s| !s.is_empty()) {
        Some(d) => validate_date(d)?,
        None => today_utc_date(),
    };
    let today_naive = NaiveDate::parse_from_str(&today, "%Y-%m-%d")
        .unwrap_or_else(|_| Utc::now().date_naive());
    let tomorrow = (today_naive + Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();

    let active_timezone = tz_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if cfg.user_profile.timezone.trim().is_empty() {
                "UTC".to_string()
            } else {
                cfg.user_profile.timezone.clone()
            }
        });

    // Detect morning vs update
    let has_completed_morning: bool = conn
        .query_row(
            "SELECT EXISTS(
                SELECT 1 FROM briefing_runs
                WHERE date = ?1 AND run_type = 'morning' AND status = 'completed'
            )",
            params![today],
            |r| r.get::<_, i64>(0),
        )
        .unwrap_or(0)
        != 0;

    let run_type = match force_run_type.map(str::trim).filter(|s| !s.is_empty()) {
        Some("morning") => "morning".to_string(),
        Some("update") => "update".to_string(),
        _ => {
            if has_completed_morning {
                "update".to_string()
            } else {
                "morning".to_string()
            }
        }
    };

    let now = Utc::now();
    let full_email_dt = now - Duration::hours(i64::from(cfg.briefing_schedule.email_lookback_hours.max(1)));
    let full_slack_dt = now - Duration::hours(i64::from(cfg.briefing_schedule.slack_lookback_hours.max(1)));
    let intel_dt = now - Duration::days(i64::from(cfg.briefing_schedule.intelligence_lookback_days.max(1)));

    // Latest completed/partial run (for update window) and latest completed morning run (for weekday clamp)
    let latest_run_ts: Option<String> = conn
        .query_row(
            "SELECT completed_at FROM briefing_runs
             WHERE status IN ('completed', 'partial') AND completed_at IS NOT NULL
             ORDER BY completed_at DESC LIMIT 1",
            [],
            |r| r.get(0),
        )
        .optional()?
        .flatten();

    let prev_morning_ts: Option<String> = conn
        .query_row(
            "SELECT completed_at FROM briefing_runs
             WHERE run_type = 'morning' AND status = 'completed' AND date < ?1 AND completed_at IS NOT NULL
             ORDER BY completed_at DESC LIMIT 1",
            params![today],
            |r| r.get(0),
        )
        .optional()?
        .flatten();

    let (email_dt, slack_dt, clamped, clamp_reason) = if run_type == "update" {
        if let Some(dt) = latest_run_ts.as_deref().and_then(parse_utc_rfc3339) {
            let since = dt - Duration::minutes(30);
            (
                since.max(full_email_dt),
                since.max(full_slack_dt),
                true,
                Some("Incremental update window: latest completed run minus 30m overlap".into()),
            )
        } else {
            (full_email_dt, full_slack_dt, false, None)
        }
    } else {
        // Smart Weekday Lookback Clamp: on Tue-Fri mornings after a completed morning run within 48h,
        // clamp steady-state email & Slack lookbacks to max(24h, since_prev_morning + 2h).
        let is_tue_to_fri = matches!(
            today_naive.weekday(),
            Weekday::Tue | Weekday::Wed | Weekday::Thu | Weekday::Fri
        );
        if is_tue_to_fri {
            if let Some(prev_dt) = prev_morning_ts.as_deref().and_then(parse_utc_rfc3339) {
                if (now - prev_dt) <= Duration::hours(48) {
                    let floor_24h = now - Duration::hours(24);
                    let since_prev = (prev_dt - Duration::hours(2)).min(floor_24h);
                    (
                        since_prev.max(full_email_dt),
                        since_prev.max(full_slack_dt),
                        true,
                        Some(format!(
                            "Weekday morning clamp (prior completed morning run at {}; new watchlist items keep full lookback)",
                            prev_dt.format("%Y-%m-%dT%H:%MZ")
                        )),
                    )
                } else {
                    (full_email_dt, full_slack_dt, false, None)
                }
            } else {
                (full_email_dt, full_slack_dt, false, None)
            }
        } else {
            (full_email_dt, full_slack_dt, false, None)
        }
    };

    let lookback_windows = CompactLookbackWindows {
        email_since: email_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        slack_since: slack_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        intel_since: intel_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        full_email_since: full_email_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        full_slack_since: full_slack_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        clamped,
        clamp_reason,
    };

    // Load cached Slack channel IDs + compact VIP list
    let slack_cache = load_slack_channel_cache(conn)?;
    let mut vip_resolved_map: HashMap<i64, Option<String>> = HashMap::new();
    let mut stmt_vip = conn.prepare("SELECT id, resolved_channel_id FROM vip_slack_channels")?;
    for row in stmt_vip
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, Option<String>>(1)?)))?
        .flatten()
    {
        vip_resolved_map.insert(row.0, row.1);
    }

    let vip_slack_channels: Vec<CompactVipChannel> = cfg
        .vip_slack_channels
        .iter()
        .map(|v| {
            let direct = vip_resolved_map.get(&v.id).cloned().flatten();
            let from_cache = slack_cache
                .get(&normalize_channel_name(&v.matcher_value))
                .cloned();
            CompactVipChannel {
                matcher_type: v.matcher_type.clone(),
                matcher_value: v.matcher_value.clone(),
                priority: v.priority.clone(),
                project_slug: v.project_slug.clone(),
                resolved_channel_id: direct.or(from_cache),
            }
        })
        .collect();

    // Filter watchlist into due vs quiet_not_due
    let prev_morning_dt = prev_morning_ts.as_deref().and_then(parse_utc_rfc3339);
    let mut due_topics = Vec::new();
    let mut quiet_not_due_topics = Vec::new();
    let mut deal_count = 0usize;
    let mut project_count = 0usize;
    let mut topic_count = 0usize;

    for t in &cfg.watchlist {
        match t.kind.as_str() {
            "deal" => deal_count += 1,
            "project" => project_count += 1,
            _ => topic_count += 1,
        }
        let last_upd = t.latest_update.as_ref().map(|u| u.created_at.as_str());
        if is_topic_due(&t.cadence, &run_type, &today, last_upd) {
            let is_newly_added = prev_morning_dt
                .and_then(|pm| parse_utc_rfc3339(&t.created_at).map(|c| c >= pm))
                .unwrap_or(last_upd.is_none());
            due_topics.push(CompactDueTopic {
                slug: t.slug.clone(),
                title: t.title.clone(),
                kind: t.kind.clone(),
                stage: t.stage.clone(),
                cadence: t.cadence.clone(),
                generate_brief: t.generate_brief,
                doc_ownership: t.doc_ownership.clone(),
                keywords: t.keywords.clone(),
                search_guidance: t.search_guidance.clone(),
                slack_channels: t
                    .slack_channels
                    .iter()
                    .filter_map(|s| serde_json::to_value(s).ok())
                    .collect(),
                last_updated_at: last_upd.map(str::to_string),
                use_full_lookback: is_newly_added,
            });
        } else {
            quiet_not_due_topics.push(t.slug.clone());
        }
    }

    let valid_tags: Vec<String> = list_tags(conn, None, None, false)?
        .into_iter()
        .filter(|t| t.namespace == "deal" || t.namespace == "topic")
        .map(|t| format!("{}:{}", t.namespace, t.slug))
        .collect();

    let open_actions: Vec<CompactOpenAction> = list_open_actions(conn)?
        .into_iter()
        .map(|a| CompactOpenAction {
            id: a.id,
            source: a.source,
            title: a.title,
            urgency: a.urgency,
            due_date: a.due_date,
        })
        .collect();

    let answered_questions: Vec<CompactAnsweredQuestion> = list_answered_questions(conn, true)?
        .into_iter()
        .filter_map(|q| {
            q.answer.map(|ans| CompactAnsweredQuestion {
                id: q.id,
                status: q.status,
                title: q.title,
                answer: ans,
            })
        })
        .collect();

    let existing_today_event_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM calendar_events WHERE date = ?1",
            params![today],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let existing_tomorrow_event_count: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM calendar_events WHERE date = ?1",
            params![tomorrow],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let high_vip = vip_slack_channels
        .iter()
        .filter(|v| v.priority == "critical" || v.priority == "high")
        .count();
    let norm_vip = vip_slack_channels.len().saturating_sub(high_vip);
    let config_fingerprint = format!(
        "{} watchlist ({} deals, {} projects, {} topics; {} due now), {} VIP Slack ({} high, {} normal), lookbacks {}h email / {}h Slack / {}d intel",
        cfg.watchlist.len(),
        deal_count,
        project_count,
        topic_count,
        due_topics.len(),
        vip_slack_channels.len(),
        high_vip,
        norm_vip,
        cfg.briefing_schedule.email_lookback_hours,
        cfg.briefing_schedule.slack_lookback_hours,
        cfg.briefing_schedule.intelligence_lookback_days
    );

    Ok(RunBootstrap {
        date: today,
        tomorrow,
        run_type,
        active_timezone,
        lookback_windows,
        config_fingerprint,
        user_profile: cfg.user_profile,
        calendar_classification: cfg.calendar_classification,
        email_auto_file_patterns: cfg.email_auto_file_patterns,
        intel_search_categories: cfg
            .intel_search_categories
            .into_iter()
            .filter_map(|c| serde_json::to_value(c).ok())
            .collect(),
        vip_slack_channels,
        slack_channel_cache: slack_cache,
        due_topics,
        quiet_not_due_topics,
        valid_tags,
        open_actions,
        answered_questions,
        existing_today_event_count,
        existing_tomorrow_event_count,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{upsert_vip_channel, UpsertVipChannelInput};
    use crate::db::{migrate, open_memory_db};
    use crate::streams::{finish_briefing_run, start_briefing_run};

    #[test]
    fn bootstrap_caches_slack_ids_and_detects_run_type() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        upsert_vip_channel(
            &conn,
            &UpsertVipChannelInput {
                id: None,
                matcher_type: "name".into(),
                matcher_value: "#corpdev-backroom".into(),
                priority: Some("high".into()),
                description: None,
                project_slug: None,
                active: Some(true),
                sort_order: None,
            },
        )
        .unwrap();

        let n = cache_slack_channels(
            &conn,
            &[SlackChannelCacheInput {
                channel_name: "corpdev-backroom".into(),
                channel_id: "G010P3AFD2M".into(),
                is_private: true,
            }],
        )
        .unwrap();
        assert_eq!(n, 1);

        let docs_dir = std::env::temp_dir();
        let b1 = get_run_bootstrap(&conn, &docs_dir, Some("2026-12-07"), Some("Europe/Berlin"), None).unwrap();
        assert_eq!(b1.run_type, "morning");
        assert_eq!(b1.tomorrow, "2026-12-08");
        assert_eq!(b1.active_timezone, "Europe/Berlin");
        assert_eq!(
            b1.vip_slack_channels[0].resolved_channel_id.as_deref(),
            Some("G010P3AFD2M")
        );

        // Complete a morning run -> next bootstrap detects update!
        let run = start_briefing_run(&conn, "2026-12-07", "morning", Some("test")).unwrap();
        finish_briefing_run(&conn, run.id, Some("completed"), Some("ok")).unwrap();

        let b2 = get_run_bootstrap(&conn, &docs_dir, Some("2026-12-07"), None, None).unwrap();
        assert_eq!(b2.run_type, "update");
        assert!(b2.lookback_windows.clamped);
    }
}
