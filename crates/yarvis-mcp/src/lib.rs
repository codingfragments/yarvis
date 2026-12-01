use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;
use yarvis_core::db::{db_status, open_and_migrate};
use yarvis_core::tags::{list_tags, upsert_tag, UpsertTagInput};

const OVERVIEW_DOC: &str = r#"# Yarvis Dashboard v2 — MCP Overview

- **Storage:** SQLite in WAL mode (`journal_mode = WAL`, `foreign_keys = ON`).
- **Timestamp invariant:** ALL timestamps must be canonical UTC RFC 3339 ending in `Z` (e.g. `2026-12-01T14:30:00Z`). Naive timestamps are rejected.
- **User-state invariant:** Routine briefing upserts never overwrite user-owned state (`action_items.status/completed_at`, `questions.answer/answered_at`, `tags.pinned`, `tags.color`, `event_conflicts.resolved`).
- **Resources:**
  - `yarvis://docs/overview` — Core system invariants
  - `yarvis://docs/tagging-conventions` — Namespaces, slug hygiene, and multi-namespace filter semantics
"#;

const TAGGING_CONVENTIONS_DOC: &str = r#"# Yarvis Dashboard v2 — Tagging Conventions

## 1. Namespaces
Every tag belongs to exactly one of five namespaces:

| Namespace | Use for | Example |
|---|---|---|
| `deal` | Active commercial deals / customer accounts (optional `metadata.stage` + hex `color`) | `deal:acme-corp` |
| `topic` | Initiatives, themes, workstreams, hiring tracks | `topic:security-review` |
| `person` | Key external or internal stakeholders / candidates | `person:elena-rostova` |
| `category` | Research streams or recurring signal classifications | `category:market-intel` |
| `custom` | Ad-hoc operational markers (`deep-work`, `exec-vis`, `blocked`) | `custom:exec-vis` |

## 2. Slug & Naming Hygiene
- Slugs are normalized to **lowercase ASCII kebab-case** (e.g. `Acme Corp` → `acme-corp`).
- Keep slugs stable across runs; call `list_tags` first so you reuse existing slugs instead of creating duplicates (`acme` vs `acme-corp`).
- Human-readable labels use normal Title Case (`Acme Corp`, `Q4 Planning`).

## 3. Multi-Namespace Filter Semantics
When filtering in Yarvis:
- Multiple tags in the **same** namespace combine with **OR** (e.g. `deal:acme-corp OR deal:globex`).
- Tags in **different** namespaces combine with **AND** (e.g. `(deal:acme-corp OR deal:globex) AND topic:security-review`).

## 4. User-State Preservation
When calling `upsert_tag`:
- Omit `pinned` during routine briefing runs so you never overwrite the user's pinned tags.
- Omit `color` unless introducing a new tag; existing user-customized colors are preserved.
"#;

/// Run a line-delimited JSON-RPC 2.0 MCP server over stdin/stdout.
pub fn run_stdio_server(db_path: &Path) -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = stdout.lock();

    for line in stdin.lock().lines() {
        let line = line?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let req: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": format!("Parse error: {e}") }
                });
                writeln!(out, "{err}")?;
                out.flush()?;
                continue;
            }
        };

        if let Some(resp) = handle_request(&req, db_path) {
            writeln!(out, "{resp}")?;
            out.flush()?;
        }
    }
    Ok(())
}

fn text_result(val: &impl serde::Serialize) -> Result<Value, (i64, String)> {
    let text = serde_json::to_string_pretty(val).map_err(|e| (-32000, e.to_string()))?;
    Ok(json!({
        "content": [{
            "type": "text",
            "text": text
        }]
    }))
}

pub fn handle_request(req: &Value, db_path: &Path) -> Option<Value> {
    let id = req.get("id").cloned()?;
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");

    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": "2024-11-05",
            "capabilities": {
                "tools": {},
                "resources": {}
            },
            "serverInfo": {
                "name": "yarvis-mcp",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({
            "tools": [
                {
                    "name": "get_db_status",
                    "description": "Inspect SQLite WAL health, schema version, latest briefing date, and row counts.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {},
                        "additionalProperties": false
                    }
                },
                {
                    "name": "list_tags",
                    "description": "List unified namespaced tags (deal, topic, person, category, custom) with per-day and total item counts. Call this before upserting to reuse existing slugs.",
                    "inputSchema": {
                        "type": "object",
                        "properties": {
                            "date": {
                                "type": "string",
                                "description": "Optional YYYY-MM-DD date for per-day counts (defaults to latest briefing day)."
                            },
                            "namespace": {
                                "type": "string",
                                "enum": ["deal", "topic", "person", "category", "custom"]
                            },
                            "include_archived": {
                                "type": "boolean",
                                "default": false
                            }
                        },
                        "additionalProperties": false
                    }
                },
                {
                    "name": "upsert_tag",
                    "description": "Create or update a namespaced tag. Preserves user-owned pinned and color values when omitted.",
                    "inputSchema": {
                        "type": "object",
                        "required": ["namespace", "slug", "label"],
                        "properties": {
                            "namespace": {
                                "type": "string",
                                "enum": ["deal", "topic", "person", "category", "custom"]
                            },
                            "slug": {
                                "type": "string",
                                "description": "Stable kebab-case identifier (normalized automatically)."
                            },
                            "label": {
                                "type": "string",
                                "description": "Human-readable display name."
                            },
                            "color": {
                                "type": "string",
                                "description": "Optional hex color (e.g. #8aadf4) for deal/highlight tags."
                            },
                            "metadata": {
                                "type": "object",
                                "description": "Optional JSON metadata (e.g. {\"stage\": \"Technical Evaluation\"})."
                            },
                            "pinned": {
                                "type": "boolean",
                                "description": "Optional pin state; omit during routine runs to preserve user choice."
                            }
                        },
                        "additionalProperties": false
                    }
                }
            ]
        })),
        "tools/call" => {
            let tool_name = req
                .pointer("/params/name")
                .and_then(Value::as_str)
                .unwrap_or("");
            let args = req
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));

            match tool_name {
                "get_db_status" => open_and_migrate(db_path)
                    .and_then(|c| db_status(&c, db_path))
                    .map_err(|e| (-32000, e.to_string()))
                    .and_then(|st| text_result(&st)),
                "list_tags" => {
                    let date = args.get("date").and_then(Value::as_str);
                    let namespace = args.get("namespace").and_then(Value::as_str);
                    let include_archived = args
                        .get("include_archived")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    open_and_migrate(db_path)
                        .and_then(|c| list_tags(&c, date, namespace, include_archived))
                        .map_err(|e| (-32000, e.to_string()))
                        .and_then(|tags| text_result(&tags))
                }
                "upsert_tag" => {
                    let namespace = args
                        .get("namespace")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let slug = args
                        .get("slug")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let label = args
                        .get("label")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let color = args.get("color").and_then(Value::as_str).map(String::from);
                    let metadata_json = args.get("metadata").map(|v| v.to_string());
                    let pinned = args.get("pinned").and_then(Value::as_bool);

                    let input = UpsertTagInput {
                        namespace,
                        slug,
                        label,
                        color,
                        metadata_json,
                        pinned,
                    };
                    open_and_migrate(db_path)
                        .and_then(|c| upsert_tag(&c, &input))
                        .map_err(|e| (-32602, e.to_string()))
                        .and_then(|tag| text_result(&tag))
                }
                other => Err((-32601, format!("Unknown tool: {other}"))),
            }
        }
        "resources/list" => Ok(json!({
            "resources": [
                {
                    "uri": "yarvis://docs/overview",
                    "name": "Yarvis Dashboard v2 MCP Overview",
                    "mimeType": "text/markdown",
                    "description": "Core invariants (SQLite WAL, UTC timestamps, user-state protection)."
                },
                {
                    "uri": "yarvis://docs/tagging-conventions",
                    "name": "Yarvis Tagging Conventions",
                    "mimeType": "text/markdown",
                    "description": "Tag namespaces, slug normalization, OR/AND filter semantics, and user-state preservation."
                }
            ]
        })),
        "resources/read" => {
            let uri = req
                .pointer("/params/uri")
                .and_then(Value::as_str)
                .unwrap_or("");
            match uri {
                "yarvis://docs/overview" => Ok(json!({
                    "contents": [{
                        "uri": "yarvis://docs/overview",
                        "mimeType": "text/markdown",
                        "text": OVERVIEW_DOC
                    }]
                })),
                "yarvis://docs/tagging-conventions" => Ok(json!({
                    "contents": [{
                        "uri": "yarvis://docs/tagging-conventions",
                        "mimeType": "text/markdown",
                        "text": TAGGING_CONVENTIONS_DOC
                    }]
                })),
                other => Err((-32602, format!("Unknown resource URI: {other}"))),
            }
        }
        other => Err((-32601, format!("Method not found: {other}"))),
    };

    Some(match result {
        Ok(res) => json!({ "jsonrpc": "2.0", "id": id, "result": res }),
        Err((code, msg)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": msg }
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn mcp_initialize_and_resources() {
        let dummy = PathBuf::from("/tmp/yarvis-mcp-test-unused.db");
        let init = handle_request(
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize"}),
            &dummy,
        )
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "yarvis-mcp");

        let doc = handle_request(
            &json!({"jsonrpc":"2.0","id":2,"method":"resources/read","params":{"uri":"yarvis://docs/tagging-conventions"}}),
            &dummy,
        )
        .unwrap();
        let text = doc["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(text.contains("OR"));
        assert!(text.contains("deal:acme-corp"));
    }

    #[test]
    fn mcp_upsert_and_list_tags() {
        let tmp = std::env::temp_dir().join(format!(
            "yarvis-mcp-tags-test-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);

        let created = handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 10,
                "method": "tools/call",
                "params": {
                    "name": "upsert_tag",
                    "arguments": {
                        "namespace": "deal",
                        "slug": "Acme Corp",
                        "label": "Acme Corp",
                        "color": "#8aadf4",
                        "metadata": { "stage": "Pilot" }
                    }
                }
            }),
            &tmp,
        )
        .unwrap();
        let body = created["result"]["content"][0]["text"].as_str().unwrap();
        assert!(body.contains("acme-corp"));

        let listed = handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 11,
                "method": "tools/call",
                "params": {
                    "name": "list_tags",
                    "arguments": { "namespace": "deal" }
                }
            }),
            &tmp,
        )
        .unwrap();
        let list_body = listed["result"]["content"][0]["text"].as_str().unwrap();
        assert!(list_body.contains("Acme Corp"));

        // Invalid namespace must return JSON-RPC error
        let bad = handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 12,
                "method": "tools/call",
                "params": {
                    "name": "upsert_tag",
                    "arguments": {
                        "namespace": "bogus",
                        "slug": "x",
                        "label": "X"
                    }
                }
            }),
            &tmp,
        )
        .unwrap();
        assert!(bad.get("error").is_some());

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));
    }
}
