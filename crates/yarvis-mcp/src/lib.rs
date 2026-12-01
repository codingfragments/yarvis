use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;
use yarvis_core::db::{db_status, open_and_migrate};

const OVERVIEW_DOC: &str = r#"# Yarvis Dashboard v2 — MCP Overview (Slice 0 Skeleton)

- Storage: SQLite in WAL mode (`journal_mode = WAL`, `foreign_keys = ON`).
- Timestamp invariant: ALL timestamps must be canonical UTC RFC 3339 ending in `Z` (e.g. `2026-12-01T14:30:00Z`). Naive timestamps are rejected.
- User-state invariant: Routine briefing upserts never overwrite user-owned state (`action_items.status/completed_at`, `questions.answer/answered_at`, `tags.pinned`, `event_conflicts.resolved`).
- Domain write tools and detailed workflow resources (`tagging-conventions`, `data-model`, `workflows/morning-run`, `workflows/update-run`) ship incrementally in Slices 1–4.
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

pub fn handle_request(req: &Value, db_path: &Path) -> Option<Value> {
    let id = req.get("id").cloned();
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");

    // Notifications (no id) get no response
    let id = id?;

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
                }
            ]
        })),
        "tools/call" => {
            let tool_name = req
                .pointer("/params/name")
                .and_then(Value::as_str)
                .unwrap_or("");
            match tool_name {
                "get_db_status" => match open_and_migrate(db_path).and_then(|c| db_status(&c, db_path)) {
                    Ok(status) => Ok(json!({
                        "content": [{
                            "type": "text",
                            "text": serde_json::to_string_pretty(&status).unwrap_or_default()
                        }]
                    })),
                    Err(e) => Err((-32000, e.to_string())),
                },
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
    fn mcp_initialize_and_overview_resource() {
        let dummy = PathBuf::from("/tmp/yarvis-mcp-test-unused.db");
        let init = handle_request(&json!({"jsonrpc":"2.0","id":1,"method":"initialize"}), &dummy).unwrap();
        assert_eq!(init["result"]["serverInfo"]["name"], "yarvis-mcp");

        let doc = handle_request(
            &json!({"jsonrpc":"2.0","id":2,"method":"resources/read","params":{"uri":"yarvis://docs/overview"}}),
            &dummy,
        )
        .unwrap();
        let text = doc["result"]["contents"][0]["text"].as_str().unwrap();
        assert!(text.contains("SQLite in WAL mode"));
    }
}
