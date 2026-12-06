use crate::time::now_utc;
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const VALID_KINDS: &[&str] = &["feature", "bug", "polish", "idea"];
pub const VALID_STATUSES: &[&str] = &["new", "approved", "in_progress", "shipped", "dismissed"];
pub const VALID_PRIORITIES: &[&str] = &["low", "normal", "high"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FeedbackItem {
    pub id: i64,
    pub kind: String,
    pub status: String,
    pub priority: String,
    pub title: String,
    pub notes: String,
    pub route: String,
    pub context_json: String,
    pub screenshot_path: Option<String>,
    pub app_version: String,
    pub resolution_note: String,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FeedbackCounts {
    pub total: i64,
    pub new_count: i64,
    pub approved_count: i64,
    pub in_progress_count: i64,
    pub shipped_count: i64,
    pub dismissed_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateFeedbackInput {
    pub kind: Option<String>,
    pub priority: Option<String>,
    pub title: String,
    pub notes: Option<String>,
    pub route: Option<String>,
    pub context_json: Option<String>,
    pub screenshot_path: Option<String>,
    pub app_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UpdateFeedbackInput {
    pub status: Option<String>,
    pub kind: Option<String>,
    pub priority: Option<String>,
    pub title: Option<String>,
    pub notes: Option<String>,
    pub resolution_note: Option<String>,
}

fn validate_in(field: &str, value: &str, allowed: &[&str]) -> Result<()> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(CoreError::Message(format!(
            "Invalid {field} '{value}'. Allowed: {}",
            allowed.join(", ")
        )))
    }
}

fn row_to_feedback(r: &rusqlite::Row<'_>) -> rusqlite::Result<FeedbackItem> {
    Ok(FeedbackItem {
        id: r.get(0)?,
        kind: r.get(1)?,
        status: r.get(2)?,
        priority: r.get(3)?,
        title: r.get(4)?,
        notes: r.get(5)?,
        route: r.get(6)?,
        context_json: r.get(7)?,
        screenshot_path: r.get(8)?,
        app_version: r.get(9)?,
        resolution_note: r.get(10)?,
        created_at: r.get(11)?,
        updated_at: r.get(12)?,
    })
}

const SELECT_COLS: &str = "id, kind, status, priority, title, notes, route, context_json, screenshot_path, app_version, resolution_note, created_at, updated_at";

pub fn create_feedback(conn: &Connection, input: &CreateFeedbackInput) -> Result<FeedbackItem> {
    let title = input.title.trim();
    if title.is_empty() {
        return Err(CoreError::Message("Feedback title cannot be empty".into()));
    }
    let kind = input
        .kind
        .as_deref()
        .unwrap_or("feature")
        .trim()
        .to_lowercase();
    validate_in("kind", &kind, VALID_KINDS)?;

    let priority = input
        .priority
        .as_deref()
        .unwrap_or("normal")
        .trim()
        .to_lowercase();
    validate_in("priority", &priority, VALID_PRIORITIES)?;

    let notes = input.notes.as_deref().unwrap_or("").trim().to_string();
    let route = input
        .route
        .as_deref()
        .unwrap_or("/")
        .trim()
        .to_string();
    let context_json = input
        .context_json
        .as_deref()
        .unwrap_or("{}")
        .trim()
        .to_string();
    let screenshot_path = input
        .screenshot_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let app_version = input
        .app_version
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();

    let now = now_utc();
    conn.execute(
        "INSERT INTO feedback_items
            (kind, status, priority, title, notes, route, context_json, screenshot_path, app_version, resolution_note, created_at, updated_at)
         VALUES (?1, 'new', ?2, ?3, ?4, ?5, ?6, ?7, ?8, '', ?9, ?9)",
        params![
            kind,
            priority,
            title,
            notes,
            route,
            context_json,
            screenshot_path,
            app_version,
            now
        ],
    )?;

    let id = conn.last_insert_rowid();
    get_feedback(conn, id)?.ok_or_else(|| CoreError::Message(format!("feedback_item {id} not found")))
}

pub fn get_feedback(conn: &Connection, id: i64) -> Result<Option<FeedbackItem>> {
    let sql = format!("SELECT {SELECT_COLS} FROM feedback_items WHERE id = ?1");
    let item = conn
        .query_row(&sql, params![id], row_to_feedback)
        .optional()?;
    Ok(item)
}

pub fn list_feedback(
    conn: &Connection,
    status: Option<&str>,
    kind: Option<&str>,
    limit: Option<i64>,
) -> Result<Vec<FeedbackItem>> {
    let status_clean = status
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(str::to_lowercase);
    if let Some(ref s) = status_clean {
        validate_in("status", s, VALID_STATUSES)?;
    }

    let kind_clean = kind
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(str::to_lowercase);
    if let Some(ref k) = kind_clean {
        validate_in("kind", k, VALID_KINDS)?;
    }

    let lim = limit.unwrap_or(200).clamp(1, 500);
    let sql = format!(
        "SELECT {SELECT_COLS}
         FROM feedback_items
         WHERE (?1 IS NULL OR status = ?1)
           AND (?2 IS NULL OR kind = ?2)
         ORDER BY
           CASE status
             WHEN 'approved' THEN 0
             WHEN 'in_progress' THEN 1
             WHEN 'new' THEN 2
             WHEN 'shipped' THEN 3
             ELSE 4
           END,
           CASE priority
             WHEN 'high' THEN 0
             WHEN 'normal' THEN 1
             ELSE 2
           END,
           created_at DESC
         LIMIT ?3"
    );

    let mut stmt = conn.prepare(&sql)?;
    let items = stmt
        .query_map(params![status_clean, kind_clean, lim], row_to_feedback)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(items)
}

pub fn update_feedback(
    conn: &Connection,
    id: i64,
    input: &UpdateFeedbackInput,
) -> Result<FeedbackItem> {
    let existing = get_feedback(conn, id)?
        .ok_or_else(|| CoreError::Message(format!("feedback_item {id} not found")))?;

    let status = match input.status.as_deref() {
        Some(s) => {
            let s = s.trim().to_lowercase();
            validate_in("status", &s, VALID_STATUSES)?;
            s
        }
        None => existing.status,
    };
    let kind = match input.kind.as_deref() {
        Some(k) => {
            let k = k.trim().to_lowercase();
            validate_in("kind", &k, VALID_KINDS)?;
            k
        }
        None => existing.kind,
    };
    let priority = match input.priority.as_deref() {
        Some(p) => {
            let p = p.trim().to_lowercase();
            validate_in("priority", &p, VALID_PRIORITIES)?;
            p
        }
        None => existing.priority,
    };
    let title = match input.title.as_deref() {
        Some(t) => {
            let t = t.trim();
            if t.is_empty() {
                return Err(CoreError::Message("Feedback title cannot be empty".into()));
            }
            t.to_string()
        }
        None => existing.title,
    };
    let notes = input
        .notes
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or(existing.notes);
    let resolution_note = input
        .resolution_note
        .as_deref()
        .map(|s| s.trim().to_string())
        .unwrap_or(existing.resolution_note);

    let now = now_utc();
    conn.execute(
        "UPDATE feedback_items
         SET status = ?1, kind = ?2, priority = ?3, title = ?4, notes = ?5, resolution_note = ?6, updated_at = ?7
         WHERE id = ?8",
        params![status, kind, priority, title, notes, resolution_note, now, id],
    )?;

    get_feedback(conn, id)?.ok_or_else(|| CoreError::Message(format!("feedback_item {id} not found")))
}

pub fn delete_feedback(conn: &Connection, id: i64, remove_screenshot_file: bool) -> Result<bool> {
    let existing = get_feedback(conn, id)?;
    let Some(item) = existing else {
        return Ok(false);
    };
    conn.execute("DELETE FROM feedback_items WHERE id = ?1", params![id])?;
    if remove_screenshot_file {
        if let Some(ref shot) = item.screenshot_path {
            let p = Path::new(shot);
            if p.exists() {
                let _ = std::fs::remove_file(p);
            }
        }
    }
    Ok(true)
}

pub fn feedback_counts(conn: &Connection) -> Result<FeedbackCounts> {
    let mut counts = FeedbackCounts::default();
    let mut stmt = conn.prepare("SELECT status, COUNT(*) FROM feedback_items GROUP BY status")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    for (status, n) in rows {
        counts.total += n;
        match status.as_str() {
            "new" => counts.new_count = n,
            "approved" => counts.approved_count = n,
            "in_progress" => counts.in_progress_count = n,
            "shipped" => counts.shipped_count = n,
            "dismissed" => counts.dismissed_count = n,
            _ => {}
        }
    }
    Ok(counts)
}

/// Format matching feedback items as a clean Markdown prompt block ready to hand to a coding agent.
pub fn export_feedback_markdown(
    conn: &Connection,
    status: Option<&str>,
    kind: Option<&str>,
) -> Result<String> {
    let items = list_feedback(conn, status, kind, Some(200))?;
    let heading_scope = status
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .unwrap_or("all");

    let mut out = format!("# Yarvis Feedback Backlog ({heading_scope} — {} items)\n\n", items.len());
    if items.is_empty() {
        out.push_str("_No matching feedback items._\n");
        return Ok(out);
    }

    for item in items {
        out.push_str(&format!(
            "## #{} [{} · {} · {}] {}\n",
            item.id, item.kind, item.priority, item.status, item.title
        ));
        out.push_str(&format!(
            "- **Screen:** `{}` | **App:** `v{}` | **Captured:** `{}`\n",
            item.route,
            if item.app_version.is_empty() { "unknown" } else { &item.app_version },
            item.created_at
        ));
        if !item.notes.is_empty() {
            out.push_str(&format!("- **Details:** {}\n", item.notes));
        }
        if !item.context_json.is_empty() && item.context_json != "{}" {
            out.push_str(&format!("- **Context JSON:** `{}`\n", item.context_json));
        }
        if let Some(ref shot) = item.screenshot_path {
            out.push_str(&format!("- **Screenshot:** `{shot}`\n"));
        }
        if !item.resolution_note.is_empty() {
            out.push_str(&format!("- **Resolution:** {}\n", item.resolution_note));
        }
        out.push('\n');
    }

    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};

    #[test]
    fn feedback_lifecycle_triage_and_export() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        let created = create_feedback(
            &conn,
            &CreateFeedbackInput {
                kind: Some("feature".into()),
                priority: Some("high".into()),
                title: "Add keyboard shortcut to jump to next conflict".into(),
                notes: Some("Especially useful on packed Tuesdays.".into()),
                route: Some("/dashboard".into()),
                context_json: Some(r#"{"tab":"calendar","selectedDate":"2026-12-04"}"#.into()),
                screenshot_path: None,
                app_version: Some("0.10.1".into()),
            },
        )
        .unwrap();

        assert_eq!(created.status, "new");
        assert_eq!(created.kind, "feature");
        assert_eq!(created.priority, "high");

        let counts = feedback_counts(&conn).unwrap();
        assert_eq!(counts.total, 1);
        assert_eq!(counts.new_count, 1);

        let approved = update_feedback(
            &conn,
            created.id,
            &UpdateFeedbackInput {
                status: Some("approved".into()),
                resolution_note: Some("Great fit for Polish Sprint 3".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(approved.status, "approved");

        let md = export_feedback_markdown(&conn, Some("approved"), None).unwrap();
        assert!(md.contains("Add keyboard shortcut to jump to next conflict"));
        assert!(md.contains("Great fit for Polish Sprint 3"));

        let deleted = delete_feedback(&conn, created.id, false).unwrap();
        assert!(deleted);
        assert_eq!(feedback_counts(&conn).unwrap().total, 0);
    }
}
