use crate::actions::{list_answered_questions, list_open_actions, list_pending_questions};
use crate::config::{
    get_harness_config, CalendarClassificationConfig, EmailAutoFilePattern, UserProfileConfig,
};
use crate::instructions::{list_pending_for_run, ClaudeInstruction};
use crate::tags::list_tags;
use crate::time::{normalize_utc, now_utc, today_utc_date, validate_date};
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
    pub vip_slack_since: String,
    pub slack_carryover_since: String,
    pub intel_since: String,
    pub full_email_since: String,
    pub full_slack_since: String,
    pub vip_slack_lookback_days: u32,
    pub slack_carryover_max_days: u32,
    pub effective_vip_slack_hours: u32,
    pub effective_carryover_hours: u32,
    pub clamped: bool,
    pub clamp_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactOpenSlackCarryover {
    /// "message" | "dm"
    pub kind: String,
    pub id: i64,
    pub channel_name: Option<String>,
    pub resolved_channel_id: Option<String>,
    /// `external_ts` for channel messages, `external_id` for DMs
    pub external_key: String,
    pub sender_or_author: String,
    /// "unanswered" | "saved"
    pub bucket: String,
    pub posted_at: String,
    pub link_url: Option<String>,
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
    pub external_key: Option<String>,
    pub status: String,
    pub title: String,
    pub context: String,
    pub answer: String,
    pub answered_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactPendingQuestion {
    pub id: i64,
    pub external_key: Option<String>,
    pub title: String,
    pub context: String,
    pub asked_date: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuestionCounts {
    pub created_today: usize,
    pub pending_total: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompactTopicStage {
    pub slug: String,
    pub title: String,
    pub kind: String,
    pub stage: Option<String>,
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
    /// Currently open `unanswered` and `saved` Slack carryovers on today's dashboard
    /// so incremental hourly update runs can reconcile items answered/unsaved in Slack.
    pub open_slack_carryovers: Vec<CompactOpenSlackCarryover>,
    pub due_topics: Vec<CompactDueTopic>,
    pub quiet_not_due_topics: Vec<String>,
    /// Compact stage snapshot for ALL active watchlist items (due and not-due) so incremental
    /// runs can detect stage mismatches accurately without extra calls.
    pub watchlist_stages: Vec<CompactTopicStage>,
    pub valid_tags: Vec<String>,
    pub open_actions: Vec<CompactOpenAction>,
    pub pending_questions: Vec<CompactPendingQuestion>,
    pub answered_questions: Vec<CompactAnsweredQuestion>,
    pub question_counts: QuestionCounts,
    pub pending_instructions: Vec<ClaudeInstruction>,
    pub existing_today_event_count: i64,
    pub existing_tomorrow_event_count: i64,
    /// Compact UI/Markdown formatting rules for this run (full spec: yarvis://docs/formatting-guidelines).
    pub formatting_guidelines: String,
}

/// Compact formatting contract returned automatically in `get_run_bootstrap` so every run
/// and its subagents format content consistently for Yarvis Dashboard v2 surfaces.
pub const COMPACT_FORMATTING_GUIDELINES: &str = "\
Yarvis UI Formatting Rules (full spec: yarvis://docs/formatting-guidelines):
- Right Rail Inspectors (~330px inner width): bold, italic, `inline code`, compact bullets/numbered lists, and 2-column tables max (| Metric | Value | or | Loop | Status |). Never use #/## headings, >2-col tables, images, fenced code blocks, or raw HTML.
- Inline [label](https://...) links: allowed ONLY in `prior_recap` and `deep_brief.summary`. Everywhere else put URLs in `link_url` or `sources[]`.
- `prior_recap` (Background & History): NEVER a single paragraph. Use reverse-chronological bullets (newest first, ~6-10 max), each starting with a bold date: `- **Dec 8** — takeaway *[Gmail]*`. Use a 2-col table only for 3+ structured metrics/open loops.
- `objective`: 2-3 sentences max; **bold** the #1 goal, decision, or blocker.
- `talking_points[]`: 3-5 items with **bold 2-4 word lead-ins**; no leading `-` or numbering.
- `event_updates.summary` & `deep_brief.summary`: 1-3 crisp lines or 2-3 tight bullets; **bold** key deltas/numbers.
- `tracked_topics`: plain `headline` (<=12 words); **bold** core change in `delta_note`; **bold** lead-in `bullets[]` (no leading `-`); full GFM in `long_markdown` (Snapshot table -> ## Recent Deltas -> ## Open Questions & Risks -> ## Key Contacts & Links).
- `email` / `slack` / `intel` summaries & `focus_text`: 1-2 crisp sentences with **bold** ask/deadline/metric; plain `action_needed` (<=12 words).
- Hygiene: readable dates (`**Dec 8**`, add year only if not current year), bold 2-5 key words (never whole sentences), tag uncertain figures `*(unverified)*`, backtick `#channels`/slugs, no decorative emoji in sidebar fields.";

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

/// Extract a Slack DM/MPIM conversation or user ID (`D...`, `G...`, `C...`, `U...`) from either
/// canonical `external_id` (`dm:<conv_id>:<ts>`) or a Slack permalink (`.../archives/<conv_id>/...`).
fn extract_dm_conversation_id(external_id: &str, link_url: Option<&str>) -> Option<String> {
    let is_slack_id = |s: &str| {
        s.len() >= 8
            && matches!(s.as_bytes().first(), Some(b'D' | b'G' | b'C' | b'U'))
            && s.bytes().all(|b| b.is_ascii_alphanumeric())
    };
    let parts: Vec<&str> = external_id.trim().split(':').collect();
    if parts.len() >= 3 && matches!(parts[0], "dm" | "s") && is_slack_id(parts[1]) {
        return Some(parts[1].to_string());
    }
    if let Some(url) = link_url {
        if let Some(after) = url.split("/archives/").nth(1) {
            let seg = after.split('/').next().unwrap_or("").trim();
            if is_slack_id(seg) {
                return Some(seg.to_string());
            }
        }
    }
    None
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
    let email_hours = cfg.briefing_schedule.email_lookback_hours.max(1);
    let slack_hours = cfg.briefing_schedule.slack_lookback_hours.clamp(1, 2160);
    let vip_slack_days = cfg.briefing_schedule.vip_slack_lookback_days.clamp(1, 30);
    let carryover_max_days = cfg
        .briefing_schedule
        .slack_carryover_max_days
        .clamp(vip_slack_days, 90);
    let effective_vip_slack_hours = (vip_slack_days * 24).max(slack_hours);
    let effective_carryover_hours = (carryover_max_days * 24).max(effective_vip_slack_hours);

    let full_email_dt = now - Duration::hours(i64::from(email_hours));
    let full_slack_dt = now - Duration::hours(i64::from(slack_hours));
    let vip_slack_dt = now - Duration::hours(i64::from(effective_vip_slack_hours));
    let slack_carryover_dt = now - Duration::hours(i64::from(effective_carryover_hours));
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
        vip_slack_since: vip_slack_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        slack_carryover_since: slack_carryover_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        intel_since: intel_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        full_email_since: full_email_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        full_slack_since: full_slack_dt.format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        vip_slack_lookback_days: vip_slack_days,
        slack_carryover_max_days: carryover_max_days,
        effective_vip_slack_hours,
        effective_carryover_hours,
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

    let watchlist_stages: Vec<CompactTopicStage> = cfg
        .watchlist
        .iter()
        .map(|t| CompactTopicStage {
            slug: t.slug.clone(),
            title: t.title.clone(),
            kind: t.kind.clone(),
            stage: t.stage.clone(),
        })
        .collect();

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

    let pending_questions: Vec<CompactPendingQuestion> = list_pending_questions(conn)?
        .into_iter()
        .map(|q| CompactPendingQuestion {
            id: q.id,
            external_key: q.external_key,
            title: q.title,
            context: q.context,
            asked_date: q.asked_date,
        })
        .collect();

    let answered_questions: Vec<CompactAnsweredQuestion> = list_answered_questions(conn, true)?
        .into_iter()
        .filter_map(|q| {
            q.answer.map(|ans| CompactAnsweredQuestion {
                id: q.id,
                external_key: q.external_key,
                status: q.status,
                title: q.title,
                context: q.context,
                answer: ans,
                answered_at: q.answered_at,
            })
        })
        .collect();

    let created_today: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM questions WHERE asked_date = ?1 AND status NOT IN ('dismissed', 'expired')",
            params![today],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let question_counts = QuestionCounts {
        created_today: created_today.max(0) as usize,
        pending_total: pending_questions.len(),
    };

    let pending_instructions = list_pending_for_run(conn).unwrap_or_default();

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

    // Open Slack carryovers on today's dashboard (`unanswered` / `saved`, unresolved)
    // so incremental update runs can surgically re-check only open items.
    let mut open_slack_carryovers: Vec<CompactOpenSlackCarryover> = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT sm.id, sc.channel_name, sm.external_ts, sm.author, sm.bucket, sm.posted_at, COALESCE(sm.link_url, sc.link_url)
             FROM slack_messages sm
             JOIN slack_channels sc ON sc.id = sm.channel_id
             WHERE sc.date = ?1
               AND sm.bucket IN ('unanswered', 'saved')
               AND sm.resolved_at IS NULL
             ORDER BY sm.posted_at DESC, sm.id DESC",
        )?;
        for row in stmt
            .query_map(params![today], |r| {
                let ch_name: String = r.get(1)?;
                let resolved_cid = slack_cache
                    .get(&normalize_channel_name(&ch_name))
                    .cloned()
                    .or_else(|| {
                        vip_slack_channels
                            .iter()
                            .find(|v| {
                                normalize_channel_name(&v.matcher_value)
                                    == normalize_channel_name(&ch_name)
                            })
                            .and_then(|v| v.resolved_channel_id.clone())
                    });
                Ok(CompactOpenSlackCarryover {
                    kind: "message".to_string(),
                    id: r.get(0)?,
                    channel_name: Some(ch_name),
                    resolved_channel_id: resolved_cid,
                    external_key: r.get(2)?,
                    sender_or_author: r.get(3)?,
                    bucket: r.get(4)?,
                    posted_at: r.get(5)?,
                    link_url: r.get(6)?,
                })
            })?
            .flatten()
        {
            open_slack_carryovers.push(row);
        }
    }
    {
        let mut stmt = conn.prepare(
            "SELECT id, external_id, sender, bucket, posted_at, link_url
             FROM slack_dms
             WHERE date = ?1
               AND bucket IN ('unanswered', 'saved')
               AND resolved_at IS NULL
             ORDER BY posted_at DESC, id DESC",
        )?;
        for row in stmt
            .query_map(params![today], |r| {
                let ext_id: String = r.get(1)?;
                let link_url: Option<String> = r.get(5)?;
                let resolved_cid = extract_dm_conversation_id(&ext_id, link_url.as_deref());
                Ok(CompactOpenSlackCarryover {
                    kind: "dm".to_string(),
                    id: r.get(0)?,
                    channel_name: None,
                    resolved_channel_id: resolved_cid,
                    external_key: ext_id,
                    sender_or_author: r.get(2)?,
                    bucket: r.get(3)?,
                    posted_at: r.get(4)?,
                    link_url,
                })
            })?
            .flatten()
        {
            open_slack_carryovers.push(row);
        }
    }

    let high_vip = vip_slack_channels
        .iter()
        .filter(|v| v.priority == "critical" || v.priority == "high")
        .count();
    let norm_vip = vip_slack_channels.len().saturating_sub(high_vip);
    let eff_vip_days_str = if effective_vip_slack_hours % 24 == 0 {
        format!("{}d", effective_vip_slack_hours / 24)
    } else {
        format!("{}h", effective_vip_slack_hours)
    };
    let eff_carry_days_str = if effective_carryover_hours % 24 == 0 {
        format!("{}d", effective_carryover_hours / 24)
    } else {
        format!("{}h", effective_carryover_hours)
    };
    let config_fingerprint = format!(
        "{} watchlist ({} deals, {} projects, {} topics; {} due now), {} VIP Slack ({} high, {} normal), lookbacks {}h email / {}h Slack ({} VIP, {} carryover) / {}d intel",
        cfg.watchlist.len(),
        deal_count,
        project_count,
        topic_count,
        due_topics.len(),
        vip_slack_channels.len(),
        high_vip,
        norm_vip,
        email_hours,
        slack_hours,
        eff_vip_days_str,
        eff_carry_days_str,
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
        open_slack_carryovers,
        due_topics,
        quiet_not_due_topics,
        watchlist_stages,
        valid_tags,
        open_actions,
        pending_questions,
        answered_questions,
        question_counts,
        pending_instructions,
        existing_today_event_count,
        existing_tomorrow_event_count,
        formatting_guidelines: COMPACT_FORMATTING_GUIDELINES.to_string(),
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateItemInput {
    pub external_id: String,
    #[serde(default)]
    pub subject: Option<String>,
    #[serde(default)]
    pub sender: Option<String>,
    /// Latest message timestamp on the thread (RFC 3339). Omit if unknown (fail-open).
    #[serde(default)]
    pub latest_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeptCandidate {
    pub external_id: String,
    pub reason: String, // "new" | "new_reply" | "unknown_timestamp"
    pub prev_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterCandidatesReport {
    pub kind: String,
    pub keep: Vec<KeptCandidate>,
    pub skipped_unchanged: usize,
    pub skipped_noise: usize,
}

fn matches_auto_file_pattern(pattern: &str, subject: &str, sender: &str) -> bool {
    let p = pattern.trim().to_lowercase();
    if p.is_empty() {
        return false;
    }
    let hay = format!("{} {}", sender.to_lowercase(), subject.to_lowercase());
    if p.contains('*') {
        let parts: Vec<&str> = p.split('*').filter(|s| !s.is_empty()).collect();
        if parts.is_empty() {
            return false;
        }
        let mut cursor = 0usize;
        for part in parts {
            if let Some(pos) = hay[cursor..].find(part) {
                cursor += pos + part.len();
            } else {
                return false;
            }
        }
        true
    } else {
        hay.contains(&p)
    }
}

/// Reply-safe deterministic pre-filter for Gmail threads & Slack DMs.
/// Drops configured auto-file noise and unchanged already-stored items,
/// while ALWAYS keeping new items, items with newer replies (`latest_at > stored`),
/// and items with missing/unparseable timestamps (fail-open).
pub fn filter_candidates(
    conn: &Connection,
    managed_docs_dir: &Path,
    kind: &str,
    candidates: &[CandidateItemInput],
) -> Result<FilterCandidatesReport> {
    let k = kind.trim().to_lowercase();
    if k != "email" && k != "slack_dm" {
        return Err(crate::CoreError::Message(format!(
            "Invalid filter_candidates kind '{kind}': expected 'email' or 'slack_dm'"
        )));
    }

    let noise_patterns: Vec<String> = if k == "email" {
        get_harness_config(conn, managed_docs_dir, true)?
            .email_auto_file_patterns
            .into_iter()
            .map(|p| p.pattern)
            .collect()
    } else {
        Vec::new()
    };

    let mut keep = Vec::new();
    let mut skipped_unchanged = 0usize;
    let mut skipped_noise = 0usize;

    for cand in candidates {
        let ext_id = cand.external_id.trim();
        if ext_id.is_empty() {
            continue;
        }
        let subj = cand.subject.as_deref().unwrap_or("");
        let sender = cand.sender.as_deref().unwrap_or("");

        if k == "email"
            && noise_patterns
                .iter()
                .any(|pat| matches_auto_file_pattern(pat, subj, sender))
        {
            skipped_noise += 1;
            continue;
        }

        let stored_ts: Option<String> = if k == "email" {
            conn.query_row(
                "SELECT MAX(received_at) FROM email_items WHERE external_id = ?1 OR thread_id = ?1",
                params![ext_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten()
        } else {
            conn.query_row(
                "SELECT MAX(posted_at) FROM slack_dms WHERE external_id = ?1",
                params![ext_id],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()?
            .flatten()
        };

        let Some(prev_raw) = stored_ts.filter(|s| !s.trim().is_empty()) else {
            // Check whether the external_id exists at all with NULL timestamp -> fail-open if no ts
            let exists_without_ts: bool = if k == "email" {
                conn.query_row(
                    "SELECT EXISTS(SELECT 1 FROM email_items WHERE external_id = ?1)",
                    params![ext_id],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                    != 0
            } else {
                false
            };
            keep.push(KeptCandidate {
                external_id: ext_id.to_string(),
                reason: if exists_without_ts {
                    "unknown_timestamp".into()
                } else {
                    "new".into()
                },
                prev_at: None,
            });
            continue;
        };

        let Some(latest_norm) = cand
            .latest_at
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .and_then(|s| normalize_utc(s).ok())
        else {
            // Fail-open when caller omitted latest_at so we never miss a reply
            keep.push(KeptCandidate {
                external_id: ext_id.to_string(),
                reason: "unknown_timestamp".into(),
                prev_at: Some(prev_raw),
            });
            continue;
        };

        let prev_dt = parse_utc_rfc3339(&prev_raw);
        let latest_dt = parse_utc_rfc3339(&latest_norm);
        match (prev_dt, latest_dt) {
            (Some(p), Some(l)) if l <= p => {
                skipped_unchanged += 1;
            }
            (Some(_), Some(_)) => {
                keep.push(KeptCandidate {
                    external_id: ext_id.to_string(),
                    reason: "new_reply".into(),
                    prev_at: Some(prev_raw),
                });
            }
            _ => {
                keep.push(KeptCandidate {
                    external_id: ext_id.to_string(),
                    reason: "unknown_timestamp".into(),
                    prev_at: Some(prev_raw),
                });
            }
        }
    }

    Ok(FilterCandidatesReport {
        kind: k,
        keep,
        skipped_unchanged,
        skipped_noise,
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

    #[test]
    fn filter_candidates_is_reply_safe_and_drops_noise() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let docs_dir = std::env::temp_dir();

        // Store an existing email at 08:40Z
        crate::streams::upsert_email_item(
            &conn,
            &crate::streams::UpsertEmailItemInput {
                date: "2026-12-07".into(),
                external_id: "thr-meticulous".into(),
                bucket: "act_today".into(),
                subject: "Meticulous Update".into(),
                sender: "brian@datadoghq.com".into(),
                summary: "Initial summary".into(),
                action_needed: None,
                urgency: Some("high".into()),
                link_url: None,
                thread_id: Some("thr-meticulous".into()),
                received_at: Some("2026-12-07T08:40:00Z".into()),
                tags: None,
            },
        )
        .unwrap();

        // Configure an auto-file noise pattern
        crate::config::save_harness_rules(
            &conn,
            &docs_dir,
            &crate::config::HarnessRulesInput {
                user_profile: None,
                briefing_schedule: None,
                email_auto_file_patterns: Some(vec![crate::config::EmailAutoFilePattern {
                    pattern: "noreply@newsletter".into(),
                    category: "newsletter".into(),
                }]),
                calendar_classification: None,
                intel_search_categories: None,
            },
        )
        .unwrap();

        let rep = filter_candidates(
            &conn,
            &docs_dir,
            "email",
            &[
                // 1. Brand new thread -> kept as "new"
                CandidateItemInput {
                    external_id: "thr-new".into(),
                    subject: Some("New deal memo".into()),
                    sender: Some("ceo@startup.ai".into()),
                    latest_at: Some("2026-12-07T09:00:00Z".into()),
                },
                // 2. Existing thread with NO newer reply -> skipped_unchanged
                CandidateItemInput {
                    external_id: "thr-meticulous".into(),
                    subject: Some("Meticulous Update".into()),
                    sender: Some("brian@datadoghq.com".into()),
                    latest_at: Some("2026-12-07T08:40:00Z".into()),
                },
                // 3. Existing thread WITH a new reply at 10:15Z -> kept as "new_reply"
                CandidateItemInput {
                    external_id: "thr-meticulous".into(),
                    subject: Some("Re: Meticulous Update".into()),
                    sender: Some("sesh@datadoghq.com".into()),
                    latest_at: Some("2026-12-07T10:15:00Z".into()),
                },
                // 4. Existing thread with missing timestamp -> fail-open kept as "unknown_timestamp"
                CandidateItemInput {
                    external_id: "thr-meticulous".into(),
                    subject: Some("Meticulous Update".into()),
                    sender: Some("brian@datadoghq.com".into()),
                    latest_at: None,
                },
                // 5. Auto-file newsletter noise -> skipped_noise
                CandidateItemInput {
                    external_id: "thr-spam".into(),
                    subject: Some("Weekly Digest".into()),
                    sender: Some("noreply@newsletter.io".into()),
                    latest_at: Some("2026-12-07T09:30:00Z".into()),
                },
            ],
        )
        .unwrap();

        assert_eq!(rep.skipped_unchanged, 1);
        assert_eq!(rep.skipped_noise, 1);
        assert_eq!(rep.keep.len(), 3);
        assert_eq!(rep.keep[0].reason, "new");
        assert_eq!(rep.keep[1].reason, "new_reply");
        assert_eq!(rep.keep[1].prev_at.as_deref(), Some("2026-12-07T08:40:00Z"));
        assert_eq!(rep.keep[2].reason, "unknown_timestamp");
    }

    #[test]
    fn slack_carryover_buckets_bootstrap_reconciliation_and_notifications() {
        use crate::notifications::{collect_and_mark_new_notifications, NotificationPrefs};
        use crate::queries::get_day_overview;
        use crate::search::search_fts;
        use crate::streams::{
            reconcile_slack_carryovers, upsert_slack_channel, upsert_slack_dm,
            ReconcileSlackCarryoversInput, SlackMessageKeyInput, UpsertSlackChannelInput,
            UpsertSlackDmInput, UpsertSlackMessageInput,
        };
        use crate::tags::{upsert_tag, UpsertTagInput};

        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let deal_tag = upsert_tag(
            &conn,
            &UpsertTagInput {
                namespace: "deal".into(),
                slug: "acme".into(),
                label: "Acme".into(),
                color: None,
                pinned: None,
                metadata_json: None,
            },
        )
        .unwrap();
        let today = today_utc_date();
        let today_naive = NaiveDate::parse_from_str(&today, "%Y-%m-%d").unwrap();
        let days_ago = |d: i64, hm: &str| {
            format!(
                "{}T{}:00Z",
                (today_naive - Duration::days(d)).format("%Y-%m-%d"),
                hm
            )
        };
        let date = today.as_str();

        // 1. Seed a VIP channel with all 4 buckets (incl. same-day saved)
        upsert_slack_channel(
            &conn,
            &UpsertSlackChannelInput {
                date: date.into(),
                channel_name: "#deal-acme".into(),
                activity_level: Some("busy".into()),
                summary: Some("Acme diligence thread".into()),
                message_count: None,
                link_url: None,
                tags: Some(vec!["deal:acme".into()]),
                messages: Some(vec![
                    UpsertSlackMessageInput {
                        external_ts: "1700001.0001".into(),
                        author: "Alice".into(),
                        summary: "Fresh update today".into(),
                        urgency: Some("critical".into()),
                        bucket: Some("recent".into()),
                        link_url: None,
                        posted_at: days_ago(0, "08:00"),
                        tags: None,
                    },
                    UpsertSlackMessageInput {
                        external_ts: "1700001.0002".into(),
                        author: "Bob".into(),
                        summary: "Rolling FYI from 3 days ago".into(),
                        urgency: Some("critical".into()),
                        bucket: Some("rolling".into()),
                        link_url: None,
                        posted_at: days_ago(3, "14:00"),
                        tags: None,
                    },
                    UpsertSlackMessageInput {
                        external_ts: "1700001.0003".into(),
                        author: "Carol".into(),
                        summary: "Unanswered diligence question from 4 days ago".into(),
                        urgency: Some("high".into()),
                        bucket: Some("unanswered".into()),
                        link_url: None,
                        posted_at: days_ago(4, "11:00"),
                        tags: None,
                    },
                    UpsertSlackMessageInput {
                        external_ts: "1700001.0004".into(),
                        author: "Dan".into(),
                        summary: "Saved term sheet link from 5 days ago".into(),
                        urgency: Some("normal".into()),
                        bucket: Some("saved".into()),
                        link_url: None,
                        posted_at: days_ago(5, "16:00"),
                        tags: None,
                    },
                    UpsertSlackMessageInput {
                        external_ts: "1700001.0005".into(),
                        author: "Eve".into(),
                        summary: "Saved message posted today".into(),
                        urgency: Some("normal".into()),
                        bucket: Some("saved".into()),
                        link_url: None,
                        posted_at: days_ago(0, "09:00"),
                        tags: None,
                    },
                ]),
            },
        )
        .unwrap();

        // Carryover-only channel with 1 older unanswered message
        upsert_slack_channel(
            &conn,
            &UpsertSlackChannelInput {
                date: date.into(),
                channel_name: "#quiet-deal".into(),
                activity_level: Some("normal".into()),
                summary: Some("Pending question".into()),
                message_count: None,
                link_url: None,
                tags: None,
                messages: Some(vec![UpsertSlackMessageInput {
                    external_ts: "1700002.0001".into(),
                    author: "Frank".into(),
                    summary: "Did you review the memo?".into(),
                    urgency: Some("normal".into()),
                    bucket: Some("unanswered".into()),
                    link_url: None,
                    posted_at: days_ago(3, "10:00"),
                    tags: None,
                }]),
            },
        )
        .unwrap();

        // DMs: older unanswered + today saved
        upsert_slack_dm(
            &conn,
            &UpsertSlackDmInput {
                date: date.into(),
                external_id: "dm-old-unanswered".into(),
                sender: "Grace".into(),
                summary: "Can we sync on pricing?".into(),
                action_needed: Some("Reply to Grace".into()),
                urgency: Some("critical".into()),
                bucket: Some("unanswered".into()),
                link_url: None,
                posted_at: days_ago(3, "15:00"),
                tags: None,
            },
        )
        .unwrap();
        upsert_slack_dm(
            &conn,
            &UpsertSlackDmInput {
                date: date.into(),
                external_id: "dm-today-saved".into(),
                sender: "Heidi".into(),
                summary: "Deck link for afternoon call".into(),
                action_needed: None,
                urgency: Some("normal".into()),
                bucket: Some("saved".into()),
                link_url: None,
                posted_at: days_ago(0, "09:15"),
                tags: None,
            },
        )
        .unwrap();

        // Routine rolling re-upsert must NOT downgrade saved/unanswered buckets
        upsert_slack_channel(
            &conn,
            &UpsertSlackChannelInput {
                date: date.into(),
                channel_name: "#deal-acme".into(),
                activity_level: Some("busy".into()),
                summary: None,
                message_count: None,
                link_url: None,
                tags: None,
                messages: Some(vec![UpsertSlackMessageInput {
                    external_ts: "1700001.0004".into(),
                    author: "Dan".into(),
                    summary: "Saved term sheet link from 5 days ago".into(),
                    urgency: Some("normal".into()),
                    bucket: Some("rolling".into()),
                    link_url: None,
                    posted_at: days_ago(5, "16:00"),
                    tags: None,
                }]),
            },
        )
        .unwrap();

        // 2. Bootstrap exposes tiered windows + exactly 6 open carryovers (no recent/rolling)
        let docs_dir = std::env::temp_dir();
        let boot = get_run_bootstrap(&conn, &docs_dir, Some(date), Some("UTC"), None).unwrap();
        assert!(boot.lookback_windows.vip_slack_since <= boot.lookback_windows.full_slack_since);
        assert!(boot.lookback_windows.slack_carryover_since <= boot.lookback_windows.vip_slack_since);
        assert_eq!(boot.open_slack_carryovers.len(), 6);
        assert!(boot
            .open_slack_carryovers
            .iter()
            .all(|c| c.bucket == "unanswered" || c.bucket == "saved"));

        // Notifications only fire for 'recent' unresolved critical messages/DMs (not rolling/unanswered!)
        let prefs = NotificationPrefs {
            enabled: true,
            notify_vip_messages: true,
            notify_critical_actions: false,
            notify_conflicts: false,
        };
        let alerts = collect_and_mark_new_notifications(&conn, &prefs).unwrap();
        assert_eq!(alerts.len(), 1);
        assert!(alerts[0].body.contains("Fresh update today"));

        // 3. Hourly update reconciliation:
        //    - Carol (4d ago) + Frank (3d ago) + Grace DM (3d ago) answered in Slack
        //    - All saved items unsaved in Slack (empty active_saved snapshot)
        let rep = reconcile_slack_carryovers(
            &conn,
            &ReconcileSlackCarryoversInput {
                date: date.into(),
                tz: Some("UTC".into()),
                resolved_messages: vec![
                    SlackMessageKeyInput {
                        channel_name: "deal-acme".into(), // without leading '#'
                        external_ts: "1700001.0003".into(),
                    },
                    SlackMessageKeyInput {
                        channel_name: "#quiet-deal".into(),
                        external_ts: "1700002.0001".into(),
                    },
                ],
                resolved_dm_external_ids: vec!["dm-old-unanswered".into()],
                active_saved_messages: Some(vec![]),
                active_saved_dm_external_ids: Some(vec![]),
            },
        )
        .unwrap();
        assert_eq!(rep.resolved_messages, 3); // Carol, Dan, Frank (all posted before date)
        assert_eq!(rep.demoted_today_messages, 1); // Eve (posted today -> demoted to 'recent')
        assert_eq!(rep.resolved_dms, 1); // Grace (posted before date)
        assert_eq!(rep.demoted_today_dms, 1); // Heidi (posted today -> demoted to 'recent')
        assert_eq!(rep.updated_channels, 2);

        // Notifications MUST NOT fire for same-day items demoted to 'recent' after reconciliation!
        let alerts_after = collect_and_mark_new_notifications(&conn, &prefs).unwrap();
        assert!(alerts_after.is_empty());

        // 4. Verify DayOverview + open_slack_carryovers + FTS
        let ov = get_day_overview(&conn, Some(date), &[]).unwrap().unwrap();
        let acme = ov
            .slack_channels
            .iter()
            .find(|c| c.channel_name == "#deal-acme")
            .unwrap();
        assert_eq!(acme.message_count, 3); // Alice (recent), Bob (rolling), Eve (demoted to recent)
        assert_eq!(acme.messages.len(), 3);
        let eve = acme
            .messages
            .iter()
            .find(|m| m.external_ts == "1700001.0005")
            .unwrap();
        assert_eq!(eve.bucket, "recent");

        let quiet = ov
            .slack_channels
            .iter()
            .find(|c| c.channel_name == "#quiet-deal")
            .unwrap();
        assert_eq!(quiet.message_count, 0);
        assert_eq!(quiet.activity_level, "quiet");
        assert!(quiet.messages.is_empty());

        // Tag filter still matches #deal-acme via channel tag
        let ov_tagged = get_day_overview(&conn, Some(date), &[deal_tag.id])
            .unwrap()
            .unwrap();
        assert_eq!(ov_tagged.slack_channels.len(), 1);
        assert_eq!(ov_tagged.slack_channels[0].channel_name, "#deal-acme");

        assert_eq!(ov.slack_dms.len(), 1);
        assert_eq!(ov.slack_dms[0].sender, "Heidi");
        assert_eq!(ov.slack_dms[0].bucket, "recent");

        // Resolved items gone from FTS
        let hits = search_fts(&conn, "diligence question", None, 10).unwrap();
        assert!(hits.is_empty());

        // Subsequent rolling sweep must NOT resurrect already-resolved Carol message
        upsert_slack_channel(
            &conn,
            &UpsertSlackChannelInput {
                date: date.into(),
                channel_name: "#deal-acme".into(),
                activity_level: Some("busy".into()),
                summary: None,
                message_count: None,
                link_url: None,
                tags: None,
                messages: Some(vec![UpsertSlackMessageInput {
                    external_ts: "1700001.0003".into(),
                    author: "Carol".into(),
                    summary: "Unanswered diligence question from 4 days ago".into(),
                    urgency: Some("high".into()),
                    bucket: Some("rolling".into()),
                    link_url: None,
                    posted_at: days_ago(4, "11:00"),
                    tags: None,
                }]),
            },
        )
        .unwrap();
        let ov2 = get_day_overview(&conn, Some(date), &[]).unwrap().unwrap();
        let acme2 = ov2
            .slack_channels
            .iter()
            .find(|c| c.channel_name == "#deal-acme")
            .unwrap();
        assert!(!acme2
            .messages
            .iter()
            .any(|m| m.external_ts == "1700001.0003"));

        let boot_after = get_run_bootstrap(&conn, &docs_dir, Some(date), Some("UTC"), None).unwrap();
        assert!(boot_after.open_slack_carryovers.is_empty());
    }

    #[test]
    fn slack_reconcile_edge_cases_tz_saved_precedence_reopen_counts_tags_fts_and_wal() {
        use crate::db::open_and_migrate;
        use crate::notifications::{collect_and_mark_new_notifications, NotificationPrefs};
        use crate::queries::{get_day_overview, get_related_context};
        use crate::search::{rebuild_search_index, search_fts};
        use crate::streams::{
            reconcile_slack_carryovers, upsert_slack_channel, upsert_slack_dm,
            ReconcileSlackCarryoversInput, SlackMessageKeyInput, UpsertSlackChannelInput,
            UpsertSlackDmInput, UpsertSlackMessageInput,
        };
        use crate::tags::{list_tags, upsert_tag, UpsertTagInput};

        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        // 1. Timezone-aware reconciliation:
        //    - Europe/Berlin (UTC+1): 2026-12-07T23:30:00Z is Dec 8 local -> DEMOTE (not resolve)
        //    - America/Los_Angeles (UTC-8): 2026-12-08T05:30:00Z is Dec 7 local -> RESOLVE (not demote)
        upsert_slack_channel(
            &conn,
            &UpsertSlackChannelInput {
                date: "2026-12-08".into(),
                channel_name: "deal-tz".into(), // no leading '#' -> canonicalized to '#deal-tz'
                activity_level: Some("busy".into()),
                summary: Some("TZ test".into()),
                message_count: Some(37), // explicit channel count with sparse highlights
                link_url: None,
                tags: None,
                messages: Some(vec![
                    UpsertSlackMessageInput {
                        external_ts: "1700.berlin".into(),
                        author: "Lukas".into(),
                        summary: "Berlin late-night message".into(),
                        urgency: Some("critical".into()),
                        bucket: Some("unanswered".into()),
                        link_url: None,
                        posted_at: "2026-12-07T23:30:00Z".into(),
                        tags: None,
                    },
                    UpsertSlackMessageInput {
                        external_ts: "1700.la".into(),
                        author: "Maya".into(),
                        summary: "LA evening message".into(),
                        urgency: Some("high".into()),
                        bucket: Some("unanswered".into()),
                        link_url: None,
                        posted_at: "2026-12-08T05:30:00Z".into(),
                        tags: None,
                    },
                ]),
            },
        )
        .unwrap();

        // Upserting with '#deal-tz' reuses the same channel row (no duplicate channel)
        upsert_slack_channel(
            &conn,
            &UpsertSlackChannelInput {
                date: "2026-12-08".into(),
                channel_name: "#deal-tz".into(),
                activity_level: Some("busy".into()),
                summary: None,
                message_count: Some(37),
                link_url: None,
                tags: None,
                messages: None,
            },
        )
        .unwrap();
        let ch_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM slack_channels WHERE date = '2026-12-08'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(ch_count, 1);

        // Reconcile Berlin message in Europe/Berlin -> demoted (same local day)
        let rep_berlin = reconcile_slack_carryovers(
            &conn,
            &ReconcileSlackCarryoversInput {
                date: "2026-12-08".into(),
                tz: Some("Europe/Berlin".into()),
                resolved_messages: vec![SlackMessageKeyInput {
                    channel_name: "#deal-tz".into(),
                    external_ts: "1700.berlin".into(),
                }],
                resolved_dm_external_ids: vec![],
                active_saved_messages: None,
                active_saved_dm_external_ids: None,
            },
        )
        .unwrap();
        assert_eq!(rep_berlin.demoted_today_messages, 1);
        assert_eq!(rep_berlin.resolved_messages, 0);

        // Reconcile LA message in America/Los_Angeles -> resolved (prior local day) & explicit count decremented 37 -> 36, stays busy!
        let rep_la = reconcile_slack_carryovers(
            &conn,
            &ReconcileSlackCarryoversInput {
                date: "2026-12-08".into(),
                tz: Some("America/Los_Angeles".into()),
                resolved_messages: vec![SlackMessageKeyInput {
                    channel_name: "#deal-tz".into(),
                    external_ts: "1700.la".into(),
                }],
                resolved_dm_external_ids: vec![],
                active_saved_messages: None,
                active_saved_dm_external_ids: None,
            },
        )
        .unwrap();
        assert_eq!(rep_la.resolved_messages, 1);
        assert_eq!(rep_la.demoted_today_messages, 0);

        let ov = get_day_overview(&conn, Some("2026-12-08"), &[])
            .unwrap()
            .unwrap();
        assert_eq!(ov.slack_channels[0].message_count, 36);
        assert_eq!(ov.slack_channels[0].activity_level, "busy");

        // 2. Omitted vs malformed vs conflicting saved snapshot + canonical DM conversation ID extraction + reopen
        let tag_zen = upsert_tag(
            &conn,
            &UpsertTagInput {
                namespace: "deal".into(),
                slug: "zen".into(),
                label: "Zen".into(),
                color: None,
                pinned: None,
                metadata_json: None,
            },
        )
        .unwrap();
        let today = today_utc_date();
        let today_naive = NaiveDate::parse_from_str(&today, "%Y-%m-%d").unwrap();
        let old_ts = format!("{}T10:00:00Z", (today_naive - Duration::days(3)).format("%Y-%m-%d"));
        let today_ts = format!("{}T09:00:00Z", today);

        upsert_slack_dm(
            &conn,
            &UpsertSlackDmInput {
                date: today.clone(),
                external_id: "dm:D09998888:1700555.0001".into(),
                sender: "Nora".into(),
                summary: "Saved AND replied DM".into(),
                action_needed: None,
                urgency: Some("critical".into()),
                bucket: Some("saved".into()),
                link_url: None,
                posted_at: old_ts.clone(),
                tags: Some(vec!["deal:zen".into()]),
            },
        )
        .unwrap();
        upsert_slack_dm(
            &conn,
            &UpsertSlackDmInput {
                date: today.clone(),
                external_id: "dm:D09998888:1700555.0002".into(),
                sender: "Owen".into(),
                summary: "Today critical DM to be demoted".into(),
                action_needed: None,
                urgency: Some("critical".into()),
                bucket: Some("unanswered".into()),
                link_url: None,
                posted_at: today_ts,
                tags: None,
            },
        )
        .unwrap();

        // Canonical DM external_id auto-populates resolved_channel_id in bootstrap!
        let docs_dir = std::env::temp_dir();
        let boot = get_run_bootstrap(&conn, &docs_dir, Some(&today), Some("UTC"), None).unwrap();
        let nora_co = boot
            .open_slack_carryovers
            .iter()
            .find(|c| c.external_key == "dm:D09998888:1700555.0001")
            .unwrap();
        assert_eq!(nora_co.resolved_channel_id.as_deref(), Some("D09998888"));

        // Malformed empty key in active_saved_dm_external_ids is REJECTED
        let bad_snap = reconcile_slack_carryovers(
            &conn,
            &ReconcileSlackCarryoversInput {
                date: today.clone(),
                tz: Some("UTC".into()),
                resolved_messages: vec![],
                resolved_dm_external_ids: vec![],
                active_saved_messages: None,
                active_saved_dm_external_ids: Some(vec!["   ".into()]),
            },
        );
        assert!(bad_snap.is_err());

        // Confirmed active saved DM survives explicit resolved_dm_external_ids; omitted snapshot preserves saves
        let rep_keep = reconcile_slack_carryovers(
            &conn,
            &ReconcileSlackCarryoversInput {
                date: today.clone(),
                tz: Some("UTC".into()),
                resolved_messages: vec![],
                resolved_dm_external_ids: vec![
                    "dm:D09998888:1700555.0001".into(), // saved -> must survive!
                    "dm:D09998888:1700555.0002".into(), // today unanswered -> demoted + notified suppressed
                ],
                active_saved_messages: None,
                active_saved_dm_external_ids: Some(vec!["dm:D09998888:1700555.0001".into()]),
            },
        )
        .unwrap();
        assert_eq!(rep_keep.resolved_dms, 0);
        assert_eq!(rep_keep.demoted_today_dms, 1);

        // Demoted critical DM MUST NOT trigger a push notification!
        let prefs = NotificationPrefs {
            enabled: true,
            notify_vip_messages: true,
            notify_critical_actions: false,
            notify_conflicts: false,
        };
        let alerts = collect_and_mark_new_notifications(&conn, &prefs).unwrap();
        assert!(alerts.is_empty());

        // Unsave Nora's DM -> resolves it, removes from tag day_item_count and FTS rebuild!
        let rep_unsave = reconcile_slack_carryovers(
            &conn,
            &ReconcileSlackCarryoversInput {
                date: today.clone(),
                tz: Some("UTC".into()),
                resolved_messages: vec![],
                resolved_dm_external_ids: vec![],
                active_saved_messages: None,
                active_saved_dm_external_ids: Some(vec![]),
            },
        )
        .unwrap();
        assert_eq!(rep_unsave.resolved_dms, 1);

        let tags_after = list_tags(&conn, Some(&today), None, false).unwrap();
        let zen_tag_row = tags_after.iter().find(|t| t.id == tag_zen.id).unwrap();
        assert_eq!(zen_tag_row.day_item_count, 0);

        rebuild_search_index(&conn).unwrap();
        assert!(search_fts(&conn, "Saved AND replied DM", None, 10)
            .unwrap()
            .is_empty());

        // Reopen resolved saved DM explicitly as 'unanswered' -> bucket becomes 'unanswered' (NOT stale 'saved')!
        let reopened = upsert_slack_dm(
            &conn,
            &UpsertSlackDmInput {
                date: today.clone(),
                external_id: "dm:D09998888:1700555.0001".into(),
                sender: "Nora".into(),
                summary: "Saved AND replied DM".into(),
                action_needed: None,
                urgency: Some("high".into()),
                bucket: Some("unanswered".into()),
                link_url: None,
                posted_at: old_ts,
                tags: None,
            },
        )
        .unwrap();
        assert_eq!(reopened.bucket, "unanswered");
        let ov_reopen = get_day_overview(&conn, Some(&today), &[]).unwrap().unwrap();
        let nora_ov = ov_reopen
            .slack_dms
            .iter()
            .find(|d| d.sender == "Nora")
            .unwrap();
        assert_eq!(nora_ov.bucket, "unanswered");

        // 3. Related-context dedup happens AFTER relevance matching and excludes prior-day self copy
        upsert_slack_channel(
            &conn,
            &UpsertSlackChannelInput {
                date: "2026-12-07".into(),
                channel_name: "#deal-rel".into(),
                activity_level: Some("normal".into()),
                summary: Some("Rel".into()),
                message_count: None,
                link_url: None,
                tags: None,
                messages: Some(vec![UpsertSlackMessageInput {
                    external_ts: "1700.self".into(),
                    author: "Sam".into(),
                    summary: "Carried message about zen".into(),
                    urgency: Some("normal".into()),
                    bucket: Some("recent".into()),
                    link_url: None,
                    posted_at: "2026-12-07T08:00:00Z".into(),
                    tags: Some(vec!["deal:zen".into()]),
                }]),
            },
        )
        .unwrap();
        upsert_slack_channel(
            &conn,
            &UpsertSlackChannelInput {
                date: "2026-12-07".into(),
                channel_name: "#eng-updates".into(),
                activity_level: Some("normal".into()),
                summary: Some("Eng".into()),
                message_count: None,
                link_url: None,
                tags: None,
                messages: Some(vec![UpsertSlackMessageInput {
                    external_ts: "1700.other".into(),
                    author: "Kim".into(),
                    summary: "Yesterday tagged copy".into(),
                    urgency: Some("normal".into()),
                    bucket: Some("recent".into()),
                    link_url: None,
                    posted_at: "2026-12-07T09:00:00Z".into(),
                    tags: Some(vec!["deal:zen".into()]),
                }]),
            },
        )
        .unwrap();
        let today_ch = upsert_slack_channel(
            &conn,
            &UpsertSlackChannelInput {
                date: "2026-12-08".into(),
                channel_name: "#deal-rel".into(),
                activity_level: Some("normal".into()),
                summary: Some("Rel".into()),
                message_count: None,
                link_url: None,
                tags: None,
                messages: Some(vec![UpsertSlackMessageInput {
                    external_ts: "1700.self".into(),
                    author: "Sam".into(),
                    summary: "Carried message about zen".into(),
                    urgency: Some("normal".into()),
                    bucket: Some("unanswered".into()),
                    link_url: None,
                    posted_at: "2026-12-07T08:00:00Z".into(),
                    tags: Some(vec!["deal:zen".into()]),
                }]),
            },
        )
        .unwrap();
        // Today's copy in #eng-updates has NO tag and no matching keyword — must NOT block yesterday's tagged copy!
        upsert_slack_channel(
            &conn,
            &UpsertSlackChannelInput {
                date: "2026-12-08".into(),
                channel_name: "#eng-updates".into(),
                activity_level: Some("normal".into()),
                summary: Some("Eng".into()),
                message_count: None,
                link_url: None,
                tags: None,
                messages: Some(vec![UpsertSlackMessageInput {
                    external_ts: "1700.other".into(),
                    author: "Kim".into(),
                    summary: "Today untagged copy".into(),
                    urgency: Some("normal".into()),
                    bucket: Some("rolling".into()),
                    link_url: None,
                    posted_at: "2026-12-07T09:00:00Z".into(),
                    tags: None,
                }]),
            },
        )
        .unwrap();
        let self_msg_id = today_ch
            .messages
            .iter()
            .find(|m| m.external_ts == "1700.self")
            .unwrap()
            .id;
        let rel = get_related_context(&conn, "slack_message", self_msg_id).unwrap();
        // Yesterday's copy of 1700.self is excluded, while yesterday's tagged 1700.other IS included!
        assert!(!rel
            .related_slack_messages
            .iter()
            .any(|r| r.summary.contains("Carried message about zen")));
        assert!(rel
            .related_slack_messages
            .iter()
            .any(|r| r.summary.contains("Yesterday tagged copy")));

        // 4. Two-connection WAL contention test (BEGIN IMMEDIATE prevents SQLITE_BUSY_SNAPSHOT)
        let tmp_dir = tempfile::tempdir().unwrap();
        let wal_db = tmp_dir.path().join("wal-reconcile.db");
        let c1 = open_and_migrate(&wal_db).unwrap();
        let c2 = open_and_migrate(&wal_db).unwrap();
        upsert_slack_dm(
            &c1,
            &UpsertSlackDmInput {
                date: "2026-12-08".into(),
                external_id: "dm:D00011122:1700.1".into(),
                sender: "Lee".into(),
                summary: "WAL test".into(),
                action_needed: None,
                urgency: Some("normal".into()),
                bucket: Some("unanswered".into()),
                link_url: None,
                posted_at: "2026-12-05T10:00:00Z".into(),
                tags: None,
            },
        )
        .unwrap();
        // Concurrent write on c2 while c1 reconciles sequentially in WAL mode succeeds cleanly
        upsert_slack_dm(
            &c2,
            &UpsertSlackDmInput {
                date: "2026-12-08".into(),
                external_id: "dm:D00011122:1700.2".into(),
                sender: "Pat".into(),
                summary: "Other writer".into(),
                action_needed: None,
                urgency: Some("normal".into()),
                bucket: Some("recent".into()),
                link_url: None,
                posted_at: "2026-12-08T10:00:00Z".into(),
                tags: None,
            },
        )
        .unwrap();
        let wal_rep = reconcile_slack_carryovers(
            &c1,
            &ReconcileSlackCarryoversInput {
                date: "2026-12-08".into(),
                tz: Some("UTC".into()),
                resolved_messages: vec![],
                resolved_dm_external_ids: vec!["dm:D00011122:1700.1".into()],
                active_saved_messages: None,
                active_saved_dm_external_ids: None,
            },
        )
        .unwrap();
        assert_eq!(wal_rep.resolved_dms, 1);
    }
}
