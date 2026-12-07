use crate::models::{
    BriefingDay, BriefingRun, EmailPreview, IntelPreview, SlackChannelPreview, SlackDmPreview,
    SlackMessagePreview,
};
use crate::search::upsert_fts_entry;
use crate::tags::{attach_tag_specs, fetch_tags_for_entities};
use crate::time::{normalize_utc, now_utc, validate_date};
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const VALID_RUN_TYPES: &[&str] = &["morning", "update", "manual"];
const VALID_RUN_STATUS: &[&str] = &["running", "completed", "partial", "failed"];
const VALID_BUCKETS: &[&str] = &["act_today", "fyi"];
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
    pub link_url: Option<String>,
    pub posted_at: String,
    pub tags: Option<Vec<String>>,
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

    // Look up cached Slack channel ID (C0.../G0...) to auto-build direct Slack permalinks when omitted
    let norm_ch = if channel_name.starts_with('#') {
        channel_name.to_lowercase()
    } else {
        format!("#{}", channel_name.to_lowercase())
    };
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
            channel_name,
            activity_level,
            summary,
            msg_count,
            effective_ch_link,
            now
        ],
    )?;

    let ch_id: i64 = tx.query_row(
        "SELECT id FROM slack_channels WHERE date = ?1 AND channel_name = ?2",
        params![date, channel_name],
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
        channel_name,
        summary,
        &ch_tag_text,
    )?;

    let mut out_messages = Vec::new();
    if let Some(ref messages) = input.messages {
        for m in messages {
            let posted_at = normalize_utc(&m.posted_at)?;
            let urg = validate_urgency(m.urgency.as_deref())?;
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
            tx.execute(
                "INSERT INTO slack_messages (channel_id, external_ts, author, summary, urgency, link_url, posted_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(channel_id, external_ts) DO UPDATE SET
                    author = excluded.author,
                    summary = excluded.summary,
                    urgency = excluded.urgency,
                    link_url = COALESCE(excluded.link_url, slack_messages.link_url),
                    posted_at = excluded.posted_at",
                params![
                    ch_id,
                    ext_ts,
                    m.author.trim(),
                    m.summary.trim(),
                    urg,
                    effective_msg_link,
                    posted_at
                ],
            )?;
            let msg_id: i64 = tx.query_row(
                "SELECT id FROM slack_messages WHERE channel_id = ?1 AND external_ts = ?2",
                params![ch_id, m.external_ts.trim()],
                |r| r.get(0),
            )?;
            let msg_tag_text = if let Some(ref specs) = m.tags {
                attach_tag_specs(&tx, "slack_message", msg_id, specs)?.join(" ")
            } else {
                String::new()
            };
            upsert_fts_entry(
                &tx,
                "slack_message",
                msg_id,
                &date,
                &format!("{channel_name} · {}", m.author.trim()),
                m.summary.trim(),
                &msg_tag_text,
            )?;
            out_messages.push(SlackMessagePreview {
                id: msg_id,
                external_ts: m.external_ts.trim().to_string(),
                author: m.author.trim().to_string(),
                summary: m.summary.trim().to_string(),
                urgency: urg,
                link_url: m.link_url.clone(),
                posted_at,
                tags: Vec::new(),
            });
        }
    }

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
        channel_name: channel_name.to_string(),
        activity_level,
        summary: summary.to_string(),
        message_count: msg_count,
        link_url: input.link_url.clone(),
        tags: ch_tags.remove(&ch_id).unwrap_or_default(),
        messages: out_messages,
    })
}

pub fn upsert_slack_dm(conn: &Connection, input: &UpsertSlackDmInput) -> Result<SlackDmPreview> {
    let date = validate_date(&input.date)?;
    let posted_at = normalize_utc(&input.posted_at)?;
    let urgency = validate_urgency(input.urgency.as_deref())?;
    let ext_id = input.external_id.trim();
    if ext_id.is_empty() || input.sender.trim().is_empty() {
        return Err(CoreError::Message(
            "Slack DM external_id and sender cannot be empty".into(),
        ));
    }
    let now = now_utc();

    let tx = conn.unchecked_transaction()?;
    ensure_day(&tx, &date, &now)?;

    tx.execute(
        "INSERT INTO slack_dms (date, external_id, sender, summary, action_needed, urgency, link_url, posted_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(date, external_id) DO UPDATE SET
            sender = excluded.sender,
            summary = excluded.summary,
            action_needed = excluded.action_needed,
            urgency = excluded.urgency,
            link_url = COALESCE(excluded.link_url, slack_dms.link_url),
            posted_at = excluded.posted_at",
        params![
            date,
            ext_id,
            input.sender.trim(),
            input.summary.trim(),
            input.action_needed,
            urgency,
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
        link_url: input.link_url.clone(),
        posted_at,
        tags: dm_tags.remove(&id).unwrap_or_default(),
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
