use crate::models::{
    BriefingDay, BriefingRun, EmailPreview, IntelPreview, SlackChannelPreview, SlackDmPreview,
    SlackMessagePreview,
};
use crate::search::{delete_fts_entry, upsert_fts_entry};
use crate::tags::{attach_tag_specs, fetch_tags_for_entities};
use crate::time::{local_date_for_rfc3339, normalize_utc, now_utc, parse_iana_tz, validate_date};
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

const VALID_RUN_TYPES: &[&str] = &["morning", "update", "manual"];
const VALID_RUN_STATUS: &[&str] = &["running", "completed", "partial", "failed"];
const VALID_BUCKETS: &[&str] = &["act_today", "fyi"];
const VALID_SLACK_BUCKETS: &[&str] = &["recent", "rolling", "unanswered", "saved"];
const VALID_URGENCY: &[&str] = &["low", "normal", "high", "critical"];
const VALID_ACTIVITY: &[&str] = &["quiet", "normal", "busy", "urgent"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertBriefingDayInput {
    pub date: String,
    pub greeting: Option<String>,
    pub focus_text: Option<String>,
    pub calendar_summary: Option<String>,
    pub fun_fact: Option<String>,
    pub fun_joke: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertEmailItemInput {
    pub date: String,
    pub external_id: String,
    pub bucket: String,
    pub subject: String,
    pub sender: String,
    pub summary: String,
    pub action_needed: Option<String>,
    pub urgency: Option<String>,
    pub link_url: Option<String>,
    pub thread_id: Option<String>,
    pub received_at: Option<String>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertSlackMessageInput {
    pub external_ts: String,
    pub author: String,
    pub summary: String,
    pub urgency: Option<String>,
    #[serde(default)]
    pub bucket: Option<String>,
    pub link_url: Option<String>,
    pub posted_at: String,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertSlackChannelInput {
    pub date: String,
    pub channel_name: String,
    pub activity_level: Option<String>,
    pub summary: Option<String>,
    pub message_count: Option<i64>,
    pub link_url: Option<String>,
    pub tags: Option<Vec<String>>,
    pub messages: Option<Vec<UpsertSlackMessageInput>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertSlackDmInput {
    pub date: String,
    pub external_id: String,
    pub sender: String,
    pub summary: String,
    pub action_needed: Option<String>,
    pub urgency: Option<String>,
    #[serde(default)]
    pub bucket: Option<String>,
    pub link_url: Option<String>,
    pub posted_at: String,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlackMessageKeyInput {
    pub channel_name: String,
    pub external_ts: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconcileSlackCarryoversInput {
    pub date: String,
    /// Active IANA timezone (e.g. `Europe/Berlin`, `America/Los_Angeles`) used to convert
    /// UTC `posted_at` instants into logical dates before comparing with `date`.
    /// Defaults to stored `user_profile.timezone` if set, else `UTC`.
    #[serde(default)]
    pub tz: Option<String>,
    /// Channel messages (`bucket = 'unanswered'`) that the user answered/reacted to in Slack.
    /// Confirmed `saved` items are governed by `active_saved_messages` and survive reply/reaction.
    #[serde(default)]
    pub resolved_messages: Vec<SlackMessageKeyInput>,
    /// DM external_ids (`bucket = 'unanswered'`) that the user answered/reacted to in Slack.
    #[serde(default)]
    pub resolved_dm_external_ids: Vec<String>,
    /// Optional authoritative snapshot of currently saved channel messages (`is:saved`/`is:todos`).
    /// Omit (`None`) whenever pagination or search coverage was incomplete.
    /// When `Some(...)`, any active `bucket = 'saved'` message for `date` not in this set is resolved.
    #[serde(default)]
    pub active_saved_messages: Option<Vec<SlackMessageKeyInput>>,
    /// Optional authoritative snapshot of currently saved DM external_ids (`is:saved`/`is:todos`).
    /// Omit (`None`) whenever pagination or search coverage was incomplete.
    /// When `Some(...)`, any active `bucket = 'saved'` DM for `date` not in this set is resolved.
    #[serde(default)]
    pub active_saved_dm_external_ids: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReconcileSlackCarryoversReport {
    pub date: String,
    pub resolved_messages: usize,
    pub demoted_today_messages: usize,
    pub resolved_dms: usize,
    pub demoted_today_dms: usize,
    pub updated_channels: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertIntelItemInput {
    pub date: String,
    pub external_id: String,
    pub category_slug: String,
    pub category_label: Option<String>,
    pub title: String,
    pub summary: String,
    pub source_name: Option<String>,
    pub link_url: Option<String>,
    pub published_at: Option<String>,
    pub tags: Option<Vec<String>>,
}

fn ensure_day(conn: &Connection, date: &str, now: &str) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO briefing_days (date, greeting, focus_text, calendar_summary, updated_at)
         VALUES (?1, '', '', '', ?2)",
        params![date, now],
    )?;
    Ok(())
}

fn validate_urgency(raw: Option<&str>) -> Result<String> {
    let u = raw.unwrap_or("normal").trim().to_lowercase();
    if VALID_URGENCY.contains(&u.as_str()) {
        Ok(u)
    } else {
        Err(CoreError::Message(format!(
            "Invalid urgency '{u}': expected one of {}",
            VALID_URGENCY.join(", ")
        )))
    }
}

fn validate_slack_bucket(raw: Option<&str>) -> Result<String> {
    let trimmed = raw.unwrap_or("recent").trim().to_lowercase();
    let b = if trimmed.is_empty() {
        "recent".to_string()
    } else {
        trimmed
    };
    if VALID_SLACK_BUCKETS.contains(&b.as_str()) {
        Ok(b)
    } else {
        Err(CoreError::Message(format!(
            "Invalid Slack bucket '{b}': expected one of {}",
            VALID_SLACK_BUCKETS.join(", ")
        )))
    }
}

fn slack_bucket_rank(bucket: &str) -> u8 {
    match bucket {
        "saved" => 3,
        "unanswered" => 2,
        "recent" => 1,
        "rolling" => 0,
        _ => 1,
    }
}

fn normalize_channel_key(name: &str) -> String {
    name.trim().trim_start_matches('#').to_lowercase()
}

fn canonical_channel_display_name(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.starts_with('#') {
        trimmed.to_string()
    } else {
        format!("#{trimmed}")
    }
}

/// Shared bucket + soft-resolution merge helper for `slack_messages` and `slack_dms`.
///
/// Rules:
/// - New row -> `(incoming_bucket, None)`.
/// - Previously resolved row:
///   - Explicit `unanswered` or `saved` reopens the row cleanly with the **incoming** bucket
///     (never ranking against stale resolved history).
///   - Routine `recent`/`rolling` (or omitted bucket) preserves `prev_bucket` and `prev_resolved`
///     so already-resolved carryovers are never resurrected.
/// - Active (`resolved_at IS NULL`) row:
///   - Omitted bucket preserves `prev_bucket`.
///   - Explicit bucket takes the higher-signal classification (`saved` > `unanswered` > `recent` > `rolling`).
fn merge_slack_bucket_and_resolved(
    existing: Option<(&str, Option<&str>)>,
    bucket_explicit: bool,
    incoming_bucket: &str,
) -> (String, Option<String>) {
    match existing {
        None => (incoming_bucket.to_string(), None),
        Some((prev_bucket, Some(prev_resolved))) => {
            if bucket_explicit && matches!(incoming_bucket, "unanswered" | "saved") {
                (incoming_bucket.to_string(), None)
            } else {
                (prev_bucket.to_string(), Some(prev_resolved.to_string()))
            }
        }
        Some((prev_bucket, None)) => {
            let merged_bucket = if !bucket_explicit {
                prev_bucket.to_string()
            } else if slack_bucket_rank(incoming_bucket) >= slack_bucket_rank(prev_bucket) {
                incoming_bucket.to_string()
            } else {
                prev_bucket.to_string()
            };
            (merged_bucket, None)
        }
    }
}

pub fn start_briefing_run(
    conn: &Connection,
    date: &str,
    run_type: &str,
    summary: Option<&str>,
) -> Result<BriefingRun> {
    let date = validate_date(date)?;
    let rt = run_type.trim().to_lowercase();
    if !VALID_RUN_TYPES.contains(&rt.as_str()) {
        return Err(CoreError::Message(format!(
            "Invalid run_type '{rt}': expected one of {}",
            VALID_RUN_TYPES.join(", ")
        )));
    }
    let now = now_utc();
    ensure_day(conn, &date, &now)?;
    let sum = summary.unwrap_or("").trim();
    conn.execute(
        "INSERT INTO briefing_runs (date, run_type, started_at, status, summary)
         VALUES (?1, ?2, ?3, 'running', ?4)",
        params![date, rt, now, sum],
    )?;
    let id = conn.last_insert_rowid();
    Ok(BriefingRun {
        id,
        date,
        run_type: rt,
        started_at: now,
        completed_at: None,
        status: "running".into(),
        summary: sum.to_string(),
    })
}

pub fn finish_briefing_run(
    conn: &Connection,
    run_id: i64,
    status: Option<&str>,
    summary: Option<&str>,
) -> Result<BriefingRun> {
    let st = status.unwrap_or("completed").trim().to_lowercase();
    if !VALID_RUN_STATUS.contains(&st.as_str()) {
        return Err(CoreError::Message(format!(
            "Invalid run status '{st}': expected one of {}",
            VALID_RUN_STATUS.join(", ")
        )));
    }
    let now = now_utc();
    let updated = conn.execute(
        "UPDATE briefing_runs
         SET status = ?1,
             completed_at = ?2,
             summary = CASE WHEN ?3 IS NOT NULL AND ?3 != '' THEN ?3 ELSE summary END
         WHERE id = ?4",
        params![st, now, summary.map(str::trim), run_id],
    )?;
    if updated == 0 {
        return Err(CoreError::Message(format!("Briefing run id {run_id} not found")));
    }

    let run: BriefingRun = conn.query_row(
        "SELECT id, date, run_type, started_at, completed_at, status, summary
         FROM briefing_runs WHERE id = ?1",
        params![run_id],
        |r| {
            Ok(BriefingRun {
                id: r.get(0)?,
                date: r.get(1)?,
                run_type: r.get(2)?,
                started_at: r.get(3)?,
                completed_at: r.get(4)?,
                status: r.get(5)?,
                summary: r.get(6)?,
            })
        },
    )?;

    conn.execute(
        "UPDATE briefing_days SET updated_at = ?1 WHERE date = ?2",
        params![now, run.date],
    )?;
    Ok(run)
}

pub fn upsert_briefing_day(
    conn: &Connection,
    input: &UpsertBriefingDayInput,
) -> Result<BriefingDay> {
    let date = validate_date(&input.date)?;
    let now = now_utc();

    conn.execute(
        "INSERT INTO briefing_days (date, greeting, focus_text, calendar_summary, fun_fact, fun_joke, updated_at)
         VALUES (?1, COALESCE(?2, ''), COALESCE(?3, ''), COALESCE(?4, ''), ?5, ?6, ?7)
         ON CONFLICT(date) DO UPDATE SET
            greeting = COALESCE(?2, briefing_days.greeting),
            focus_text = COALESCE(?3, briefing_days.focus_text),
            calendar_summary = COALESCE(?4, briefing_days.calendar_summary),
            fun_fact = COALESCE(?5, briefing_days.fun_fact),
            fun_joke = COALESCE(?6, briefing_days.fun_joke),
            updated_at = ?7",
        params![
            date,
            input.greeting,
            input.focus_text,
            input.calendar_summary,
            input.fun_fact,
            input.fun_joke,
            now
        ],
    )?;

    conn.query_row(
        "SELECT date, greeting, focus_text, calendar_summary, fun_fact, fun_joke, updated_at
         FROM briefing_days WHERE date = ?1",
        params![date],
        |r| {
            Ok(BriefingDay {
                date: r.get(0)?,
                greeting: r.get(1)?,
                focus_text: r.get(2)?,
                calendar_summary: r.get(3)?,
                fun_fact: r.get(4)?,
                fun_joke: r.get(5)?,
                updated_at: r.get(6)?,
            })
        },
    )
    .map_err(Into::into)
}

pub fn upsert_email_item(conn: &Connection, input: &UpsertEmailItemInput) -> Result<EmailPreview> {
    let date = validate_date(&input.date)?;
    let bucket = input.bucket.trim().to_lowercase();
    if !VALID_BUCKETS.contains(&bucket.as_str()) {
        return Err(CoreError::Message(format!(
            "Invalid email bucket '{bucket}': expected 'act_today' or 'fyi'"
        )));
    }
    let urgency = validate_urgency(input.urgency.as_deref())?;
    let received_at = match &input.received_at {
        Some(ts) if !ts.trim().is_empty() => Some(normalize_utc(ts)?),
        _ => None,
    };
    let ext_id = input.external_id.trim();
    if ext_id.is_empty() || input.subject.trim().is_empty() {
        return Err(CoreError::Message(
            "Email external_id and subject cannot be empty".into(),
        ));
    }
    let now = now_utc();

    let tx = conn.unchecked_transaction()?;
    ensure_day(&tx, &date, &now)?;

    tx.execute(
        "INSERT INTO email_items (
            date, external_id, bucket, subject, sender, summary, action_needed, urgency, link_url, thread_id, received_at, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
         ON CONFLICT(date, external_id) DO UPDATE SET
            bucket = excluded.bucket,
            subject = excluded.subject,
            sender = excluded.sender,
            summary = excluded.summary,
            action_needed = excluded.action_needed,
            urgency = excluded.urgency,
            link_url = COALESCE(excluded.link_url, email_items.link_url),
            thread_id = COALESCE(excluded.thread_id, email_items.thread_id),
            received_at = COALESCE(excluded.received_at, email_items.received_at),
            updated_at = excluded.updated_at",
        params![
            date,
            ext_id,
            bucket,
            input.subject.trim(),
            input.sender.trim(),
            input.summary.trim(),
            input.action_needed,
            urgency,
            input.link_url,
            input.thread_id,
            received_at,
            now
        ],
    )?;

    let id: i64 = tx.query_row(
        "SELECT id FROM email_items WHERE date = ?1 AND external_id = ?2",
        params![date, ext_id],
        |r| r.get(0),
    )?;

    let tag_text = if let Some(ref specs) = input.tags {
        attach_tag_specs(&tx, "email_item", id, specs)?.join(" ")
    } else {
        String::new()
    };

    upsert_fts_entry(
        &tx,
        "email_item",
        id,
        &date,
        input.subject.trim(),
        &format!(
            "{} {} {}",
            input.sender.trim(),
            input.summary.trim(),
            input.action_needed.as_deref().unwrap_or("")
        ),
        &tag_text,
    )?;

    tx.execute(
        "UPDATE briefing_days SET updated_at = ?1 WHERE date = ?2",
        params![now, date],
    )?;
    tx.commit()?;

    let mut tags = fetch_tags_for_entities(conn, "email_item", &[id])?;
    Ok(EmailPreview {
        id,
        bucket,
        subject: input.subject.trim().to_string(),
        sender: input.sender.trim().to_string(),
        summary: input.summary.trim().to_string(),
        action_needed: input.action_needed.clone(),
        urgency,
        link_url: input.link_url.clone(),
        received_at,
        tags: tags.remove(&id).unwrap_or_default(),
    })
}

pub fn upsert_slack_channel(
    conn: &Connection,
    input: &UpsertSlackChannelInput,
) -> Result<SlackChannelPreview> {
    let date = validate_date(&input.date)?;
    let channel_name = input.channel_name.trim();
    if channel_name.is_empty() {
        return Err(CoreError::Message("channel_name cannot be empty".into()));
    }
    let activity_level = input
        .activity_level
        .as_deref()
        .unwrap_or("normal")
        .trim()
        .to_lowercase();
    if !VALID_ACTIVITY.contains(&activity_level.as_str()) {
        return Err(CoreError::Message(format!(
            "Invalid activity_level '{activity_level}': expected one of {}",
            VALID_ACTIVITY.join(", ")
        )));
    }
    let summary = input.summary.as_deref().unwrap_or("").trim();
    let msg_count = input
        .message_count
        .unwrap_or_else(|| input.messages.as_ref().map(|m| m.len() as i64).unwrap_or(0));
    let now = now_utc();

    let tx = conn.unchecked_transaction()?;
    ensure_day(&tx, &date, &now)?;

    // Canonicalize channel lookup case-insensitively with/without leading '#' so
    // '#deal-acme' and 'deal-acme' reuse one row instead of duplicating channels.
    let norm_key = normalize_channel_key(channel_name);
    let existing_ch: Option<(i64, String, String)> = tx
        .query_row(
            "SELECT id, channel_name, activity_level
             FROM slack_channels
             WHERE date = ?1 AND LOWER(LTRIM(channel_name, '#')) = ?2
             ORDER BY id ASC LIMIT 1",
            params![date, norm_key],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let effective_channel_name = existing_ch
        .as_ref()
        .map(|(_, name, _)| name.clone())
        .unwrap_or_else(|| canonical_channel_display_name(channel_name));
    let prev_activity_level = existing_ch.as_ref().map(|(_, _, lvl)| lvl.clone());

    // Look up cached Slack channel ID (C0.../G0...) to auto-build direct Slack permalinks when omitted
    let norm_ch = format!("#{norm_key}");
    let cached_channel_id: Option<String> = tx
        .query_row(
            "SELECT channel_id FROM slack_channel_cache WHERE LOWER(channel_name) = ?1",
            params![norm_ch],
            |r| r.get(0),
        )
        .optional()?
        .or_else(|| {
            tx.query_row(
                "SELECT resolved_channel_id FROM vip_slack_channels
                 WHERE LOWER(matcher_value) = ?1 AND resolved_channel_id IS NOT NULL AND resolved_channel_id != ''",
                params![norm_ch],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
        });

    let effective_ch_link: Option<String> = input
        .link_url
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            cached_channel_id
                .as_ref()
                .map(|cid| format!("https://dd.slack.com/archives/{cid}"))
        });

    tx.execute(
        "INSERT INTO slack_channels (date, channel_name, activity_level, summary, message_count, link_url, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(date, channel_name) DO UPDATE SET
            activity_level = excluded.activity_level,
            summary = CASE WHEN excluded.summary = '' THEN slack_channels.summary ELSE excluded.summary END,
            message_count = excluded.message_count,
            link_url = COALESCE(excluded.link_url, slack_channels.link_url),
            updated_at = excluded.updated_at",
        params![
            date,
            effective_channel_name,
            activity_level,
            summary,
            msg_count,
            effective_ch_link,
            now
        ],
    )?;

    let ch_id: i64 = tx.query_row(
        "SELECT id FROM slack_channels WHERE date = ?1 AND channel_name = ?2",
        params![date, effective_channel_name],
        |r| r.get(0),
    )?;

    let ch_tag_text = if let Some(ref specs) = input.tags {
        attach_tag_specs(&tx, "slack_channel", ch_id, specs)?.join(" ")
    } else {
        String::new()
    };

    upsert_fts_entry(
        &tx,
        "slack_channel",
        ch_id,
        &date,
        &effective_channel_name,
        summary,
        &ch_tag_text,
    )?;

    let mut out_messages = Vec::new();
    if let Some(ref messages) = input.messages {
        for m in messages {
            let posted_at = normalize_utc(&m.posted_at)?;
            let urg = validate_urgency(m.urgency.as_deref())?;
            let bucket_explicit = m
                .bucket
                .as_deref()
                .map(str::trim)
                .is_some_and(|s| !s.is_empty());
            let incoming_bucket = validate_slack_bucket(m.bucket.as_deref())?;
            let ext_ts = m.external_ts.trim();
            let effective_msg_link: Option<String> = m
                .link_url
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| {
                    cached_channel_id.as_ref().map(|cid| {
                        // Build exact Slack message permalink when external_ts looks like a Slack ts (digits + optional dot)
                        let digits: String = ext_ts.chars().filter(|c| c.is_ascii_digit()).collect();
                        if digits.len() >= 10 {
                            format!("https://dd.slack.com/archives/{cid}/p{digits}")
                        } else {
                            format!("https://dd.slack.com/archives/{cid}")
                        }
                    })
                });
            let existing: Option<(i64, String, Option<String>)> = tx
                .query_row(
                    "SELECT id, bucket, resolved_at FROM slack_messages WHERE channel_id = ?1 AND external_ts = ?2",
                    params![ch_id, ext_ts],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;

            let (final_bucket, final_resolved_at) = merge_slack_bucket_and_resolved(
                existing
                    .as_ref()
                    .map(|(_, b, r)| (b.as_str(), r.as_deref())),
                bucket_explicit,
                &incoming_bucket,
            );

            tx.execute(
                "INSERT INTO slack_messages (channel_id, external_ts, author, summary, urgency, bucket, resolved_at, link_url, posted_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT(channel_id, external_ts) DO UPDATE SET
                    author = excluded.author,
                    summary = excluded.summary,
                    urgency = excluded.urgency,
                    bucket = excluded.bucket,
                    resolved_at = excluded.resolved_at,
                    link_url = COALESCE(excluded.link_url, slack_messages.link_url),
                    posted_at = excluded.posted_at",
                params![
                    ch_id,
                    ext_ts,
                    m.author.trim(),
                    m.summary.trim(),
                    urg,
                    final_bucket,
                    final_resolved_at,
                    effective_msg_link,
                    posted_at
                ],
            )?;
            let msg_id: i64 = tx.query_row(
                "SELECT id FROM slack_messages WHERE channel_id = ?1 AND external_ts = ?2",
                params![ch_id, ext_ts],
                |r| r.get(0),
            )?;
            let msg_tag_text = if let Some(ref specs) = m.tags {
                attach_tag_specs(&tx, "slack_message", msg_id, specs)?.join(" ")
            } else {
                String::new()
            };
            if final_resolved_at.is_none() {
                upsert_fts_entry(
                    &tx,
                    "slack_message",
                    msg_id,
                    &date,
                    &format!("{effective_channel_name} · {}", m.author.trim()),
                    m.summary.trim(),
                    &msg_tag_text,
                )?;
                out_messages.push(SlackMessagePreview {
                    id: msg_id,
                    external_ts: ext_ts.to_string(),
                    author: m.author.trim().to_string(),
                    summary: m.summary.trim().to_string(),
                    urgency: urg,
                    bucket: final_bucket,
                    link_url: effective_msg_link,
                    posted_at,
                    tags: Vec::new(),
                });
            }
        }
    }

    // Recompute message_count from active (unresolved) rows when caller did not pin an explicit count.
    // Also avoid flipping a quiet channel to busy if every supplied message was already resolved.
    let (final_msg_count, final_activity_level): (i64, String) =
        if input.message_count.is_none() && input.messages.is_some() {
            let active_cnt: i64 = tx.query_row(
                "SELECT COUNT(*) FROM slack_messages WHERE channel_id = ?1 AND resolved_at IS NULL",
                params![ch_id],
                |r| r.get(0),
            )?;
            let eff_activity = if active_cnt == 0 && out_messages.is_empty() {
                prev_activity_level.unwrap_or_else(|| "quiet".to_string())
            } else {
                activity_level.clone()
            };
            tx.execute(
                "UPDATE slack_channels SET message_count = ?1, activity_level = ?2 WHERE id = ?3",
                params![active_cnt, eff_activity, ch_id],
            )?;
            (active_cnt, eff_activity)
        } else {
            (msg_count, activity_level)
        };

    tx.execute(
        "UPDATE briefing_days SET updated_at = ?1 WHERE date = ?2",
        params![now, date],
    )?;
    tx.commit()?;

    let mut ch_tags = fetch_tags_for_entities(conn, "slack_channel", &[ch_id])?;
    let msg_ids: Vec<i64> = out_messages.iter().map(|m| m.id).collect();
    let mut msg_tags = fetch_tags_for_entities(conn, "slack_message", &msg_ids)?;
    for m in &mut out_messages {
        if let Some(t) = msg_tags.remove(&m.id) {
            m.tags = t;
        }
    }

    Ok(SlackChannelPreview {
        id: ch_id,
        channel_name: effective_channel_name,
        activity_level: final_activity_level,
        summary: summary.to_string(),
        message_count: final_msg_count,
        link_url: effective_ch_link,
        tags: ch_tags.remove(&ch_id).unwrap_or_default(),
        messages: out_messages,
    })
}

pub fn upsert_slack_dm(conn: &Connection, input: &UpsertSlackDmInput) -> Result<SlackDmPreview> {
    let date = validate_date(&input.date)?;
    let posted_at = normalize_utc(&input.posted_at)?;
    let urgency = validate_urgency(input.urgency.as_deref())?;
    let bucket_explicit = input
        .bucket
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    let incoming_bucket = validate_slack_bucket(input.bucket.as_deref())?;
    let ext_id = input.external_id.trim();
    if ext_id.is_empty() || input.sender.trim().is_empty() {
        return Err(CoreError::Message(
            "Slack DM external_id and sender cannot be empty".into(),
        ));
    }
    let now = now_utc();

    let tx = conn.unchecked_transaction()?;
    ensure_day(&tx, &date, &now)?;

    let existing: Option<(i64, String, Option<String>)> = tx
        .query_row(
            "SELECT id, bucket, resolved_at FROM slack_dms WHERE date = ?1 AND external_id = ?2",
            params![date, ext_id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    let (final_bucket, final_resolved_at) = merge_slack_bucket_and_resolved(
        existing
            .as_ref()
            .map(|(_, b, r)| (b.as_str(), r.as_deref())),
        bucket_explicit,
        &incoming_bucket,
    );

    tx.execute(
        "INSERT INTO slack_dms (date, external_id, sender, summary, action_needed, urgency, bucket, resolved_at, link_url, posted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(date, external_id) DO UPDATE SET
            sender = excluded.sender,
            summary = excluded.summary,
            action_needed = excluded.action_needed,
            urgency = excluded.urgency,
            bucket = excluded.bucket,
            resolved_at = excluded.resolved_at,
            link_url = COALESCE(excluded.link_url, slack_dms.link_url),
            posted_at = excluded.posted_at",
        params![
            date,
            ext_id,
            input.sender.trim(),
            input.summary.trim(),
            input.action_needed,
            urgency,
            final_bucket,
            final_resolved_at,
            input.link_url,
            posted_at
        ],
    )?;

    let id: i64 = tx.query_row(
        "SELECT id FROM slack_dms WHERE date = ?1 AND external_id = ?2",
        params![date, ext_id],
        |r| r.get(0),
    )?;

    let tag_text = if let Some(ref specs) = input.tags {
        attach_tag_specs(&tx, "slack_dm", id, specs)?.join(" ")
    } else {
        String::new()
    };

    if final_resolved_at.is_none() {
        upsert_fts_entry(
            &tx,
            "slack_dm",
            id,
            &date,
            &format!("DM: {}", input.sender.trim()),
            &format!(
                "{} {}",
                input.summary.trim(),
                input.action_needed.as_deref().unwrap_or("")
            ),
            &tag_text,
        )?;
    }

    tx.execute(
        "UPDATE briefing_days SET updated_at = ?1 WHERE date = ?2",
        params![now, date],
    )?;
    tx.commit()?;

    let mut dm_tags = fetch_tags_for_entities(conn, "slack_dm", &[id])?;
    Ok(SlackDmPreview {
        id,
        sender: input.sender.trim().to_string(),
        summary: input.summary.trim().to_string(),
        action_needed: input.action_needed.clone(),
        urgency,
        bucket: final_bucket,
        link_url: input.link_url.clone(),
        posted_at,
        tags: dm_tags.remove(&id).unwrap_or_default(),
    })
}

/// Reconcile carried-over Slack items (`unanswered` / `saved`) on incremental hourly update runs.
///
/// - Uses `BEGIN IMMEDIATE` to prevent WAL read-to-write `SQLITE_BUSY_SNAPSHOT` upgrade races.
/// - Converts UTC `posted_at` instants into the active IANA timezone (`input.tz`, falling back to
///   stored `user_profile.timezone`, else `UTC`) before comparing against logical briefing `date`.
/// - `resolved_messages` / `resolved_dm_external_ids` only resolve `bucket = 'unanswered'` rows
///   (and skip any key confirmed in `active_saved_*` so active bookmarks survive replies/reactions).
/// - `active_saved_*` snapshots validate every entry (rejecting blank/malformed keys) and reconcile
///   only `bucket = 'saved'` rows. Omit (`None`) when Slack pagination/coverage was incomplete.
/// - Older carried-over items (`local_date < date`) are soft-resolved (`resolved_at = now`) and
///   removed from `search_fts`; same-day items (`local_date >= date`) are demoted to `bucket = 'recent'`
///   and recorded in `notified_events` so already-handled items never trigger stale push notifications.
/// - Channel `message_count` is decremented by the number of resolved messages (preserving explicit
///   channel activity counts) and only flipped to `quiet` when the resulting count reaches 0.
pub fn reconcile_slack_carryovers(
    conn: &Connection,
    input: &ReconcileSlackCarryoversInput,
) -> Result<ReconcileSlackCarryoversReport> {
    let date = validate_date(&input.date)?;

    // Validate snapshot entries strictly BEFORE starting transaction so malformed keys never
    // silently collapse an authoritative snapshot into an empty set.
    let active_saved_msg_set: Option<HashSet<(String, String)>> = match input.active_saved_messages {
        Some(ref list) => {
            let mut set = HashSet::with_capacity(list.len());
            for (idx, k) in list.iter().enumerate() {
                let ch = normalize_channel_key(&k.channel_name);
                let ts = k.external_ts.trim().to_string();
                if ch.is_empty() || ts.is_empty() {
                    return Err(CoreError::Message(format!(
                        "active_saved_messages[{idx}] has empty channel_name or external_ts"
                    )));
                }
                set.insert((ch, ts));
            }
            Some(set)
        }
        None => None,
    };

    let active_saved_dm_set: Option<HashSet<String>> = match input.active_saved_dm_external_ids {
        Some(ref list) => {
            let mut set = HashSet::with_capacity(list.len());
            for (idx, raw) in list.iter().enumerate() {
                let id = raw.trim().to_string();
                if id.is_empty() {
                    return Err(CoreError::Message(format!(
                        "active_saved_dm_external_ids[{idx}] cannot be empty"
                    )));
                }
                set.insert(id);
            }
            Some(set)
        }
        None => None,
    };

    // Resolve effective IANA timezone: explicit input.tz -> stored user_profile.timezone -> UTC
    let effective_tz_raw: Option<String> = input
        .tz
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            conn.query_row(
                "SELECT json_extract(value_json, '$.timezone') FROM harness_rules WHERE key = 'user_profile'",
                [],
                |r| r.get::<_, Option<String>>(0),
            )
            .optional()
            .ok()
            .flatten()
            .flatten()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
        });
    let tz = parse_iana_tz(effective_tz_raw.as_deref())?;
    let now = now_utc();

    // Acquire write lock up-front (`BEGIN IMMEDIATE`) so parallel subagent writers cannot cause
    // SQLITE_BUSY_SNAPSHOT when upgrading from read snapshot to write lock in WAL mode.
    let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;

    // Collect candidate (msg_id, channel_id, posted_at) to resolve/demote
    let mut target_msgs: Vec<(i64, i64, String)> = Vec::new();
    let mut seen_msg_ids: HashSet<i64> = HashSet::new();

    // 1. Explicitly resolved channel messages (reply/reaction -> 'unanswered' only; never overrides active saved)
    {
        let mut stmt = tx.prepare(
            "SELECT sm.id, sm.channel_id, sm.posted_at
             FROM slack_messages sm
             JOIN slack_channels sc ON sc.id = sm.channel_id
             WHERE sc.date = ?1
               AND LOWER(LTRIM(sc.channel_name, '#')) = ?2
               AND sm.external_ts = ?3
               AND sm.bucket = 'unanswered'
               AND sm.resolved_at IS NULL",
        )?;
        for key in &input.resolved_messages {
            let norm_ch = normalize_channel_key(&key.channel_name);
            let ext_ts = key.external_ts.trim();
            if norm_ch.is_empty() || ext_ts.is_empty() {
                continue;
            }
            if active_saved_msg_set
                .as_ref()
                .is_some_and(|set| set.contains(&(norm_ch.clone(), ext_ts.to_string())))
            {
                continue;
            }
            for row in stmt
                .query_map(params![date, norm_ch, ext_ts], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .flatten()
            {
                if seen_msg_ids.insert(row.0) {
                    target_msgs.push(row);
                }
            }
        }
    }

    // 2. Authoritative `is:saved` snapshot reconciliation for channel messages ('saved' only)
    if let Some(ref active_set) = active_saved_msg_set {
        let mut stmt = tx.prepare(
            "SELECT sm.id, sm.channel_id, sc.channel_name, sm.external_ts, sm.posted_at
             FROM slack_messages sm
             JOIN slack_channels sc ON sc.id = sm.channel_id
             WHERE sc.date = ?1
               AND sm.bucket = 'saved'
               AND sm.resolved_at IS NULL",
        )?;
        for row in stmt
            .query_map(params![date], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })?
            .flatten()
        {
            let key = (normalize_channel_key(&row.2), row.3.trim().to_string());
            if !active_set.contains(&key) && seen_msg_ids.insert(row.0) {
                target_msgs.push((row.0, row.1, row.4));
            }
        }
    }

    let mut resolved_messages = 0usize;
    let mut demoted_today_messages = 0usize;
    let mut resolved_per_channel: HashMap<i64, i64> = HashMap::new();

    for (msg_id, ch_id, posted_at) in target_msgs {
        let posted_local_day = local_date_for_rfc3339(&posted_at, tz)?;
        if posted_local_day.as_str() < date.as_str() {
            tx.execute(
                "UPDATE slack_messages SET resolved_at = ?1 WHERE id = ?2",
                params![now, msg_id],
            )?;
            delete_fts_entry(&tx, "slack_message", msg_id)?;
            resolved_messages += 1;
            *resolved_per_channel.entry(ch_id).or_insert(0) += 1;
        } else {
            tx.execute(
                "UPDATE slack_messages SET bucket = 'recent' WHERE id = ?1",
                params![msg_id],
            )?;
            // Suppress push notification for an already-handled same-day message demoted to 'recent'
            tx.execute(
                "INSERT OR IGNORE INTO notified_events (kind, entity_id, notified_at)
                 VALUES ('slack_message', ?1, ?2)",
                params![msg_id, now],
            )?;
            demoted_today_messages += 1;
        }
    }

    // Adjust channel counts by decrementing only the number of messages actually resolved here
    // (preserving explicit channel activity counts when only sparse highlights are stored).
    let updated_channels = resolved_per_channel.len();
    for (ch_id, resolved_here) in resolved_per_channel {
        let active_cnt: i64 = tx.query_row(
            "SELECT COUNT(*) FROM slack_messages WHERE channel_id = ?1 AND resolved_at IS NULL",
            params![ch_id],
            |r| r.get(0),
        )?;
        let prev_count: i64 = tx.query_row(
            "SELECT message_count FROM slack_channels WHERE id = ?1",
            params![ch_id],
            |r| r.get(0),
        )?;
        let new_count = (prev_count - resolved_here).max(active_cnt).max(0);
        tx.execute(
            "UPDATE slack_channels
             SET message_count = ?1,
                 activity_level = CASE WHEN ?1 = 0 THEN 'quiet' ELSE activity_level END,
                 updated_at = ?2
             WHERE id = ?3",
            params![new_count, now, ch_id],
        )?;
    }

    // 3. Collect candidate (dm_id, posted_at) for Slack DMs ('unanswered' only; skips active saved)
    let mut target_dms: Vec<(i64, String)> = Vec::new();
    let mut seen_dm_ids: HashSet<i64> = HashSet::new();

    {
        let mut stmt = tx.prepare(
            "SELECT id, posted_at
             FROM slack_dms
             WHERE date = ?1
               AND external_id = ?2
               AND bucket = 'unanswered'
               AND resolved_at IS NULL",
        )?;
        for ext_id in &input.resolved_dm_external_ids {
            let ext_id = ext_id.trim();
            if ext_id.is_empty() {
                continue;
            }
            if active_saved_dm_set
                .as_ref()
                .is_some_and(|set| set.contains(ext_id))
            {
                continue;
            }
            for row in stmt
                .query_map(params![date, ext_id], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                })?
                .flatten()
            {
                if seen_dm_ids.insert(row.0) {
                    target_dms.push(row);
                }
            }
        }
    }

    // 4. Authoritative `is:saved` snapshot reconciliation for DMs ('saved' only)
    if let Some(ref active_set) = active_saved_dm_set {
        let mut stmt = tx.prepare(
            "SELECT id, external_id, posted_at
             FROM slack_dms
             WHERE date = ?1
               AND bucket = 'saved'
               AND resolved_at IS NULL",
        )?;
        for row in stmt
            .query_map(params![date], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .flatten()
        {
            if !active_set.contains(row.1.trim()) && seen_dm_ids.insert(row.0) {
                target_dms.push((row.0, row.2));
            }
        }
    }

    let mut resolved_dms = 0usize;
    let mut demoted_today_dms = 0usize;

    for (dm_id, posted_at) in target_dms {
        let posted_local_day = local_date_for_rfc3339(&posted_at, tz)?;
        if posted_local_day.as_str() < date.as_str() {
            tx.execute(
                "UPDATE slack_dms SET resolved_at = ?1 WHERE id = ?2",
                params![now, dm_id],
            )?;
            delete_fts_entry(&tx, "slack_dm", dm_id)?;
            resolved_dms += 1;
        } else {
            tx.execute(
                "UPDATE slack_dms SET bucket = 'recent' WHERE id = ?1",
                params![dm_id],
            )?;
            // Suppress push notification for an already-handled same-day DM demoted to 'recent'
            tx.execute(
                "INSERT OR IGNORE INTO notified_events (kind, entity_id, notified_at)
                 VALUES ('slack_dm', ?1, ?2)",
                params![dm_id, now],
            )?;
            demoted_today_dms += 1;
        }
    }

    if resolved_messages + demoted_today_messages + resolved_dms + demoted_today_dms > 0 {
        tx.execute(
            "UPDATE briefing_days SET updated_at = ?1 WHERE date = ?2",
            params![now, date],
        )?;
    }

    tx.commit()?;

    Ok(ReconcileSlackCarryoversReport {
        date,
        resolved_messages,
        demoted_today_messages,
        resolved_dms,
        demoted_today_dms,
        updated_channels,
    })
}

pub fn upsert_intel_item(conn: &Connection, input: &UpsertIntelItemInput) -> Result<IntelPreview> {
    let date = validate_date(&input.date)?;
    let ext_id = input.external_id.trim();
    let cat_slug = input.category_slug.trim().to_lowercase();
    if ext_id.is_empty() || cat_slug.is_empty() || input.title.trim().is_empty() {
        return Err(CoreError::Message(
            "Intel external_id, category_slug, and title cannot be empty".into(),
        ));
    }
    let published_at = match &input.published_at {
        Some(ts) if !ts.trim().is_empty() => Some(normalize_utc(ts)?),
        _ => None,
    };
    let now = now_utc();

    let tx = conn.unchecked_transaction()?;
    ensure_day(&tx, &date, &now)?;

    let default_label = input
        .category_label
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&cat_slug)
        .to_string();

    tx.execute(
        "INSERT OR IGNORE INTO intel_categories (slug, label, sort_order, description)
         VALUES (?1, ?2, 50, '')",
        params![cat_slug, default_label],
    )?;
    let cat_label: String = tx
        .query_row(
            "SELECT label FROM intel_categories WHERE slug = ?1",
            params![cat_slug],
            |r| r.get(0),
        )
        .optional()?
        .unwrap_or(default_label);

    tx.execute(
        "INSERT INTO intel_items (date, external_id, category_slug, title, summary, source_name, link_url, published_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(date, external_id) DO UPDATE SET
            category_slug = excluded.category_slug,
            title = excluded.title,
            summary = excluded.summary,
            source_name = COALESCE(excluded.source_name, intel_items.source_name),
            link_url = COALESCE(excluded.link_url, intel_items.link_url),
            published_at = COALESCE(excluded.published_at, intel_items.published_at),
            updated_at = excluded.updated_at",
        params![
            date,
            ext_id,
            cat_slug,
            input.title.trim(),
            input.summary.trim(),
            input.source_name,
            input.link_url,
            published_at,
            now
        ],
    )?;

    let id: i64 = tx.query_row(
        "SELECT id FROM intel_items WHERE date = ?1 AND external_id = ?2",
        params![date, ext_id],
        |r| r.get(0),
    )?;

    let tag_text = if let Some(ref specs) = input.tags {
        attach_tag_specs(&tx, "intel_item", id, specs)?.join(" ")
    } else {
        String::new()
    };

    upsert_fts_entry(
        &tx,
        "intel_item",
        id,
        &date,
        input.title.trim(),
        &format!(
            "{} {}",
            input.summary.trim(),
            input.source_name.as_deref().unwrap_or("")
        ),
        &tag_text,
    )?;

    tx.execute(
        "UPDATE briefing_days SET updated_at = ?1 WHERE date = ?2",
        params![now, date],
    )?;
    tx.commit()?;

    let mut tags = fetch_tags_for_entities(conn, "intel_item", &[id])?;
    Ok(IntelPreview {
        id,
        category_slug: cat_slug,
        category_label: cat_label,
        title: input.title.trim().to_string(),
        summary: input.summary.trim().to_string(),
        source_name: input.source_name.clone(),
        link_url: input.link_url.clone(),
        published_at,
        tags: tags.remove(&id).unwrap_or_default(),
    })
}
