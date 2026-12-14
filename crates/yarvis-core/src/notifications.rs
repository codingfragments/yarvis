use crate::time::{now_utc, today_utc_date};
use crate::Result;
use chrono::{Duration, NaiveDate};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NotificationPrefs {
    pub enabled: bool,
    pub notify_critical_actions: bool,
    pub notify_vip_messages: bool,
    pub notify_conflicts: bool,
}

impl Default for NotificationPrefs {
    fn default() -> Self {
        Self {
            enabled: true,
            notify_critical_actions: true,
            notify_vip_messages: true,
            notify_conflicts: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingNotification {
    pub kind: String,
    pub entity_id: i64,
    pub title: String,
    pub body: String,
    pub route: String,
}

fn recent_date_floor() -> String {
    let today = NaiveDate::parse_from_str(&today_utc_date(), "%Y-%m-%d")
        .unwrap_or_else(|_| chrono::Utc::now().date_naive());
    (today - Duration::days(1)).format("%Y-%m-%d").to_string()
}

/// Seed `notified_events` with all currently existing qualifying rows on app startup
/// so launching Yarvis against an already-populated DB never replays old alerts.
pub fn baseline_existing_notifications(conn: &Connection) -> Result<usize> {
    let now = now_utc();
    let tx = conn.unchecked_transaction()?;
    let mut marked = 0usize;

    marked += tx.execute(
        "INSERT OR IGNORE INTO notified_events (kind, entity_id, notified_at)
         SELECT 'action_item', id, ?1 FROM action_items
         WHERE status = 'open' AND urgency = 'critical'",
        params![now],
    )?;

    marked += tx.execute(
        "INSERT OR IGNORE INTO notified_events (kind, entity_id, notified_at)
         SELECT 'email_item', id, ?1 FROM email_items
         WHERE bucket = 'act_today' AND urgency = 'critical'",
        params![now],
    )?;

    marked += tx.execute(
        "INSERT OR IGNORE INTO notified_events (kind, entity_id, notified_at)
         SELECT 'slack_dm', id, ?1 FROM slack_dms
         WHERE urgency = 'critical'",
        params![now],
    )?;

    marked += tx.execute(
        "INSERT OR IGNORE INTO notified_events (kind, entity_id, notified_at)
         SELECT 'slack_message', sm.id, ?1
         FROM slack_messages sm
         JOIN slack_channels sc ON sc.id = sm.channel_id
         WHERE sm.urgency = 'critical'
            OR sc.activity_level = 'urgent'
            OR EXISTS (
                SELECT 1 FROM vip_slack_channels v
                WHERE v.active = 1 AND v.priority = 'critical'
                  AND v.matcher_type = 'name'
                  AND LOWER(v.matcher_value) = LOWER(sc.channel_name)
            )",
        params![now],
    )?;

    marked += tx.execute(
        "INSERT OR IGNORE INTO notified_events (kind, entity_id, notified_at)
         SELECT 'event_conflict', id, ?1 FROM event_conflicts
         WHERE resolved = 0",
        params![now],
    )?;

    tx.commit()?;
    Ok(marked)
}

/// Collect newly arrived critical actions, critical/VIP messages, and unresolved conflicts
/// that have not been notified yet, and atomically record them in `notified_events`.
pub fn collect_and_mark_new_notifications(
    conn: &Connection,
    prefs: &NotificationPrefs,
) -> Result<Vec<PendingNotification>> {
    if !prefs.enabled {
        return Ok(Vec::new());
    }

    let now = now_utc();
    let floor = recent_date_floor();
    let mut alerts = Vec::new();

    // 1. Critical open actions / todos
    if prefs.notify_critical_actions {
        let mut stmt = conn.prepare(
            "SELECT ai.id, ai.title, ai.source
             FROM action_items ai
             WHERE ai.status = 'open'
               AND ai.urgency = 'critical'
               AND NOT EXISTS (
                   SELECT 1 FROM notified_events ne
                   WHERE ne.kind = 'action_item' AND ne.entity_id = ai.id
               )
             ORDER BY ai.id ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for (id, title, source) in rows {
            alerts.push(PendingNotification {
                kind: "action_item".into(),
                entity_id: id,
                title: format!("Critical Todo ({source})"),
                body: title,
                route: "/dashboard".into(),
            });
        }
    }

    // 2. Critical / VIP Email & Slack messages (today/tomorrow window)
    if prefs.notify_vip_messages {
        // Critical act-today emails
        let mut stmt = conn.prepare(
            "SELECT em.id, em.subject, em.sender
             FROM email_items em
             WHERE em.date >= ?1
               AND em.bucket = 'act_today'
               AND em.urgency = 'critical'
               AND NOT EXISTS (
                   SELECT 1 FROM notified_events ne
                   WHERE ne.kind = 'email_item' AND ne.entity_id = em.id
               )
             ORDER BY em.id ASC",
        )?;
        let emails = stmt
            .query_map(params![floor], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for (id, subject, sender) in emails {
            alerts.push(PendingNotification {
                kind: "email_item".into(),
                entity_id: id,
                title: "Critical Email".into(),
                body: format!("{subject} — {sender}"),
                route: "/dashboard#email".into(),
            });
        }

        // Critical Slack DMs (only fresh 'recent' unresolved DMs trigger push notifications)
        let mut stmt = conn.prepare(
            "SELECT sd.id, sd.sender, sd.summary
             FROM slack_dms sd
             WHERE sd.date >= ?1
               AND sd.resolved_at IS NULL
               AND sd.bucket = 'recent'
               AND sd.urgency = 'critical'
               AND NOT EXISTS (
                   SELECT 1 FROM notified_events ne
                   WHERE ne.kind = 'slack_dm' AND ne.entity_id = sd.id
               )
             ORDER BY sd.id ASC",
        )?;
        let dms = stmt
            .query_map(params![floor], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for (id, sender, summary) in dms {
            alerts.push(PendingNotification {
                kind: "slack_dm".into(),
                entity_id: id,
                title: format!("VIP Slack DM · {sender}"),
                body: summary,
                route: "/dashboard#slack".into(),
            });
        }

        // Critical / VIP Slack channel messages (only fresh 'recent' unresolved messages notify)
        let mut stmt = conn.prepare(
            "SELECT sm.id, sc.channel_name, sm.author, sm.summary
             FROM slack_messages sm
             JOIN slack_channels sc ON sc.id = sm.channel_id
             WHERE sc.date >= ?1
               AND sm.resolved_at IS NULL
               AND sm.bucket = 'recent'
               AND (
                   sm.urgency = 'critical'
                   OR sc.activity_level = 'urgent'
                   OR EXISTS (
                       SELECT 1 FROM vip_slack_channels v
                       WHERE v.active = 1 AND v.priority = 'critical'
                         AND v.matcher_type = 'name'
                         AND LOWER(v.matcher_value) = LOWER(sc.channel_name)
                   )
               )
               AND NOT EXISTS (
                   SELECT 1 FROM notified_events ne
                   WHERE ne.kind = 'slack_message' AND ne.entity_id = sm.id
               )
             ORDER BY sm.id ASC",
        )?;
        let msgs = stmt
            .query_map(params![floor], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for (id, channel, author, summary) in msgs {
            alerts.push(PendingNotification {
                kind: "slack_message".into(),
                entity_id: id,
                title: format!("VIP Slack · {channel}"),
                body: format!("{author}: {summary}"),
                route: "/dashboard#slack".into(),
            });
        }
    }

    // 3. New unresolved calendar conflicts (today/tomorrow)
    if prefs.notify_conflicts {
        let mut stmt = conn.prepare(
            "SELECT c.id, c.date, c.description
             FROM event_conflicts c
             WHERE c.date >= ?1
               AND c.resolved = 0
               AND NOT EXISTS (
                   SELECT 1 FROM notified_events ne
                   WHERE ne.kind = 'event_conflict' AND ne.entity_id = c.id
               )
             ORDER BY c.id ASC",
        )?;
        let conflicts = stmt
            .query_map(params![floor], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for (id, date, desc) in conflicts {
            alerts.push(PendingNotification {
                kind: "event_conflict".into(),
                entity_id: id,
                title: format!("Schedule Conflict ({date})"),
                body: desc,
                route: "/dashboard#calendar".into(),
            });
        }
    }

    if !alerts.is_empty() {
        let tx = conn.unchecked_transaction()?;
        for a in &alerts {
            tx.execute(
                "INSERT OR IGNORE INTO notified_events (kind, entity_id, notified_at) VALUES (?1, ?2, ?3)",
                params![a.kind, a.entity_id, now],
            )?;
        }
        tx.commit()?;
    }

    Ok(alerts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::{create_manual_action, CreateManualActionInput};
    use crate::calendar::{upsert_conflict, UpsertConflictInput};
    use crate::db::{migrate, open_memory_db};
    use crate::streams::{upsert_email_item, upsert_slack_dm, UpsertEmailItemInput, UpsertSlackDmInput};

    #[test]
    fn baseline_suppresses_old_items_and_collects_only_new_once() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let today = today_utc_date();

        // Pre-existing critical action before startup
        create_manual_action(
            &conn,
            &CreateManualActionInput {
                title: "Pre-existing critical task".into(),
                details: None,
                source: None,
                source_url: None,
                source_label: None,
                urgency: Some("critical".into()),
                due_date: None,
                event_id: None,
                first_seen_date: Some(today.clone()),
                tag_ids: None,
            },
        )
        .unwrap();

        let baselined = baseline_existing_notifications(&conn).unwrap();
        assert_eq!(baselined, 1);

        let prefs = NotificationPrefs::default();
        assert!(collect_and_mark_new_notifications(&conn, &prefs)
            .unwrap()
            .is_empty());

        // Now new critical items arrive after startup
        create_manual_action(
            &conn,
            &CreateManualActionInput {
                title: "Sign off urgent legal redline".into(),
                details: None,
                source: None,
                source_url: None,
                source_label: None,
                urgency: Some("critical".into()),
                due_date: None,
                event_id: None,
                first_seen_date: Some(today.clone()),
                tag_ids: None,
            },
        )
        .unwrap();
        upsert_email_item(
            &conn,
            &UpsertEmailItemInput {
                date: today.clone(),
                external_id: "em-crit-1".into(),
                bucket: "act_today".into(),
                subject: "Board deck deadline".into(),
                sender: "CEO".into(),
                summary: "Need final sign-off".into(),
                action_needed: Some("Reply ASAP".into()),
                urgency: Some("critical".into()),
                link_url: None,
                thread_id: None,
                received_at: None,
                tags: None,
            },
        )
        .unwrap();
        upsert_slack_dm(
            &conn,
            &UpsertSlackDmInput {
                date: today.clone(),
                external_id: "dm-crit-1".into(),
                sender: "VP CorpDev".into(),
                summary: "Call moved up 30 minutes".into(),
                action_needed: None,
                urgency: Some("critical".into()),
                bucket: None,
                link_url: None,
                posted_at: now_utc(),
                tags: None,
            },
        )
        .unwrap();
        upsert_conflict(
            &conn,
            &UpsertConflictInput {
                date: today,
                event_a_id: None,
                event_b_id: None,
                conflict_time: now_utc(),
                description: "Double-booked at 14:00".into(),
                action_needed: None,
            },
        )
        .unwrap();

        let first = collect_and_mark_new_notifications(&conn, &prefs).unwrap();
        assert_eq!(first.len(), 4);

        // Second poll must return 0 (deduplicated)
        let second = collect_and_mark_new_notifications(&conn, &prefs).unwrap();
        assert!(second.is_empty());
    }
}
