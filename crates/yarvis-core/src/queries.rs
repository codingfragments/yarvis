use crate::calendar::list_conflicts_for_date;
use crate::db::{db_status, default_managed_docs_dir};
use crate::models::{
    ActionItemPreview, BriefingDay, BriefingRun, CalendarEventPreview, DayCounts, DayOverview,
    DayOverviewResponse, EmailPreview, IntelPreview, QuestionPreview, SlackChannelPreview,
    SlackDmPreview, SlackMessagePreview, TagSummary,
};
use crate::tags::{
    fetch_tags_for_entities, group_tag_ids_by_namespace, list_filter_presets, list_tags,
};
use crate::topics::list_tracked_topics;
use crate::Result;
use rusqlite::{params, Connection, OptionalExtension, ToSql};
use std::collections::HashSet;
use std::path::Path;

/// List all briefing dates in descending chronological order (`YYYY-MM-DD`).
pub fn list_dates(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare("SELECT date FROM briefing_days ORDER BY date DESC")?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Build SQL `AND EXISTS (...)` clauses enforcing:
/// - **OR** within the same tag namespace (`tag_id IN (...)`)
/// - **AND** across distinct namespaces (one `EXISTS` per selected namespace group).
fn build_tag_filter_sql(
    entity_type: &str,
    id_column: &str,
    groups: &[(String, Vec<i64>)],
    start_param_idx: usize,
) -> (String, Vec<i64>) {
    if groups.is_empty() {
        return (String::new(), Vec::new());
    }
    let mut clauses = Vec::with_capacity(groups.len());
    let mut bind_vals = Vec::new();
    let mut idx = start_param_idx;

    for (_ns, ids) in groups {
        let ph: Vec<String> = ids
            .iter()
            .map(|id| {
                bind_vals.push(*id);
                let s = format!("?{idx}");
                idx += 1;
                s
            })
            .collect();
        clauses.push(format!(
            "AND EXISTS (
                SELECT 1 FROM entity_tags et
                WHERE et.entity_type = '{entity_type}'
                  AND et.entity_id = {id_column}
                  AND et.tag_id IN ({})
            )",
            ph.join(",")
        ));
    }

    (clauses.join(" "), bind_vals)
}

/// Build Slack channel filter SQL that matches either channel-level tags OR any child message tags.
fn build_slack_channel_tag_filter_sql(
    groups: &[(String, Vec<i64>)],
    start_param_idx: usize,
) -> (String, Vec<i64>) {
    if groups.is_empty() {
        return (String::new(), Vec::new());
    }
    let mut clauses = Vec::with_capacity(groups.len());
    let mut bind_vals = Vec::new();
    let mut idx = start_param_idx;

    for (_ns, ids) in groups {
        let ph1: Vec<String> = ids
            .iter()
            .map(|id| {
                bind_vals.push(*id);
                let s = format!("?{idx}");
                idx += 1;
                s
            })
            .collect();
        let ph2: Vec<String> = ids
            .iter()
            .map(|id| {
                bind_vals.push(*id);
                let s = format!("?{idx}");
                idx += 1;
                s
            })
            .collect();
        clauses.push(format!(
            "AND (
                EXISTS (
                    SELECT 1 FROM entity_tags et
                    WHERE et.entity_type = 'slack_channel'
                      AND et.entity_id = sc.id
                      AND et.tag_id IN ({})
                )
                OR EXISTS (
                    SELECT 1 FROM slack_messages sm
                    JOIN entity_tags et ON et.entity_type = 'slack_message' AND et.entity_id = sm.id
                    WHERE sm.channel_id = sc.id
                      AND et.tag_id IN ({})
                )
            )",
            ph1.join(","),
            ph2.join(",")
        ));
    }

    (clauses.join(" "), bind_vals)
}

/// Fetch the full DayOverview for a given date (or latest available date), filtered by `tag_ids`.
/// Filter semantics: OR within a tag namespace, AND across distinct tag namespaces.
pub fn get_day_overview(
    conn: &Connection,
    date: Option<&str>,
    tag_ids: &[i64],
) -> Result<Option<DayOverview>> {
    get_day_overview_with_docs_dir(conn, &default_managed_docs_dir(), date, tag_ids)
}

pub fn get_day_overview_with_docs_dir(
    conn: &Connection,
    managed_docs_dir: &Path,
    date: Option<&str>,
    tag_ids: &[i64],
) -> Result<Option<DayOverview>> {
    let target_date: Option<String> = match date {
        Some(d) if !d.trim().is_empty() => {
            let requested = d.trim();
            // Exact match first; otherwise prefer the most recent day <= requested (so staging
            // tomorrow's meetings never hijacks startup away from today), else latest available.
            let exact: Option<String> = conn
                .query_row(
                    "SELECT date FROM briefing_days WHERE date = ?1",
                    params![requested],
                    |r| r.get(0),
                )
                .optional()?;
            match exact {
                Some(found) => Some(found),
                None => {
                    let prev_or_eq: Option<String> = conn
                        .query_row(
                            "SELECT MAX(date) FROM briefing_days WHERE date <= ?1",
                            params![requested],
                            |r| r.get(0),
                        )
                        .optional()?
                        .flatten();
                    match prev_or_eq {
                        Some(found) => Some(found),
                        None => conn
                            .query_row("SELECT MAX(date) FROM briefing_days", [], |r| r.get(0))
                            .optional()?
                            .flatten(),
                    }
                }
            }
        }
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

    let tag_groups = group_tag_ids_by_namespace(conn, tag_ids)?;
    let active_tag_ids: Vec<i64> = tag_groups
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();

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

    // Calendar events (filtered by tag groups)
    let (ev_filter, ev_binds) = build_tag_filter_sql("calendar_event", "e.id", &tag_groups, 2);
    let ev_sql = format!(
        "SELECT
            e.id,
            e.title,
            e.start_at,
            e.end_at,
            e.event_type,
            e.urgency,
            e.location,
            e.meeting_url,
            (SELECT COUNT(*) FROM event_attendees a WHERE a.event_id = e.id) AS attendee_count,
            (SELECT COUNT(*) FROM event_attendees a WHERE a.event_id = e.id AND a.is_external = 1) AS ext_count,
            (SELECT COUNT(*) FROM event_attendees a WHERE a.event_id = e.id AND a.rsvp_status = 'accepted') AS rsvp_acc,
            (SELECT COUNT(*) FROM event_attendees a WHERE a.event_id = e.id AND a.rsvp_status = 'tentative') AS rsvp_tent,
            (SELECT COUNT(*) FROM event_attendees a WHERE a.event_id = e.id AND a.rsvp_status = 'declined') AS rsvp_dec,
            (SELECT COUNT(*) FROM event_attendees a WHERE a.event_id = e.id AND a.rsvp_status = 'needs_action') AS rsvp_pend,
            CASE WHEN e.prep_doc_id IS NOT NULL THEN 1 ELSE 0 END AS has_prep,
            (SELECT COUNT(*) FROM event_deep_briefs edb WHERE edb.event_id = e.id) AS db_count,
            (SELECT COUNT(*) FROM event_updates eu WHERE eu.event_id = e.id) AS upd_count,
            (SELECT COUNT(*) FROM event_conflicts c
                WHERE c.date = e.date AND c.resolved = 0
                  AND (c.event_a_id = e.id OR c.event_b_id = e.id)) AS conflict_count,
            (SELECT eu.summary FROM event_updates eu WHERE eu.event_id = e.id ORDER BY eu.created_at DESC, eu.id DESC LIMIT 1) AS latest_upd,
            (SELECT eu.created_at FROM event_updates eu WHERE eu.event_id = e.id ORDER BY eu.created_at DESC, eu.id DESC LIMIT 1) AS latest_upd_at
         FROM calendar_events e
         WHERE e.date = ?1 {ev_filter}
         ORDER BY e.start_at ASC, e.id ASC"
    );
    let mut ev_params: Vec<&dyn ToSql> = Vec::with_capacity(1 + ev_binds.len());
    ev_params.push(&day.date);
    for b in &ev_binds {
        ev_params.push(b);
    }
    let mut stmt = conn.prepare(&ev_sql)?;
    let mut calendar_events = stmt
        .query_map(ev_params.as_slice(), |r| {
            Ok(CalendarEventPreview {
                id: r.get(0)?,
                title: r.get(1)?,
                start_at: r.get(2)?,
                end_at: r.get(3)?,
                event_type: r.get(4)?,
                urgency: r.get(5)?,
                location: r.get(6)?,
                meeting_url: r.get(7)?,
                attendee_count: r.get(8)?,
                external_attendee_count: r.get(9)?,
                rsvp_accepted: r.get(10)?,
                rsvp_tentative: r.get(11)?,
                rsvp_declined: r.get(12)?,
                rsvp_pending: r.get(13)?,
                has_prep: r.get::<_, i64>(14)? > 0,
                deep_brief_count: r.get(15)?,
                deep_brief_subjects: Vec::new(),
                update_count: r.get(16)?,
                has_conflict: r.get::<_, i64>(17)? > 0,
                latest_update_summary: r.get(18)?,
                latest_update_at: r.get(19)?,
                tags: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let ev_ids: Vec<i64> = calendar_events.iter().map(|e| e.id).collect();
    let mut ev_tags = fetch_tags_for_entities(conn, "calendar_event", &ev_ids)?;
    let mut db_stmt = conn.prepare(
        "SELECT db.subject_name
         FROM event_deep_briefs edb
         JOIN deep_briefs db ON db.id = edb.deep_brief_id
         WHERE edb.event_id = ?1
         ORDER BY db.subject_name ASC",
    )?;
    for ev in &mut calendar_events {
        if let Some(t) = ev_tags.remove(&ev.id) {
            ev.tags = t;
        }
        if ev.deep_brief_count > 0 {
            ev.deep_brief_subjects = db_stmt
                .query_map(params![ev.id], |r| r.get::<_, String>(0))?
                .collect::<std::result::Result<Vec<_>, _>>()?;
        }
    }

    // Open action items (durable across days, filtered by tag groups)
    let (act_filter, act_binds) = build_tag_filter_sql("action_item", "ai.id", &tag_groups, 2);
    let act_sql = format!(
        "SELECT ai.id, ai.title, ai.details, ai.source, ai.urgency, ai.status, ai.due_date, ai.completed_at, ai.event_id, ai.things_dedup_key, ai.first_seen_date
         FROM action_items ai
         WHERE ai.status = 'open' AND ai.first_seen_date <= ?1 {act_filter}
         ORDER BY
            CASE ai.urgency WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            COALESCE(ai.due_date, '9999-12-31') ASC,
            ai.id ASC"
    );
    let mut act_params: Vec<&dyn ToSql> = Vec::with_capacity(1 + act_binds.len());
    act_params.push(&day.date);
    for b in &act_binds {
        act_params.push(b);
    }
    let mut stmt = conn.prepare(&act_sql)?;
    let mut open_actions = stmt
        .query_map(act_params.as_slice(), |r| {
            Ok(ActionItemPreview {
                id: r.get(0)?,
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
                tags: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let act_ids: Vec<i64> = open_actions.iter().map(|a| a.id).collect();
    let mut act_tags = fetch_tags_for_entities(conn, "action_item", &act_ids)?;
    for act in &mut open_actions {
        if let Some(t) = act_tags.remove(&act.id) {
            act.tags = t;
        }
    }

    // Recently completed action items (for optional "Show done" toggle in the Actions rail)
    let done_sql = format!(
        "SELECT ai.id, ai.title, ai.details, ai.source, ai.urgency, ai.status, ai.due_date, ai.completed_at, ai.event_id, ai.things_dedup_key, ai.first_seen_date
         FROM action_items ai
         WHERE ai.status = 'done' AND ai.first_seen_date <= ?1 {act_filter}
         ORDER BY COALESCE(ai.completed_at, ai.updated_at) DESC, ai.id DESC
         LIMIT 25"
    );
    let mut stmt = conn.prepare(&done_sql)?;
    let mut completed_actions = stmt
        .query_map(act_params.as_slice(), |r| {
            Ok(ActionItemPreview {
                id: r.get(0)?,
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
                tags: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let done_ids: Vec<i64> = completed_actions.iter().map(|a| a.id).collect();
    let mut done_tags = fetch_tags_for_entities(conn, "action_item", &done_ids)?;
    for act in &mut completed_actions {
        if let Some(t) = done_tags.remove(&act.id) {
            act.tags = t;
        }
    }

    // Questions (filtered by tag groups)
    let (q_filter, q_binds) = build_tag_filter_sql("question", "q.id", &tag_groups, 2);
    let q_sql = format!(
        "SELECT q.id, q.title, q.context, q.status, q.answer, q.asked_date, q.answered_at, q.processed_at
         FROM questions q
         WHERE q.asked_date <= ?1 {q_filter}
         ORDER BY
            CASE q.status WHEN 'pending' THEN 0 WHEN 'answered' THEN 1 ELSE 2 END,
            q.asked_date DESC,
            q.id DESC"
    );
    let mut q_params: Vec<&dyn ToSql> = Vec::with_capacity(1 + q_binds.len());
    q_params.push(&day.date);
    for b in &q_binds {
        q_params.push(b);
    }
    let mut stmt = conn.prepare(&q_sql)?;
    let mut questions = stmt
        .query_map(q_params.as_slice(), |r| {
            Ok(QuestionPreview {
                id: r.get(0)?,
                title: r.get(1)?,
                context: r.get(2)?,
                status: r.get(3)?,
                answer: r.get(4)?,
                asked_date: r.get(5)?,
                answered_at: r.get(6)?,
                processed_at: r.get(7)?,
                tags: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let q_ids: Vec<i64> = questions.iter().map(|q| q.id).collect();
    let mut q_tags = fetch_tags_for_entities(conn, "question", &q_ids)?;
    for q in &mut questions {
        if let Some(t) = q_tags.remove(&q.id) {
            q.tags = t;
        }
    }

    // Emails (filtered by tag groups)
    let (em_filter, em_binds) = build_tag_filter_sql("email_item", "em.id", &tag_groups, 2);
    let em_sql = format!(
        "SELECT em.id, em.bucket, em.subject, em.sender, em.summary, em.action_needed, em.urgency, em.link_url, em.received_at
         FROM email_items em
         WHERE em.date = ?1 {em_filter}
         ORDER BY
            CASE em.bucket WHEN 'act_today' THEN 0 ELSE 1 END,
            CASE em.urgency WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            em.id ASC"
    );
    let mut em_params: Vec<&dyn ToSql> = Vec::with_capacity(1 + em_binds.len());
    em_params.push(&day.date);
    for b in &em_binds {
        em_params.push(b);
    }
    let mut stmt = conn.prepare(&em_sql)?;
    let mut emails = stmt
        .query_map(em_params.as_slice(), |r| {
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
    let em_ids: Vec<i64> = emails.iter().map(|e| e.id).collect();
    let mut em_tags = fetch_tags_for_entities(conn, "email_item", &em_ids)?;
    for em in &mut emails {
        if let Some(t) = em_tags.remove(&em.id) {
            em.tags = t;
        }
    }

    // Slack channels (channel-level OR child message-level tags) + nested messages
    let (sc_filter, sc_binds) = build_slack_channel_tag_filter_sql(&tag_groups, 2);
    let sc_sql = format!(
        "SELECT sc.id, sc.channel_name, sc.activity_level, sc.summary, sc.message_count, sc.link_url
         FROM slack_channels sc
         WHERE sc.date = ?1 {sc_filter}
         ORDER BY
            CASE sc.activity_level WHEN 'urgent' THEN 0 WHEN 'busy' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            sc.message_count DESC,
            sc.channel_name ASC"
    );
    let mut sc_params: Vec<&dyn ToSql> = Vec::with_capacity(1 + sc_binds.len());
    sc_params.push(&day.date);
    for b in &sc_binds {
        sc_params.push(b);
    }
    let mut stmt = conn.prepare(&sc_sql)?;
    let mut slack_channels = stmt
        .query_map(sc_params.as_slice(), |r| {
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
    let sc_ids: Vec<i64> = slack_channels.iter().map(|c| c.id).collect();
    let mut sc_tags = fetch_tags_for_entities(conn, "slack_channel", &sc_ids)?;
    let mut msg_stmt = conn.prepare(
        "SELECT id, external_ts, author, summary, urgency, link_url, posted_at
         FROM slack_messages
         WHERE channel_id = ?1
         ORDER BY posted_at DESC, id DESC",
    )?;
    let mut all_msg_ids: Vec<i64> = Vec::new();
    for sc in &mut slack_channels {
        if let Some(t) = sc_tags.remove(&sc.id) {
            sc.tags = t;
        }
        let msgs = msg_stmt
            .query_map(params![sc.id], |r| {
                Ok(SlackMessagePreview {
                    id: r.get(0)?,
                    external_ts: r.get(1)?,
                    author: r.get(2)?,
                    summary: r.get(3)?,
                    urgency: r.get(4)?,
                    link_url: r.get(5)?,
                    posted_at: r.get(6)?,
                    tags: Vec::new(),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for m in &msgs {
            all_msg_ids.push(m.id);
        }
        sc.messages = msgs;
    }
    let mut msg_tags = fetch_tags_for_entities(conn, "slack_message", &all_msg_ids)?;
    for sc in &mut slack_channels {
        for m in &mut sc.messages {
            if let Some(t) = msg_tags.remove(&m.id) {
                m.tags = t;
            }
        }
    }

    // Slack DMs (filtered by tag groups)
    let (dm_filter, dm_binds) = build_tag_filter_sql("slack_dm", "sd.id", &tag_groups, 2);
    let dm_sql = format!(
        "SELECT sd.id, sd.sender, sd.summary, sd.action_needed, sd.urgency, sd.link_url, sd.posted_at
         FROM slack_dms sd
         WHERE sd.date = ?1 {dm_filter}
         ORDER BY
            CASE sd.urgency WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            sd.posted_at DESC,
            sd.id DESC"
    );
    let mut dm_params: Vec<&dyn ToSql> = Vec::with_capacity(1 + dm_binds.len());
    dm_params.push(&day.date);
    for b in &dm_binds {
        dm_params.push(b);
    }
    let mut stmt = conn.prepare(&dm_sql)?;
    let mut slack_dms_list = stmt
        .query_map(dm_params.as_slice(), |r| {
            Ok(SlackDmPreview {
                id: r.get(0)?,
                sender: r.get(1)?,
                summary: r.get(2)?,
                action_needed: r.get(3)?,
                urgency: r.get(4)?,
                link_url: r.get(5)?,
                posted_at: r.get(6)?,
                tags: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let dm_ids: Vec<i64> = slack_dms_list.iter().map(|d| d.id).collect();
    let mut dm_tags = fetch_tags_for_entities(conn, "slack_dm", &dm_ids)?;
    for dm in &mut slack_dms_list {
        if let Some(t) = dm_tags.remove(&dm.id) {
            dm.tags = t;
        }
    }
    let slack_dms = slack_dms_list.len() as i64;

    // Research / intel items (filtered by tag groups)
    let (int_filter, int_binds) = build_tag_filter_sql("intel_item", "i.id", &tag_groups, 2);
    let int_sql = format!(
        "SELECT i.id, i.category_slug, c.label, i.title, i.summary, i.source_name, i.link_url, i.published_at
         FROM intel_items i
         JOIN intel_categories c ON c.slug = i.category_slug
         WHERE i.date = ?1 {int_filter}
         ORDER BY c.sort_order ASC, i.id ASC"
    );
    let mut int_params: Vec<&dyn ToSql> = Vec::with_capacity(1 + int_binds.len());
    int_params.push(&day.date);
    for b in &int_binds {
        int_params.push(b);
    }
    let mut stmt = conn.prepare(&int_sql)?;
    let mut intel_items = stmt
        .query_map(int_params.as_slice(), |r| {
            Ok(IntelPreview {
                id: r.get(0)?,
                category_slug: r.get(1)?,
                category_label: r.get(2)?,
                title: r.get(3)?,
                summary: r.get(4)?,
                source_name: r.get(5)?,
                link_url: r.get(6)?,
                published_at: r.get(7)?,
                tags: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let int_ids: Vec<i64> = intel_items.iter().map(|i| i.id).collect();
    let mut int_tags = fetch_tags_for_entities(conn, "intel_item", &int_ids)?;
    for item in &mut intel_items {
        if let Some(t) = int_tags.remove(&item.id) {
            item.tags = t;
        }
    }

    // Conflicts matching visible events (or all conflicts for the day when unfiltered)
    let visible_ev_set: HashSet<i64> = calendar_events.iter().map(|e| e.id).collect();
    let conflict_records = if tag_groups.is_empty() {
        list_conflicts_for_date(conn, &day.date, None)?
    } else {
        list_conflicts_for_date(conn, &day.date, Some(&visible_ev_set))?
    };
    let conflicts = conflict_records.iter().filter(|c| !c.resolved).count() as i64;

    // All non-archived tags with per-day item counts + saved filter presets
    let all_tags = list_tags(conn, Some(&day.date), None, false)?;
    let filter_presets = list_filter_presets(conn)?;
    let active_day_tags = all_tags.iter().filter(|t| t.day_item_count > 0).count() as i64;
    let total_tags = all_tags.len() as i64;

    let mut top_candidates: Vec<&crate::models::TagRecord> = all_tags
        .iter()
        .filter(|t| t.pinned || t.day_item_count > 0)
        .collect();
    top_candidates.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then_with(|| b.day_item_count.cmp(&a.day_item_count))
            .then_with(|| a.label.cmp(&b.label))
    });
    let top_tags: Vec<TagSummary> = top_candidates
        .into_iter()
        .take(8)
        .map(|t| TagSummary {
            id: t.id,
            namespace: t.namespace.clone(),
            slug: t.slug.clone(),
            label: t.label.clone(),
            color: t.color.clone(),
            pinned: t.pinned,
            item_count: t.day_item_count,
        })
        .collect();

    let tracked_topics =
        list_tracked_topics(conn, managed_docs_dir, true, true, None, &active_tag_ids)?;

    let email_act_today = emails.iter().filter(|e| e.bucket == "act_today").count() as i64;
    let pending_questions = questions.iter().filter(|q| q.status == "pending").count() as i64;

    let counts = DayCounts {
        calendar: calendar_events.len() as i64,
        conflicts,
        email: emails.len() as i64,
        email_act_today,
        slack_channels: slack_channels.len() as i64,
        slack_dms,
        research: (intel_items.len() + tracked_topics.len()) as i64,
        open_actions: open_actions.len() as i64,
        pending_questions,
        total_tags,
        active_day_tags,
    };

    Ok(Some(DayOverview {
        day,
        runs,
        counts,
        active_tag_ids,
        all_tags,
        filter_presets,
        top_tags,
        calendar_events,
        conflicts: conflict_records,
        open_actions,
        completed_actions,
        questions,
        emails,
        slack_channels,
        slack_dms: slack_dms_list,
        intel_items,
        tracked_topics,
    }))
}

pub fn get_day_overview_response<P: AsRef<Path>>(
    conn: &Connection,
    db_path: P,
    managed_docs_dir: &Path,
    date: Option<&str>,
    tag_ids: &[i64],
) -> Result<DayOverviewResponse> {
    let status = db_status(conn, db_path)?;
    let available_dates = list_dates(conn)?;
    let overview = get_day_overview_with_docs_dir(conn, managed_docs_dir, date, tag_ids)?;
    let selected_date = overview.as_ref().map(|o| o.day.date.clone());
    Ok(DayOverviewResponse {
        status,
        available_dates,
        selected_date,
        overview,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};
    use crate::seed::{seed_demo, seed_tag_stress, SeedDemoOpts};
    use crate::tags::resolve_tag_spec;
    use tempfile::tempdir;

    #[test]
    fn multi_namespace_tag_filter_or_within_and_across() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let docs = tempdir().unwrap();

        seed_demo(
            &conn,
            docs.path(),
            &SeedDemoOpts {
                days: 2,
                tags: 40,
                write_sample_docs: false,
                reset: true,
                anchor_date: Some("2026-12-01".into()),
            },
        )
        .unwrap();

        let acme = resolve_tag_spec(&conn, "deal:acme-corp").unwrap();
        let globex = resolve_tag_spec(&conn, "deal:globex").unwrap();
        let security = resolve_tag_spec(&conn, "topic:security-review").unwrap();

        // Single tag: deal:acme-corp -> 1 calendar event (Acme Corp Architecture & Security Review)
        let only_acme = get_day_overview(&conn, Some("2026-12-01"), &[acme.id])
            .unwrap()
            .unwrap();
        assert_eq!(only_acme.calendar_events.len(), 1);
        assert!(only_acme.calendar_events[0].title.contains("Acme"));
        assert!(!only_acme.calendar_events[0].tags.is_empty());

        // Same namespace (OR): deal:acme-corp OR deal:globex -> 2 calendar events (Acme + Globex sync)
        let acme_or_globex = get_day_overview(&conn, Some("2026-12-01"), &[acme.id, globex.id])
            .unwrap()
            .unwrap();
        assert_eq!(acme_or_globex.calendar_events.len(), 2);

        // Cross namespace (AND): (deal:acme-corp OR deal:globex) AND topic:security-review -> only Acme
        let cross = get_day_overview(
            &conn,
            Some("2026-12-01"),
            &[acme.id, globex.id, security.id],
        )
        .unwrap()
        .unwrap();
        assert_eq!(cross.calendar_events.len(), 1);
        assert!(cross.calendar_events[0].title.contains("Acme"));
    }

    #[test]
    fn tag_stress_80_tags_lists_and_filters_cleanly() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let docs = tempdir().unwrap();

        seed_demo(
            &conn,
            docs.path(),
            &SeedDemoOpts {
                days: 2,
                tags: 40,
                write_sample_docs: false,
                reset: true,
                anchor_date: Some("2026-12-01".into()),
            },
        )
        .unwrap();
        let stress = seed_tag_stress(&conn, 80).unwrap();
        assert!(stress.tags_ensured >= 80);

        let ov = get_day_overview(&conn, Some("2026-12-01"), &[])
            .unwrap()
            .unwrap();
        assert!(ov.all_tags.len() >= 80);
        assert!(ov.counts.active_day_tags >= 40);
    }

    #[test]
    fn requesting_today_prefers_today_over_staged_tomorrow() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let docs = tempdir().unwrap();

        seed_demo(
            &conn,
            docs.path(),
            &SeedDemoOpts {
                days: 3, // 2026-12-01, 2026-12-02, 2026-12-03
                tags: 40,
                write_sample_docs: false,
                reset: true,
                anchor_date: Some("2026-12-03".into()),
            },
        )
        .unwrap();

        // Requesting today (2026-12-02) returns today even though tomorrow (2026-12-03) exists
        let today = get_day_overview(&conn, Some("2026-12-02"), &[])
            .unwrap()
            .unwrap();
        assert_eq!(today.day.date, "2026-12-02");

        // Deleting today and still requesting 2026-12-02 falls back to yesterday (2026-12-01), NOT tomorrow
        conn.execute("DELETE FROM briefing_days WHERE date = '2026-12-02'", [])
            .unwrap();
        let fallback = get_day_overview(&conn, Some("2026-12-02"), &[])
            .unwrap()
            .unwrap();
        assert_eq!(fallback.day.date, "2026-12-01");
    }
}
