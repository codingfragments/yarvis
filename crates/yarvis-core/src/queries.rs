use crate::db::db_status;
use crate::models::{
    ActionItemPreview, BriefingDay, BriefingRun, CalendarEventPreview, DayCounts, DayOverview,
    DayOverviewResponse, EmailPreview, IntelPreview, QuestionPreview, SlackChannelPreview,
    TagSummary,
};
use crate::Result;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;

/// List all briefing dates in descending chronological order (`YYYY-MM-DD`).
pub fn list_dates(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT date FROM briefing_days ORDER BY date DESC")?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Fetch the full Slice 0 DayOverview for a given date (or the latest available date).
pub fn get_day_overview(conn: &Connection, date: Option<&str>) -> Result<Option<DayOverview>> {
    let target_date: Option<String> = match date {
        Some(d) if !d.trim().is_empty() => Some(d.trim().to_string()),
        _ => conn
            .query_row("SELECT MAX(date) FROM briefing_days", [], |r| r.get(0))
            .optional()?
            .flatten(),
    };

    let Some(date_str) = target_date else {
        return Ok(None);
    };

    let day: Option<BriefingDay> = conn
        .query_row(
            "SELECT date, greeting, focus_text, calendar_summary, fun_fact, fun_joke, updated_at
             FROM briefing_days WHERE date = ?1",
            params![date_str],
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
        .optional()?;

    let Some(day) = day else {
        return Ok(None);
    };

    // Runs for this day (newest first)
    let mut stmt = conn.prepare(
        "SELECT id, date, run_type, started_at, completed_at, status, summary
         FROM briefing_runs WHERE date = ?1 ORDER BY started_at DESC, id DESC",
    )?;
    let runs = stmt
        .query_map(params![day.date], |r| {
            Ok(BriefingRun {
                id: r.get(0)?,
                date: r.get(1)?,
                run_type: r.get(2)?,
                started_at: r.get(3)?,
                completed_at: r.get(4)?,
                status: r.get(5)?,
                summary: r.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Calendar event previews with attendee/prep/deep_brief/update/conflict stats
    let mut stmt = conn.prepare(
        "SELECT
            e.id,
            e.title,
            e.start_at,
            e.end_at,
            e.event_type,
            e.urgency,
            (SELECT COUNT(*) FROM event_attendees a WHERE a.event_id = e.id) AS attendee_count,
            (SELECT COUNT(*) FROM event_attendees a WHERE a.event_id = e.id AND a.is_external = 1) AS ext_count,
            CASE WHEN e.prep_doc_id IS NOT NULL THEN 1 ELSE 0 END AS has_prep,
            (SELECT COUNT(*) FROM event_deep_briefs edb WHERE edb.event_id = e.id) AS db_count,
            (SELECT COUNT(*) FROM event_updates eu WHERE eu.event_id = e.id) AS upd_count,
            (SELECT COUNT(*) FROM event_conflicts c
                WHERE c.date = e.date AND c.resolved = 0
                  AND (c.event_a_id = e.id OR c.event_b_id = e.id)) AS conflict_count,
            (SELECT eu.summary FROM event_updates eu WHERE eu.event_id = e.id ORDER BY eu.created_at DESC, eu.id DESC LIMIT 1) AS latest_upd,
            (SELECT eu.created_at FROM event_updates eu WHERE eu.event_id = e.id ORDER BY eu.created_at DESC, eu.id DESC LIMIT 1) AS latest_upd_at
         FROM calendar_events e
         WHERE e.date = ?1
         ORDER BY e.start_at ASC, e.id ASC",
    )?;
    let calendar_events = stmt
        .query_map(params![day.date], |r| {
            Ok(CalendarEventPreview {
                id: r.get(0)?,
                title: r.get(1)?,
                start_at: r.get(2)?,
                end_at: r.get(3)?,
                event_type: r.get(4)?,
                urgency: r.get(5)?,
                attendee_count: r.get(6)?,
                external_attendee_count: r.get(7)?,
                has_prep: r.get::<_, i64>(8)? > 0,
                deep_brief_count: r.get(9)?,
                update_count: r.get(10)?,
                has_conflict: r.get::<_, i64>(11)? > 0,
                latest_update_summary: r.get(12)?,
                latest_update_at: r.get(13)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Open action items (durable across days, first_seen_date <= selected date)
    let mut stmt = conn.prepare(
        "SELECT id, title, source, urgency, status, due_date, first_seen_date
         FROM action_items
         WHERE status = 'open' AND first_seen_date <= ?1
         ORDER BY
            CASE urgency WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            COALESCE(due_date, '9999-12-31') ASC,
            id ASC",
    )?;
    let open_actions = stmt
        .query_map(params![day.date], |r| {
            Ok(ActionItemPreview {
                id: r.get(0)?,
                title: r.get(1)?,
                source: r.get(2)?,
                urgency: r.get(3)?,
                status: r.get(4)?,
                due_date: r.get(5)?,
                first_seen_date: r.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Questions (pending or answered, asked on or before selected date)
    let mut stmt = conn.prepare(
        "SELECT id, title, context, status, answer, asked_date
         FROM questions
         WHERE asked_date <= ?1
         ORDER BY
            CASE status WHEN 'pending' THEN 0 WHEN 'answered' THEN 1 ELSE 2 END,
            asked_date DESC,
            id DESC",
    )?;
    let questions = stmt
        .query_map(params![day.date], |r| {
            Ok(QuestionPreview {
                id: r.get(0)?,
                title: r.get(1)?,
                context: r.get(2)?,
                status: r.get(3)?,
                answer: r.get(4)?,
                asked_date: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Emails for this day
    let mut stmt = conn.prepare(
        "SELECT id, bucket, subject, sender, summary, urgency
         FROM email_items
         WHERE date = ?1
         ORDER BY
            CASE bucket WHEN 'act_today' THEN 0 ELSE 1 END,
            CASE urgency WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            id ASC",
    )?;
    let emails = stmt
        .query_map(params![day.date], |r| {
            Ok(EmailPreview {
                id: r.get(0)?,
                bucket: r.get(1)?,
                subject: r.get(2)?,
                sender: r.get(3)?,
                summary: r.get(4)?,
                urgency: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Slack channels for this day
    let mut stmt = conn.prepare(
        "SELECT id, channel_name, activity_level, summary, message_count
         FROM slack_channels
         WHERE date = ?1
         ORDER BY
            CASE activity_level WHEN 'urgent' THEN 0 WHEN 'busy' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            message_count DESC,
            channel_name ASC",
    )?;
    let slack_channels = stmt
        .query_map(params![day.date], |r| {
            Ok(SlackChannelPreview {
                id: r.get(0)?,
                channel_name: r.get(1)?,
                activity_level: r.get(2)?,
                summary: r.get(3)?,
                message_count: r.get(4)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Research / intel items for this day
    let mut stmt = conn.prepare(
        "SELECT i.id, i.category_slug, c.label, i.title, i.summary, i.source_name
         FROM intel_items i
         JOIN intel_categories c ON c.slug = i.category_slug
         WHERE i.date = ?1
         ORDER BY c.sort_order ASC, i.id ASC",
    )?;
    let intel_items = stmt
        .query_map(params![day.date], |r| {
            Ok(IntelPreview {
                id: r.get(0)?,
                category_slug: r.get(1)?,
                category_label: r.get(2)?,
                title: r.get(3)?,
                summary: r.get(4)?,
                source_name: r.get(5)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    // Top tags active on this day (preview for Slice 0 filter bar)
    let mut stmt = conn.prepare(
        "WITH day_entities(entity_type, entity_id) AS (
            SELECT 'calendar_event', id FROM calendar_events WHERE date = ?1
            UNION ALL
            SELECT 'email_item', id FROM email_items WHERE date = ?1
            UNION ALL
            SELECT 'slack_channel', id FROM slack_channels WHERE date = ?1
            UNION ALL
            SELECT 'slack_dm', id FROM slack_dms WHERE date = ?1
            UNION ALL
            SELECT 'intel_item', id FROM intel_items WHERE date = ?1
            UNION ALL
            SELECT 'action_item', id FROM action_items WHERE status = 'open' AND first_seen_date <= ?1
            UNION ALL
            SELECT 'question', id FROM questions WHERE status = 'pending' AND asked_date <= ?1
        )
        SELECT t.id, t.namespace, t.slug, t.label, t.color, t.pinned, COUNT(*) AS cnt
        FROM tags t
        JOIN entity_tags et ON et.tag_id = t.id
        JOIN day_entities de ON de.entity_type = et.entity_type AND de.entity_id = et.entity_id
        WHERE t.archived = 0
        GROUP BY t.id
        ORDER BY t.pinned DESC, cnt DESC, t.label ASC
        LIMIT 8",
    )?;
    let top_tags = stmt
        .query_map(params![day.date], |r| {
            Ok(TagSummary {
                id: r.get(0)?,
                namespace: r.get(1)?,
                slug: r.get(2)?,
                label: r.get(3)?,
                color: r.get(4)?,
                pinned: r.get::<_, i64>(5)? != 0,
                item_count: r.get(6)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let conflicts: i64 = conn.query_row(
        "SELECT COUNT(*) FROM event_conflicts WHERE date = ?1 AND resolved = 0",
        params![day.date],
        |r| r.get(0),
    )?;
    let slack_dms: i64 = conn.query_row(
        "SELECT COUNT(*) FROM slack_dms WHERE date = ?1",
        params![day.date],
        |r| r.get(0),
    )?;
    let total_tags: i64 =
        conn.query_row("SELECT COUNT(*) FROM tags WHERE archived = 0", [], |r| {
            r.get(0)
        })?;
    let active_day_tags: i64 = conn.query_row(
        "WITH day_entities(entity_type, entity_id) AS (
            SELECT 'calendar_event', id FROM calendar_events WHERE date = ?1
            UNION ALL
            SELECT 'email_item', id FROM email_items WHERE date = ?1
            UNION ALL
            SELECT 'slack_channel', id FROM slack_channels WHERE date = ?1
            UNION ALL
            SELECT 'slack_dm', id FROM slack_dms WHERE date = ?1
            UNION ALL
            SELECT 'intel_item', id FROM intel_items WHERE date = ?1
            UNION ALL
            SELECT 'action_item', id FROM action_items WHERE status = 'open' AND first_seen_date <= ?1
        )
        SELECT COUNT(DISTINCT et.tag_id)
        FROM entity_tags et
        JOIN day_entities de ON de.entity_type = et.entity_type AND de.entity_id = et.entity_id",
        params![day.date],
        |r| r.get(0),
    )?;

    let email_act_today = emails.iter().filter(|e| e.bucket == "act_today").count() as i64;
    let pending_questions = questions.iter().filter(|q| q.status == "pending").count() as i64;

    let counts = DayCounts {
        calendar: calendar_events.len() as i64,
        conflicts,
        email: emails.len() as i64,
        email_act_today,
        slack_channels: slack_channels.len() as i64,
        slack_dms,
        research: intel_items.len() as i64,
        open_actions: open_actions.len() as i64,
        pending_questions,
        total_tags,
        active_day_tags,
    };

    Ok(Some(DayOverview {
        day,
        runs,
        counts,
        top_tags,
        calendar_events,
        open_actions,
        questions,
        emails,
        slack_channels,
        intel_items,
    }))
}

pub fn get_day_overview_response<P: AsRef<Path>>(
    conn: &Connection,
    db_path: P,
    date: Option<&str>,
) -> Result<DayOverviewResponse> {
    let status = db_status(conn, db_path)?;
    let available_dates = list_dates(conn)?;
    let overview = get_day_overview(conn, date)?;
    let selected_date = overview.as_ref().map(|o| o.day.date.clone());
    Ok(DayOverviewResponse {
        status,
        available_dates,
        selected_date,
        overview,
    })
}
