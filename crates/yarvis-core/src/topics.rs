use crate::db::expand_tilde;
use crate::docs::{register_document, RegisterDocumentInput};
use crate::models::{
    TagBadge, TopicSourceLink, TopicUpdateRecord, TrackedTopicDetail, TrackedTopicRecord,
};
use crate::search::upsert_fts_entry;
use crate::tags::normalize_slug;
use crate::time::{normalize_utc, now_utc, today_utc_date, validate_date};
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const VALID_CADENCES: &[&str] = &["every_run", "daily", "weekly", "on_demand"];
const VALID_OWNERSHIPS: &[&str] = &["managed", "external"];
const VALID_SIGNALS: &[&str] = &["quiet", "notable", "action_needed"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertTrackedTopicInput {
    pub id: Option<i64>,
    pub slug: Option<String>,
    pub title: String,
    pub description: Option<String>,
    pub tag_id: Option<i64>,
    pub tracking_prompt: Option<String>,
    pub sources_json: Option<String>,
    pub cadence: Option<String>,
    pub active: Option<bool>,
    pub sort_order: Option<i64>,
    pub doc_ownership: Option<String>,
    pub doc_path_override: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertTopicUpdateInput {
    pub topic_slug: String,
    pub date: Option<String>,
    pub headline: String,
    pub delta_note: Option<String>,
    pub bullets: Option<Vec<String>>,
    pub signal_level: Option<String>,
    pub sources: Option<Vec<TopicSourceLink>>,
    pub long_markdown: Option<String>,
    pub run_id: Option<i64>,
    pub created_at: Option<String>,
}

pub fn resolve_topic_doc_path(
    managed_docs_dir: &Path,
    slug: &str,
    ownership: &str,
    override_path: Option<&str>,
) -> PathBuf {
    if ownership == "external" {
        if let Some(p) = override_path.map(str::trim).filter(|s| !s.is_empty()) {
            return expand_tilde(p);
        }
    }
    if let Some(p) = override_path.map(str::trim).filter(|s| !s.is_empty()) {
        return expand_tilde(p);
    }
    managed_docs_dir.join("topics").join(format!("{slug}.md"))
}

fn validate_cadence(raw: Option<&str>) -> Result<String> {
    let c = raw.unwrap_or("daily").trim().to_lowercase();
    if VALID_CADENCES.contains(&c.as_str()) {
        Ok(c)
    } else {
        Err(CoreError::Message(format!(
            "Invalid cadence '{c}': expected one of {}",
            VALID_CADENCES.join(", ")
        )))
    }
}

fn validate_ownership(raw: Option<&str>) -> Result<String> {
    let o = raw.unwrap_or("managed").trim().to_lowercase();
    if VALID_OWNERSHIPS.contains(&o.as_str()) {
        Ok(o)
    } else {
        Err(CoreError::Message(format!(
            "Invalid doc_ownership '{o}': expected 'managed' or 'external'"
        )))
    }
}

fn validate_signal(raw: Option<&str>) -> Result<String> {
    let s = raw.unwrap_or("notable").trim().to_lowercase();
    if VALID_SIGNALS.contains(&s.as_str()) {
        Ok(s)
    } else {
        Err(CoreError::Message(format!(
            "Invalid signal_level '{s}': expected one of {}",
            VALID_SIGNALS.join(", ")
        )))
    }
}

fn row_to_update(r: &rusqlite::Row<'_>) -> rusqlite::Result<TopicUpdateRecord> {
    let bullets_raw: String = r.get(5)?;
    let sources_raw: String = r.get(7)?;
    let bullets: Vec<String> = serde_json::from_str(&bullets_raw).unwrap_or_default();
    let sources: Vec<TopicSourceLink> = serde_json::from_str(&sources_raw).unwrap_or_default();
    Ok(TopicUpdateRecord {
        id: r.get(0)?,
        topic_id: r.get(1)?,
        run_id: r.get(2)?,
        date: r.get(3)?,
        headline: r.get(4)?,
        delta_note: r.get(6)?,
        bullets,
        signal_level: r.get(8)?,
        sources,
        created_at: r.get(9)?,
    })
}

fn load_topic_record(
    conn: &Connection,
    managed_docs_dir: &Path,
    topic_id: i64,
) -> Result<Option<TrackedTopicRecord>> {
    struct RawTopic {
        id: i64,
        slug: String,
        title: String,
        description: String,
        tag_id: Option<i64>,
        tracking_prompt: String,
        sources_json: String,
        cadence: String,
        active: bool,
        sort_order: i64,
        doc_ownership: String,
        doc_path_override: Option<String>,
        doc_id: Option<i64>,
        created_at: String,
        updated_at: String,
    }

    let raw: Option<RawTopic> = conn
        .query_row(
            "SELECT id, slug, title, description, tag_id, tracking_prompt, sources_json,
                    cadence, active, sort_order, doc_ownership, doc_path_override, doc_id,
                    created_at, updated_at
             FROM tracked_topics WHERE id = ?1",
            params![topic_id],
            |r| {
                Ok(RawTopic {
                    id: r.get(0)?,
                    slug: r.get(1)?,
                    title: r.get(2)?,
                    description: r.get(3)?,
                    tag_id: r.get(4)?,
                    tracking_prompt: r.get(5)?,
                    sources_json: r.get(6)?,
                    cadence: r.get(7)?,
                    active: r.get::<_, i64>(8)? != 0,
                    sort_order: r.get(9)?,
                    doc_ownership: r.get(10)?,
                    doc_path_override: r.get(11)?,
                    doc_id: r.get(12)?,
                    created_at: r.get(13)?,
                    updated_at: r.get(14)?,
                })
            },
        )
        .optional()?;

    let Some(raw) = raw else {
        return Ok(None);
    };

    let tag: Option<TagBadge> = match raw.tag_id {
        Some(tid) => conn
            .query_row(
                "SELECT id, namespace, slug, label, color, pinned FROM tags WHERE id = ?1",
                params![tid],
                |r| {
                    Ok(TagBadge {
                        id: r.get(0)?,
                        namespace: r.get(1)?,
                        slug: r.get(2)?,
                        label: r.get(3)?,
                        color: r.get(4)?,
                        pinned: r.get::<_, i64>(5)? != 0,
                    })
                },
            )
            .optional()?,
        None => None,
    };

    let resolved = resolve_topic_doc_path(
        managed_docs_dir,
        &raw.slug,
        &raw.doc_ownership,
        raw.doc_path_override.as_deref(),
    );
    let doc_exists = resolved.is_file();

    let update_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM topic_updates WHERE topic_id = ?1",
        params![raw.id],
        |r| r.get(0),
    )?;

    let latest_update: Option<TopicUpdateRecord> = conn
        .query_row(
            "SELECT id, topic_id, run_id, date, headline, bullets_json, delta_note, sources_json, signal_level, created_at
             FROM topic_updates
             WHERE topic_id = ?1
             ORDER BY created_at DESC, id DESC
             LIMIT 1",
            params![raw.id],
            row_to_update,
        )
        .optional()?;

    Ok(Some(TrackedTopicRecord {
        id: raw.id,
        slug: raw.slug,
        title: raw.title,
        description: raw.description,
        tag_id: raw.tag_id,
        tag,
        tracking_prompt: raw.tracking_prompt,
        sources_json: raw.sources_json,
        cadence: raw.cadence,
        active: raw.active,
        sort_order: raw.sort_order,
        doc_ownership: raw.doc_ownership,
        doc_path_override: raw.doc_path_override,
        doc_id: raw.doc_id,
        resolved_doc_path: resolved.to_string_lossy().to_string(),
        doc_exists,
        update_count,
        latest_update,
        created_at: raw.created_at,
        updated_at: raw.updated_at,
    }))
}

pub fn list_tracked_topics(
    conn: &Connection,
    managed_docs_dir: &Path,
    active_only: bool,
    cadence: Option<&str>,
    tag_ids: &[i64],
) -> Result<Vec<TrackedTopicRecord>> {
    let cadence_filter = match cadence {
        Some(c) if !c.trim().is_empty() => Some(validate_cadence(Some(c))?),
        _ => None,
    };

    let mut stmt = conn.prepare(
        "SELECT id FROM tracked_topics
         WHERE (?1 = 0 OR active = 1)
           AND (?2 IS NULL OR cadence = ?2)
         ORDER BY active DESC, sort_order ASC, id ASC",
    )?;
    let ids: Vec<i64> = stmt
        .query_map(
            params![if active_only { 1 } else { 0 }, cadence_filter],
            |r| r.get(0),
        )?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(rec) = load_topic_record(conn, managed_docs_dir, id)? {
            if !tag_ids.is_empty() {
                let matches = rec
                    .tag_id
                    .map(|tid| tag_ids.contains(&tid))
                    .unwrap_or(false);
                if !matches {
                    continue;
                }
            }
            out.push(rec);
        }
    }
    Ok(out)
}

pub fn get_tracked_topic_detail(
    conn: &Connection,
    managed_docs_dir: &Path,
    topic_id: i64,
) -> Result<Option<TrackedTopicDetail>> {
    let Some(topic) = load_topic_record(conn, managed_docs_dir, topic_id)? else {
        return Ok(None);
    };
    let mut stmt = conn.prepare(
        "SELECT id, topic_id, run_id, date, headline, bullets_json, delta_note, sources_json, signal_level, created_at
         FROM topic_updates
         WHERE topic_id = ?1
         ORDER BY created_at DESC, id DESC
         LIMIT 50",
    )?;
    let updates = stmt
        .query_map(params![topic_id], row_to_update)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(Some(TrackedTopicDetail { topic, updates }))
}

pub fn upsert_tracked_topic(
    conn: &Connection,
    managed_docs_dir: &Path,
    input: &UpsertTrackedTopicInput,
) -> Result<TrackedTopicRecord> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(CoreError::Message("Topic title cannot be empty".into()));
    }
    let slug = match &input.slug {
        Some(s) if !s.trim().is_empty() => normalize_slug(s)?,
        _ => normalize_slug(title)?,
    };
    let cadence = validate_cadence(input.cadence.as_deref())?;
    let ownership = validate_ownership(input.doc_ownership.as_deref())?;
    let description = input.description.as_deref().unwrap_or("").trim();
    let tracking_prompt = input.tracking_prompt.as_deref().unwrap_or("").trim();
    let sources_json = match &input.sources_json {
        Some(s) if !s.trim().is_empty() => {
            let _: serde_json::Value = serde_json::from_str(s)?;
            s.clone()
        }
        _ => r#"{"slack":true,"email":true,"calendar":true,"web":true,"notes":""}"#.to_string(),
    };
    let active = if input.active.unwrap_or(true) { 1 } else { 0 };
    let override_path = input
        .doc_path_override
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);

    if ownership == "external" && override_path.is_none() {
        return Err(CoreError::Message(
            "External document ownership requires a doc_path_override path".into(),
        ));
    }

    let resolved = resolve_topic_doc_path(
        managed_docs_dir,
        &slug,
        &ownership,
        override_path.as_deref(),
    );
    let now = now_utc();

    // Register document row so MarkdownViewer / Reveal in Finder work immediately once file exists
    let doc = register_document(
        conn,
        &RegisterDocumentInput {
            kind: "note".into(),
            title: format!("Topic Brief: {title}"),
            path: resolved.to_string_lossy().to_string(),
            ownership: ownership.clone(),
            summary: Some(description.to_string()),
        },
    )?;

    let id: i64 = if let Some(existing_id) = input.id {
        let sort_order = match input.sort_order {
            Some(so) => so,
            None => conn
                .query_row(
                    "SELECT sort_order FROM tracked_topics WHERE id = ?1",
                    params![existing_id],
                    |r| r.get(0),
                )
                .unwrap_or(0),
        };
        conn.execute(
            "UPDATE tracked_topics
             SET slug = ?1, title = ?2, description = ?3, tag_id = ?4, tracking_prompt = ?5,
                 sources_json = ?6, cadence = ?7, active = ?8, sort_order = ?9,
                 doc_ownership = ?10, doc_path_override = ?11, doc_id = ?12, updated_at = ?13
             WHERE id = ?14",
            params![
                slug,
                title,
                description,
                input.tag_id,
                tracking_prompt,
                sources_json,
                cadence,
                active,
                sort_order,
                ownership,
                override_path,
                doc.id,
                now,
                existing_id
            ],
        )?;
        existing_id
    } else {
        let next_order: i64 = match input.sort_order {
            Some(so) => so,
            None => conn
                .query_row(
                    "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM tracked_topics",
                    [],
                    |r| r.get(0),
                )
                .unwrap_or(0),
        };
        conn.execute(
            "INSERT INTO tracked_topics (
                slug, title, description, tag_id, tracking_prompt, sources_json,
                cadence, active, sort_order, doc_ownership, doc_path_override, doc_id,
                created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?13)
             ON CONFLICT(slug) DO UPDATE SET
                title = excluded.title,
                description = excluded.description,
                tag_id = COALESCE(excluded.tag_id, tracked_topics.tag_id),
                tracking_prompt = excluded.tracking_prompt,
                sources_json = excluded.sources_json,
                cadence = excluded.cadence,
                active = excluded.active,
                doc_ownership = excluded.doc_ownership,
                doc_path_override = excluded.doc_path_override,
                doc_id = excluded.doc_id,
                updated_at = excluded.updated_at",
            params![
                slug,
                title,
                description,
                input.tag_id,
                tracking_prompt,
                sources_json,
                cadence,
                active,
                next_order,
                ownership,
                override_path,
                doc.id,
                now
            ],
        )?;
        conn.query_row(
            "SELECT id FROM tracked_topics WHERE slug = ?1",
            params![slug],
            |r| r.get(0),
        )?
    };

    upsert_fts_entry(
        conn,
        "tracked_topic",
        id,
        "",
        title,
        &format!("{description} {tracking_prompt}"),
        &format!("topic:{slug} {cadence}"),
    )?;

    load_topic_record(conn, managed_docs_dir, id)?
        .ok_or_else(|| CoreError::Message("Upserted tracked topic missing".into()))
}

pub fn set_topic_active(
    conn: &Connection,
    managed_docs_dir: &Path,
    topic_id: i64,
    active: bool,
) -> Result<TrackedTopicRecord> {
    let updated = conn.execute(
        "UPDATE tracked_topics SET active = ?1, updated_at = ?2 WHERE id = ?3",
        params![if active { 1 } else { 0 }, now_utc(), topic_id],
    )?;
    if updated == 0 {
        return Err(CoreError::Message(format!(
            "Tracked topic id {topic_id} not found"
        )));
    }
    load_topic_record(conn, managed_docs_dir, topic_id)?
        .ok_or_else(|| CoreError::Message(format!("Tracked topic id {topic_id} not found")))
}

pub fn reorder_tracked_topics(conn: &Connection, ordered_ids: &[i64]) -> Result<()> {
    let tx = conn.unchecked_transaction()?;
    let now = now_utc();
    for (idx, id) in ordered_ids.iter().enumerate() {
        tx.execute(
            "UPDATE tracked_topics SET sort_order = ?1, updated_at = ?2 WHERE id = ?3",
            params![idx as i64, now, id],
        )?;
    }
    tx.commit()?;
    Ok(())
}

pub fn delete_tracked_topic(conn: &Connection, topic_id: i64) -> Result<()> {
    let deleted = conn.execute("DELETE FROM tracked_topics WHERE id = ?1", params![topic_id])?;
    if deleted == 0 {
        return Err(CoreError::Message(format!(
            "Tracked topic id {topic_id} not found"
        )));
    }
    conn.execute(
        "DELETE FROM search_fts WHERE entity_type = 'tracked_topic' AND entity_id = ?1",
        params![topic_id],
    )?;
    Ok(())
}

/// Record a scheduled LLM short-structured topic update and (for managed topics) atomically write the living `.md` brief.
pub fn upsert_topic_update(
    conn: &Connection,
    managed_docs_dir: &Path,
    input: &UpsertTopicUpdateInput,
) -> Result<TrackedTopicRecord> {
    let slug = normalize_slug(&input.topic_slug)?;
    let topic_id: i64 = conn
        .query_row(
            "SELECT id FROM tracked_topics WHERE slug = ?1",
            params![slug],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| CoreError::Message(format!("Tracked topic '{slug}' not found")))?;

    let topic = load_topic_record(conn, managed_docs_dir, topic_id)?
        .ok_or_else(|| CoreError::Message(format!("Tracked topic '{slug}' not found")))?;

    let headline = input.headline.trim();
    if headline.is_empty() {
        return Err(CoreError::Message("Topic update headline cannot be empty".into()));
    }
    let delta_note = input.delta_note.as_deref().unwrap_or("").trim();
    let signal_level = validate_signal(input.signal_level.as_deref())?;
    let date = match &input.date {
        Some(d) if !d.trim().is_empty() => validate_date(d)?,
        _ => today_utc_date(),
    };
    let created_at = match &input.created_at {
        Some(ts) if !ts.trim().is_empty() => normalize_utc(ts)?,
        _ => now_utc(),
    };
    let bullets = input.bullets.clone().unwrap_or_default();
    let bullets_json = serde_json::to_string(&bullets)?;
    let sources = input.sources.clone().unwrap_or_default();
    let sources_json = serde_json::to_string(&sources)?;

    // For managed topics, atomically write the living `.md` file when `long_markdown` is provided.
    // For external topics, never overwrite external vault files unexpectedly — only link & index.
    let target_path = PathBuf::from(&topic.resolved_doc_path);
    let mut md_excerpt = String::new();

    if topic.doc_ownership == "managed" {
        if let Some(ref md) = input.long_markdown {
            if let Some(parent) = target_path.parent() {
                fs::create_dir_all(parent)?;
            }
            let tmp_path = target_path.with_extension("md.tmp");
            fs::write(&tmp_path, md)?;
            fs::rename(&tmp_path, &target_path)?;
            md_excerpt = md.chars().take(1200).collect();
        }
    } else if target_path.is_file() {
        if let Ok(existing_md) = fs::read_to_string(&target_path) {
            md_excerpt = existing_md.chars().take(1200).collect();
        }
    }

    let doc = register_document(
        conn,
        &RegisterDocumentInput {
            kind: "note".into(),
            title: format!("Topic Brief: {}", topic.title),
            path: target_path.to_string_lossy().to_string(),
            ownership: topic.doc_ownership.clone(),
            summary: Some(headline.to_string()),
        },
    )?;
    let doc_id = Some(doc.id);

    conn.execute(
        "INSERT INTO topic_updates (topic_id, run_id, date, headline, delta_note, bullets_json, signal_level, sources_json, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            topic.id,
            input.run_id,
            date,
            headline,
            delta_note,
            bullets_json,
            signal_level,
            sources_json,
            created_at
        ],
    )?;

    conn.execute(
        "UPDATE tracked_topics SET doc_id = ?1, updated_at = ?2 WHERE id = ?3",
        params![doc_id, created_at, topic.id],
    )?;

    // Refresh FTS5 for this topic with latest structured delta + living markdown excerpt
    let body = format!(
        "{} {} {} {} {}",
        topic.description,
        headline,
        delta_note,
        bullets.join(" "),
        md_excerpt
    );
    upsert_fts_entry(
        conn,
        "tracked_topic",
        topic.id,
        &date,
        &topic.title,
        &body,
        &format!("topic:{} {}", topic.slug, signal_level),
    )?;

    // Touch latest briefing_day if matching date exists so WAL observers refresh
    conn.execute(
        "UPDATE briefing_days SET updated_at = ?1 WHERE date = ?2",
        params![created_at, date],
    )?;

    load_topic_record(conn, managed_docs_dir, topic.id)?
        .ok_or_else(|| CoreError::Message("Updated tracked topic missing".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};
    use crate::search::search_fts;
    use tempfile::tempdir;

    #[test]
    fn managed_topic_writes_living_md_atomically_and_external_never_overwrites() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        let docs = tempdir().unwrap();

        // 1. Managed topic
        let managed = upsert_tracked_topic(
            &conn,
            docs.path(),
            &UpsertTrackedTopicInput {
                id: None,
                slug: Some("eu-ai-act".into()),
                title: "EU AI Act Compliance".into(),
                description: Some("Track GPAI enforcement milestones".into()),
                tag_id: None,
                tracking_prompt: Some("Watch EU AI Office guidance and customer compliance asks.".into()),
                sources_json: None,
                cadence: Some("daily".into()),
                active: Some(true),
                sort_order: None,
                doc_ownership: Some("managed".into()),
                doc_path_override: None,
            },
        )
        .unwrap();
        assert!(!managed.doc_exists);

        let updated = upsert_topic_update(
            &conn,
            docs.path(),
            &UpsertTopicUpdateInput {
                topic_slug: "eu-ai-act".into(),
                date: Some("2026-12-01".into()),
                headline: "Annex IV technical docs template published".into(),
                delta_note: Some("EU AI Office released final GPAI template today".into()),
                bullets: Some(vec![
                    "Annex IV template finalized".into(),
                    "Acme Corp asked about audit export".into(),
                ]),
                signal_level: Some("notable".into()),
                sources: Some(vec![TopicSourceLink {
                    label: "EU AI Office".into(),
                    url: "https://example.com/eu-ai-act".into(),
                }]),
                long_markdown: Some("# EU AI Act Living Brief\n\n## Current State\nAnnex IV finalized.\n".into()),
                run_id: None,
                created_at: Some("2026-12-01T10:30:00Z".into()),
            },
        )
        .unwrap();
        assert!(updated.doc_exists);
        assert_eq!(updated.update_count, 1);
        let written = fs::read_to_string(&updated.resolved_doc_path).unwrap();
        assert!(written.contains("Annex IV finalized."));

        // FTS5 finds the tracked topic
        let hits = search_fts(&conn, "Annex IV", None, 10).unwrap();
        assert!(hits.iter().any(|h| h.entity_type == "tracked_topic"));

        // 2. External topic must NEVER overwrite external file
        let ext_file = docs.path().join("obsidian-note.md");
        fs::write(&ext_file, "# My Personal Obsidian Note\nDo not clobber.").unwrap();
        let ext = upsert_tracked_topic(
            &conn,
            docs.path(),
            &UpsertTrackedTopicInput {
                id: None,
                slug: Some("rust-local-first".into()),
                title: "Rust Local-First Architecture".into(),
                description: Some("SQLite WAL & Tauri patterns".into()),
                tag_id: None,
                tracking_prompt: Some("Track SQLite WAL & local-first sync".into()),
                sources_json: None,
                cadence: Some("weekly".into()),
                active: Some(true),
                sort_order: None,
                doc_ownership: Some("external".into()),
                doc_path_override: Some(ext_file.to_string_lossy().to_string()),
            },
        )
        .unwrap();
        assert!(ext.doc_exists);

        upsert_topic_update(
            &conn,
            docs.path(),
            &UpsertTopicUpdateInput {
                topic_slug: "rust-local-first".into(),
                date: Some("2026-12-01".into()),
                headline: "Quiet week".into(),
                delta_note: Some("No breaking SQLite changes".into()),
                bullets: None,
                signal_level: Some("quiet".into()),
                sources: None,
                long_markdown: Some("# Attempted overwrite".into()),
                run_id: None,
                created_at: None,
            },
        )
        .unwrap();
        let after_ext = fs::read_to_string(&ext_file).unwrap();
        assert!(after_ext.contains("Do not clobber."));
    }
}
