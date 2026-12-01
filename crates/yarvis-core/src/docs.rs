use crate::db::expand_tilde;
use crate::models::{DocumentContent, DocumentRecord};
use crate::time::now_utc;
use crate::{CoreError, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

const VALID_DOC_KINDS: &[&str] = &["prep", "deep_brief", "memory", "note"];
const VALID_OWNERSHIPS: &[&str] = &["managed", "external"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RegisterDocumentInput {
    pub kind: String,
    pub title: String,
    pub path: String,
    pub ownership: String,
    pub summary: Option<String>,
}

fn validate_doc_kind(raw: &str) -> Result<String> {
    let k = raw.trim().to_lowercase();
    if VALID_DOC_KINDS.contains(&k.as_str()) {
        Ok(k)
    } else {
        Err(CoreError::Message(format!(
            "Invalid document kind '{raw}': expected one of {}",
            VALID_DOC_KINDS.join(", ")
        )))
    }
}

fn validate_ownership(raw: &str) -> Result<String> {
    let o = raw.trim().to_lowercase();
    if VALID_OWNERSHIPS.contains(&o.as_str()) {
        Ok(o)
    } else {
        Err(CoreError::Message(format!(
            "Invalid document ownership '{raw}': expected 'managed' or 'external'"
        )))
    }
}

fn row_to_document(r: &rusqlite::Row<'_>) -> rusqlite::Result<DocumentRecord> {
    let path: String = r.get(3)?;
    let expanded = expand_tilde(&path);
    Ok(DocumentRecord {
        id: r.get(0)?,
        kind: r.get(1)?,
        title: r.get(2)?,
        path,
        ownership: r.get(4)?,
        summary: r.get(5)?,
        exists: expanded.is_file(),
        updated_at: r.get(6)?,
    })
}

pub fn register_document(conn: &Connection, input: &RegisterDocumentInput) -> Result<DocumentRecord> {
    let kind = validate_doc_kind(&input.kind)?;
    let ownership = validate_ownership(&input.ownership)?;
    let title = input.title.trim();
    if title.is_empty() {
        return Err(CoreError::Message("Document title cannot be empty".into()));
    }
    let resolved_path = expand_tilde(&input.path);
    let path_str = resolved_path.to_string_lossy().to_string();
    if path_str.is_empty() {
        return Err(CoreError::Message("Document path cannot be empty".into()));
    }
    let summary = input.summary.as_deref().unwrap_or("").trim();
    let now = now_utc();

    conn.execute(
        "INSERT INTO documents (kind, title, path, ownership, summary, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(path) DO UPDATE SET
            kind = excluded.kind,
            title = excluded.title,
            ownership = excluded.ownership,
            summary = CASE WHEN excluded.summary = '' THEN documents.summary ELSE excluded.summary END,
            updated_at = excluded.updated_at",
        params![kind, title, path_str, ownership, summary, now],
    )?;

    let id: i64 = conn.query_row(
        "SELECT id FROM documents WHERE path = ?1",
        params![path_str],
        |r| r.get(0),
    )?;
    get_document(conn, id)?.ok_or_else(|| CoreError::Message("Registered document missing".into()))
}

pub fn get_document(conn: &Connection, doc_id: i64) -> Result<Option<DocumentRecord>> {
    conn.query_row(
        "SELECT id, kind, title, path, ownership, summary, updated_at
         FROM documents WHERE id = ?1",
        params![doc_id],
        row_to_document,
    )
    .optional()
    .map_err(Into::into)
}

pub fn list_documents(conn: &Connection, kind: Option<&str>) -> Result<Vec<DocumentRecord>> {
    let kind_filter = match kind {
        Some(k) if !k.trim().is_empty() => Some(validate_doc_kind(k)?),
        _ => None,
    };
    let mut stmt = conn.prepare(
        "SELECT id, kind, title, path, ownership, summary, updated_at
         FROM documents
         WHERE (?1 IS NULL OR kind = ?1)
         ORDER BY kind ASC, updated_at DESC, id DESC",
    )?;
    let rows = stmt
        .query_map(params![kind_filter], row_to_document)?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    Ok(rows)
}

/// Safely read the Markdown content of a registered document (`managed` or `external`).
pub fn read_document_markdown(conn: &Connection, doc_id: i64) -> Result<DocumentContent> {
    let doc = get_document(conn, doc_id)?
        .ok_or_else(|| CoreError::Message(format!("Document id {doc_id} not found")))?;
    let path = expand_tilde(&doc.path);
    ensure_markdown_file(&path)?;
    if !path.is_file() {
        return Err(CoreError::Message(format!(
            "Document file not found on disk: {}",
            path.display()
        )));
    }
    let content = fs::read_to_string(&path)?;
    Ok(DocumentContent {
        document: doc,
        content,
    })
}

pub fn ensure_markdown_file(path: &Path) -> Result<()> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    if ext != "md" && ext != "markdown" && ext != "txt" {
        return Err(CoreError::Message(format!(
            "Refusing to open non-markdown document: {}",
            path.display()
        )));
    }
    Ok(())
}
