use crate::db::expand_tilde;
use crate::models::{DocumentContent, DocumentRecord};
use crate::time::now_utc;
use crate::{CoreError, Result};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalBriefCandidate {
    pub kind: String,
    pub ownership: String,
    pub source_dir: String,
    pub filename: String,
    pub path: String,
    pub modified_at: String,
    pub size_bytes: u64,
    pub already_registered: bool,
    pub doc_id: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalDocumentSnippet {
    pub path: String,
    pub filename: String,
    pub doc_id: Option<i64>,
    pub total_chars: usize,
    pub truncated: bool,
    pub content: String,
}

#[derive(Debug, Clone)]
pub struct BriefScanRoot {
    pub dir: PathBuf,
    pub source_dir: String,
    pub default_kind: String,
    pub ownership: String,
    pub max_depth: usize,
}

pub fn default_brief_scan_roots(managed_docs_dir: &Path) -> Vec<BriefScanRoot> {
    vec![
        BriefScanRoot {
            dir: expand_tilde("~/claude-chats/company-brief"),
            source_dir: "company-brief".into(),
            default_kind: "deep_brief".into(),
            ownership: "external".into(),
            max_depth: 1,
        },
        BriefScanRoot {
            dir: expand_tilde("~/claude-docs/company-briefings"),
            source_dir: "company-briefings".into(),
            default_kind: "deep_brief".into(),
            ownership: "external".into(),
            max_depth: 1,
        },
        BriefScanRoot {
            dir: expand_tilde("~/claude-chats/people-brief"),
            source_dir: "people-brief".into(),
            default_kind: "deep_brief".into(),
            ownership: "external".into(),
            max_depth: 1,
        },
        BriefScanRoot {
            dir: expand_tilde("~/claude-chats/briefings"),
            source_dir: "briefings".into(),
            default_kind: "prep".into(),
            ownership: "external".into(),
            max_depth: 2,
        },
        BriefScanRoot {
            dir: managed_docs_dir.to_path_buf(),
            source_dir: "yarvis-docs".into(),
            default_kind: "note".into(),
            ownership: "managed".into(),
            max_depth: 2,
        },
    ]
}

fn infer_managed_kind(path: &Path, default_kind: &str) -> String {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    let full = path.to_string_lossy().to_lowercase();
    if fname == "memory.md" {
        "memory".into()
    } else if fname.starts_with("prep-") || full.contains("/preps/") {
        "prep".into()
    } else if fname.contains("brief") || full.contains("/briefs/") {
        "deep_brief".into()
    } else {
        default_kind.into()
    }
}

fn collect_md_files(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<PathBuf>) {
    if depth > max_depth || !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            if depth < max_depth {
                collect_md_files(&p, depth + 1, max_depth, out);
            }
        } else if p.is_file() {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            if ext == "md" || ext == "markdown" {
                out.push(p);
            }
        }
    }
}

fn matches_query(haystack: &str, query: Option<&str>) -> bool {
    let Some(q) = query.map(str::trim).filter(|s| !s.is_empty()) else {
        return true;
    };
    let h = haystack.to_lowercase();
    // Split on whitespace/punctuation so "Adaptive ML" matches "adaptive-ml"
    let tokens: Vec<String> = q
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect();
    if tokens.is_empty() {
        return true;
    }
    tokens.iter().all(|tok| h.contains(tok))
}

/// Scan allowlisted host brief/prep directories and return canonical macOS paths
/// cross-referenced against the SQLite `documents` registry.
pub fn scan_local_briefs(
    conn: &Connection,
    managed_docs_dir: &Path,
    query: Option<&str>,
    kind: Option<&str>,
    limit: usize,
) -> Result<Vec<LocalBriefCandidate>> {
    let roots = default_brief_scan_roots(managed_docs_dir);
    scan_local_briefs_in_roots(conn, &roots, query, kind, limit)
}

pub fn scan_local_briefs_in_roots(
    conn: &Connection,
    roots: &[BriefScanRoot],
    query: Option<&str>,
    kind: Option<&str>,
    limit: usize,
) -> Result<Vec<LocalBriefCandidate>> {
    let kind_filter = match kind {
        Some(k) if !k.trim().is_empty() && !k.trim().eq_ignore_ascii_case("all") => {
            Some(validate_doc_kind(k)?)
        }
        _ => None,
    };

    // Build lookup map of already-registered documents by canonical & raw path
    let mut registered: HashMap<String, i64> = HashMap::new();
    let mut stmt = conn.prepare("SELECT id, path FROM documents")?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?
        .collect::<std::result::Result<Vec<_>, _>>()?;
    for (id, p) in rows {
        let expanded = expand_tilde(&p);
        registered.insert(expanded.to_string_lossy().to_string(), id);
        if let Ok(canon) = expanded.canonicalize() {
            registered.insert(canon.to_string_lossy().to_string(), id);
        }
    }

    let mut results: Vec<LocalBriefCandidate> = Vec::new();
    for root in roots {
        let mut files = Vec::new();
        collect_md_files(&root.dir, 1, root.max_depth, &mut files);
        for file in files {
            let inferred_kind = if root.source_dir == "yarvis-docs" {
                infer_managed_kind(&file, &root.default_kind)
            } else {
                root.default_kind.clone()
            };
            if let Some(ref kf) = kind_filter {
                if &inferred_kind != kf {
                    continue;
                }
            }
            let filename = file
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let path_str = file.to_string_lossy().to_string();
            if !matches_query(&format!("{filename} {path_str}"), query) {
                continue;
            }

            let meta = fs::metadata(&file).ok();
            let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
            let modified_at = meta
                .and_then(|m| m.modified().ok())
                .map(|st| {
                    let dt: DateTime<Utc> = st.into();
                    dt.format("%Y-%m-%dT%H:%M:%SZ").to_string()
                })
                .unwrap_or_else(now_utc);

            let doc_id = registered.get(&path_str).copied().or_else(|| {
                file.canonicalize()
                    .ok()
                    .and_then(|c| registered.get(&c.to_string_lossy().to_string()).copied())
            });

            results.push(LocalBriefCandidate {
                kind: inferred_kind,
                ownership: root.ownership.clone(),
                source_dir: root.source_dir.clone(),
                filename,
                path: path_str,
                modified_at,
                size_bytes,
                already_registered: doc_id.is_some(),
                doc_id,
            });
        }
    }

    // Newest modified first, then filename descending (puts -v3 before -v2, newer dates first)
    results.sort_by(|a, b| {
        b.modified_at
            .cmp(&a.modified_at)
            .then_with(|| b.filename.cmp(&a.filename))
    });
    let cap = limit.clamp(1, 200);
    results.truncate(cap);
    Ok(results)
}

/// Read up to `max_chars` of a local Markdown document by `doc_id` OR allowlisted `path`.
pub fn read_local_document_snippet(
    conn: &Connection,
    managed_docs_dir: &Path,
    doc_id: Option<i64>,
    path: Option<&str>,
    max_chars: usize,
) -> Result<LocalDocumentSnippet> {
    let roots = default_brief_scan_roots(managed_docs_dir);
    read_local_document_snippet_in_roots(conn, &roots, doc_id, path, max_chars)
}

pub fn read_local_document_snippet_in_roots(
    conn: &Connection,
    roots: &[BriefScanRoot],
    doc_id: Option<i64>,
    path: Option<&str>,
    max_chars: usize,
) -> Result<LocalDocumentSnippet> {
    let (resolved_path, resolved_doc_id, allowed_via_registry) = if let Some(id) = doc_id {
        let doc = get_document(conn, id)?
            .ok_or_else(|| CoreError::Message(format!("Document id {id} not found")))?;
        (expand_tilde(&doc.path), Some(id), true)
    } else if let Some(raw) = path.map(str::trim).filter(|s| !s.is_empty()) {
        let p = expand_tilde(raw);
        let p_str = p.to_string_lossy().to_string();
        let existing_id: Option<i64> = conn
            .query_row("SELECT id FROM documents WHERE path = ?1", params![p_str], |r| r.get(0))
            .optional()?;
        (p, existing_id, existing_id.is_some())
    } else {
        return Err(CoreError::Message(
            "Provide either doc_id or path to read_local_document".into(),
        ));
    };

    ensure_markdown_file(&resolved_path)?;
    if !resolved_path.is_file() {
        return Err(CoreError::Message(format!(
            "Document file not found on disk: {}",
            resolved_path.display()
        )));
    }

    let canon_target = resolved_path.canonicalize()?;
    if !allowed_via_registry {
        let in_allowlist = roots.iter().any(|r| {
            r.dir
                .canonicalize()
                .map(|base| canon_target.starts_with(&base))
                .unwrap_or(false)
        });
        if !in_allowlist {
            return Err(CoreError::Message(format!(
                "Refusing to read unregistered document outside allowlisted brief/docs folders: {}",
                resolved_path.display()
            )));
        }
    }

    let full = fs::read_to_string(&canon_target)?;
    let total_chars = full.chars().count();
    let cap = max_chars.clamp(200, 32_000);
    let (content, truncated) = if total_chars > cap {
        (full.chars().take(cap).collect::<String>(), true)
    } else {
        (full, false)
    };

    let filename = canon_target
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();

    Ok(LocalDocumentSnippet {
        path: canon_target.to_string_lossy().to_string(),
        filename,
        doc_id: resolved_doc_id,
        total_chars,
        truncated,
        content,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{migrate, open_memory_db};

    #[test]
    fn scan_and_read_local_briefs_matches_tokens_and_registry() {
        let conn = open_memory_db().unwrap();
        migrate(&conn).unwrap();

        let base = std::env::temp_dir().join(format!("yarvis_brief_scan_{}", std::process::id()));
        let company_dir = base.join("company-brief");
        let people_dir = base.join("people-brief");
        fs::create_dir_all(&company_dir).unwrap();
        fs::create_dir_all(&people_dir).unwrap();

        let b1 = company_dir.join("2026-12-01-deep-company-brief-adaptive-ml.md");
        let b2 = company_dir.join("2026-12-05-deep-company-brief-adaptive-ml-v2.md");
        let p1 = people_dir.join("2026-12-04-candidate-jane-doe.md");
        fs::write(&b1, "# Adaptive ML v1\nInitial research.").unwrap();
        fs::write(&b2, "# Adaptive ML v2\nUpdated valuation and traction.").unwrap();
        fs::write(&p1, "# Jane Doe\nVP Engineering candidate.").unwrap();

        let reg = register_document(
            &conn,
            &RegisterDocumentInput {
                kind: "deep_brief".into(),
                title: "Adaptive ML v2".into(),
                path: b2.to_string_lossy().to_string(),
                ownership: "external".into(),
                summary: None,
            },
        )
        .unwrap();

        let roots = vec![
            BriefScanRoot {
                dir: company_dir.clone(),
                source_dir: "company-brief".into(),
                default_kind: "deep_brief".into(),
                ownership: "external".into(),
                max_depth: 1,
            },
            BriefScanRoot {
                dir: people_dir.clone(),
                source_dir: "people-brief".into(),
                default_kind: "deep_brief".into(),
                ownership: "external".into(),
                max_depth: 1,
            },
        ];

        let hits = scan_local_briefs_in_roots(&conn, &roots, Some("Adaptive ML"), None, 20).unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits.iter().any(|h| h.already_registered && h.doc_id == Some(reg.id)));
        assert!(hits.iter().any(|h| !h.already_registered && h.filename.ends_with("adaptive-ml.md")));

        let snippet = read_local_document_snippet_in_roots(
            &conn,
            &roots,
            None,
            Some(&b2.to_string_lossy()),
            4000,
        )
        .unwrap();
        assert!(!snippet.truncated);
        assert!(snippet.content.contains("Updated valuation and traction."));
        assert_eq!(snippet.doc_id, Some(reg.id));

        let _ = fs::remove_dir_all(&base);
    }
}
