use crate::models::{FilterPresetRecord, TagBadge, TagRecord};
use crate::time::now_utc;
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const VALID_NAMESPACES: &[&str] = &["deal", "topic", "person", "category", "custom"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertTagInput {
    pub namespace: String,
    pub slug: String,
    pub label: String,
    pub color: Option<String>,
    pub metadata_json: Option<String>,
    /// When `None`, preserves existing `pinned` state on update (user-state invariant).
    pub pinned: Option<bool>,
}

pub fn validate_namespace(raw: &str) -> Result<String> {
    let ns = raw.trim().to_lowercase();
    if VALID_NAMESPACES.contains(&ns.as_str()) {
        Ok(ns)
    } else {
        Err(CoreError::Message(format!(
            "Invalid tag namespace '{raw}': expected one of {}",
            VALID_NAMESPACES.join(", ")
        )))
    }
}

pub fn normalize_slug(raw: &str) -> Result<String> {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().to_lowercase().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            prev_dash = false;
        } else if (ch == '-' || ch == '_' || ch == ' ') && !out.is_empty() && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        return Err(CoreError::Message(format!(
            "Invalid tag slug '{raw}': must contain at least one ASCII alphanumeric character"
        )));
    }
    Ok(out)
}

fn namespace_sort_case() -> &'static str {
    "CASE t.namespace
        WHEN 'deal' THEN 0
        WHEN 'topic' THEN 1
        WHEN 'person' THEN 2
        WHEN 'category' THEN 3
        ELSE 4
     END"
}

/// Upsert a tag while respecting user-owned fields (`pinned`, custom `color`, `archived`)
/// AND preventing duplicate `topic:<slug>` creation when `deal:<slug>` already exists.
pub fn upsert_tag(conn: &Connection, input: &UpsertTagInput) -> Result<TagRecord> {
    let ns = validate_namespace(&input.namespace)?;
    let slug = normalize_slug(&input.slug)?;
    let label = input.label.trim();
    if label.is_empty() {
        return Err(CoreError::Message("Tag label cannot be empty".into()));
    }

    // Cross-namespace guard: never create `topic:<slug>` when `deal:<slug>` already exists
    // (the #1 source of duplicate tags like deal:meticulous + topic:meticulous).
    if ns == "topic" {
        let deal_exists: bool = conn
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM tags WHERE namespace = 'deal' AND slug = ?1)",
                params![slug],
                |r| r.get::<_, i64>(0),
            )
            .unwrap_or(0)
            != 0;
        if deal_exists {
            return Err(CoreError::Message(format!(
                "Slug '{slug}' already exists as 'deal:{slug}'. Reuse 'deal:{slug}' instead of creating duplicate 'topic:{slug}'."
            )));
        }
    }

    let metadata_json = match &input.metadata_json {
        Some(m) if !m.trim().is_empty() => {
            // Validate JSON
            let _: serde_json::Value = serde_json::from_str(m)?;
            m.clone()
        }
        _ => "{}".to_string(),
    };
    let color = input
        .color
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let now = now_utc();

    let insert_pinned = if input.pinned.unwrap_or(false) { 1 } else { 0 };
    let update_pinned: Option<i64> = input.pinned.map(|b| if b { 1 } else { 0 });

    conn.execute(
        "INSERT INTO tags (namespace, slug, label, color, metadata_json, pinned, archived, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7, ?7)
         ON CONFLICT(namespace, slug) DO UPDATE SET
            label = excluded.label,
            color = COALESCE(tags.color, excluded.color),
            metadata_json = CASE WHEN excluded.metadata_json = '{}' THEN tags.metadata_json ELSE excluded.metadata_json END,
            pinned = COALESCE(?8, tags.pinned),
            updated_at = excluded.updated_at",
        params![ns, slug, label, color, metadata_json, insert_pinned, now, update_pinned],
    )?;

    let id: i64 = conn.query_row(
        "SELECT id FROM tags WHERE namespace = ?1 AND slug = ?2",
        params![ns, slug],
        |r| r.get(0),
    )?;
    get_tag_by_id(conn, id, None)?.ok_or_else(|| CoreError::Message("Inserted tag missing".into()))
}

pub fn get_tag_by_id(
    conn: &Connection,
    tag_id: i64,
    date: Option<&str>,
) -> Result<Option<TagRecord>> {
    let all = list_tags(conn, date, None, true)?;
    Ok(all.into_iter().find(|t| t.id == tag_id))
}

/// Resolve a CLI tag reference like `deal:acme-corp` or a numeric ID.
pub fn resolve_tag_spec(conn: &Connection, spec: &str) -> Result<TagRecord> {
    let trimmed = spec.trim();
    if let Ok(id) = trimmed.parse::<i64>() {
        return get_tag_by_id(conn, id, None)?
            .ok_or_else(|| CoreError::Message(format!("Tag id {id} not found")));
    }
    let Some((raw_ns, raw_slug)) = trimmed.split_once(':') else {
        return Err(CoreError::Message(format!(
            "Invalid tag specifier '{spec}': expected '<namespace>:<slug>' or numeric id"
        )));
    };
    let ns = validate_namespace(raw_ns)?;
    let slug = normalize_slug(raw_slug)?;
    let id: Option<i64> = conn
        .query_row(
            "SELECT id FROM tags WHERE namespace = ?1 AND slug = ?2",
            params![ns, slug],
            |r| r.get(0),
        )
        .optional()?;
    let id = id.ok_or_else(|| CoreError::Message(format!("Tag '{ns}:{slug}' not found")))?;
    get_tag_by_id(conn, id, None)?
        .ok_or_else(|| CoreError::Message(format!("Tag '{ns}:{slug}' not found")))
}

pub fn set_tag_pinned(conn: &Connection, tag_id: i64, pinned: bool) -> Result<TagRecord> {
    let updated = conn.execute(
        "UPDATE tags SET pinned = ?1, updated_at = ?2 WHERE id = ?3",
        params![if pinned { 1 } else { 0 }, now_utc(), tag_id],
    )?;
    if updated == 0 {
        return Err(CoreError::Message(format!("Tag id {tag_id} not found")));
    }
    get_tag_by_id(conn, tag_id, None)?
        .ok_or_else(|| CoreError::Message(format!("Tag id {tag_id} not found")))
}

pub fn set_tag_archived(conn: &Connection, tag_id: i64, archived: bool) -> Result<TagRecord> {
    let updated = conn.execute(
        "UPDATE tags SET archived = ?1, updated_at = ?2 WHERE id = ?3",
        params![if archived { 1 } else { 0 }, now_utc(), tag_id],
    )?;
    if updated == 0 {
        return Err(CoreError::Message(format!("Tag id {tag_id} not found")));
    }
    get_tag_by_id(conn, tag_id, None)?
        .ok_or_else(|| CoreError::Message(format!("Tag id {tag_id} not found")))
}

/// Update a tag's display label and/or color (user-initiated management).
pub fn update_tag(
    conn: &Connection,
    tag_id: i64,
    label: Option<&str>,
    color: Option<Option<&str>>,
) -> Result<TagRecord> {
    let cur = get_tag_by_id(conn, tag_id, None)?
        .ok_or_else(|| CoreError::Message(format!("Tag id {tag_id} not found")))?;
    let next_label = match label {
        Some(l) if !l.trim().is_empty() => l.trim().to_string(),
        _ => cur.label,
    };
    let next_color: Option<String> = match color {
        Some(Some(c)) if !c.trim().is_empty() => Some(c.trim().to_string()),
        Some(_) => None,
        None => cur.color,
    };
    conn.execute(
        "UPDATE tags SET label = ?1, color = ?2, updated_at = ?3 WHERE id = ?4",
        params![next_label, next_color, now_utc(), tag_id],
    )?;
    get_tag_by_id(conn, tag_id, None)?
        .ok_or_else(|| CoreError::Message(format!("Tag id {tag_id} not found")))
}

/// Permanently delete a tag (cascades `entity_tags` and nulls `tracked_topics.tag_id`).
pub fn delete_tag(conn: &Connection, tag_id: i64) -> Result<()> {
    let deleted = conn.execute("DELETE FROM tags WHERE id = ?1", params![tag_id])?;
    if deleted == 0 {
        return Err(CoreError::Message(format!("Tag id {tag_id} not found")));
    }
    Ok(())
}

// ── Saved Filter Presets ─────────────────────────────────────────────────────

pub fn list_filter_presets(conn: &Connection) -> Result<Vec<FilterPresetRecord>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, tag_ids_json, sort_order, created_at
         FROM filter_presets
         ORDER BY sort_order ASC, name ASC",
    )?;
    let rows = stmt
        .query_map([], |r| {
            let raw: String = r.get(2)?;
            let tag_ids: Vec<i64> = serde_json::from_str(&raw).unwrap_or_default();
            Ok(FilterPresetRecord {
                id: r.get(0)?,
                name: r.get(1)?,
                tag_ids,
                sort_order: r.get(3)?,
                created_at: r.get(4)?,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

pub fn save_filter_preset(
    conn: &Connection,
    name: &str,
    tag_ids: &[i64],
) -> Result<FilterPresetRecord> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err(CoreError::Message("Filter preset name cannot be empty".into()));
    }
    let mut deduped: Vec<i64> = Vec::new();
    for &id in tag_ids {
        if !deduped.contains(&id) {
            deduped.push(id);
        }
    }
    if deduped.is_empty() {
        return Err(CoreError::Message(
            "Select at least one tag before saving a preset".into(),
        ));
    }
    let json = serde_json::to_string(&deduped)?;
    let now = now_utc();
    let next_order: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(sort_order), -1) + 1 FROM filter_presets",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);

    conn.execute(
        "INSERT INTO filter_presets (name, tag_ids_json, sort_order, created_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(name) DO UPDATE SET tag_ids_json = excluded.tag_ids_json",
        params![clean_name, json, next_order, now],
    )?;

    conn.query_row(
        "SELECT id, name, tag_ids_json, sort_order, created_at
         FROM filter_presets WHERE name = ?1",
        params![clean_name],
        |r| {
            let raw: String = r.get(2)?;
            let ids: Vec<i64> = serde_json::from_str(&raw).unwrap_or_default();
            Ok(FilterPresetRecord {
                id: r.get(0)?,
                name: r.get(1)?,
                tag_ids: ids,
                sort_order: r.get(3)?,
                created_at: r.get(4)?,
            })
        },
    )
    .map_err(Into::into)
}

pub fn delete_filter_preset(conn: &Connection, id: i64) -> Result<()> {
    let deleted = conn.execute("DELETE FROM filter_presets WHERE id = ?1", params![id])?;
    if deleted == 0 {
        return Err(CoreError::Message(format!("Filter preset id {id} not found")));
    }
    Ok(())
}

/// Suggest existing active `deal:` / `topic:` tags when an agent passes an unknown or wrong-namespace tag.
fn suggest_tag_alternatives(conn: &Connection, requested_ns: &str, slug: &str) -> String {
    // 1. Exact slug match in another namespace (e.g. caller passed topic:meticulous when deal:meticulous exists)
    let mut exact_other: Vec<String> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT namespace || ':' || slug FROM tags
         WHERE slug = ?1 AND namespace != ?2 AND archived = 0
         ORDER BY CASE namespace WHEN 'deal' THEN 0 WHEN 'topic' THEN 1 ELSE 2 END",
    ) {
        if let Ok(rows) = stmt.query_map(params![slug, requested_ns], |r| r.get::<_, String>(0)) {
            exact_other = rows.filter_map(|r| r.ok()).collect();
        }
    }
    if !exact_other.is_empty() {
        return format!(
            "Did you mean {}? Retry using the existing configured tag instead of '{}:{}'.",
            exact_other.join(" or "),
            requested_ns,
            slug
        );
    }

    // 2. Partial slug matches across active deal/topic tags
    let like_pat = format!("%{slug}%");
    let mut partial: Vec<String> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT namespace || ':' || slug FROM tags
         WHERE archived = 0 AND namespace IN ('deal', 'topic')
           AND (slug LIKE ?1 OR LOWER(label) LIKE ?1)
         ORDER BY namespace ASC, slug ASC
         LIMIT 6",
    ) {
        if let Ok(rows) = stmt.query_map(params![like_pat], |r| r.get::<_, String>(0)) {
            partial = rows.filter_map(|r| r.ok()).collect();
        }
    }
    if !partial.is_empty() {
        return format!(
            "Closest configured tags: {}. Call list_tags() to see all valid deal/topic tags and retry.",
            partial.join(", ")
        );
    }

    // 3. Fallback: list up to 10 configured deal/topic tags
    let mut sample: Vec<String> = Vec::new();
    if let Ok(mut stmt) = conn.prepare(
        "SELECT namespace || ':' || slug FROM tags
         WHERE archived = 0 AND namespace IN ('deal', 'topic')
         ORDER BY namespace ASC, slug ASC
         LIMIT 10",
    ) {
        if let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(0)) {
            sample = rows.filter_map(|r| r.ok()).collect();
        }
    }
    if sample.is_empty() {
        "No configured deal/topic tags exist yet. Call list_tags() or create a tag via upsert_tag() / Dashboard Setup first.".to_string()
    } else {
        format!(
            "Configured deal/topic tags include: {}. Call list_tags() to inspect all valid tags, or use person:/category:/custom: for ad-hoc labels.",
            sample.join(", ")
        )
    }
}

/// Centralized tag attachment helper used by all entity writers (Calendar, Actions, Questions, Email, Slack, Intel).
///
/// Strict Guardrails:
/// 1. Configured namespaces (`deal:` and `topic:`) MUST already exist as active tags (never silently
///    auto-created or silently moved across namespaces). On a mismatch, returns an actionable warning/error
///    naming the valid alternative (e.g. `deal:meticulous`) so the agent retries with the right tag.
/// 2. Archived (user-hidden) tags return a clear warning so the agent omits them instead of resurrecting them.
/// 3. Open ad-hoc namespaces (`person:`, `category:`, `custom:`) auto-create on demand when not archived.
pub fn attach_tag_specs(
    conn: &Connection,
    entity_type: &str,
    entity_id: i64,
    specs: &[String],
) -> Result<Vec<String>> {
    let mut labels = Vec::new();
    for spec in specs {
        let trimmed = spec.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (ns, slug) = if let Some((raw_ns, raw_slug)) = trimmed.split_once(':') {
            (validate_namespace(raw_ns)?, normalize_slug(raw_slug)?)
        } else {
            // Bare ad-hoc tag (e.g. "mcp", "bits-ai"): reuse an existing active configured
            // deal:/topic: slug if present, otherwise map cleanly to custom:<slug>.
            let slug = normalize_slug(trimmed)?;
            let matched_ns: Option<String> = conn
                .query_row(
                    "SELECT namespace FROM tags
                     WHERE slug = ?1 AND archived = 0 AND namespace IN ('deal', 'topic')
                     ORDER BY CASE namespace WHEN 'deal' THEN 0 ELSE 1 END
                     LIMIT 1",
                    params![slug],
                    |r| r.get(0),
                )
                .optional()?;
            (matched_ns.unwrap_or_else(|| "custom".to_string()), slug)
        };

        // Check existing row (including archived)
        let existing: Option<(i64, String, i64)> = conn
            .query_row(
                "SELECT id, label, archived FROM tags WHERE namespace = ?1 AND slug = ?2",
                params![ns, slug],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        let (tag_id, tag_label) = match existing {
            Some((_id, _lbl, archived)) if archived != 0 => {
                return Err(CoreError::Message(format!(
                    "Tag warning: '{ns}:{slug}' is hidden/archived by the user. Omit '{ns}:{slug}' and retry."
                )));
            }
            Some((id, lbl, _)) => (id, lbl),
            None => {
                if ns == "deal" || ns == "topic" {
                    let hint = suggest_tag_alternatives(conn, &ns, &slug);
                    return Err(CoreError::Message(format!(
                        "Tag warning: '{ns}:{slug}' is not a configured tag. {hint}"
                    )));
                }
                let derived_label = slug
                    .split(['-', '_'])
                    .filter(|p| !p.is_empty())
                    .map(|w| {
                        let mut c = w.chars();
                        match c.next() {
                            None => String::new(),
                            Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let created = upsert_tag(
                    conn,
                    &UpsertTagInput {
                        namespace: ns.clone(),
                        slug: slug.clone(),
                        label: if derived_label.is_empty() {
                            slug.clone()
                        } else {
                            derived_label
                        },
                        color: None,
                        metadata_json: None,
                        pinned: None,
                    },
                )?;
                (created.id, created.label)
            }
        };

        conn.execute(
            "INSERT OR IGNORE INTO entity_tags (entity_type, entity_id, tag_id) VALUES (?1, ?2, ?3)",
            params![entity_type, entity_id, tag_id],
        )?;
        labels.push(format!("{ns}:{slug} {tag_label}"));
    }
    Ok(labels)
}

/// List tags with per-day item counts (for `date`, or latest briefing day if omitted) and total counts.
pub fn list_tags(
    conn: &Connection,
    date: Option<&str>,
    namespace: Option<&str>,
    include_archived: bool,
) -> Result<Vec<TagRecord>> {
    let ns_filter = match namespace {
        Some(n) if !n.trim().is_empty() => Some(validate_namespace(n)?),
        _ => None,
    };

    let effective_date: Option<String> = match date {
        Some(d) if !d.trim().is_empty() => Some(d.trim().to_string()),
        _ => conn
            .query_row("SELECT MAX(date) FROM briefing_days", [], |r| r.get(0))
            .optional()?
            .flatten(),
    };

    let date_param = effective_date.unwrap_or_else(|| "0000-00-00".to_string());
    let sql = format!(
        "WITH day_entities(entity_type, entity_id) AS (
            SELECT 'calendar_event', id FROM calendar_events WHERE date = ?1
            UNION ALL
            SELECT 'email_item', id FROM email_items WHERE date = ?1
            UNION ALL
            SELECT 'slack_channel', id FROM slack_channels WHERE date = ?1
            UNION ALL
            SELECT 'slack_message', m.id FROM slack_messages m
                JOIN slack_channels c ON c.id = m.channel_id
                WHERE c.date = ?1 AND m.resolved_at IS NULL
            UNION ALL
            SELECT 'slack_dm', id FROM slack_dms WHERE date = ?1 AND resolved_at IS NULL
            UNION ALL
            SELECT 'intel_item', id FROM intel_items WHERE date = ?1
            UNION ALL
            SELECT 'action_item', id FROM action_items WHERE status = 'open' AND first_seen_date <= ?1
            UNION ALL
            SELECT 'question', id FROM questions WHERE status = 'pending' AND asked_date <= ?1
        ),
        day_counts AS (
            SELECT et.tag_id, COUNT(*) AS cnt
            FROM entity_tags et
            JOIN day_entities de ON de.entity_type = et.entity_type AND de.entity_id = et.entity_id
            GROUP BY et.tag_id
        ),
        total_counts AS (
            SELECT tag_id, COUNT(*) AS cnt
            FROM entity_tags
            GROUP BY tag_id
        )
        SELECT
            t.id,
            t.namespace,
            t.slug,
            t.label,
            t.color,
            t.metadata_json,
            t.pinned,
            t.archived,
            COALESCE(dc.cnt, 0) AS day_item_count,
            COALESCE(tc.cnt, 0) AS total_item_count
        FROM tags t
        LEFT JOIN day_counts dc ON dc.tag_id = t.id
        LEFT JOIN total_counts tc ON tc.tag_id = t.id
        WHERE (?2 = 1 OR t.archived = 0)
          AND (?3 IS NULL OR t.namespace = ?3)
        ORDER BY
            {ns_order},
            t.pinned DESC,
            day_item_count DESC,
            t.label ASC",
        ns_order = namespace_sort_case()
    );

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(
            params![date_param, if include_archived { 1 } else { 0 }, ns_filter],
            |r| {
                Ok(TagRecord {
                    id: r.get(0)?,
                    namespace: r.get(1)?,
                    slug: r.get(2)?,
                    label: r.get(3)?,
                    color: r.get(4)?,
                    metadata_json: r.get(5)?,
                    pinned: r.get::<_, i64>(6)? != 0,
                    archived: r.get::<_, i64>(7)? != 0,
                    day_item_count: r.get(8)?,
                    total_item_count: r.get(9)?,
                })
            },
        )?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    Ok(rows)
}

/// Group selected tag IDs by their namespace for OR-within-namespace / AND-across-namespace SQL filtering.
pub fn group_tag_ids_by_namespace(
    conn: &Connection,
    tag_ids: &[i64],
) -> Result<Vec<(String, Vec<i64>)>> {
    if tag_ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders: Vec<String> = (1..=tag_ids.len()).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "SELECT id, namespace FROM tags WHERE id IN ({}) ORDER BY namespace ASC, id ASC",
        placeholders.join(",")
    );
    let mut stmt = conn.prepare(&sql)?;
    let params_vec: Vec<&dyn rusqlite::ToSql> =
        tag_ids.iter().map(|id| id as &dyn rusqlite::ToSql).collect();
    let mut by_ns: HashMap<String, Vec<i64>> = HashMap::new();
    let rows = stmt.query_map(params_vec.as_slice(), |r| {
        Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
    })?;
    for row in rows {
        let (id, ns) = row?;
        by_ns.entry(ns).or_default().push(id);
    }

    let mut groups: Vec<(String, Vec<i64>)> = by_ns.into_iter().collect();
    groups.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(groups)
}

/// Batch-load compact `TagBadge` lists for a set of entity IDs (single query, zero N+1).
pub fn fetch_tags_for_entities(
    conn: &Connection,
    entity_type: &str,
    entity_ids: &[i64],
) -> Result<HashMap<i64, Vec<TagBadge>>> {
    let mut map: HashMap<i64, Vec<TagBadge>> = HashMap::new();
    if entity_ids.is_empty() {
        return Ok(map);
    }

    let placeholders: Vec<String> = (2..=entity_ids.len() + 1).map(|i| format!("?{i}")).collect();
    let sql = format!(
        "SELECT et.entity_id, t.id, t.namespace, t.slug, t.label, t.color, t.pinned
         FROM entity_tags et
         JOIN tags t ON t.id = et.tag_id
         WHERE et.entity_type = ?1
           AND t.archived = 0
           AND et.entity_id IN ({})
         ORDER BY {ns_order}, t.pinned DESC, t.label ASC",
        placeholders.join(","),
        ns_order = namespace_sort_case()
    );

    let mut params_vec: Vec<&dyn rusqlite::ToSql> = Vec::with_capacity(entity_ids.len() + 1);
    params_vec.push(&entity_type);
    for id in entity_ids {
        params_vec.push(id);
    }

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params_vec.as_slice(), |r| {
        Ok((
            r.get::<_, i64>(0)?,
            TagBadge {
                id: r.get(1)?,
                namespace: r.get(2)?,
                slug: r.get(3)?,
                label: r.get(4)?,
                color: r.get(5)?,
                pinned: r.get::<_, i64>(6)? != 0,
            },
        ))
    })?;

    for row in rows {
        let (entity_id, badge) = row?;
        map.entry(entity_id).or_default().push(badge);
    }

    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};

    #[test]
    fn validates_namespace_and_normalizes_slug() {
        assert_eq!(validate_namespace("DEAL").unwrap(), "deal");
        assert!(validate_namespace("invalid").is_err());
        assert_eq!(normalize_slug("  Acme_Corp HQ! ").unwrap(), "acme-corp-hq");
        assert!(normalize_slug("---").is_err());
    }

    #[test]
    fn upsert_tag_preserves_user_pinned_and_color_when_unspecified() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        let created = upsert_tag(
            &conn,
            &UpsertTagInput {
                namespace: "deal".into(),
                slug: "acme".into(),
                label: "Acme Corp".into(),
                color: Some("#8aadf4".into()),
                metadata_json: Some(r#"{"stage":"Pilot"}"#.into()),
                pinned: Some(true),
            },
        )
        .unwrap();
        assert!(created.pinned);
        assert_eq!(created.color.as_deref(), Some("#8aadf4"));

        // Routine MCP upsert without pinned/color must NOT overwrite user state
        let updated = upsert_tag(
            &conn,
            &UpsertTagInput {
                namespace: "deal".into(),
                slug: "acme".into(),
                label: "Acme Corporation".into(),
                color: None,
                metadata_json: None,
                pinned: None,
            },
        )
        .unwrap();
        assert_eq!(updated.id, created.id);
        assert_eq!(updated.label, "Acme Corporation");
        assert!(updated.pinned);
        assert_eq!(updated.color.as_deref(), Some("#8aadf4"));
        assert_eq!(updated.metadata_json, r#"{"stage":"Pilot"}"#);
    }

    #[test]
    fn guard_blocks_duplicate_topic_for_existing_deal_and_resolves_attach_silently() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        let deal = upsert_tag(
            &conn,
            &UpsertTagInput {
                namespace: "deal".into(),
                slug: "meticulous".into(),
                label: "Meticulous".into(),
                color: None,
                metadata_json: None,
                pinned: None,
            },
        )
        .unwrap();

        // Direct upsert_tag("topic", "meticulous") must be refused
        assert!(upsert_tag(
            &conn,
            &UpsertTagInput {
                namespace: "topic".into(),
                slug: "meticulous".into(),
                label: "Meticulous".into(),
                color: None,
                metadata_json: None,
                pinned: None,
            },
        )
        .is_err());

        // attach_tag_specs with unconfigured "topic:meticulous" MUST return an actionable warning
        // pointing at "deal:meticulous" rather than silently moving or creating a duplicate!
        let err = attach_tag_specs(&conn, "action_item", 99, &["topic:meticulous".into()])
            .unwrap_err()
            .to_string();
        assert!(err.contains("Did you mean deal:meticulous"));

        // Valid configured tag succeeds cleanly
        let attached = attach_tag_specs(&conn, "action_item", 99, &["deal:meticulous".into()]).unwrap();
        assert_eq!(attached.len(), 1);
        let topic_count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM tags WHERE namespace = 'topic' AND slug = 'meticulous'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(topic_count, 0);

        // Open ad-hoc namespace (person:) still auto-creates cleanly
        let adhoc = attach_tag_specs(&conn, "action_item", 99, &["person:elena-rostova".into()]).unwrap();
        assert_eq!(adhoc.len(), 1);

        // Archived tag returns clear warning instead of resurrecting
        set_tag_archived(&conn, deal.id, true).unwrap();
        let archived_err = attach_tag_specs(&conn, "action_item", 100, &["deal:meticulous".into()])
            .unwrap_err()
            .to_string();
        assert!(archived_err.contains("hidden/archived"));

        // Filter presets CRUD
        let preset = save_filter_preset(&conn, "CorpDev Deals", &[deal.id, deal.id]).unwrap();
        assert_eq!(preset.tag_ids, vec![deal.id]);
        assert_eq!(list_filter_presets(&conn).unwrap().len(), 1);
        delete_filter_preset(&conn, preset.id).unwrap();
        assert!(list_filter_presets(&conn).unwrap().is_empty());
    }
}
