use crate::db::expand_tilde;
use crate::docs::get_document;
use crate::models::{
    ActionItemPreview, AttendeeRecord, CalendarEventDetail, ConflictRecord, DeepBriefRecord,
    DocumentRecord, EmailPreview, EventUpdateRecord, SlackChannelPreview,
};
use crate::tags::{attach_tag_specs, fetch_tags_for_entities};
use crate::time::{normalize_utc, now_utc, validate_date};
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension, ToSql};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const VALID_RSVP: &[&str] = &["accepted", "tentative", "declined", "needs_action"];
const VALID_URGENCY: &[&str] = &["low", "normal", "high", "critical"];
const VALID_SUBJECT_TYPES: &[&str] = &["company", "candidate", "person"];
const VALID_UPDATE_SOURCES: &[&str] = &["slack", "email", "calendar", "note"];

pub use crate::actions::set_action_status;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertAttendeeInput {
    pub name: String,
    pub email: Option<String>,
    pub rsvp_status: Option<String>,
    pub is_external: Option<bool>,
    pub is_organizer: Option<bool>,
    pub role: Option<String>,
    pub company: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertCalendarEventInput {
    pub date: String,
    pub external_id: String,
    pub series_id: Option<String>,
    pub title: String,
    pub start_at: String,
    pub end_at: String,
    pub event_type: Option<String>,
    pub urgency: Option<String>,
    pub location: Option<String>,
    pub meeting_url: Option<String>,
    pub doc_url: Option<String>,
    pub calendar_url: Option<String>,
    pub objective: Option<String>,
    pub talking_points: Option<Vec<String>>,
    pub prior_recap: Option<String>,
    pub prep_doc_id: Option<i64>,
    pub notes: Option<String>,
    /// Optional full attendee list; when provided, replaces attendees for this event.
    pub attendees: Option<Vec<UpsertAttendeeInput>>,
    /// Optional tag specs (`namespace:slug`, e.g. `deal:acme-corp`).
    pub tags: Option<Vec<String>>,
    /// Optional deep brief IDs to link.
    pub deep_brief_ids: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertConflictInput {
    pub date: String,
    pub event_a_id: Option<i64>,
    pub event_b_id: Option<i64>,
    pub conflict_time: String,
    pub description: String,
    pub action_needed: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertDeepBriefInput {
    pub subject_type: String,
    pub subject_name: String,
    pub summary: String,
    pub doc_id: Option<i64>,
    /// Optional list of registered document IDs (all linked to this brief; first is primary).
    pub doc_ids: Option<Vec<i64>>,
    pub external_url: Option<String>,
    /// Optional numeric event ID to immediately link this deep brief to.
    pub event_id: Option<i64>,
    /// Optional (date + event_external_id) alternative to numeric event_id.
    #[serde(default)]
    pub date: Option<String>,
    #[serde(default)]
    pub event_external_id: Option<String>,
    /// Optional concise 1-page quick brief Markdown. When provided, yarvis mcp atomically writes
    /// ~/.yarvis/docs/briefs/<date>-<subject_type>-<slug>.md (ownership: managed), registers it,
    /// indexes it in FTS5, and links it to this brief & calendar event.
    #[serde(default)]
    pub quick_brief_markdown: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddEventUpdateInput {
    /// Target by numeric event_id OR by (date + event_external_id).
    pub event_id: Option<i64>,
    pub date: Option<String>,
    pub event_external_id: Option<String>,
    pub run_id: Option<i64>,
    pub source: String,
    pub title: String,
    pub summary: String,
    pub link_url: Option<String>,
    /// Optional UTC/offset RFC3339 timestamp; defaults to now_utc().
    pub created_at: Option<String>,
}

fn ensure_briefing_day_exists(conn: &Connection, date: &str, now: &str) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO briefing_days (date, greeting, focus_text, calendar_summary, updated_at)
         VALUES (?1, '', '', '', ?2)",
        params![date, now],
    )?;
    Ok(())
}

fn resolve_event_id(
    conn: &Connection,
    event_id: Option<i64>,
    date: Option<&str>,
    external_id: Option<&str>,
) -> Result<i64> {
    if let Some(id) = event_id {
        let exists: Option<i64> = conn
            .query_row(
                "SELECT id FROM calendar_events WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        return exists.ok_or_else(|| CoreError::Message(format!("Calendar event id {id} not found")));
    }
    let ext = external_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            CoreError::Message("Provide either event_id or (date + event_external_id)".into())
        })?;
    let target_date: String = match date {
        Some(d) if !d.trim().is_empty() => validate_date(d)?,
        _ => conn
            .query_row("SELECT MAX(date) FROM briefing_days", [], |r| r.get(0))
            .optional()?
            .flatten()
            .ok_or_else(|| CoreError::Message("No briefing days exist yet".into()))?,
    };
    conn.query_row(
        "SELECT id FROM calendar_events WHERE date = ?1 AND external_id = ?2",
        params![target_date, ext],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| {
        CoreError::Message(format!(
            "Calendar event external_id='{ext}' on date='{target_date}' not found"
        ))
    })
}

pub fn list_conflicts_for_date(
    conn: &Connection,
    date: &str,
    visible_event_ids: Option<&HashSet<i64>>,
) -> Result<Vec<ConflictRecord>> {
    let mut stmt = conn.prepare(
        "SELECT
            c.id,
            c.date,
            c.event_a_id,
            c.event_b_id,
            ea.title,
            eb.title,
            c.conflict_time,
            c.description,
            c.action_needed,
            c.resolved
         FROM event_conflicts c
         LEFT JOIN calendar_events ea ON ea.id = c.event_a_id
         LEFT JOIN calendar_events eb ON eb.id = c.event_b_id
         WHERE c.date = ?1
         ORDER BY c.resolved ASC, c.conflict_time ASC, c.id ASC",
    )?;
    let rows = stmt
        .query_map(params![date], |r| {
            Ok(ConflictRecord {
                id: r.get(0)?,
                date: r.get(1)?,
                event_a_id: r.get(2)?,
                event_b_id: r.get(3)?,
                event_a_title: r.get(4)?,
                event_b_title: r.get(5)?,
                conflict_time: r.get(6)?,
                description: r.get(7)?,
                action_needed: r.get(8)?,
                resolved: r.get::<_, i64>(9)? != 0,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    match visible_event_ids {
        Some(set) => Ok(rows
            .into_iter()
            .filter(|c| {
                c.event_a_id.map(|id| set.contains(&id)).unwrap_or(false)
                    || c.event_b_id.map(|id| set.contains(&id)).unwrap_or(false)
            })
            .collect()),
        None => Ok(rows),
    }
}

/// Fetch complete rich details for the Calendar Right-Hand Detail Inspector.
pub fn get_event_detail(conn: &Connection, event_id: i64) -> Result<Option<CalendarEventDetail>> {
    struct BaseEvent {
        id: i64,
        date: String,
        external_id: String,
        series_id: Option<String>,
        title: String,
        start_at: String,
        end_at: String,
        event_type: String,
        urgency: String,
        location: Option<String>,
        meeting_url: Option<String>,
        doc_url: Option<String>,
        calendar_url: Option<String>,
        objective: Option<String>,
        talking_points_json: String,
        prior_recap: Option<String>,
        prep_doc_id: Option<i64>,
        notes: Option<String>,
        updated_at: String,
    }

    let base: Option<BaseEvent> = conn
        .query_row(
            "SELECT
                id, date, external_id, series_id, title, start_at, end_at,
                event_type, urgency, location, meeting_url, doc_url, calendar_url,
                objective, talking_points_json, prior_recap, prep_doc_id, notes, updated_at
             FROM calendar_events WHERE id = ?1",
            params![event_id],
            |r| {
                Ok(BaseEvent {
                    id: r.get(0)?,
                    date: r.get(1)?,
                    external_id: r.get(2)?,
                    series_id: r.get(3)?,
                    title: r.get(4)?,
                    start_at: r.get(5)?,
                    end_at: r.get(6)?,
                    event_type: r.get(7)?,
                    urgency: r.get(8)?,
                    location: r.get(9)?,
                    meeting_url: r.get(10)?,
                    doc_url: r.get(11)?,
                    calendar_url: r.get(12)?,
                    objective: r.get(13)?,
                    talking_points_json: r.get(14)?,
                    prior_recap: r.get(15)?,
                    prep_doc_id: r.get(16)?,
                    notes: r.get(17)?,
                    updated_at: r.get(18)?,
                })
            },
        )
        .optional()?;

    let Some(base) = base else {
        return Ok(None);
    };

    let talking_points: Vec<String> =
        serde_json::from_str(&base.talking_points_json).unwrap_or_default();

    let prep_doc = match base.prep_doc_id {
        Some(doc_id) => get_document(conn, doc_id)?,
        None => None,
    };

    // Attendees ordered: external first, then organizer, then accepted -> tentative -> pending -> declined
    let mut stmt = conn.prepare(
        "SELECT id, name, email, rsvp_status, is_external, is_organizer, role, company, notes
         FROM event_attendees
         WHERE event_id = ?1
         ORDER BY
            is_external DESC,
            is_organizer DESC,
            CASE rsvp_status
                WHEN 'accepted' THEN 0
                WHEN 'tentative' THEN 1
                WHEN 'needs_action' THEN 2
                ELSE 3
            END,
            name ASC",
    )?;
    let attendees = stmt
        .query_map(params![event_id], |r| {
            Ok(AttendeeRecord {
                id: r.get(0)?,
                name: r.get(1)?,
                email: r.get(2)?,
                rsvp_status: r.get(3)?,
                is_external: r.get::<_, i64>(4)? != 0,
                is_organizer: r.get::<_, i64>(5)? != 0,
                role: r.get(6)?,
                company: r.get(7)?,
                notes: r.get(8)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Conflicts involving this event
    let mut single_set = HashSet::new();
    single_set.insert(event_id);
    let conflicts = list_conflicts_for_date(conn, &base.date, Some(&single_set))?;

    // Linked deep briefs (company / candidate / person) with all attached .md documents
    let mut stmt = conn.prepare(
        "SELECT
            db.id, db.subject_type, db.subject_name, db.summary,
            db.doc_id, d.path, d.ownership, db.external_url, db.updated_at
         FROM event_deep_briefs edb
         JOIN deep_briefs db ON db.id = edb.deep_brief_id
         LEFT JOIN documents d ON d.id = db.doc_id
         WHERE edb.event_id = ?1
         ORDER BY db.subject_type ASC, db.subject_name ASC",
    )?;
    let mut deep_briefs = stmt
        .query_map(params![event_id], |r| {
            let doc_path: Option<String> = r.get(5)?;
            let doc_exists = doc_path
                .as_deref()
                .map(|p| expand_tilde(p).is_file())
                .unwrap_or(false);
            Ok(DeepBriefRecord {
                id: r.get(0)?,
                subject_type: r.get(1)?,
                subject_name: r.get(2)?,
                summary: r.get(3)?,
                doc_id: r.get(4)?,
                doc_path,
                doc_ownership: r.get(6)?,
                doc_exists,
                docs: Vec::new(),
                external_url: r.get(7)?,
                updated_at: r.get(8)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    for brief in &mut deep_briefs {
        brief.docs = fetch_deep_brief_docs(conn, brief.id)?;
        if brief.doc_id.is_none() {
            if let Some(first) = brief.docs.first() {
                brief.doc_id = Some(first.id);
                brief.doc_path = Some(first.path.clone());
                brief.doc_ownership = Some(first.ownership.clone());
                brief.doc_exists = first.exists;
            }
        }
    }

    // Incremental event updates (e.g. midday Slack message summaries) — newest first
    let mut stmt = conn.prepare(
        "SELECT id, event_id, run_id, source, title, summary, link_url, created_at
         FROM event_updates
         WHERE event_id = ?1
         ORDER BY created_at DESC, id DESC",
    )?;
    let updates = stmt
        .query_map(params![event_id], |r| {
            Ok(EventUpdateRecord {
                id: r.get(0)?,
                event_id: r.get(1)?,
                run_id: r.get(2)?,
                source: r.get(3)?,
                title: r.get(4)?,
                summary: r.get(5)?,
                link_url: r.get(6)?,
                created_at: r.get(7)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Tags attached to this event
    let tags = fetch_tags_for_entities(conn, "calendar_event", &[event_id])?
        .remove(&event_id)
        .unwrap_or_default();
    let tag_ids: Vec<i64> = tags.iter().map(|t| t.id).collect();

    // Cross-linked actions: directly linked via event_id OR sharing any tag with this event
    let related_actions = fetch_related_actions(conn, event_id, &base.date, &tag_ids)?;
    let related_emails = fetch_related_emails(conn, &base.date, &tag_ids)?;
    let related_slack = fetch_related_slack(conn, &base.date, &tag_ids)?;

    Ok(Some(CalendarEventDetail {
        id: base.id,
        date: base.date,
        external_id: base.external_id,
        series_id: base.series_id,
        title: base.title,
        start_at: base.start_at,
        end_at: base.end_at,
        event_type: base.event_type,
        urgency: base.urgency,
        location: base.location,
        meeting_url: base.meeting_url,
        doc_url: base.doc_url,
        calendar_url: base.calendar_url,
        objective: base.objective,
        talking_points,
        prior_recap: base.prior_recap,
        notes: base.notes,
        updated_at: base.updated_at,
        prep_doc,
        attendees,
        conflicts,
        deep_briefs,
        updates,
        tags,
        related_actions,
        related_emails,
        related_slack,
    }))
}

fn fetch_related_actions(
    conn: &Connection,
    event_id: i64,
    date: &str,
    tag_ids: &[i64],
) -> Result<Vec<ActionItemPreview>> {
    let mut sql = String::from(
        "SELECT DISTINCT ai.id, ai.title, ai.details, ai.source, ai.urgency, ai.status, ai.due_date, ai.completed_at, ai.event_id, ai.things_dedup_key, ai.first_seen_date, ai.source_url, ai.source_label, ai.external_key
         FROM action_items ai
         WHERE ai.status != 'dismissed'
           AND ai.first_seen_date <= ?1
           AND (ai.event_id = ?2",
    );
    let mut params_vec: Vec<&dyn ToSql> = Vec::with_capacity(2 + tag_ids.len());
    params_vec.push(&date);
    params_vec.push(&event_id);

    if !tag_ids.is_empty() {
        let ph: Vec<String> = (3..=2 + tag_ids.len()).map(|i| format!("?{i}")).collect();
        sql.push_str(&format!(
            " OR EXISTS (
                SELECT 1 FROM entity_tags et
                WHERE et.entity_type = 'action_item'
                  AND et.entity_id = ai.id
                  AND et.tag_id IN ({})
            )",
            ph.join(",")
        ));
        for tid in tag_ids {
            params_vec.push(tid);
        }
    }
    sql.push_str(
        ") ORDER BY
            CASE ai.status WHEN 'open' THEN 0 ELSE 1 END,
            CASE WHEN ai.event_id = ?2 THEN 0 ELSE 1 END,
            CASE ai.urgency WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            ai.id ASC
         LIMIT 12",
    );

    let mut stmt = conn.prepare(&sql)?;
    let mut items = stmt
        .query_map(params_vec.as_slice(), |r| {
            Ok(ActionItemPreview {
                id: r.get(0)?,
                external_key: r.get(13)?,
                title: r.get(1)?,
                details: r.get(2)?,
                source: r.get(3)?,
                urgency: r.get(4)?,
                status: r.get(5)?,
                due_date: r.get(6)?,
                completed_at: r.get(7)?,
                event_id: r.get(8)?,
                things_dedup_key: r.get(9)?,
                first_seen_date: r.get(10)?,
                source_url: r.get(11)?,
                source_label: r.get(12)?,
                tags: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let ids: Vec<i64> = items.iter().map(|a| a.id).collect();
    let mut tmap = fetch_tags_for_entities(conn, "action_item", &ids)?;
    for item in &mut items {
        if let Some(t) = tmap.remove(&item.id) {
            item.tags = t;
        }
    }
    Ok(items)
}

fn fetch_related_emails(
    conn: &Connection,
    date: &str,
    tag_ids: &[i64],
) -> Result<Vec<EmailPreview>> {
    if tag_ids.is_empty() {
        return Ok(Vec::new());
    }
    let ph: Vec<String> = (2..=1 + tag_ids.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "SELECT DISTINCT em.id, em.bucket, em.subject, em.sender, em.summary, em.action_needed, em.urgency, em.link_url, em.received_at
         FROM email_items em
         JOIN entity_tags et ON et.entity_type = 'email_item' AND et.entity_id = em.id
         WHERE em.date = ?1 AND et.tag_id IN ({})
         ORDER BY CASE em.bucket WHEN 'act_today' THEN 0 ELSE 1 END, em.id ASC
         LIMIT 6",
        ph.join(",")
    );
    let mut params_vec: Vec<&dyn ToSql> = Vec::with_capacity(1 + tag_ids.len());
    params_vec.push(&date);
    for tid in tag_ids {
        params_vec.push(tid);
    }
    let mut stmt = conn.prepare(&sql)?;
    let mut items = stmt
        .query_map(params_vec.as_slice(), |r| {
            Ok(EmailPreview {
                id: r.get(0)?,
                bucket: r.get(1)?,
                subject: r.get(2)?,
                sender: r.get(3)?,
                summary: r.get(4)?,
                action_needed: r.get(5)?,
                urgency: r.get(6)?,
                link_url: r.get(7)?,
                received_at: r.get(8)?,
                tags: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let ids: Vec<i64> = items.iter().map(|e| e.id).collect();
    let mut tmap = fetch_tags_for_entities(conn, "email_item", &ids)?;
    for item in &mut items {
        if let Some(t) = tmap.remove(&item.id) {
            item.tags = t;
        }
    }
    Ok(items)
}

fn fetch_related_slack(
    conn: &Connection,
    date: &str,
    tag_ids: &[i64],
) -> Result<Vec<SlackChannelPreview>> {
    if tag_ids.is_empty() {
        return Ok(Vec::new());
    }
    let ph: Vec<String> = (2..=1 + tag_ids.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "SELECT DISTINCT sc.id, sc.channel_name, sc.activity_level, sc.summary, sc.message_count, sc.link_url
         FROM slack_channels sc
         JOIN entity_tags et ON et.entity_type = 'slack_channel' AND et.entity_id = sc.id
         WHERE sc.date = ?1 AND et.tag_id IN ({})
         ORDER BY sc.message_count DESC, sc.channel_name ASC
         LIMIT 6",
        ph.join(",")
    );
    let mut params_vec: Vec<&dyn ToSql> = Vec::with_capacity(1 + tag_ids.len());
    params_vec.push(&date);
    for tid in tag_ids {
        params_vec.push(tid);
    }
    let mut stmt = conn.prepare(&sql)?;
    let mut items = stmt
        .query_map(params_vec.as_slice(), |r| {
            Ok(SlackChannelPreview {
                id: r.get(0)?,
                channel_name: r.get(1)?,
                activity_level: r.get(2)?,
                summary: r.get(3)?,
                message_count: r.get(4)?,
                link_url: r.get(5)?,
                tags: Vec::new(),
                messages: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let ids: Vec<i64> = items.iter().map(|c| c.id).collect();
    let mut tmap = fetch_tags_for_entities(conn, "slack_channel", &ids)?;
    for item in &mut items {
        if let Some(t) = tmap.remove(&item.id) {
            item.tags = t;
        }
    }
    Ok(items)
}

/// Upsert a calendar event (normalizing timestamps to UTC `Z`) with optional attendees, tags, and deep briefs.
pub fn upsert_calendar_event(
    conn: &Connection,
    input: &UpsertCalendarEventInput,
) -> Result<CalendarEventDetail> {
    let date = validate_date(&input.date)?;
    let start_at = normalize_utc(&input.start_at)?;
    let end_at = normalize_utc(&input.end_at)?;
    let ext_id = input.external_id.trim();
    if ext_id.is_empty() {
        return Err(CoreError::Message("external_id cannot be empty".into()));
    }
    let title = input.title.trim();
    if title.is_empty() {
        return Err(CoreError::Message("title cannot be empty".into()));
    }
    let explicit_urgency: Option<String> = match &input.urgency {
        Some(raw) if !raw.trim().is_empty() => {
            let u = raw.trim().to_lowercase();
            if !VALID_URGENCY.contains(&u.as_str()) {
                return Err(CoreError::Message(format!(
                    "Invalid urgency '{u}': expected one of {}",
                    VALID_URGENCY.join(", ")
                )));
            }
            Some(u)
        }
        _ => None,
    };
    let insert_urgency = explicit_urgency.as_deref().unwrap_or("normal");

    let explicit_event_type: Option<String> = input
        .event_type
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase);
    let insert_event_type = explicit_event_type.as_deref().unwrap_or("meeting");

    let talking_points_json = match &input.talking_points {
        Some(tp) => serde_json::to_string(tp)?,
        None => "[]".to_string(),
    };
    let now = now_utc();

    let tx = conn.unchecked_transaction()?;
    ensure_briefing_day_exists(&tx, &date, &now)?;

    tx.execute(
        "INSERT INTO calendar_events (
            date, external_id, series_id, title, start_at, end_at, event_type, urgency,
            location, meeting_url, doc_url, calendar_url, objective, talking_points_json,
            prior_recap, prep_doc_id, notes, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)
         ON CONFLICT(date, external_id) DO UPDATE SET
            series_id = COALESCE(excluded.series_id, calendar_events.series_id),
            title = excluded.title,
            start_at = excluded.start_at,
            end_at = excluded.end_at,
            event_type = COALESCE(?19, calendar_events.event_type),
            urgency = COALESCE(?20, calendar_events.urgency),
            location = COALESCE(excluded.location, calendar_events.location),
            meeting_url = COALESCE(excluded.meeting_url, calendar_events.meeting_url),
            doc_url = COALESCE(excluded.doc_url, calendar_events.doc_url),
            calendar_url = COALESCE(excluded.calendar_url, calendar_events.calendar_url),
            objective = COALESCE(excluded.objective, calendar_events.objective),
            talking_points_json = CASE WHEN excluded.talking_points_json = '[]' THEN calendar_events.talking_points_json ELSE excluded.talking_points_json END,
            prior_recap = COALESCE(excluded.prior_recap, calendar_events.prior_recap),
            prep_doc_id = COALESCE(excluded.prep_doc_id, calendar_events.prep_doc_id),
            notes = COALESCE(excluded.notes, calendar_events.notes),
            updated_at = excluded.updated_at",
        params![
            date,
            ext_id,
            input.series_id,
            title,
            start_at,
            end_at,
            insert_event_type,
            insert_urgency,
            input.location,
            input.meeting_url,
            input.doc_url,
            input.calendar_url,
            input.objective,
            talking_points_json,
            input.prior_recap,
            input.prep_doc_id,
            input.notes,
            now,
            explicit_event_type,
            explicit_urgency
        ],
    )?;

    let event_id: i64 = tx.query_row(
        "SELECT id FROM calendar_events WHERE date = ?1 AND external_id = ?2",
        params![date, ext_id],
        |r| r.get(0),
    )?;

    if let Some(ref attendees) = input.attendees {
        tx.execute(
            "DELETE FROM event_attendees WHERE event_id = ?1",
            params![event_id],
        )?;
        for a in attendees {
            let rsvp = a
                .rsvp_status
                .as_deref()
                .unwrap_or("needs_action")
                .trim()
                .to_lowercase();
            if !VALID_RSVP.contains(&rsvp.as_str()) {
                return Err(CoreError::Message(format!(
                    "Invalid rsvp_status '{rsvp}': expected one of {}",
                    VALID_RSVP.join(", ")
                )));
            }
            tx.execute(
                "INSERT INTO event_attendees (event_id, name, email, rsvp_status, is_external, is_organizer, role, company, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    event_id,
                    a.name.trim(),
                    a.email,
                    rsvp,
                    if a.is_external.unwrap_or(false) { 1 } else { 0 },
                    if a.is_organizer.unwrap_or(false) { 1 } else { 0 },
                    a.role,
                    a.company,
                    a.notes
                ],
            )?;
        }
    }

    if let Some(ref tag_specs) = input.tags {
        attach_tag_specs(&tx, "calendar_event", event_id, tag_specs)?;
    }

    if let Some(ref db_ids) = input.deep_brief_ids {
        for brief_id in db_ids {
            tx.execute(
                "INSERT OR IGNORE INTO event_deep_briefs (event_id, deep_brief_id) VALUES (?1, ?2)",
                params![event_id, brief_id],
            )?;
        }
    }

    // Refresh FTS5 row for this event
    tx.execute(
        "DELETE FROM search_fts WHERE entity_type = 'calendar_event' AND entity_id = ?1",
        params![event_id],
    )?;
    let body_text = [
        input.objective.as_deref().unwrap_or(""),
        input.notes.as_deref().unwrap_or(""),
        input.prior_recap.as_deref().unwrap_or(""),
    ]
    .join(" ");
    tx.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         VALUES ('calendar_event', ?1, ?2, ?3, ?4, '')",
        params![event_id, date, title, body_text.trim()],
    )?;

    tx.execute(
        "UPDATE briefing_days SET updated_at = ?1 WHERE date = ?2",
        params![now, date],
    )?;
    tx.commit()?;

    get_event_detail(conn, event_id)?
        .ok_or_else(|| CoreError::Message("Upserted event missing".into()))
}

const NON_BLOCKING_CONFLICT_KEYWORDS: &[&str] = &[
    "all hands",
    "all-hands",
    "town hall",
    "global sales call",
    "company meeting",
    "office hours",
    "out of office",
    "ooo",
    "lunch",
    "focus",
    "hold",
];

/// Deterministically detect overlapping timed meetings for `date`, skipping declined
/// events and optional/company-wide broadcasts (All Hands, Town Hall, etc.), and
/// collapsing N-way overlapping stacks into 1 clustered conflict per slot instead of
/// N*(N-1)/2 pairwise rows. Preserves any user-resolved conflicts.
pub fn detect_and_upsert_conflicts(conn: &Connection, date: &str) -> Result<Vec<ConflictRecord>> {
    let target_date = validate_date(date)?;
    let user_email: String = conn
        .query_row(
            "SELECT value_json FROM harness_rules WHERE key = 'user_profile'",
            [],
            |r| r.get::<_, String>(0),
        )
        .optional()?
        .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        .and_then(|v| v.get("email").and_then(|e| e.as_str()).map(|s| s.to_lowercase()))
        .unwrap_or_default();

    let mut stmt = conn.prepare(
        "SELECT id, title, start_at, end_at, event_type
         FROM calendar_events
         WHERE date = ?1 AND event_type != 'all_day'
         ORDER BY start_at ASC, end_at ASC",
    )?;
    let raw_events: Vec<(i64, String, String, String, String)> = stmt
        .query_map(params![target_date], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    struct TimedEv {
        id: i64,
        title: String,
        start_at: String,
        start_ms: i64,
        end_ms: i64,
    }

    let mut active: Vec<TimedEv> = Vec::new();
    for (id, title, start_at, end_at, _etype) in raw_events {
        let lower = title.to_lowercase();
        if NON_BLOCKING_CONFLICT_KEYWORDS.iter().any(|kw| lower.contains(kw)) {
            continue;
        }
        // Skip if user declined this event
        if !user_email.is_empty() {
            let declined: bool = conn
                .query_row(
                    "SELECT EXISTS(
                        SELECT 1 FROM event_attendees
                        WHERE event_id = ?1 AND LOWER(email) = ?2 AND rsvp_status = 'declined'
                    )",
                    params![id, user_email],
                    |r| r.get::<_, i64>(0),
                )
                .unwrap_or(0)
                != 0;
            if declined {
                continue;
            }
        }
        let Ok(sdt) = chrono::DateTime::parse_from_rfc3339(&start_at) else {
            continue;
        };
        let Ok(edt) = chrono::DateTime::parse_from_rfc3339(&end_at) else {
            continue;
        };
        let s_ms = sdt.timestamp_millis();
        let e_ms = edt.timestamp_millis();
        if e_ms <= s_ms {
            continue;
        }
        active.push(TimedEv {
            id,
            title,
            start_at,
            start_ms: s_ms,
            end_ms: e_ms,
        });
    }

    // Build connected overlap clusters (sweep-line)
    let mut clusters: Vec<Vec<&TimedEv>> = Vec::new();
    let mut cur_cluster: Vec<&TimedEv> = Vec::new();
    let mut cur_max_end: i64 = i64::MIN;

    for ev in &active {
        if cur_cluster.is_empty() {
            cur_cluster.push(ev);
            cur_max_end = ev.end_ms;
        } else if ev.start_ms < cur_max_end {
            cur_cluster.push(ev);
            if ev.end_ms > cur_max_end {
                cur_max_end = ev.end_ms;
            }
        } else {
            if cur_cluster.len() >= 2 {
                clusters.push(cur_cluster);
            }
            cur_cluster = vec![ev];
            cur_max_end = ev.end_ms;
        }
    }
    if cur_cluster.len() >= 2 {
        clusters.push(cur_cluster);
    }

    // Replace only unresolved conflicts for `target_date` (preserve user-resolved decisions!)
    conn.execute(
        "DELETE FROM event_conflicts WHERE date = ?1 AND resolved = 0",
        params![target_date],
    )?;

    let mut written = Vec::new();
    for cluster in clusters {
        let first = cluster[0];
        let second = cluster[1];
        let titles: Vec<&str> = cluster.iter().map(|e| e.title.as_str()).collect();
        let description = if cluster.len() == 2 {
            format!("{} overlaps {}", titles[0], titles[1])
        } else {
            format!("{}-way overlap: {}", cluster.len(), titles.join(" · "))
        };
        let rec = upsert_conflict(
            conn,
            &UpsertConflictInput {
                date: target_date.clone(),
                event_a_id: Some(first.id),
                event_b_id: Some(second.id),
                conflict_time: second.start_at.clone(),
                description,
                action_needed: Some("Pick primary meeting and decline or reschedule others".into()),
            },
        )?;
        written.push(rec);
    }

    Ok(written)
}

pub fn upsert_conflict(conn: &Connection, input: &UpsertConflictInput) -> Result<ConflictRecord> {
    let date = validate_date(&input.date)?;
    let conflict_time = normalize_utc(&input.conflict_time)?;
    let now = now_utc();
    ensure_briefing_day_exists(conn, &date, &now)?;

    // Check if an identical (date, event_a_id, event_b_id) conflict already exists; preserve user `resolved`.
    let existing_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM event_conflicts
             WHERE date = ?1 AND event_a_id IS ?2 AND event_b_id IS ?3
             LIMIT 1",
            params![date, input.event_a_id, input.event_b_id],
            |r| r.get(0),
        )
        .optional()?;

    let id = if let Some(cid) = existing_id {
        conn.execute(
            "UPDATE event_conflicts
             SET conflict_time = ?1, description = ?2, action_needed = ?3, updated_at = ?4
             WHERE id = ?5",
            params![
                conflict_time,
                input.description.trim(),
                input.action_needed,
                now,
                cid
            ],
        )?;
        cid
    } else {
        conn.execute(
            "INSERT INTO event_conflicts (date, event_a_id, event_b_id, conflict_time, description, action_needed, resolved, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)",
            params![
                date,
                input.event_a_id,
                input.event_b_id,
                conflict_time,
                input.description.trim(),
                input.action_needed,
                now
            ],
        )?;
        conn.last_insert_rowid()
    };

    list_conflicts_for_date(conn, &date, None)?
        .into_iter()
        .find(|c| c.id == id)
        .ok_or_else(|| CoreError::Message("Upserted conflict missing".into()))
}

pub fn set_conflict_resolved(
    conn: &Connection,
    conflict_id: i64,
    resolved: bool,
) -> Result<ConflictRecord> {
    let date: String = conn
        .query_row(
            "SELECT date FROM event_conflicts WHERE id = ?1",
            params![conflict_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| CoreError::Message(format!("Conflict id {conflict_id} not found")))?;

    conn.execute(
        "UPDATE event_conflicts SET resolved = ?1, updated_at = ?2 WHERE id = ?3",
        params![if resolved { 1 } else { 0 }, now_utc(), conflict_id],
    )?;

    list_conflicts_for_date(conn, &date, None)?
        .into_iter()
        .find(|c| c.id == conflict_id)
        .ok_or_else(|| CoreError::Message(format!("Conflict id {conflict_id} not found")))
}

fn fetch_deep_brief_docs(conn: &Connection, deep_brief_id: i64) -> Result<Vec<DocumentRecord>> {
    let mut stmt = conn.prepare(
        "SELECT d.id, d.kind, d.title, d.path, d.ownership, d.summary, d.updated_at
         FROM deep_brief_docs dbd
         JOIN documents d ON d.id = dbd.doc_id
         WHERE dbd.deep_brief_id = ?1
         ORDER BY dbd.sort_order ASC, d.updated_at DESC, d.id DESC",
    )?;
    let rows = stmt
        .query_map(params![deep_brief_id], |r| {
            let path: String = r.get(3)?;
            let exists = expand_tilde(&path).is_file();
            Ok(DocumentRecord {
                id: r.get(0)?,
                kind: r.get(1)?,
                title: r.get(2)?,
                path,
                ownership: r.get(4)?,
                summary: r.get(5)?,
                exists,
                updated_at: r.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn upsert_deep_brief(
    conn: &Connection,
    input: &UpsertDeepBriefInput,
) -> Result<DeepBriefRecord> {
    let docs_dir = crate::db::default_managed_docs_dir();
    upsert_deep_brief_with_docs(conn, &docs_dir, input)
}

pub fn upsert_deep_brief_with_docs(
    conn: &Connection,
    managed_docs_dir: &std::path::Path,
    input: &UpsertDeepBriefInput,
) -> Result<DeepBriefRecord> {
    let subject_type = input.subject_type.trim().to_lowercase();
    if !VALID_SUBJECT_TYPES.contains(&subject_type.as_str()) {
        return Err(CoreError::Message(format!(
            "Invalid subject_type '{subject_type}': expected one of {}",
            VALID_SUBJECT_TYPES.join(", ")
        )));
    }
    let subject_name = input.subject_name.trim();
    if subject_name.is_empty() {
        return Err(CoreError::Message("subject_name cannot be empty".into()));
    }
    let summary = input.summary.trim();
    if summary.is_empty() {
        return Err(CoreError::Message("summary cannot be empty".into()));
    }
    let now = now_utc();

    // Combine doc_id + doc_ids in order (deduplicated), preserving earlier links in deep_brief_docs
    let mut incoming_doc_ids: Vec<i64> = Vec::new();
    if let Some(id) = input.doc_id {
        incoming_doc_ids.push(id);
    }
    if let Some(ref ids) = input.doc_ids {
        for &id in ids {
            if !incoming_doc_ids.contains(&id) {
                incoming_doc_ids.push(id);
            }
        }
    }

    // If quick_brief_markdown is provided, atomically write a managed brief .md under
    // <managed_docs_dir>/briefs/ and link it (after any external full deep dives).
    if let Some(md) = input
        .quick_brief_markdown
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let brief_date = input
            .date
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(crate::time::today_utc_date);
        let reg = crate::docs::write_managed_brief_markdown(
            conn,
            managed_docs_dir,
            &brief_date,
            &subject_type,
            subject_name,
            md,
        )?;
        if !incoming_doc_ids.contains(&reg.id) {
            incoming_doc_ids.push(reg.id);
        }
    }
    let primary_doc_id = incoming_doc_ids.first().copied();

    conn.execute(
        "INSERT INTO deep_briefs (subject_type, subject_name, summary, doc_id, external_url, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(subject_type, subject_name) DO UPDATE SET
            summary = excluded.summary,
            doc_id = COALESCE(excluded.doc_id, deep_briefs.doc_id),
            external_url = COALESCE(excluded.external_url, deep_briefs.external_url),
            updated_at = excluded.updated_at",
        params![
            subject_type,
            subject_name,
            summary,
            primary_doc_id,
            input.external_url,
            now
        ],
    )?;

    let id: i64 = conn.query_row(
        "SELECT id FROM deep_briefs WHERE subject_type = ?1 AND subject_name = ?2",
        params![subject_type, subject_name],
        |r| r.get(0),
    )?;

    for (idx, doc_id) in incoming_doc_ids.iter().enumerate() {
        conn.execute(
            "INSERT INTO deep_brief_docs (deep_brief_id, doc_id, sort_order)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(deep_brief_id, doc_id) DO UPDATE SET sort_order = excluded.sort_order",
            params![id, doc_id, idx as i64],
        )?;
    }

    if input.event_id.is_some()
        || input
            .event_external_id
            .as_deref()
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
    {
        let ev_id = resolve_event_id(
            conn,
            input.event_id,
            input.date.as_deref(),
            input.event_external_id.as_deref(),
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO event_deep_briefs (event_id, deep_brief_id) VALUES (?1, ?2)",
            params![ev_id, id],
        )?;
    }

    conn.execute(
        "DELETE FROM search_fts WHERE entity_type = 'deep_brief' AND entity_id = ?1",
        params![id],
    )?;
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         VALUES ('deep_brief', ?1, '', ?2, ?3, ?4)",
        params![id, subject_name, summary, subject_type],
    )?;

    let docs = fetch_deep_brief_docs(conn, id)?;
    let mut rec = conn.query_row(
        "SELECT
            db.id, db.subject_type, db.subject_name, db.summary,
            db.doc_id, d.path, d.ownership, db.external_url, db.updated_at
         FROM deep_briefs db
         LEFT JOIN documents d ON d.id = db.doc_id
         WHERE db.id = ?1",
        params![id],
        |r| {
            let doc_path: Option<String> = r.get(5)?;
            let doc_exists = doc_path
                .as_deref()
                .map(|p| expand_tilde(p).is_file())
                .unwrap_or(false);
            Ok(DeepBriefRecord {
                id: r.get(0)?,
                subject_type: r.get(1)?,
                subject_name: r.get(2)?,
                summary: r.get(3)?,
                doc_id: r.get(4)?,
                doc_path,
                doc_ownership: r.get(6)?,
                doc_exists,
                docs: Vec::new(),
                external_url: r.get(7)?,
                updated_at: r.get(8)?,
            })
        },
    )?;
    rec.docs = docs;
    Ok(rec)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachEventUpdateBatchItem {
    pub date: Option<String>,
    pub event_id: Option<i64>,
    pub event_external_id: Option<String>,
    /// Case-insensitive title substring/token hint when event_id & event_external_id are unknown.
    pub event_title_hint: Option<String>,
    pub run_id: Option<i64>,
    pub source: String,
    pub title: String,
    pub summary: String,
    pub link_url: Option<String>,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AttachEventUpdatesBatchReport {
    pub written: usize,
    pub ids: Vec<i64>,
    pub errors: Vec<serde_json::Value>,
}

/// Resolve an event by numeric ID, `(date, event_external_id)`, or fuzzy `event_title_hint`
/// and attach a batch of event updates cleanly in Phase 4 (after Calendar has written all events).
pub fn attach_event_updates_batch(
    conn: &Connection,
    items: &[AttachEventUpdateBatchItem],
) -> Result<AttachEventUpdatesBatchReport> {
    let mut ids = Vec::new();
    let mut errors = Vec::new();

    for (idx, item) in items.iter().enumerate() {
        let resolved_id = if item.event_id.is_some()
            || item
                .event_external_id
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
        {
            resolve_event_id(
                conn,
                item.event_id,
                item.date.as_deref(),
                item.event_external_id.as_deref(),
            )
        } else if let Some(hint) = item
            .event_title_hint
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let target_date = match item.date.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                Some(d) => validate_date(d)?,
                None => conn
                    .query_row("SELECT MAX(date) FROM briefing_days", [], |r| r.get(0))
                    .optional()?
                    .flatten()
                    .ok_or_else(|| CoreError::Message("No briefing days exist yet".into()))?,
            };
            let hint_lower = hint.to_lowercase();
            let hint_tokens: Vec<&str> = hint_lower
                .split(|c: char| !c.is_ascii_alphanumeric())
                .filter(|t| t.len() >= 3)
                .collect();

            let mut stmt = conn.prepare(
                "SELECT id, title FROM calendar_events WHERE date = ?1 ORDER BY start_at ASC",
            )?;
            let candidates: Vec<(i64, String)> = stmt
                .query_map(params![target_date], |r| Ok((r.get(0)?, r.get(1)?)))?
                .flatten()
                .collect();

            // Prefer full substring match, else highest token overlap (>= 1 meaningful token)
            let direct = candidates
                .iter()
                .find(|(_, t)| t.to_lowercase().contains(&hint_lower))
                .map(|(id, _)| *id);

            let best = direct.or_else(|| {
                candidates
                    .iter()
                    .filter_map(|(id, t)| {
                        let tl = t.to_lowercase();
                        let score = hint_tokens.iter().filter(|tok| tl.contains(**tok)).count();
                        if score > 0 {
                            Some((*id, score))
                        } else {
                            None
                        }
                    })
                    .max_by_key(|(_, score)| *score)
                    .map(|(id, _)| id)
            });

            best.ok_or_else(|| {
                CoreError::Message(format!(
                    "No calendar event on '{target_date}' matched title hint '{hint}'"
                ))
            })
        } else {
            Err(CoreError::Message(
                "Provide event_id, event_external_id, or event_title_hint".into(),
            ))
        };

        match resolved_id.and_then(|ev_id| {
            add_event_update(
                conn,
                &AddEventUpdateInput {
                    event_id: Some(ev_id),
                    date: item.date.clone(),
                    event_external_id: None,
                    run_id: item.run_id,
                    source: item.source.clone(),
                    title: item.title.clone(),
                    summary: item.summary.clone(),
                    link_url: item.link_url.clone(),
                    created_at: item.created_at.clone(),
                },
            )
        }) {
            Ok(rec) => ids.push(rec.id),
            Err(e) => errors.push(serde_json::json!({
                "index": idx,
                "title": item.title,
                "error": e.to_string()
            })),
        }
    }

    Ok(AttachEventUpdatesBatchReport {
        written: ids.len(),
        ids,
        errors,
    })
}

pub fn add_event_update(conn: &Connection, input: &AddEventUpdateInput) -> Result<EventUpdateRecord> {
    let source = input.source.trim().to_lowercase();
    if !VALID_UPDATE_SOURCES.contains(&source.as_str()) {
        return Err(CoreError::Message(format!(
            "Invalid update source '{source}': expected one of {}",
            VALID_UPDATE_SOURCES.join(", ")
        )));
    }
    let title = input.title.trim();
    let summary = input.summary.trim();
    if title.is_empty() || summary.is_empty() {
        return Err(CoreError::Message(
            "Event update title and summary cannot be empty".into(),
        ));
    }
    let created_at = match &input.created_at {
        Some(ts) if !ts.trim().is_empty() => normalize_utc(ts)?,
        _ => now_utc(),
    };

    let event_id = resolve_event_id(
        conn,
        input.event_id,
        input.date.as_deref(),
        input.event_external_id.as_deref(),
    )?;

    conn.execute(
        "INSERT INTO event_updates (event_id, run_id, source, title, summary, link_url, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        params![
            event_id,
            input.run_id,
            source,
            title,
            summary,
            input.link_url,
            created_at
        ],
    )?;
    let id = conn.last_insert_rowid();

    // Touch briefing_days.updated_at so WAL observers know the day changed
    conn.execute(
        "UPDATE briefing_days SET updated_at = ?1
         WHERE date = (SELECT date FROM calendar_events WHERE id = ?2)",
        params![created_at, event_id],
    )?;

    Ok(EventUpdateRecord {
        id,
        event_id,
        run_id: input.run_id,
        source,
        title: title.to_string(),
        summary: summary.to_string(),
        link_url: input.link_url.clone(),
        created_at,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};
    use crate::docs::{read_document_markdown, register_document, RegisterDocumentInput};
    use crate::seed::{seed_demo, SeedDemoOpts};
    use tempfile::tempdir;

    #[test]
    fn event_detail_includes_attendees_prep_deep_briefs_updates_and_related_context() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let docs = tempdir().unwrap();

        seed_demo(
            &conn,
            docs.path(),
            &SeedDemoOpts {
                days: 2,
                tags: 40,
                write_sample_docs: true,
                reset: true,
                anchor_date: Some("2026-12-01".into()),
            },
        )
        .unwrap();

        let acme_id: i64 = conn
            .query_row(
                "SELECT id FROM calendar_events WHERE date = '2026-12-01' AND external_id = 'ev-acme'",
                [],
                |r| r.get(0),
            )
            .unwrap();

        let detail = get_event_detail(&conn, acme_id).unwrap().unwrap();
        assert_eq!(detail.attendees.len(), 4);
        assert!(detail.prep_doc.as_ref().unwrap().exists);
        assert_eq!(detail.deep_briefs.len(), 1);
        assert_eq!(detail.deep_briefs[0].subject_type, "company");
        assert_eq!(detail.conflicts.len(), 1);
        assert_eq!(detail.updates.len(), 1);
        assert!(!detail.related_actions.is_empty());
        assert!(!detail.related_emails.is_empty());
        assert!(!detail.related_slack.is_empty());

        // Read managed prep markdown safely
        let md = read_document_markdown(&conn, detail.prep_doc.unwrap().id).unwrap();
        assert!(md.content.contains("Acme Corp"));

        // Push a fresh Slack update by (date + external_id)
        let upd = add_event_update(
            &conn,
            &AddEventUpdateInput {
                event_id: None,
                date: Some("2026-12-01".into()),
                event_external_id: Some("ev-acme".into()),
                run_id: None,
                source: "slack".into(),
                title: "#deal-acme-corp".into(),
                summary: "Legal signed off on redlines.".into(),
                link_url: Some("https://slack.com/archives/C01/p999".into()),
                created_at: Some("2026-12-01T11:15:00+01:00".into()),
            },
        )
        .unwrap();
        assert_eq!(upd.created_at, "2026-12-01T10:15:00Z");

        let refreshed = get_event_detail(&conn, acme_id).unwrap().unwrap();
        assert_eq!(refreshed.updates.len(), 2);
        assert_eq!(refreshed.updates[0].summary, "Legal signed off on redlines.");

        // Resolve conflict and confirm user state sticks across upsert_conflict
        let cid = refreshed.conflicts[0].id;
        let resolved = set_conflict_resolved(&conn, cid, true).unwrap();
        assert!(resolved.resolved);

        let re_upserted = upsert_conflict(
            &conn,
            &UpsertConflictInput {
                date: "2026-12-01".into(),
                event_a_id: refreshed.conflicts[0].event_a_id,
                event_b_id: refreshed.conflicts[0].event_b_id,
                conflict_time: "2026-12-01T10:30:00Z".into(),
                description: "Updated conflict copy".into(),
                action_needed: None,
            },
        )
        .unwrap();
        assert!(re_upserted.resolved);

        // Register external doc & upsert candidate deep brief
        let ext_file = docs.path().join("candidate-brief.md");
        let ext_file_v2 = docs.path().join("candidate-brief-v2.md");
        std::fs::write(&ext_file, "# External Candidate Brief").unwrap();
        std::fs::write(&ext_file_v2, "# External Candidate Brief v2").unwrap();
        let reg = register_document(
            &conn,
            &RegisterDocumentInput {
                kind: "deep_brief".into(),
                title: "Candidate Brief".into(),
                path: ext_file.to_string_lossy().to_string(),
                ownership: "external".into(),
                summary: Some("External brief".into()),
            },
        )
        .unwrap();
        let reg2 = register_document(
            &conn,
            &RegisterDocumentInput {
                kind: "deep_brief".into(),
                title: "Candidate Brief v2".into(),
                path: ext_file_v2.to_string_lossy().to_string(),
                ownership: "external".into(),
                summary: Some("Updated deep dive".into()),
            },
        )
        .unwrap();
        assert!(reg.exists);
        let brief = upsert_deep_brief(
            &conn,
            &UpsertDeepBriefInput {
                subject_type: "candidate".into(),
                subject_name: "Alex Rivera".into(),
                summary: "Principal engineer specializing in query engines.".into(),
                doc_id: Some(reg.id),
                doc_ids: Some(vec![reg2.id, reg.id]),
                external_url: None,
                event_id: Some(acme_id),
                date: None,
                event_external_id: None,
                quick_brief_markdown: None,
            },
        )
        .unwrap();
        assert!(brief.doc_exists);
        assert_eq!(brief.docs.len(), 2);

        // Regression: partial upsert_calendar_event omitting event_type & urgency preserves existing values
        let initial = upsert_calendar_event(
            &conn,
            &UpsertCalendarEventInput {
                date: "2026-12-01".into(),
                external_id: "ev-yasp-demo".into(),
                series_id: None,
                title: "Yasp Demo".into(),
                start_at: "2026-12-01T15:00:00Z".into(),
                end_at: "2026-12-01T15:45:00Z".into(),
                event_type: Some("customer".into()),
                urgency: Some("high".into()),
                location: None,
                meeting_url: None,
                doc_url: None,
                calendar_url: None,
                objective: Some("Evaluate Yasp".into()),
                talking_points: None,
                prior_recap: None,
                prep_doc_id: None,
                notes: None,
                attendees: None,
                tags: None,
                deep_brief_ids: None,
            },
        )
        .unwrap();
        assert_eq!(initial.event_type, "customer");
        assert_eq!(initial.urgency, "high");

        let patched = upsert_calendar_event(
            &conn,
            &UpsertCalendarEventInput {
                date: "2026-12-01".into(),
                external_id: "ev-yasp-demo".into(),
                series_id: None,
                title: "Yasp Demo (rescheduled)".into(),
                start_at: "2026-12-01T16:00:00Z".into(),
                end_at: "2026-12-01T16:45:00Z".into(),
                event_type: None,
                urgency: None,
                location: Some("Zoom".into()),
                meeting_url: None,
                doc_url: None,
                calendar_url: None,
                objective: None,
                talking_points: None,
                prior_recap: None,
                prep_doc_id: None,
                notes: None,
                attendees: None,
                tags: None,
                deep_brief_ids: None,
            },
        )
        .unwrap();
        assert_eq!(patched.event_type, "customer");
        assert_eq!(patched.urgency, "high");
        assert_eq!(patched.location.as_deref(), Some("Zoom"));
        assert_eq!(patched.objective.as_deref(), Some("Evaluate Yasp"));
    }
}
