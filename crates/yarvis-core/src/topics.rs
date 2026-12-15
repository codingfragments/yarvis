use crate::db::expand_tilde;
use crate::docs::{register_document, RegisterDocumentInput};
use crate::models::{
    SlackMatcher, TagBadge, TopicSourceLink, TopicUpdateRecord, TrackedTopicDetail,
    TrackedTopicRecord,
};
use crate::search::upsert_fts_entry;
use crate::tags::{normalize_slug, update_tag, upsert_tag, UpsertTagInput};
use crate::time::{normalize_utc, now_utc, today_utc_date, validate_date};
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const VALID_KINDS: &[&str] = &["deal", "project", "topic"];
const VALID_MATCHER_TYPES: &[&str] = &["name", "pattern", "id"];
const VALID_CADENCES: &[&str] = &["every_run", "daily", "weekly", "on_demand"];
const VALID_OWNERSHIPS: &[&str] = &["managed", "external"];
const VALID_SIGNALS: &[&str] = &["quiet", "notable", "action_needed"];

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpsertTrackedTopicInput {
    pub id: Option<i64>,
    pub slug: Option<String>,
    pub title: String,
    /// "deal" | "project" | "topic" (defaults to "topic")
    pub kind: Option<String>,
    pub stage: Option<String>,
    pub description: Option<String>,
    /// Free-form search / classification instructions used by the briefing agent for this deal/project/topic.
    pub search_guidance: Option<String>,
    pub keywords: Option<Vec<String>>,
    pub slack_channels: Option<Vec<SlackMatcher>>,
    pub key_contacts: Option<Vec<String>>,
    pub internal_leads: Option<Vec<String>>,
    pub show_in_lens: Option<bool>,
    /// When true, appears on Research tab as an Executive Delta card with a living `.md` brief.
    pub generate_brief: Option<bool>,
    /// Optional custom hex color applied to the linked tag (e.g. `#8aadf4`; empty string clears color).
    pub color: Option<String>,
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
    if let Some(p) = override_path.map(str::trim).filter(|s| !s.is_empty()) {
        return expand_tilde(p);
    }
    if ownership == "external" {
        return PathBuf::new();
    }
    managed_docs_dir.join("topics").join(format!("{slug}.md"))
}

fn validate_kind(raw: Option<&str>) -> Result<String> {
    let k = raw.unwrap_or("topic").trim().to_lowercase();
    let mapped = match k.as_str() {
        "initiative" => "project".to_string(),
        other => other.to_string(),
    };
    if VALID_KINDS.contains(&mapped.as_str()) {
        Ok(mapped)
    } else {
        Err(CoreError::Message(format!(
            "Invalid watchlist kind '{k}': expected one of {}",
            VALID_KINDS.join(", ")
        )))
    }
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

fn clean_strings(items: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    for item in items {
        let trimmed = item.trim();
        if !trimmed.is_empty() && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(trimmed)) {
            out.push(trimmed.to_string());
        }
    }
    out
}

fn clean_matchers(items: Vec<SlackMatcher>) -> Result<Vec<SlackMatcher>> {
    let mut out = Vec::new();
    for m in items {
        let mt = m.matcher_type.trim().to_lowercase();
        if !VALID_MATCHER_TYPES.contains(&mt.as_str()) {
            return Err(CoreError::Message(format!(
                "Invalid matcher_type '{mt}': expected one of {}",
                VALID_MATCHER_TYPES.join(", ")
            )));
        }
        let val = m.value.trim().to_string();
        if val.is_empty() {
            continue;
        }
        let item = SlackMatcher {
            matcher_type: mt,
            value: val,
        };
        if !out.contains(&item) {
            out.push(item);
        }
    }
    Ok(out)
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
        kind: String,
        stage: Option<String>,
        description: String,
        search_guidance: String,
        keywords_json: String,
        slack_channels_json: String,
        key_contacts_json: String,
        internal_leads_json: String,
        show_in_lens: bool,
        generate_brief: bool,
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
            "SELECT id, slug, title, kind, stage, description, search_guidance,
                    keywords_json, slack_channels_json, key_contacts_json, internal_leads_json,
                    show_in_lens, generate_brief, tag_id, tracking_prompt, sources_json,
                    cadence, active, sort_order, doc_ownership, doc_path_override, doc_id,
                    created_at, updated_at
             FROM tracked_topics WHERE id = ?1",
            params![topic_id],
            |r| {
                Ok(RawTopic {
                    id: r.get(0)?,
                    slug: r.get(1)?,
                    title: r.get(2)?,
                    kind: r.get(3)?,
                    stage: r.get(4)?,
                    description: r.get(5)?,
                    search_guidance: r.get(6)?,
                    keywords_json: r.get(7)?,
                    slack_channels_json: r.get(8)?,
                    key_contacts_json: r.get(9)?,
                    internal_leads_json: r.get(10)?,
                    show_in_lens: r.get::<_, i64>(11)? != 0,
                    generate_brief: r.get::<_, i64>(12)? != 0,
                    tag_id: r.get(13)?,
                    tracking_prompt: r.get(14)?,
                    sources_json: r.get(15)?,
                    cadence: r.get(16)?,
                    active: r.get::<_, i64>(17)? != 0,
                    sort_order: r.get(18)?,
                    doc_ownership: r.get(19)?,
                    doc_path_override: r.get(20)?,
                    doc_id: r.get(21)?,
                    created_at: r.get(22)?,
                    updated_at: r.get(23)?,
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
    let doc_exists = !resolved.as_os_str().is_empty() && resolved.is_file();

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
        kind: raw.kind,
        stage: raw.stage,
        description: raw.description,
        search_guidance: raw.search_guidance,
        keywords: serde_json::from_str(&raw.keywords_json).unwrap_or_default(),
        slack_channels: serde_json::from_str(&raw.slack_channels_json).unwrap_or_default(),
        key_contacts: serde_json::from_str(&raw.key_contacts_json).unwrap_or_default(),
        internal_leads: serde_json::from_str(&raw.internal_leads_json).unwrap_or_default(),
        show_in_lens: raw.show_in_lens,
        generate_brief: raw.generate_brief,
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

/// List unified watchlist items (Deals, Projects & Topics).
/// Pass `briefs_only = true` to return only items with `generate_brief = 1` (Research Watchlist / LLM topic-update runs).
pub fn list_tracked_topics(
    conn: &Connection,
    managed_docs_dir: &Path,
    active_only: bool,
    briefs_only: bool,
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
           AND (?2 = 0 OR generate_brief = 1)
           AND (?3 IS NULL OR cadence = ?3)
         ORDER BY
            active DESC,
            generate_brief DESC,
            CASE kind WHEN 'deal' THEN 0 WHEN 'project' THEN 1 ELSE 2 END,
            sort_order ASC,
            title ASC",
    )?;
    let ids: Vec<i64> = stmt
        .query_map(
            params![
                if active_only { 1 } else { 0 },
                if briefs_only { 1 } else { 0 },
                cadence_filter
            ],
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

/// Upsert a unified Watchlist item (Deal, Project, or Topic).
/// Automatically creates/links a matching `deal:<slug>` or `topic:<slug>` tag when `tag_id` is omitted.
pub fn upsert_tracked_topic(
    conn: &Connection,
    managed_docs_dir: &Path,
    input: &UpsertTrackedTopicInput,
) -> Result<TrackedTopicRecord> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(CoreError::Message("Title cannot be empty".into()));
    }
    let slug = match &input.slug {
        Some(s) if !s.trim().is_empty() => normalize_slug(s)?,
        _ => normalize_slug(title)?,
    };
    let kind = validate_kind(input.kind.as_deref())?;
    let stage = input
        .stage
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from);
    let cadence = validate_cadence(input.cadence.as_deref())?;
    let ownership = validate_ownership(input.doc_ownership.as_deref())?;
    let description = input.description.as_deref().unwrap_or("").trim();
    let search_guidance = input.search_guidance.as_deref().unwrap_or("").trim();
    let tracking_prompt = input.tracking_prompt.as_deref().unwrap_or("").trim();
    let keywords = clean_strings(input.keywords.clone().unwrap_or_default());
    let slack_channels = clean_matchers(input.slack_channels.clone().unwrap_or_default())?;
    let key_contacts = clean_strings(input.key_contacts.clone().unwrap_or_default());
    let internal_leads = clean_strings(input.internal_leads.clone().unwrap_or_default());
    let show_in_lens = if input.show_in_lens.unwrap_or(true) { 1 } else { 0 };
    let generate_brief = if input.generate_brief.unwrap_or(true) { 1 } else { 0 };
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

    if generate_brief == 1 && ownership == "external" && override_path.is_none() {
        return Err(CoreError::Message(
            "External document ownership requires a doc_path_override path".into(),
        ));
    }

    let now = now_utc();

    // If creating/upserting by slug (no explicit id), check whether this slug already exists
    // so enriching an existing `deal` from an initiative/project never spawns a duplicate `topic:<slug>` tag.
    let existing_by_slug: Option<(String, Option<i64>)> = if input.id.is_none() {
        conn.query_row(
            "SELECT kind, tag_id FROM tracked_topics WHERE slug = ?1",
            params![slug],
            |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)),
        )
        .optional()?
    } else {
        None
    };

    let effective_kind = match existing_by_slug {
        Some((ref existing_kind, _)) if existing_kind == "deal" => "deal".to_string(),
        _ => kind,
    };

    // Resolve or auto-create matching tag (`deal:<slug>` for deals, `topic:<slug>` for projects/topics)
    let resolved_tag_id = match input.tag_id {
        Some(tid) => {
            if let Some(ref c) = input.color {
                let c_trim = c.trim();
                let _ = update_tag(
                    conn,
                    tid,
                    None,
                    Some(if c_trim.is_empty() { None } else { Some(c_trim) }),
                );
            }
            Some(tid)
        }
        None => {
            let tag_ns = if effective_kind == "deal" {
                "deal"
            } else {
                "topic"
            };
            let tag_meta = stage
                .as_ref()
                .map(|s| serde_json::json!({ "stage": s }).to_string());
            let tag = upsert_tag(
                conn,
                &UpsertTagInput {
                    namespace: tag_ns.to_string(),
                    slug: slug.clone(),
                    label: title.to_string(),
                    color: input
                        .color
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(String::from),
                    metadata_json: tag_meta,
                    pinned: None,
                },
            )?;
            if let Some(ref c) = input.color {
                let c_trim = c.trim();
                let _ = update_tag(
                    conn,
                    tag.id,
                    None,
                    Some(if c_trim.is_empty() { None } else { Some(c_trim) }),
                );
            }
            Some(tag.id)
        }
    };

    // Register living document row when brief generation is enabled
    let doc_id: Option<i64> = if generate_brief == 1 {
        let resolved = resolve_topic_doc_path(
            managed_docs_dir,
            &slug,
            &ownership,
            override_path.as_deref(),
        );
        if !resolved.as_os_str().is_empty() {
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
            Some(doc.id)
        } else {
            None
        }
    } else {
        None
    };

    let kw_json = serde_json::to_string(&keywords)?;
    let sc_json = serde_json::to_string(&slack_channels)?;
    let kc_json = serde_json::to_string(&key_contacts)?;
    let il_json = serde_json::to_string(&internal_leads)?;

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
             SET slug = ?1, title = ?2, kind = ?3, stage = ?4, description = ?5,
                 search_guidance = ?6, keywords_json = ?7, slack_channels_json = ?8,
                 key_contacts_json = ?9, internal_leads_json = ?10, show_in_lens = ?11,
                 generate_brief = ?12, tag_id = ?13, tracking_prompt = ?14, sources_json = ?15,
                 cadence = ?16, active = ?17, sort_order = ?18, doc_ownership = ?19,
                 doc_path_override = ?20, doc_id = COALESCE(?21, doc_id), updated_at = ?22
             WHERE id = ?23",
            params![
                slug,
                title,
                effective_kind,
                stage,
                description,
                search_guidance,
                kw_json,
                sc_json,
                kc_json,
                il_json,
                show_in_lens,
                generate_brief,
                resolved_tag_id,
                tracking_prompt,
                sources_json,
                cadence,
                active,
                sort_order,
                ownership,
                override_path,
                doc_id,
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
        let preserve_brief: Option<i64> = input.generate_brief.map(|b| if b { 1 } else { 0 });
        conn.execute(
            "INSERT INTO tracked_topics (
                slug, title, kind, stage, description, search_guidance, keywords_json,
                slack_channels_json, key_contacts_json, internal_leads_json, show_in_lens,
                generate_brief, tag_id, tracking_prompt, sources_json, cadence, active,
                sort_order, doc_ownership, doc_path_override, doc_id, created_at, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?22)
             ON CONFLICT(slug) DO UPDATE SET
                title = excluded.title,
                kind = CASE WHEN tracked_topics.kind = 'deal' THEN 'deal' ELSE excluded.kind END,
                stage = COALESCE(excluded.stage, tracked_topics.stage),
                description = CASE WHEN excluded.description = '' THEN tracked_topics.description ELSE excluded.description END,
                search_guidance = CASE WHEN excluded.search_guidance = '' THEN tracked_topics.search_guidance ELSE excluded.search_guidance END,
                keywords_json = CASE WHEN excluded.keywords_json = '[]' THEN tracked_topics.keywords_json ELSE excluded.keywords_json END,
                slack_channels_json = CASE WHEN excluded.slack_channels_json = '[]' THEN tracked_topics.slack_channels_json ELSE excluded.slack_channels_json END,
                key_contacts_json = CASE WHEN excluded.key_contacts_json = '[]' THEN tracked_topics.key_contacts_json ELSE excluded.key_contacts_json END,
                internal_leads_json = CASE WHEN excluded.internal_leads_json = '[]' THEN tracked_topics.internal_leads_json ELSE excluded.internal_leads_json END,
                show_in_lens = excluded.show_in_lens,
                generate_brief = CASE WHEN tracked_topics.generate_brief = 1 AND ?23 = 0 THEN 1 ELSE COALESCE(?23, tracked_topics.generate_brief) END,
                tag_id = COALESCE(excluded.tag_id, tracked_topics.tag_id),
                tracking_prompt = CASE WHEN excluded.tracking_prompt = '' THEN tracked_topics.tracking_prompt ELSE excluded.tracking_prompt END,
                sources_json = excluded.sources_json,
                cadence = excluded.cadence,
                active = excluded.active,
                doc_ownership = excluded.doc_ownership,
                doc_path_override = COALESCE(excluded.doc_path_override, tracked_topics.doc_path_override),
                doc_id = COALESCE(excluded.doc_id, tracked_topics.doc_id),
                updated_at = excluded.updated_at",
            params![
                slug,
                title,
                effective_kind,
                stage,
                description,
                search_guidance,
                kw_json,
                sc_json,
                kc_json,
                il_json,
                show_in_lens,
                generate_brief,
                resolved_tag_id,
                tracking_prompt,
                sources_json,
                cadence,
                active,
                next_order,
                ownership,
                override_path,
                doc_id,
                now,
                preserve_brief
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
        &format!(
            "{} {} {} {}",
            description,
            search_guidance,
            tracking_prompt,
            keywords.join(" ")
        ),
        &format!("{effective_kind}:{slug} {cadence}"),
    )?;

    load_topic_record(conn, managed_docs_dir, id)?
        .ok_or_else(|| CoreError::Message("Upserted watchlist item missing".into()))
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
            "Watchlist item id {topic_id} not found"
        )));
    }
    load_topic_record(conn, managed_docs_dir, topic_id)?
        .ok_or_else(|| CoreError::Message(format!("Watchlist item id {topic_id} not found")))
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
            "Watchlist item id {topic_id} not found"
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
        return Err(CoreError::Message(
            "Topic update headline cannot be empty".into(),
        ));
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
        "UPDATE tracked_topics SET doc_id = ?1, generate_brief = 1, updated_at = ?2 WHERE id = ?3",
        params![doc_id, created_at, topic.id],
    )?;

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
        &format!("{}:{} {}", topic.kind, topic.slug, signal_level),
    )?;

    conn.execute(
        "UPDATE briefing_days SET updated_at = ?1 WHERE date = ?2",
        params![created_at, date],
    )?;

    load_topic_record(conn, managed_docs_dir, topic.id)?
        .ok_or_else(|| CoreError::Message("Updated tracked topic missing".into()))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyAnsweredTopicStageInput {
    pub question_id: i64,
    pub topic_slug: String,
    /// Guard: must match the topic's current `stage` (use null or empty string if currently unset).
    #[serde(default)]
    pub expected_current_stage: Option<String>,
    /// New stage value (e.g. `active`, `diligence`, `post_loi`, `late_stage_ma`, `passed`, `closed`).
    pub new_stage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplyAnsweredTopicStageResult {
    pub question_id: i64,
    pub topic_slug: String,
    pub previous_stage: Option<String>,
    pub new_stage: String,
    pub updated_at: String,
}

/// Narrow, user-decision-gated stage update on `tracked_topics`.
///
/// Requires an answered (or processed) question with a non-empty user answer and checks
/// `expected_current_stage` before mutating ONLY `tracked_topics.stage` & `updated_at`,
/// preserving all other watchlist configuration, tags, guidance, and documents.
pub fn apply_answered_topic_stage(
    conn: &Connection,
    input: &ApplyAnsweredTopicStageInput,
) -> Result<ApplyAnsweredTopicStageResult> {
    let slug = input.topic_slug.trim().to_lowercase();
    if slug.is_empty() {
        return Err(CoreError::Message("topic_slug cannot be empty".into()));
    }
    let new_stage = input.new_stage.trim().to_string();
    if new_stage.is_empty() {
        return Err(CoreError::Message("new_stage cannot be empty".into()));
    }

    let q_row: Option<(String, Option<String>)> = conn
        .query_row(
            "SELECT status, answer FROM questions WHERE id = ?1",
            params![input.question_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((q_status, q_answer)) = q_row else {
        return Err(CoreError::Message(format!(
            "Question id {} not found",
            input.question_id
        )));
    };
    if !matches!(q_status.as_str(), "answered" | "processed")
        || q_answer.as_deref().map(str::trim).unwrap_or("").is_empty()
    {
        return Err(CoreError::Message(format!(
            "Question id {} must be answered with non-empty user text before updating topic stage (status='{q_status}')",
            input.question_id
        )));
    }

    let topic_row: Option<(i64, String, Option<String>)> = conn
        .query_row(
            "SELECT id, slug, stage FROM tracked_topics WHERE LOWER(slug) = ?1",
            params![slug],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;
    let Some((topic_id, persisted_slug, current_stage)) = topic_row else {
        return Err(CoreError::Message(format!(
            "Tracked topic '{slug}' not found"
        )));
    };

    let norm_opt = |s: Option<&str>| {
        s.map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_lowercase)
    };
    let expected_norm = norm_opt(input.expected_current_stage.as_deref());
    let actual_norm = norm_opt(current_stage.as_deref());
    if expected_norm != actual_norm {
        return Err(CoreError::Message(format!(
            "Stage mismatch on topic '{persisted_slug}': expected {:?}, actual {:?}",
            input.expected_current_stage, current_stage
        )));
    }

    let now = now_utc();
    conn.execute(
        "UPDATE tracked_topics SET stage = ?1, updated_at = ?2 WHERE id = ?3",
        params![new_stage, now, topic_id],
    )?;

    Ok(ApplyAnsweredTopicStageResult {
        question_id: input.question_id,
        topic_slug: persisted_slug,
        previous_stage: current_stage,
        new_stage,
        updated_at: now,
    })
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

        let managed = upsert_tracked_topic(
            &conn,
            docs.path(),
            &UpsertTrackedTopicInput {
                slug: Some("eu-ai-act".into()),
                title: "EU AI Act Compliance".into(),
                kind: Some("topic".into()),
                description: Some("Track GPAI enforcement milestones".into()),
                tracking_prompt: Some("Watch EU AI Office guidance and customer compliance asks.".into()),
                cadence: Some("daily".into()),
                active: Some(true),
                generate_brief: Some(true),
                doc_ownership: Some("managed".into()),
                ..Default::default()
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

        let hits = search_fts(&conn, "Annex IV", None, 10).unwrap();
        assert!(hits.iter().any(|h| h.entity_type == "tracked_topic"));

        let ext_file = docs.path().join("obsidian-note.md");
        fs::write(&ext_file, "# My Personal Obsidian Note\nDo not clobber.").unwrap();
        let ext = upsert_tracked_topic(
            &conn,
            docs.path(),
            &UpsertTrackedTopicInput {
                slug: Some("rust-local-first".into()),
                title: "Rust Local-First Architecture".into(),
                kind: Some("topic".into()),
                description: Some("SQLite WAL & Tauri patterns".into()),
                tracking_prompt: Some("Track SQLite WAL & local-first sync".into()),
                cadence: Some("weekly".into()),
                active: Some(true),
                generate_brief: Some(true),
                doc_ownership: Some("external".into()),
                doc_path_override: Some(ext_file.to_string_lossy().to_string()),
                ..Default::default()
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
