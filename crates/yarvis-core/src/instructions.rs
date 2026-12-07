use crate::time::now_utc;
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

pub const VALID_ENTITY_TYPES: &[&str] = &[
    "calendar_event",
    "email_item",
    "slack_channel",
    "slack_message",
    "slack_dm",
    "tracked_topic",
    "action_item",
    "global",
];
pub const VALID_SCOPES: &[&str] = &["next_run", "recurring"];
pub const VALID_STATUSES: &[&str] = &["pending", "applied", "dismissed"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeInstruction {
    pub id: i64,
    pub entity_type: String,
    pub entity_id: Option<i64>,
    pub entity_title: String,
    pub date: Option<String>,
    pub instruction: String,
    pub scope: String,
    pub status: String,
    pub applied_note: String,
    pub applied_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateInstructionInput {
    pub entity_type: String,
    #[serde(default)]
    pub entity_id: Option<i64>,
    #[serde(default)]
    pub entity_title: Option<String>,
    #[serde(default)]
    pub date: Option<String>,
    pub instruction: String,
    #[serde(default)]
    pub scope: Option<String>,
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

fn row_to_instruction(r: &rusqlite::Row<'_>) -> rusqlite::Result<ClaudeInstruction> {
    Ok(ClaudeInstruction {
        id: r.get(0)?,
        entity_type: r.get(1)?,
        entity_id: r.get(2)?,
        entity_title: r.get(3)?,
        date: r.get(4)?,
        instruction: r.get(5)?,
        scope: r.get(6)?,
        status: r.get(7)?,
        applied_note: r.get(8)?,
        applied_at: r.get(9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
    })
}

const SELECT_COLS: &str = "id, entity_type, entity_id, entity_title, date, instruction, scope, status, applied_note, applied_at, created_at, updated_at";

pub fn create_instruction(
    conn: &Connection,
    input: &CreateInstructionInput,
) -> Result<ClaudeInstruction> {
    let etype = input.entity_type.trim().to_lowercase();
    validate_in("entity_type", &etype, VALID_ENTITY_TYPES)?;

    let text = input.instruction.trim();
    if text.is_empty() {
        return Err(CoreError::Message("Instruction cannot be empty".into()));
    }

    let scope = input
        .scope
        .as_deref()
        .unwrap_or("next_run")
        .trim()
        .to_lowercase();
    validate_in("scope", &scope, VALID_SCOPES)?;

    let title = input
        .entity_title
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_string();
    let date = input
        .date
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let now = now_utc();
    conn.execute(
        "INSERT INTO claude_instructions
            (entity_type, entity_id, entity_title, date, instruction, scope, status, applied_note, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 'pending', '', ?7, ?7)",
        params![etype, input.entity_id, title, date, text, scope, now],
    )?;

    let id = conn.last_insert_rowid();
    get_instruction(conn, id)?
        .ok_or_else(|| CoreError::Message(format!("claude_instruction {id} not found")))
}

pub fn get_instruction(conn: &Connection, id: i64) -> Result<Option<ClaudeInstruction>> {
    let sql = format!("SELECT {SELECT_COLS} FROM claude_instructions WHERE id = ?1");
    conn.query_row(&sql, params![id], row_to_instruction)
        .optional()
        .map_err(Into::into)
}

pub fn list_instructions(
    conn: &Connection,
    entity_type: Option<&str>,
    entity_id: Option<i64>,
    status: Option<&str>,
) -> Result<Vec<ClaudeInstruction>> {
    let et_clean = entity_type
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(str::to_lowercase);
    if let Some(ref e) = et_clean {
        validate_in("entity_type", e, VALID_ENTITY_TYPES)?;
    }

    let st_clean = status
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("all"))
        .map(str::to_lowercase);
    if let Some(ref s) = st_clean {
        validate_in("status", s, VALID_STATUSES)?;
    }

    let sql = format!(
        "SELECT {SELECT_COLS}
         FROM claude_instructions
         WHERE (?1 IS NULL OR entity_type = ?1)
           AND (?2 IS NULL OR entity_id = ?2)
           AND (?3 IS NULL OR status = ?3)
         ORDER BY
           CASE status WHEN 'pending' THEN 0 WHEN 'applied' THEN 1 ELSE 2 END,
           CASE scope WHEN 'recurring' THEN 0 ELSE 1 END,
           created_at DESC
         LIMIT 200"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map(params![et_clean, entity_id, st_clean], row_to_instruction)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Return every instruction Claude should execute on the current run:
/// all `pending` one-shots AND all active `recurring` instructions (`status != 'dismissed'`).
pub fn list_pending_for_run(conn: &Connection) -> Result<Vec<ClaudeInstruction>> {
    let sql = format!(
        "SELECT {SELECT_COLS}
         FROM claude_instructions
         WHERE status = 'pending'
            OR (scope = 'recurring' AND status != 'dismissed')
         ORDER BY
           CASE scope WHEN 'next_run' THEN 0 ELSE 1 END,
           created_at ASC"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt
        .query_map([], row_to_instruction)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Record that Claude applied an instruction. For `next_run`, transitions status to `applied`.
/// For `recurring`, updates `applied_at` & `applied_note` while keeping it active for future runs.
pub fn mark_instruction_applied(
    conn: &Connection,
    id: i64,
    note: Option<&str>,
) -> Result<ClaudeInstruction> {
    let existing = get_instruction(conn, id)?
        .ok_or_else(|| CoreError::Message(format!("claude_instruction {id} not found")))?;
    let next_status = if existing.scope == "recurring" {
        existing.status.as_str()
    } else {
        "applied"
    };
    let applied_note = note
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(existing.applied_note);
    let now = now_utc();
    conn.execute(
        "UPDATE claude_instructions
         SET status = ?1, applied_note = ?2, applied_at = ?3, updated_at = ?3
         WHERE id = ?4",
        params![next_status, applied_note, now, id],
    )?;
    get_instruction(conn, id)?
        .ok_or_else(|| CoreError::Message(format!("claude_instruction {id} not found")))
}

pub fn dismiss_instruction(conn: &Connection, id: i64) -> Result<ClaudeInstruction> {
    let now = now_utc();
    let updated = conn.execute(
        "UPDATE claude_instructions SET status = 'dismissed', updated_at = ?1 WHERE id = ?2",
        params![now, id],
    )?;
    if updated == 0 {
        return Err(CoreError::Message(format!("claude_instruction {id} not found")));
    }
    get_instruction(conn, id)?
        .ok_or_else(|| CoreError::Message(format!("claude_instruction {id} not found")))
}

pub fn delete_instruction(conn: &Connection, id: i64) -> Result<bool> {
    let deleted = conn.execute("DELETE FROM claude_instructions WHERE id = ?1", params![id])?;
    Ok(deleted > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};

    #[test]
    fn next_run_and_recurring_instructions_lifecycle() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        let one_shot = create_instruction(
            &conn,
            &CreateInstructionInput {
                entity_type: "calendar_event".into(),
                entity_id: Some(42),
                entity_title: Some("Stefan / Gabriel".into()),
                date: Some("2026-12-07".into()),
                instruction: "Add Rizz valuation question".into(),
                scope: Some("next_run".into()),
            },
        )
        .unwrap();

        let recurring = create_instruction(
            &conn,
            &CreateInstructionInput {
                entity_type: "calendar_event".into(),
                entity_id: Some(42),
                entity_title: Some("Stefan / Gabriel".into()),
                date: None,
                instruction: "Always pull last 7d #corpdev-sec-pod context".into(),
                scope: Some("recurring".into()),
            },
        )
        .unwrap();

        assert_eq!(list_pending_for_run(&conn).unwrap().len(), 2);

        // Mark both applied -> one-shot drops out of pending_for_run; recurring stays active!
        let a1 = mark_instruction_applied(&conn, one_shot.id, Some("Added to talking_points")).unwrap();
        assert_eq!(a1.status, "applied");
        let a2 = mark_instruction_applied(&conn, recurring.id, Some("Included sec-pod summary")).unwrap();
        assert_eq!(a2.status, "pending");
        assert!(a2.applied_at.is_some());

        let remaining = list_pending_for_run(&conn).unwrap();
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].id, recurring.id);

        // Dismiss recurring -> nothing pending
        dismiss_instruction(&conn, recurring.id).unwrap();
        assert!(list_pending_for_run(&conn).unwrap().is_empty());
    }
}
