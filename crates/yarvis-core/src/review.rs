use crate::models::{
    ActionItemPreview, PeriodReviewStats, PeriodSummary, QuestionPreview, ReviewMeetingRow,
    ReviewTopicDeltaRow, TagBreakdownRow, TopicSourceLink,
};
use crate::tags::{fetch_tags_for_entities, group_tag_ids_by_namespace, list_tags};
use crate::time::validate_date;
use crate::topics::resolve_topic_doc_path;
use crate::{CoreError, Result};
use chrono::DateTime;
use rusqlite::{params, Connection, ToSql};
use std::collections::HashMap;
use std::path::Path;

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

fn duration_minutes(start_iso: &str, end_iso: &str) -> i64 {
    let Ok(s) = DateTime::parse_from_rfc3339(start_iso) else {
        return 0;
    };
    let Ok(e) = DateTime::parse_from_rfc3339(end_iso) else {
        return 0;
    };
    (e - s).num_minutes().max(0)
}

/// Compute a structured multi-day / weekly review across `[from_date, to_date]` (inclusive),
/// honoring the unified OR-within-namespace / AND-across-namespace tag filter engine.
pub fn get_period_summary(
    conn: &Connection,
    managed_docs_dir: &Path,
    from_date: &str,
    to_date: &str,
    tag_ids: &[i64],
) -> Result<PeriodSummary> {
    let from = validate_date(from_date)?;
    let to = validate_date(to_date)?;
    if from > to {
        return Err(CoreError::Message(format!(
            "Invalid date range: from_date ({from}) is after to_date ({to})"
        )));
    }

    let tag_groups = group_tag_ids_by_namespace(conn, tag_ids)?;
    let active_tag_ids: Vec<i64> = tag_groups
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect();

    let days_covered: i64 = conn.query_row(
        "SELECT COUNT(*) FROM briefing_days WHERE date >= ?1 AND date <= ?2",
        params![from, to],
        |r| r.get(0),
    )?;

    // 1. Meetings across the range
    let (ev_filter, ev_binds) = build_tag_filter_sql("calendar_event", "e.id", &tag_groups, 3);
    let ev_sql = format!(
        "SELECT
            e.id, e.date, e.title, e.start_at, e.end_at, e.event_type,
            (SELECT COUNT(*) FROM event_attendees a WHERE a.event_id = e.id AND a.is_external = 1) AS ext_cnt,
            (SELECT COUNT(*) FROM event_conflicts c
                WHERE c.date = e.date AND c.resolved = 0
                  AND (c.event_a_id = e.id OR c.event_b_id = e.id)) AS conflict_cnt
         FROM calendar_events e
         WHERE e.date >= ?1 AND e.date <= ?2 {ev_filter}
         ORDER BY e.date DESC, e.start_at ASC, e.id ASC"
    );
    let mut ev_params: Vec<&dyn ToSql> = Vec::with_capacity(2 + ev_binds.len());
    ev_params.push(&from);
    ev_params.push(&to);
    for b in &ev_binds {
        ev_params.push(b);
    }
    let mut stmt = conn.prepare(&ev_sql)?;
    let mut meetings = stmt
        .query_map(ev_params.as_slice(), |r| {
            let start_at: String = r.get(3)?;
            let end_at: String = r.get(4)?;
            let dur = duration_minutes(&start_at, &end_at);
            Ok(ReviewMeetingRow {
                id: r.get(0)?,
                date: r.get(1)?,
                title: r.get(2)?,
                start_at,
                end_at,
                duration_minutes: dur,
                event_type: r.get(5)?,
                external_attendee_count: r.get(6)?,
                deep_brief_subjects: Vec::new(),
                has_conflict: r.get::<_, i64>(7)? > 0,
                tags: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let ev_ids: Vec<i64> = meetings.iter().map(|m| m.id).collect();
    let mut ev_tags = fetch_tags_for_entities(conn, "calendar_event", &ev_ids)?;
    let mut db_stmt = conn.prepare(
        "SELECT db.subject_name
         FROM event_deep_briefs edb
         JOIN deep_briefs db ON db.id = edb.deep_brief_id
         WHERE edb.event_id = ?1
         ORDER BY db.subject_name ASC",
    )?;
    for m in &mut meetings {
        if let Some(t) = ev_tags.remove(&m.id) {
            m.tags = t;
        }
        m.deep_brief_subjects = db_stmt
            .query_map(params![m.id], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
    }

    let total_meetings = meetings.len() as i64;
    let total_meeting_minutes: i64 = meetings.iter().map(|m| m.duration_minutes).sum();
    let external_meetings = meetings
        .iter()
        .filter(|m| m.external_attendee_count > 0 || !m.deep_brief_subjects.is_empty())
        .count() as i64;

    // 2. Completed actions during [from, to]
    let (act_filter, act_binds) = build_tag_filter_sql("action_item", "ai.id", &tag_groups, 3);
    let done_sql = format!(
        "SELECT ai.id, ai.title, ai.details, ai.source, ai.urgency, ai.status,
                ai.due_date, ai.completed_at, ai.event_id, ai.things_dedup_key, ai.first_seen_date,
                ai.source_url, ai.source_label, ai.external_key
         FROM action_items ai
         WHERE ai.status = 'done'
           AND SUBSTR(COALESCE(ai.completed_at, ai.updated_at), 1, 10) >= ?1
           AND SUBSTR(COALESCE(ai.completed_at, ai.updated_at), 1, 10) <= ?2
           {act_filter}
         ORDER BY COALESCE(ai.completed_at, ai.updated_at) DESC, ai.id DESC"
    );
    let mut done_params: Vec<&dyn ToSql> = Vec::with_capacity(2 + act_binds.len());
    done_params.push(&from);
    done_params.push(&to);
    for b in &act_binds {
        done_params.push(b);
    }
    let mut stmt = conn.prepare(&done_sql)?;
    let mut completed_actions = stmt
        .query_map(done_params.as_slice(), |r| {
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
    let done_ids: Vec<i64> = completed_actions.iter().map(|a| a.id).collect();
    let mut done_tags = fetch_tags_for_entities(conn, "action_item", &done_ids)?;
    for a in &mut completed_actions {
        if let Some(t) = done_tags.remove(&a.id) {
            a.tags = t;
        }
    }

    // 3. Open carryover actions (open and first seen <= to_date)
    let (open_filter, open_binds) = build_tag_filter_sql("action_item", "ai.id", &tag_groups, 2);
    let open_sql = format!(
        "SELECT ai.id, ai.title, ai.details, ai.source, ai.urgency, ai.status,
                ai.due_date, ai.completed_at, ai.event_id, ai.things_dedup_key, ai.first_seen_date,
                ai.source_url, ai.source_label, ai.external_key
         FROM action_items ai
         WHERE ai.status = 'open' AND ai.first_seen_date <= ?1 {open_filter}
         ORDER BY
            CASE ai.urgency WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            ai.first_seen_date ASC,
            ai.id ASC"
    );
    let mut open_params: Vec<&dyn ToSql> = Vec::with_capacity(1 + open_binds.len());
    open_params.push(&to);
    for b in &open_binds {
        open_params.push(b);
    }
    let mut stmt = conn.prepare(&open_sql)?;
    let mut open_carryover_actions = stmt
        .query_map(open_params.as_slice(), |r| {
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
    let open_ids: Vec<i64> = open_carryover_actions.iter().map(|a| a.id).collect();
    let mut open_tags = fetch_tags_for_entities(conn, "action_item", &open_ids)?;
    for a in &mut open_carryover_actions {
        if let Some(t) = open_tags.remove(&a.id) {
            a.tags = t;
        }
    }

    // 4. Answered / processed questions during [from, to]
    let (q_filter, q_binds) = build_tag_filter_sql("question", "q.id", &tag_groups, 3);
    let q_sql = format!(
        "SELECT q.id, q.external_key, q.title, q.context, q.status, q.answer, q.asked_date, q.answered_at, q.processed_at
         FROM questions q
         WHERE q.status IN ('answered', 'processed')
           AND (
             (q.asked_date >= ?1 AND q.asked_date <= ?2)
             OR (q.answered_at IS NOT NULL AND SUBSTR(q.answered_at, 1, 10) >= ?1 AND SUBSTR(q.answered_at, 1, 10) <= ?2)
           )
           {q_filter}
         ORDER BY COALESCE(q.answered_at, q.updated_at) DESC, q.id DESC"
    );
    let mut q_params: Vec<&dyn ToSql> = Vec::with_capacity(2 + q_binds.len());
    q_params.push(&from);
    q_params.push(&to);
    for b in &q_binds {
        q_params.push(b);
    }
    let mut stmt = conn.prepare(&q_sql)?;
    let mut answered_questions = stmt
        .query_map(q_params.as_slice(), |r| {
            Ok(QuestionPreview {
                id: r.get(0)?,
                external_key: r.get(1)?,
                title: r.get(2)?,
                context: r.get(3)?,
                status: r.get(4)?,
                answer: r.get(5)?,
                asked_date: r.get(6)?,
                answered_at: r.get(7)?,
                processed_at: r.get(8)?,
                tags: Vec::new(),
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let q_ids: Vec<i64> = answered_questions.iter().map(|q| q.id).collect();
    let mut q_tags = fetch_tags_for_entities(conn, "question", &q_ids)?;
    for q in &mut answered_questions {
        if let Some(t) = q_tags.remove(&q.id) {
            q.tags = t;
        }
    }

    // 5. Watchlist Executive Delta Timeline across [from, to]
    let mut stmt = conn.prepare(
        "SELECT
            tu.id, tu.topic_id, tt.slug, tt.title, tt.doc_id, tt.doc_ownership, tt.doc_path_override,
            tt.tag_id, tu.date, tu.headline, tu.delta_note, tu.bullets_json, tu.signal_level,
            tu.sources_json, tu.created_at
         FROM topic_updates tu
         JOIN tracked_topics tt ON tt.id = tu.topic_id
         WHERE tu.date >= ?1 AND tu.date <= ?2
         ORDER BY tu.created_at DESC, tu.id DESC",
    )?;
    let raw_deltas = stmt
        .query_map(params![from, to], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, Option<i64>>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<String>>(6)?,
                r.get::<_, Option<i64>>(7)?,
                r.get::<_, String>(8)?,
                r.get::<_, String>(9)?,
                r.get::<_, String>(10)?,
                r.get::<_, String>(11)?,
                r.get::<_, String>(12)?,
                r.get::<_, String>(13)?,
                r.get::<_, String>(14)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut topic_deltas = Vec::new();
    let mut delta_counts_by_tag: HashMap<i64, i64> = HashMap::new();
    for (
        update_id,
        topic_id,
        topic_slug,
        topic_title,
        doc_id,
        doc_ownership,
        doc_path_override,
        topic_tag_id,
        date,
        headline,
        delta_note,
        bullets_raw,
        signal_level,
        sources_raw,
        created_at,
    ) in raw_deltas
    {
        if !active_tag_ids.is_empty() {
            let matches = topic_tag_id
                .map(|tid| active_tag_ids.contains(&tid))
                .unwrap_or(false);
            if !matches {
                continue;
            }
        }
        if let Some(tid) = topic_tag_id {
            *delta_counts_by_tag.entry(tid).or_insert(0) += 1;
        }
        let resolved = resolve_topic_doc_path(
            managed_docs_dir,
            &topic_slug,
            &doc_ownership,
            doc_path_override.as_deref(),
        );
        let doc_exists = !resolved.as_os_str().is_empty() && resolved.is_file();
        let bullets: Vec<String> = serde_json::from_str(&bullets_raw).unwrap_or_default();
        let sources: Vec<TopicSourceLink> = serde_json::from_str(&sources_raw).unwrap_or_default();
        topic_deltas.push(ReviewTopicDeltaRow {
            update_id,
            topic_id,
            topic_slug,
            topic_title,
            doc_id,
            doc_exists,
            date,
            headline,
            delta_note,
            bullets,
            signal_level,
            sources,
            created_at,
        });
    }

    // 6. Period auxiliary counts (emails act_today + unresolved conflicts)
    let (em_filter, em_binds) = build_tag_filter_sql("email_item", "em.id", &tag_groups, 3);
    let em_sql = format!(
        "SELECT COUNT(*) FROM email_items em
         WHERE em.date >= ?1 AND em.date <= ?2 AND em.bucket = 'act_today' {em_filter}"
    );
    let mut em_params: Vec<&dyn ToSql> = Vec::with_capacity(2 + em_binds.len());
    em_params.push(&from);
    em_params.push(&to);
    for b in &em_binds {
        em_params.push(b);
    }
    let emails_act_today: i64 = conn.query_row(&em_sql, em_params.as_slice(), |r| r.get(0))?;

    let conflicts_unresolved: i64 = conn.query_row(
        "SELECT COUNT(*) FROM event_conflicts WHERE date >= ?1 AND date <= ?2 AND resolved = 0",
        params![from, to],
        |r| r.get(0),
    )?;

    // 7. Build By-Tag Breakdown (focusing on deal & topic tags with activity in this period)
    let all_tags = list_tags(conn, Some(&to), None, false)?;
    let mut breakdown_map: HashMap<i64, TagBreakdownRow> = HashMap::new();
    let tag_lookup: HashMap<i64, &crate::models::TagRecord> =
        all_tags.iter().map(|t| (t.id, t)).collect();

    fn ensure_row<'a>(
        map: &'a mut HashMap<i64, TagBreakdownRow>,
        lookup: &HashMap<i64, &crate::models::TagRecord>,
        tag_id: i64,
    ) -> Option<&'a mut TagBreakdownRow> {
        if !map.contains_key(&tag_id) {
            let t = lookup.get(&tag_id)?;
            map.insert(
                tag_id,
                TagBreakdownRow {
                    tag_id: t.id,
                    namespace: t.namespace.clone(),
                    slug: t.slug.clone(),
                    label: t.label.clone(),
                    color: t.color.clone(),
                    meeting_count: 0,
                    meeting_minutes: 0,
                    open_actions: 0,
                    completed_actions: 0,
                    topic_deltas: 0,
                },
            );
        }
        map.get_mut(&tag_id)
    }

    for m in &meetings {
        for t in &m.tags {
            if let Some(row) = ensure_row(&mut breakdown_map, &tag_lookup, t.id) {
                row.meeting_count += 1;
                row.meeting_minutes += m.duration_minutes;
            }
        }
    }
    for a in &open_carryover_actions {
        for t in &a.tags {
            if let Some(row) = ensure_row(&mut breakdown_map, &tag_lookup, t.id) {
                row.open_actions += 1;
            }
        }
    }
    for a in &completed_actions {
        for t in &a.tags {
            if let Some(row) = ensure_row(&mut breakdown_map, &tag_lookup, t.id) {
                row.completed_actions += 1;
            }
        }
    }
    for (tid, cnt) in delta_counts_by_tag {
        if let Some(row) = ensure_row(&mut breakdown_map, &tag_lookup, tid) {
            row.topic_deltas += cnt;
        }
    }

    let mut by_tag: Vec<TagBreakdownRow> = breakdown_map.into_values().collect();
    by_tag.sort_by(|a, b| {
        let a_score = a.meeting_minutes + (a.open_actions + a.completed_actions + a.topic_deltas) * 30;
        let b_score = b.meeting_minutes + (b.open_actions + b.completed_actions + b.topic_deltas) * 30;
        b_score
            .cmp(&a_score)
            .then_with(|| a.label.cmp(&b.label))
    });
    by_tag.truncate(16);

    let stats = PeriodReviewStats {
        days_covered,
        total_meetings,
        total_meeting_minutes,
        external_meetings,
        actions_completed: completed_actions.len() as i64,
        actions_open_carryover: open_carryover_actions.len() as i64,
        questions_answered: answered_questions.len() as i64,
        topic_deltas_count: topic_deltas.len() as i64,
        emails_act_today,
        conflicts_unresolved,
    };

    Ok(PeriodSummary {
        from_date: from,
        to_date: to,
        active_tag_ids,
        all_tags,
        stats,
        by_tag,
        completed_actions,
        open_carryover_actions,
        topic_deltas,
        answered_questions,
        meetings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::set_action_status;
    use crate::db::{migrate, open_memory_db};
    use crate::seed::{seed_demo, SeedDemoOpts};
    use crate::tags::resolve_tag_spec;
    use tempfile::tempdir;

    #[test]
    fn period_summary_rolls_up_multi_day_meetings_actions_deltas_and_filters_by_tag() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let docs = tempdir().unwrap();

        seed_demo(
            &conn,
            docs.path(),
            &SeedDemoOpts {
                days: 5,
                tags: 40,
                write_sample_docs: true,
                reset: true,
                anchor_date: Some("2026-12-05".into()),
            },
        )
        .unwrap();

        // Mark one action done on 2026-12-03 so it shows in completed_actions
        let first_act_id: i64 = conn
            .query_row("SELECT id FROM action_items ORDER BY id ASC LIMIT 1", [], |r| r.get(0))
            .unwrap();
        set_action_status(&conn, first_act_id, "done").unwrap();
        conn.execute(
            "UPDATE action_items SET completed_at = '2026-12-03T15:00:00Z' WHERE id = ?1",
            params![first_act_id],
        )
        .unwrap();

        let summary = get_period_summary(&conn, docs.path(), "2026-12-01", "2026-12-05", &[])
            .unwrap();
        assert_eq!(summary.stats.days_covered, 5);
        assert_eq!(summary.stats.total_meetings, 25);
        assert!(summary.stats.total_meeting_minutes > 1000);
        assert_eq!(summary.stats.actions_completed, 1);
        assert_eq!(summary.stats.actions_open_carryover, 3);
        assert!(summary.stats.topic_deltas_count >= 3);
        assert!(!summary.by_tag.is_empty());

        // Filter to deal:acme-corp -> 5 meetings (1 per day)
        let acme = resolve_tag_spec(&conn, "deal:acme-corp").unwrap();
        let filtered =
            get_period_summary(&conn, docs.path(), "2026-12-01", "2026-12-05", &[acme.id]).unwrap();
        assert_eq!(filtered.stats.total_meetings, 5);
        assert_eq!(filtered.stats.total_meeting_minutes, 300);

        // Reject inverted range
        assert!(get_period_summary(&conn, docs.path(), "2026-12-05", "2026-12-01", &[]).is_err());
    }
}
