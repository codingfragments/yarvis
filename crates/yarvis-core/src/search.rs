use crate::models::SearchHit;
use crate::Result;
use rusqlite::{params, Connection, OptionalExtension};

/// Insert or replace a single entity row in `search_fts`.
pub fn upsert_fts_entry(
    conn: &Connection,
    entity_type: &str,
    entity_id: i64,
    date: &str,
    title: &str,
    body: &str,
    tags_text: &str,
) -> Result<()> {
    conn.execute(
        "DELETE FROM search_fts WHERE entity_type = ?1 AND entity_id = ?2",
        params![entity_type, entity_id],
    )?;
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![entity_type, entity_id, date, title, body, tags_text],
    )?;
    Ok(())
}

/// Remove a single entity row from `search_fts`.
pub fn delete_fts_entry(conn: &Connection, entity_type: &str, entity_id: i64) -> Result<()> {
    conn.execute(
        "DELETE FROM search_fts WHERE entity_type = ?1 AND entity_id = ?2",
        params![entity_type, entity_id],
    )?;
    Ok(())
}

/// Rebuild the entire `search_fts` index from all operational tables (including attendees, deep briefs, docs).
pub fn rebuild_search_index(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM search_fts", [])?;

    // Calendar events (including attendee names, roles, companies, and event_updates summaries!)
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT
            'calendar_event',
            e.id,
            e.date,
            e.title,
            TRIM(
                COALESCE(e.objective, '') || ' ' ||
                COALESCE(e.notes, '') || ' ' ||
                COALESCE(e.prior_recap, '') || ' ' ||
                COALESCE((SELECT GROUP_CONCAT(a.name || ' ' || COALESCE(a.role, '') || ' ' || COALESCE(a.company, ''), ' ')
                          FROM event_attendees a WHERE a.event_id = e.id), '') || ' ' ||
                COALESCE((SELECT GROUP_CONCAT(u.title || ' ' || u.summary, ' ')
                          FROM event_updates u WHERE u.event_id = e.id), '')
            ),
            COALESCE((SELECT GROUP_CONCAT(t.namespace || ':' || t.slug || ' ' || t.label, ' ')
                      FROM entity_tags et JOIN tags t ON t.id = et.tag_id
                      WHERE et.entity_type = 'calendar_event' AND et.entity_id = e.id), '')
         FROM calendar_events e",
        [],
    )?;

    // Deep briefs
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT
            'deep_brief',
            db.id,
            COALESCE((SELECT MAX(e.date) FROM event_deep_briefs edb JOIN calendar_events e ON e.id = edb.event_id WHERE edb.deep_brief_id = db.id), ''),
            db.subject_name,
            db.summary,
            db.subject_type
         FROM deep_briefs db",
        [],
    )?;

    // Registered documents
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT 'document', d.id, '', d.title, d.summary || ' ' || d.path, d.kind || ' ' || d.ownership
         FROM documents d",
        [],
    )?;

    // Action items
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT
            'action_item',
            ai.id,
            ai.first_seen_date,
            ai.title,
            COALESCE(ai.details, '') || ' ' || ai.source || ' ' || ai.status,
            COALESCE((SELECT GROUP_CONCAT(t.namespace || ':' || t.slug || ' ' || t.label, ' ')
                      FROM entity_tags et JOIN tags t ON t.id = et.tag_id
                      WHERE et.entity_type = 'action_item' AND et.entity_id = ai.id), '')
         FROM action_items ai
         WHERE ai.status != 'dismissed'",
        [],
    )?;

    // Questions
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT
            'question',
            q.id,
            q.asked_date,
            q.title,
            q.context || ' ' || COALESCE(q.answer, ''),
            COALESCE((SELECT GROUP_CONCAT(t.namespace || ':' || t.slug || ' ' || t.label, ' ')
                      FROM entity_tags et JOIN tags t ON t.id = et.tag_id
                      WHERE et.entity_type = 'question' AND et.entity_id = q.id), '')
         FROM questions q",
        [],
    )?;

    // Emails
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT
            'email_item',
            em.id,
            em.date,
            em.subject,
            em.sender || ' ' || em.summary || ' ' || COALESCE(em.action_needed, ''),
            COALESCE((SELECT GROUP_CONCAT(t.namespace || ':' || t.slug || ' ' || t.label, ' ')
                      FROM entity_tags et JOIN tags t ON t.id = et.tag_id
                      WHERE et.entity_type = 'email_item' AND et.entity_id = em.id), '')
         FROM email_items em",
        [],
    )?;

    // Slack channels
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT
            'slack_channel',
            sc.id,
            sc.date,
            sc.channel_name,
            sc.summary,
            COALESCE((SELECT GROUP_CONCAT(t.namespace || ':' || t.slug || ' ' || t.label, ' ')
                      FROM entity_tags et JOIN tags t ON t.id = et.tag_id
                      WHERE et.entity_type = 'slack_channel' AND et.entity_id = sc.id), '')
         FROM slack_channels sc",
        [],
    )?;

    // Slack messages
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT
            'slack_message',
            sm.id,
            sc.date,
            sc.channel_name || ' · ' || sm.author,
            sm.summary,
            COALESCE((SELECT GROUP_CONCAT(t.namespace || ':' || t.slug || ' ' || t.label, ' ')
                      FROM entity_tags et JOIN tags t ON t.id = et.tag_id
                      WHERE et.entity_type = 'slack_message' AND et.entity_id = sm.id), '')
         FROM slack_messages sm
         JOIN slack_channels sc ON sc.id = sm.channel_id
         WHERE sm.resolved_at IS NULL",
        [],
    )?;

    // Slack DMs
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT
            'slack_dm',
            sd.id,
            sd.date,
            'DM: ' || sd.sender,
            sd.summary || ' ' || COALESCE(sd.action_needed, ''),
            COALESCE((SELECT GROUP_CONCAT(t.namespace || ':' || t.slug || ' ' || t.label, ' ')
                      FROM entity_tags et JOIN tags t ON t.id = et.tag_id
                      WHERE et.entity_type = 'slack_dm' AND et.entity_id = sd.id), '')
         FROM slack_dms sd
         WHERE sd.resolved_at IS NULL",
        [],
    )?;

    // Intel items
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT
            'intel_item',
            i.id,
            i.date,
            i.title,
            i.summary || ' ' || COALESCE(i.source_name, ''),
            COALESCE((SELECT GROUP_CONCAT(t.namespace || ':' || t.slug || ' ' || t.label, ' ')
                      FROM entity_tags et JOIN tags t ON t.id = et.tag_id
                      WHERE et.entity_type = 'intel_item' AND et.entity_id = i.id), '')
         FROM intel_items i",
        [],
    )?;

    // Tracked topics (including latest headlines & delta notes)
    conn.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         SELECT
            'tracked_topic',
            tt.id,
            COALESCE((SELECT MAX(tu.date) FROM topic_updates tu WHERE tu.topic_id = tt.id), ''),
            tt.title,
            TRIM(
                tt.description || ' ' ||
                COALESCE((SELECT GROUP_CONCAT(tu.headline || ' ' || tu.delta_note || ' ' || tu.bullets_json, ' ')
                          FROM topic_updates tu WHERE tu.topic_id = tt.id), '')
            ),
            'topic:' || tt.slug || ' ' || tt.cadence
         FROM tracked_topics tt",
        [],
    )?;

    // Executive Ask Tracker items (if table exists)
    let has_trackers: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'tracker_asks'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    if has_trackers > 0 {
        conn.execute(
            "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
             SELECT
                'tracker_ask',
                t.seq_id,
                t.ask_date,
                CASE WHEN t.topic != '' THEN t.topic || ' — ' || t.subject ELSE t.subject END,
                TRIM(t.summary || ' ' || t.quote || ' ' || COALESCE(t.company, '') || ' ' || t.owner || ' ' || t.triage_note),
                'tracker:' || t.tracker_slug || ' ' || t.state || ' ' || t.owner_group || ' ' || t.theme
             FROM tracker_asks t",
            [],
        )?;
    }

    Ok(())
}

/// Convert raw user input into safe FTS5 prefix query tokens (immune to punctuation / syntax errors).
fn build_fts_query(raw: &str) -> Option<String> {
    let tokens: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| format!("\"{}\"*", t.replace('"', "")))
        .collect();
    if tokens.is_empty() {
        None
    } else {
        Some(tokens.join(" "))
    }
}

/// Execute instant SQLite FTS5 search across today (when `date` is Some) or full history (`date` is None).
pub fn search_fts(
    conn: &Connection,
    raw_query: &str,
    date: Option<&str>,
    limit: usize,
) -> Result<Vec<SearchHit>> {
    let Some(fts_query) = build_fts_query(raw_query) else {
        return Ok(Vec::new());
    };
    let cap = limit.clamp(1, 50) as i64;
    let date_filter = date.map(str::trim).filter(|s| !s.is_empty());

    let sql = if date_filter.is_some() {
        "SELECT entity_type, entity_id, date, title,
                snippet(search_fts, 4, '', '', '…', 18) AS snip
         FROM search_fts
         WHERE search_fts MATCH ?1
           AND (date = ?2 OR date = '' OR entity_type IN ('action_item', 'question', 'deep_brief', 'document', 'tracked_topic'))
         ORDER BY bm25(search_fts) ASC
         LIMIT ?3"
    } else {
        "SELECT entity_type, entity_id, date, title,
                snippet(search_fts, 4, '', '', '…', 18) AS snip
         FROM search_fts
         WHERE search_fts MATCH ?1
         ORDER BY bm25(search_fts) ASC
         LIMIT ?2"
    };

    let mut stmt = conn.prepare(sql)?;
    let raw_rows: Vec<(String, i64, String, String, String)> = if let Some(d) = date_filter {
        stmt.query_map(params![fts_query, d, cap], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?
    } else {
        stmt.query_map(params![fts_query, cap], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?
    };

    let mut hits = Vec::with_capacity(raw_rows.len());
    for (entity_type, entity_id, hit_date, title, snippet) in raw_rows {
        let (tab, subtitle, link_url, doc_id) =
            resolve_hit_metadata(conn, &entity_type, entity_id, &hit_date)?;
        hits.push(SearchHit {
            entity_type,
            entity_id,
            date: if hit_date.is_empty() {
                None
            } else {
                Some(hit_date)
            },
            title,
            snippet,
            subtitle,
            link_url,
            doc_id,
            tab,
        });
    }

    Ok(hits)
}

fn resolve_hit_metadata(
    conn: &Connection,
    entity_type: &str,
    entity_id: i64,
    date: &str,
) -> Result<(String, String, Option<String>, Option<i64>)> {
    match entity_type {
        "calendar_event" => {
            let row: Option<(String, Option<String>)> = conn
                .query_row(
                    "SELECT start_at, meeting_url FROM calendar_events WHERE id = ?1",
                    params![entity_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (sub, url) = match row {
                Some((start, u)) => (format!("Calendar · {date} · {}", &start[11..16]), u),
                None => (format!("Calendar · {date}"), None),
            };
            Ok(("calendar".into(), sub, url, None))
        }
        "deep_brief" => {
            let row: Option<(String, Option<i64>, Option<String>)> = conn
                .query_row(
                    "SELECT subject_type, doc_id, external_url FROM deep_briefs WHERE id = ?1",
                    params![entity_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
                )
                .optional()?;
            let (sub, doc, url) = match row {
                Some((st, d, u)) => (format!("Deep Brief ({st})"), d, u),
                None => ("Deep Brief".into(), None, None),
            };
            Ok(("calendar".into(), sub, url, doc))
        }
        "document" => {
            let row: Option<(String, String)> = conn
                .query_row(
                    "SELECT kind, ownership FROM documents WHERE id = ?1",
                    params![entity_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let sub = match row {
                Some((k, o)) => format!("Document · {k} ({o})"),
                None => "Document".into(),
            };
            Ok(("summary".into(), sub, None, Some(entity_id)))
        }
        "action_item" => {
            let row: Option<(String, Option<String>)> = conn
                .query_row(
                    "SELECT status, source_url FROM action_items WHERE id = ?1",
                    params![entity_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (st, url) = row.unwrap_or_else(|| ("open".into(), None));
            Ok(("summary".into(), format!("Action · {st}"), url, None))
        }
        "question" => {
            let status: Option<String> = conn
                .query_row(
                    "SELECT status FROM questions WHERE id = ?1",
                    params![entity_id],
                    |r| r.get(0),
                )
                .optional()?;
            Ok((
                "summary".into(),
                format!("Question · {}", status.unwrap_or_else(|| "pending".into())),
                None,
                None,
            ))
        }
        "email_item" => {
            let row: Option<(String, Option<String>)> = conn
                .query_row(
                    "SELECT sender, link_url FROM email_items WHERE id = ?1",
                    params![entity_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (sub, url) = match row {
                Some((s, u)) => (format!("Email · {s}"), u),
                None => ("Email".into(), None),
            };
            Ok(("email".into(), sub, url, None))
        }
        "slack_channel" => {
            let url: Option<String> = conn
                .query_row(
                    "SELECT link_url FROM slack_channels WHERE id = ?1",
                    params![entity_id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            Ok(("slack".into(), format!("Slack · {date}"), url, None))
        }
        "slack_message" => {
            let url: Option<String> = conn
                .query_row(
                    "SELECT link_url FROM slack_messages WHERE id = ?1",
                    params![entity_id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            Ok(("slack".into(), format!("Slack message · {date}"), url, None))
        }
        "slack_dm" => {
            let url: Option<String> = conn
                .query_row(
                    "SELECT link_url FROM slack_dms WHERE id = ?1",
                    params![entity_id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            Ok(("slack".into(), format!("Slack DM · {date}"), url, None))
        }
        "intel_item" => {
            let row: Option<(Option<String>, Option<String>)> = conn
                .query_row(
                    "SELECT source_name, link_url FROM intel_items WHERE id = ?1",
                    params![entity_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (sub, url) = match row {
                Some((src, u)) => (
                    format!("Research · {}", src.unwrap_or_else(|| date.to_string())),
                    u,
                ),
                None => ("Research".into(), None),
            };
            Ok(("research".into(), sub, url, None))
        }
        "tracked_topic" => {
            let row: Option<(String, Option<i64>)> = conn
                .query_row(
                    "SELECT cadence, doc_id FROM tracked_topics WHERE id = ?1",
                    params![entity_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (sub, doc) = match row {
                Some((cad, d)) => (format!("Tracked Topic · {cad}"), d),
                None => ("Tracked Topic".into(), None),
            };
            Ok(("research".into(), sub, None, doc))
        }
        "tracker_ask" => {
            let row: Option<(String, String, String, String, Option<String>)> = conn
                .query_row(
                    "SELECT t.tracker_slug, t.state, t.owner, t.owner_group, t.url
                     FROM tracker_asks t WHERE t.seq_id = ?1",
                    params![entity_id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .optional()?;
            let (tab, sub, url) = match row {
                Some((slug, st, owner, grp, u)) => {
                    let display: String = conn
                        .query_row(
                            "SELECT display_name FROM ask_trackers WHERE slug = ?1",
                            params![slug],
                            |r| r.get(0),
                        )
                        .unwrap_or_else(|_| format!("{slug} Ask"));
                    let subtitle = format!(
                        "{display} · {st}{}",
                        if owner.is_empty() {
                            format!(" · {grp}")
                        } else {
                            format!(" · {owner} ({grp})")
                        }
                    );
                    (format!("trackers/{slug}"), subtitle, u)
                }
                None => ("trackers".into(), "Ask Tracker".into(), None),
            };
            Ok((tab, sub, url, None))
        }
        _ => Ok(("summary".into(), entity_type.to_string(), None, None)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};
    use crate::seed::{seed_demo, SeedDemoOpts};
    use tempfile::tempdir;

    #[test]
    fn fts_search_finds_attendees_deep_briefs_emails_and_handles_punctuation() {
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

        // Attendee search inside calendar events
        let elena = search_fts(&conn, "Elena Rostova", Some("2026-12-01"), 15).unwrap();
        assert!(elena.iter().any(|h| h.entity_type == "calendar_event"));

        // Candidate deep brief search
        let maya = search_fts(&conn, "Maya Lin", Some("2026-12-01"), 15).unwrap();
        assert!(maya.iter().any(|h| h.entity_type == "deep_brief" && h.doc_id.is_some()));

        // Email / Slack / punctuation safety
        let kms = search_fts(&conn, "KMS-rotation! \"90-day\"", Some("2026-12-01"), 15).unwrap();
        assert!(kms.iter().any(|h| h.entity_type == "email_item"));

        // Empty or punctuation-only query returns empty cleanly
        assert!(search_fts(&conn, "   ---  ", None, 10).unwrap().is_empty());
    }
}
