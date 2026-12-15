use crate::maintenance::parse_cutoff_date;
use crate::models::{ActionItemPreview, QuestionPreview};
use crate::search::upsert_fts_entry;
use crate::tags::{attach_tag_specs, fetch_tags_for_entities};
use crate::time::{now_utc, today_utc_date, validate_date};
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const VALID_URGENCY: &[&str] = &["low", "normal", "high", "critical"];
const VALID_ACTION_STATUS: &[&str] = &["open", "done", "dismissed"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertActionItemInput {
    #[serde(default)]
    pub id: Option<i64>,
    pub external_key: Option<String>,
    #[serde(default)]
    pub title: String,
    pub details: Option<String>,
    pub source: Option<String>,
    #[serde(default, alias = "source_link", alias = "url", alias = "link_url")]
    pub source_url: Option<String>,
    #[serde(default)]
    pub source_label: Option<String>,
    pub urgency: Option<String>,
    pub due_date: Option<String>,
    pub event_id: Option<i64>,
    pub first_seen_date: Option<String>,
    pub tags: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateManualActionInput {
    pub title: String,
    pub details: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default, alias = "source_link", alias = "url", alias = "link_url")]
    pub source_url: Option<String>,
    #[serde(default)]
    pub source_label: Option<String>,
    pub urgency: Option<String>,
    pub due_date: Option<String>,
    pub event_id: Option<i64>,
    pub first_seen_date: Option<String>,
    pub tag_ids: Option<Vec<i64>>,
}

fn extract_first_url(text: Option<&str>) -> Option<String> {
    let raw = text?;
    for token in raw.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | ',' | '.' | ';'));
        if cleaned.starts_with("https://")
            || cleaned.starts_with("http://")
            || cleaned.starts_with("obsidian://")
            || cleaned.starts_with("slack://")
        {
            return Some(cleaned.to_string());
        }
    }
    None
}

fn clean_opt_str(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpsertQuestionInput {
    pub external_key: Option<String>,
    pub title: String,
    pub context: Option<String>,
    pub asked_date: Option<String>,
    pub tags: Option<Vec<String>>,
}

fn row_to_action(r: &rusqlite::Row<'_>) -> rusqlite::Result<ActionItemPreview> {
    Ok(ActionItemPreview {
        id: r.get(0)?,
        external_key: r.get(13)?,
        title: r.get(1)?,
        details: r.get(2)?,
        source: r.get(3)?,
        source_url: r.get(11)?,
        source_label: r.get(12)?,
        urgency: r.get(4)?,
        status: r.get(5)?,
        due_date: r.get(6)?,
        completed_at: r.get(7)?,
        event_id: r.get(8)?,
        things_dedup_key: r.get(9)?,
        first_seen_date: r.get(10)?,
        tags: Vec::new(),
    })
}

fn row_to_question(r: &rusqlite::Row<'_>) -> rusqlite::Result<QuestionPreview> {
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
}

pub fn get_action_by_id(conn: &Connection, action_id: i64) -> Result<Option<ActionItemPreview>> {
    let item = conn
        .query_row(
            "SELECT id, title, details, source, urgency, status, due_date, completed_at, event_id, things_dedup_key, first_seen_date, source_url, source_label, external_key
             FROM action_items WHERE id = ?1",
            params![action_id],
            row_to_action,
        )
        .optional()?;
    let Some(mut item) = item else {
        return Ok(None);
    };
    if let Some(t) = fetch_tags_for_entities(conn, "action_item", &[action_id])?.remove(&action_id)
    {
        item.tags = t;
    }
    Ok(Some(item))
}

pub fn get_question_by_id(conn: &Connection, question_id: i64) -> Result<Option<QuestionPreview>> {
    let item = conn
        .query_row(
            "SELECT id, external_key, title, context, status, answer, asked_date, answered_at, processed_at
             FROM questions WHERE id = ?1",
            params![question_id],
            row_to_question,
        )
        .optional()?;
    let Some(mut item) = item else {
        return Ok(None);
    };
    if let Some(t) = fetch_tags_for_entities(conn, "question", &[question_id])?.remove(&question_id)
    {
        item.tags = t;
    }
    Ok(Some(item))
}

/// Upsert a durable action item. Preserves user-owned `status`, `completed_at`, and `things_dedup_key`.
pub fn upsert_action_item(
    conn: &Connection,
    input: &UpsertActionItemInput,
) -> Result<ActionItemPreview> {
    let title = input.title.trim();
    if title.is_empty() && input.id.is_none() {
        return Err(CoreError::Message("Action item title cannot be empty".into()));
    }
    let explicit_urgency = match input.urgency.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => {
            let u = raw.to_lowercase();
            if !VALID_URGENCY.contains(&u.as_str()) {
                return Err(CoreError::Message(format!(
                    "Invalid urgency '{u}': expected one of {}",
                    VALID_URGENCY.join(", ")
                )));
            }
            Some(u)
        }
        None => None,
    };
    let urgency = explicit_urgency.clone().unwrap_or_else(|| "normal".to_string());
    let due_date = match &input.due_date {
        Some(d) if !d.trim().is_empty() => Some(validate_date(d)?),
        _ => None,
    };
    let first_seen = match &input.first_seen_date {
        Some(d) if !d.trim().is_empty() => validate_date(d)?,
        _ => today_utc_date(),
    };
    let explicit_source = clean_opt_str(input.source.as_deref());
    let source = explicit_source.clone().unwrap_or_else(|| "briefing".to_string());
    let ext_key = input
        .external_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let source_url = clean_opt_str(input.source_url.as_deref())
        .or_else(|| extract_first_url(input.details.as_deref()));
    let source_label = clean_opt_str(input.source_label.as_deref());
    let now = now_utc();

    let tx = conn.unchecked_transaction()?;
    let id: i64 = if let Some(target_id) = input.id {
        let updated = tx.execute(
            "UPDATE action_items SET
                external_key = COALESCE(?1, external_key),
                title = CASE WHEN ?2 = '' THEN title ELSE ?2 END,
                details = COALESCE(?3, details),
                source = COALESCE(?4, source),
                source_url = COALESCE(?5, source_url),
                source_label = COALESCE(?6, source_label),
                urgency = COALESCE(?7, urgency),
                due_date = COALESCE(?8, due_date),
                event_id = COALESCE(?9, event_id),
                updated_at = ?10
             WHERE id = ?11",
            params![
                ext_key,
                title,
                input.details,
                explicit_source,
                source_url,
                source_label,
                explicit_urgency,
                due_date,
                input.event_id,
                now,
                target_id
            ],
        )?;
        if updated == 0 {
            return Err(CoreError::Message(format!(
                "Action item id={target_id} not found"
            )));
        }
        target_id
    } else if let Some(key) = ext_key {
        tx.execute(
            "INSERT INTO action_items (
                external_key, title, details, source, source_url, source_label, urgency, status, due_date, event_id, first_seen_date, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'open', ?8, ?9, ?10, ?11)
             ON CONFLICT(external_key) DO UPDATE SET
                title = excluded.title,
                details = COALESCE(excluded.details, action_items.details),
                source = excluded.source,
                source_url = COALESCE(excluded.source_url, action_items.source_url),
                source_label = COALESCE(excluded.source_label, action_items.source_label),
                urgency = excluded.urgency,
                due_date = COALESCE(excluded.due_date, action_items.due_date),
                event_id = COALESCE(excluded.event_id, action_items.event_id),
                updated_at = excluded.updated_at",
            params![
                key,
                title,
                input.details,
                source,
                source_url,
                source_label,
                urgency,
                due_date,
                input.event_id,
                first_seen,
                now
            ],
        )?;
        tx.query_row(
            "SELECT id FROM action_items WHERE external_key = ?1",
            params![key],
            |r| r.get(0),
        )?
    } else {
        tx.execute(
            "INSERT INTO action_items (
                title, details, source, source_url, source_label, urgency, status, due_date, event_id, first_seen_date, updated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'open', ?7, ?8, ?9, ?10)",
            params![
                title,
                input.details,
                source,
                source_url,
                source_label,
                urgency,
                due_date,
                input.event_id,
                first_seen,
                now
            ],
        )?;
        tx.last_insert_rowid()
    };

    if let Some(ref specs) = input.tags {
        attach_tag_specs(&tx, "action_item", id, specs)?;
    }

    let (fts_date, fts_title, fts_body): (String, String, String) = tx.query_row(
        "SELECT first_seen_date, title, COALESCE(details, '') FROM action_items WHERE id = ?1",
        params![id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    tx.execute(
        "DELETE FROM search_fts WHERE entity_type = 'action_item' AND entity_id = ?1",
        params![id],
    )?;
    tx.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         VALUES ('action_item', ?1, ?2, ?3, ?4, '')",
        params![id, fts_date, fts_title, fts_body],
    )?;

    tx.commit()?;

    get_action_by_id(conn, id)?.ok_or_else(|| CoreError::Message("Upserted action missing".into()))
}

/// Create a manual ad-hoc action item directly from the Yarvis UI (Actions rail or Event Inspector).
pub fn create_manual_action(
    conn: &Connection,
    input: &CreateManualActionInput,
) -> Result<ActionItemPreview> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(CoreError::Message("Action title cannot be empty".into()));
    }
    let urgency = input
        .urgency
        .as_deref()
        .unwrap_or("normal")
        .trim()
        .to_lowercase();
    if !VALID_URGENCY.contains(&urgency.as_str()) {
        return Err(CoreError::Message(format!(
            "Invalid urgency '{urgency}': expected one of {}",
            VALID_URGENCY.join(", ")
        )));
    }
    let due_date = match &input.due_date {
        Some(d) if !d.trim().is_empty() => Some(validate_date(d)?),
        _ => None,
    };
    let first_seen = match &input.first_seen_date {
        Some(d) if !d.trim().is_empty() => validate_date(d)?,
        _ => today_utc_date(),
    };
    let source = clean_opt_str(input.source.as_deref()).unwrap_or_else(|| "manual".to_string());
    let source_url = clean_opt_str(input.source_url.as_deref())
        .or_else(|| extract_first_url(input.details.as_deref()));
    let source_label = clean_opt_str(input.source_label.as_deref());
    let now = now_utc();

    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO action_items (
            title, details, source, source_url, source_label, urgency, status, due_date, event_id, first_seen_date, updated_at
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'open', ?7, ?8, ?9, ?10)",
        params![
            title,
            input.details.as_deref().map(str::trim).filter(|s| !s.is_empty()),
            source,
            source_url,
            source_label,
            urgency,
            due_date,
            input.event_id,
            first_seen,
            now
        ],
    )?;
    let id = tx.last_insert_rowid();

    if let Some(ref tag_ids) = input.tag_ids {
        for &tid in tag_ids {
            tx.execute(
                "INSERT OR IGNORE INTO entity_tags (entity_type, entity_id, tag_id) VALUES ('action_item', ?1, ?2)",
                params![id, tid],
            )?;
        }
    }

    tx.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         VALUES ('action_item', ?1, ?2, ?3, ?4, 'manual')",
        params![id, first_seen, title, input.details.as_deref().unwrap_or("")],
    )?;

    tx.commit()?;
    get_action_by_id(conn, id)?.ok_or_else(|| CoreError::Message("Created action missing".into()))
}

pub fn list_open_actions(conn: &Connection) -> Result<Vec<ActionItemPreview>> {
    let mut stmt = conn.prepare(
        "SELECT id, title, details, source, urgency, status, due_date, completed_at, event_id, things_dedup_key, first_seen_date, source_url, source_label, external_key
         FROM action_items
         WHERE status = 'open'
         ORDER BY
            CASE urgency WHEN 'critical' THEN 0 WHEN 'high' THEN 1 WHEN 'normal' THEN 2 ELSE 3 END,
            COALESCE(due_date, '9999-12-31') ASC,
            id ASC",
    )?;
    let mut items = stmt
        .query_map([], row_to_action)?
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

/// Toggle an action item's status (`open` | `done` | `dismissed`).
pub fn set_action_status(
    conn: &Connection,
    action_id: i64,
    status: &str,
) -> Result<ActionItemPreview> {
    let status_norm = status.trim().to_lowercase();
    if !VALID_ACTION_STATUS.contains(&status_norm.as_str()) {
        return Err(CoreError::Message(format!(
            "Invalid action status '{status}': expected one of {}",
            VALID_ACTION_STATUS.join(", ")
        )));
    }
    let now = now_utc();
    let completed_at: Option<&str> = if status_norm == "done" {
        Some(&now)
    } else {
        None
    };

    let updated = conn.execute(
        "UPDATE action_items SET status = ?1, completed_at = ?2, updated_at = ?3 WHERE id = ?4",
        params![status_norm, completed_at, now, action_id],
    )?;
    if updated == 0 {
        return Err(CoreError::Message(format!(
            "Action item id {action_id} not found"
        )));
    }

    get_action_by_id(conn, action_id)?
        .ok_or_else(|| CoreError::Message(format!("Action item id {action_id} not found")))
}

/// Persist the Things dedup key on an action item after sending it to Things.
pub fn set_action_things_key(
    conn: &Connection,
    action_id: i64,
    dedup_key: &str,
) -> Result<ActionItemPreview> {
    let key = dedup_key.trim();
    if key.is_empty() {
        return Err(CoreError::Message("things_dedup_key cannot be empty".into()));
    }
    let updated = conn.execute(
        "UPDATE action_items SET things_dedup_key = ?1, updated_at = ?2 WHERE id = ?3",
        params![key, now_utc(), action_id],
    )?;
    if updated == 0 {
        return Err(CoreError::Message(format!(
            "Action item id {action_id} not found"
        )));
    }
    get_action_by_id(conn, action_id)?
        .ok_or_else(|| CoreError::Message(format!("Action item id {action_id} not found")))
}

/// Upsert a durable question. Preserves user-owned `status`, `answer`, `answered_at`, and `processed_at`.
pub fn upsert_question(
    conn: &Connection,
    input: &UpsertQuestionInput,
) -> Result<QuestionPreview> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(CoreError::Message("Question title cannot be empty".into()));
    }
    let context = input.context.as_deref().unwrap_or("").trim();
    let asked_date = match &input.asked_date {
        Some(d) if !d.trim().is_empty() => validate_date(d)?,
        _ => today_utc_date(),
    };
    let ext_key = input
        .external_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let now = now_utc();

    let tx = conn.unchecked_transaction()?;
    let id: i64 = if let Some(key) = ext_key {
        tx.execute(
            "INSERT INTO questions (external_key, title, context, status, asked_date, updated_at)
             VALUES (?1, ?2, ?3, 'pending', ?4, ?5)
             ON CONFLICT(external_key) DO UPDATE SET
                title = excluded.title,
                context = CASE WHEN excluded.context = '' THEN questions.context ELSE excluded.context END,
                updated_at = excluded.updated_at",
            params![key, title, context, asked_date, now],
        )?;
        tx.query_row(
            "SELECT id FROM questions WHERE external_key = ?1",
            params![key],
            |r| r.get(0),
        )?
    } else {
        tx.execute(
            "INSERT INTO questions (title, context, status, asked_date, updated_at)
             VALUES (?1, ?2, 'pending', ?3, ?4)",
            params![title, context, asked_date, now],
        )?;
        tx.last_insert_rowid()
    };

    if let Some(ref specs) = input.tags {
        attach_tag_specs(&tx, "question", id, specs)?;
    }

    // Index the persisted row (preserving original asked_date, merged context, and existing answer)
    let (persisted_date, persisted_title, persisted_ctx, persisted_ans): (
        String,
        String,
        String,
        Option<String>,
    ) = tx.query_row(
        "SELECT asked_date, title, context, answer FROM questions WHERE id = ?1",
        params![id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
    )?;
    let fts_body = format!(
        "{} {}",
        persisted_ctx,
        persisted_ans.as_deref().unwrap_or("")
    );
    tx.execute(
        "DELETE FROM search_fts WHERE entity_type = 'question' AND entity_id = ?1",
        params![id],
    )?;
    tx.execute(
        "INSERT INTO search_fts (entity_type, entity_id, date, title, body, tags_text)
         VALUES ('question', ?1, ?2, ?3, ?4, '')",
        params![id, persisted_date, persisted_title, fts_body.trim()],
    )?;

    tx.commit()?;

    get_question_by_id(conn, id)?.ok_or_else(|| CoreError::Message("Upserted question missing".into()))
}

/// Save or update a user's answer to any question (pending, answered, OR processed — because
/// SQLite `questions` is the live authoritative Decisions Log, never locked out after processing!).
/// Saving empty text reverts the question to `pending`. Editing a processed answer clears
/// `processed_at` so the next briefing run knows to re-incorporate the updated answer.
pub fn answer_question(
    conn: &Connection,
    question_id: i64,
    answer: &str,
) -> Result<QuestionPreview> {
    let current = get_question_by_id(conn, question_id)?
        .ok_or_else(|| CoreError::Message(format!("Question id {question_id} not found")))?;

    let trimmed = answer.trim();
    let now = now_utc();
    if trimmed.is_empty() {
        conn.execute(
            "UPDATE questions SET status = 'pending', answer = NULL, answered_at = NULL, processed_at = NULL, updated_at = ?1 WHERE id = ?2",
            params![now, question_id],
        )?;
    } else {
        conn.execute(
            "UPDATE questions SET status = 'answered', answer = ?1, answered_at = ?2, processed_at = NULL, updated_at = ?2 WHERE id = ?3",
            params![trimmed, now, question_id],
        )?;
    }

    // Keep search_fts immediately synchronized with edited/cleared answers
    let body = format!("{} {}", current.context, trimmed);
    upsert_fts_entry(
        conn,
        "question",
        question_id,
        &current.asked_date,
        &current.title,
        body.trim(),
        "",
    )?;

    get_question_by_id(conn, question_id)?
        .ok_or_else(|| CoreError::Message(format!("Question id {question_id} not found")))
}

/// Retire a pending question without fabricating an answer (`dismissed` by user or `expired` after deadline).
/// Refuses to overwrite an already `answered` or `processed` decision.
pub fn close_question(
    conn: &Connection,
    question_id: i64,
    status: &str,
) -> Result<QuestionPreview> {
    let st = status.trim().to_lowercase();
    if st != "dismissed" && st != "expired" {
        return Err(CoreError::Message(format!(
            "Invalid close status '{st}': expected 'dismissed' or 'expired'"
        )));
    }
    let current = get_question_by_id(conn, question_id)?
        .ok_or_else(|| CoreError::Message(format!("Question id {question_id} not found")))?;
    if matches!(current.status.as_str(), "answered" | "processed") {
        return Err(CoreError::Message(format!(
            "Cannot mark an {} question as '{st}' (preserves Decisions Log)",
            current.status
        )));
    }
    let now = now_utc();
    conn.execute(
        "UPDATE questions SET status = ?1, updated_at = ?2 WHERE id = ?3",
        params![st, now, question_id],
    )?;
    get_question_by_id(conn, question_id)?
        .ok_or_else(|| CoreError::Message(format!("Question id {question_id} not found")))
}

/// List all questions (pending, answered, processed, dismissed, expired) newest first.
pub fn list_all_questions(conn: &Connection) -> Result<Vec<QuestionPreview>> {
    let mut stmt = conn.prepare(
        "SELECT id, external_key, title, context, status, answer, asked_date, answered_at, processed_at
         FROM questions
         ORDER BY
            CASE status WHEN 'answered' THEN 0 WHEN 'pending' THEN 1 WHEN 'processed' THEN 2 ELSE 3 END,
            COALESCE(answered_at, updated_at) DESC,
            id DESC",
    )?;
    let mut items = stmt
        .query_map([], row_to_question)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let ids: Vec<i64> = items.iter().map(|q| q.id).collect();
    let mut tmap = fetch_tags_for_entities(conn, "question", &ids)?;
    for item in &mut items {
        if let Some(t) = tmap.remove(&item.id) {
            item.tags = t;
        }
    }
    Ok(items)
}

/// List currently pending (unanswered, active) questions newest first for startup bootstrap.
pub fn list_pending_questions(conn: &Connection) -> Result<Vec<QuestionPreview>> {
    let mut stmt = conn.prepare(
        "SELECT id, external_key, title, context, status, answer, asked_date, answered_at, processed_at
         FROM questions
         WHERE status = 'pending'
         ORDER BY asked_date DESC, id DESC",
    )?;
    let mut items = stmt
        .query_map([], row_to_question)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let ids: Vec<i64> = items.iter().map(|q| q.id).collect();
    let mut tmap = fetch_tags_for_entities(conn, "question", &ids)?;
    for item in &mut items {
        if let Some(t) = tmap.remove(&item.id) {
            item.tags = t;
        }
    }
    Ok(items)
}

/// Permanently delete a question/answer (removes entity_tags and search_fts entry).
pub fn delete_question(conn: &Connection, question_id: i64) -> Result<()> {
    let deleted = conn.execute("DELETE FROM questions WHERE id = ?1", params![question_id])?;
    if deleted == 0 {
        return Err(CoreError::Message(format!(
            "Question id {question_id} not found"
        )));
    }
    conn.execute(
        "DELETE FROM entity_tags WHERE entity_type = 'question' AND entity_id = ?1",
        params![question_id],
    )?;
    conn.execute(
        "DELETE FROM search_fts WHERE entity_type = 'question' AND entity_id = ?1",
        params![question_id],
    )?;
    Ok(())
}

/// Purge old answered/processed (or all) questions older than `older_than` (e.g. `"30d"` or `"YYYY-MM-DD"`).
pub fn purge_old_questions(
    conn: &Connection,
    older_than: &str,
    include_pending: bool,
) -> Result<i64> {
    let cutoff = parse_cutoff_date(older_than)?;
    let where_sql = if include_pending {
        "asked_date < ?1"
    } else {
        "status IN ('answered', 'processed', 'dismissed', 'expired') AND COALESCE(SUBSTR(answered_at, 1, 10), asked_date) < ?1"
    };

    let mut stmt = conn.prepare(&format!("SELECT id FROM questions WHERE {where_sql}"))?;
    let ids: Vec<i64> = stmt
        .query_map(params![cutoff], |r| r.get(0))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    drop(stmt);

    let tx = conn.unchecked_transaction()?;
    for id in &ids {
        tx.execute("DELETE FROM questions WHERE id = ?1", params![id])?;
        tx.execute(
            "DELETE FROM entity_tags WHERE entity_type = 'question' AND entity_id = ?1",
            params![id],
        )?;
        tx.execute(
            "DELETE FROM search_fts WHERE entity_type = 'question' AND entity_id = ?1",
            params![id],
        )?;
    }
    tx.commit()?;
    Ok(ids.len() as i64)
}

/// Mark an answered question as processed by the agent harness.
pub fn mark_question_processed(conn: &Connection, question_id: i64) -> Result<QuestionPreview> {
    let current = get_question_by_id(conn, question_id)?
        .ok_or_else(|| CoreError::Message(format!("Question id {question_id} not found")))?;
    if !matches!(current.status.as_str(), "answered" | "processed") {
        return Err(CoreError::Message(format!(
            "Cannot mark a {} question as processed (must be answered first)",
            current.status
        )));
    }
    let now = now_utc();
    conn.execute(
        "UPDATE questions SET status = 'processed', processed_at = ?1, updated_at = ?1 WHERE id = ?2",
        params![now, question_id],
    )?;
    get_question_by_id(conn, question_id)?
        .ok_or_else(|| CoreError::Message(format!("Question id {question_id} not found")))
}

pub fn list_answered_questions(
    conn: &Connection,
    include_processed: bool,
) -> Result<Vec<QuestionPreview>> {
    let sql = if include_processed {
        "SELECT id, external_key, title, context, status, answer, asked_date, answered_at, processed_at
         FROM questions
         WHERE status IN ('answered', 'processed')
         ORDER BY COALESCE(answered_at, updated_at) DESC, id DESC"
    } else {
        "SELECT id, external_key, title, context, status, answer, asked_date, answered_at, processed_at
         FROM questions
         WHERE status = 'answered'
         ORDER BY COALESCE(answered_at, updated_at) DESC, id DESC"
    };
    let mut stmt = conn.prepare(sql)?;
    let mut items = stmt
        .query_map([], row_to_question)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let ids: Vec<i64> = items.iter().map(|q| q.id).collect();
    let mut tmap = fetch_tags_for_entities(conn, "question", &ids)?;
    for item in &mut items {
        if let Some(t) = tmap.remove(&item.id) {
            item.tags = t;
        }
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};

    #[test]
    fn action_upsert_preserves_user_done_state_and_things_key() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        crate::tags::upsert_tag(
            &conn,
            &crate::tags::UpsertTagInput {
                namespace: "deal".into(),
                slug: "acme-corp".into(),
                label: "Acme Corp".into(),
                color: None,
                metadata_json: None,
                pinned: None,
            },
        )
        .unwrap();

        let created = upsert_action_item(
            &conn,
            &UpsertActionItemInput {
                id: None,
                external_key: Some("act-001".into()),
                title: "Send KMS doc to Acme".into(),
                details: Some("Include rotation SLA".into()),
                source: Some("email".into()),
                source_url: Some("https://mail.google.com/mail/u/0/#all/19abc1234567890".into()),
                source_label: Some("Gmail".into()),
                urgency: Some("high".into()),
                due_date: Some("2026-12-01".into()),
                event_id: None,
                first_seen_date: Some("2026-12-01".into()),
                tags: Some(vec!["deal:acme-corp".into()]),
            },
        )
        .unwrap();
        assert_eq!(created.status, "open");
        assert_eq!(created.tags.len(), 1);
        assert_eq!(
            created.source_url.as_deref(),
            Some("https://mail.google.com/mail/u/0/#all/19abc1234567890")
        );
        assert_eq!(created.source_label.as_deref(), Some("Gmail"));

        let sent = set_action_things_key(&conn, created.id, "yarvis-v2-act-001").unwrap();
        assert_eq!(sent.things_dedup_key.as_deref(), Some("yarvis-v2-act-001"));

        let done = set_action_status(&conn, created.id, "done").unwrap();
        assert_eq!(done.status, "done");
        assert!(done.completed_at.is_some());

        // Simulated MCP rerun must NOT flip status back to open or clear things_dedup_key
        let rerun = upsert_action_item(
            &conn,
            &UpsertActionItemInput {
                id: None,
                external_key: Some("act-001".into()),
                title: "Send KMS doc to Acme (updated)".into(),
                details: None,
                source: Some("email".into()),
                source_url: None,
                source_label: None,
                urgency: Some("critical".into()),
                due_date: None,
                event_id: None,
                first_seen_date: Some("2026-12-02".into()),
                tags: None,
            },
        )
        .unwrap();
        assert_eq!(rerun.id, created.id);
        assert_eq!(rerun.status, "done");
        assert!(rerun.completed_at.is_some());
        assert_eq!(rerun.things_dedup_key.as_deref(), Some("yarvis-v2-act-001"));
        assert_eq!(
            rerun.source_url.as_deref(),
            Some("https://mail.google.com/mail/u/0/#all/19abc1234567890"),
            "rerun with None source_url must preserve existing link"
        );
        assert_eq!(rerun.external_key.as_deref(), Some("act-001"));

        // In-place update by id (without repeating title) attaches new link without creating duplicates
        let patched = upsert_action_item(
            &conn,
            &UpsertActionItemInput {
                id: Some(created.id),
                external_key: None,
                title: String::new(),
                details: None,
                source: None,
                source_url: Some("https://dd.enterprise.slack.com/archives/C01/p1234567890123456".into()),
                source_label: Some("#corpdev".into()),
                urgency: None,
                due_date: None,
                event_id: None,
                first_seen_date: None,
                tags: None,
            },
        )
        .unwrap();
        assert_eq!(patched.id, created.id);
        assert_eq!(patched.title, "Send KMS doc to Acme (updated)");
        assert_eq!(patched.status, "done");
        assert_eq!(patched.source_label.as_deref(), Some("#corpdev"));
        assert!(list_open_actions(&conn).unwrap().is_empty());
    }

    #[test]
    fn question_lifecycle_answer_revert_process_and_rerun_protection() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();
        crate::tags::upsert_tag(
            &conn,
            &crate::tags::UpsertTagInput {
                namespace: "deal".into(),
                slug: "globex".into(),
                label: "Globex".into(),
                color: None,
                metadata_json: None,
                pinned: None,
            },
        )
        .unwrap();

        let q = upsert_question(
            &conn,
            &UpsertQuestionInput {
                external_key: Some("q-001".into()),
                title: "Delegate Globex call?".into(),
                context: Some("Overlaps Acme review".into()),
                asked_date: Some("2026-12-01".into()),
                tags: Some(vec!["deal:globex".into()]),
            },
        )
        .unwrap();
        assert_eq!(q.status, "pending");

        // Answer
        let ans = answer_question(&conn, q.id, "Yes, ask Marcus to cover.").unwrap();
        assert_eq!(ans.status, "answered");
        assert_eq!(ans.answer.as_deref(), Some("Yes, ask Marcus to cover."));
        assert!(ans.answered_at.is_some());

        // Rerun upsert must preserve user's answer AND keep answer-only text indexed in search_fts
        let rerun = upsert_question(
            &conn,
            &UpsertQuestionInput {
                external_key: Some("q-001".into()),
                title: "Delegate Globex call?".into(),
                context: Some("Updated context".into()),
                asked_date: Some("2026-12-09".into()),
                tags: None,
            },
        )
        .unwrap();
        assert_eq!(rerun.status, "answered");
        assert_eq!(rerun.external_key.as_deref(), Some("q-001"));
        assert_eq!(rerun.answer.as_deref(), Some("Yes, ask Marcus to cover."));
        let fts_hits = crate::search::search_fts(&conn, "Marcus", None, 10).unwrap();
        assert!(
            fts_hits.iter().any(|h| h.entity_type == "question" && h.entity_id == q.id),
            "answer text must stay searchable in FTS after keyed rerun"
        );

        // Harness reads answered questions
        assert_eq!(list_answered_questions(&conn, false).unwrap().len(), 1);

        // Empty answer reverts to pending before processing
        let reverted = answer_question(&conn, q.id, "   ").unwrap();
        assert_eq!(reverted.status, "pending");
        assert!(reverted.answer.is_none());

        // Re-answer and mark processed
        answer_question(&conn, q.id, "Confirmed — Marcus owns it.").unwrap();
        let proc = mark_question_processed(&conn, q.id).unwrap();
        assert_eq!(proc.status, "processed");
        assert!(proc.processed_at.is_some());
        assert!(list_answered_questions(&conn, false).unwrap().is_empty());
        assert_eq!(list_answered_questions(&conn, true).unwrap().len(), 1);

        // Editing a processed question IS allowed (live source of truth!), transitions back to answered,
        // and clears processed_at so the next run records a fresh processing timestamp.
        let revised = answer_question(&conn, q.id, "Updated: Elena will cover instead.").unwrap();
        assert_eq!(revised.status, "answered");
        assert!(revised.processed_at.is_none());
        assert_eq!(
            revised.answer.as_deref(),
            Some("Updated: Elena will cover instead.")
        );
        // close_question refuses to overwrite an answered decision
        assert!(close_question(&conn, q.id, "expired").is_err());

        // Separate pending question can be retired via close_question ('expired' / 'dismissed')
        let q_stale = upsert_question(
            &conn,
            &UpsertQuestionInput {
                external_key: Some("q:v1:schedule:slot-1".into()),
                title: "Pick ScaleOps slot".into(),
                context: Some("Dec 21 vs Dec 22".into()),
                asked_date: Some("2026-12-01".into()),
                tags: None,
            },
        )
        .unwrap();
        assert_eq!(list_pending_questions(&conn).unwrap().len(), 1);
        let expired = close_question(&conn, q_stale.id, "expired").unwrap();
        assert_eq!(expired.status, "expired");
        assert!(list_pending_questions(&conn).unwrap().is_empty());
        assert!(mark_question_processed(&conn, q_stale.id).is_err());

        // Delete questions cleanly
        delete_question(&conn, q.id).unwrap();
        delete_question(&conn, q_stale.id).unwrap();
        assert!(list_all_questions(&conn).unwrap().is_empty());
    }
}
