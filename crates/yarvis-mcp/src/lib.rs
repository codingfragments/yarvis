use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::Path;
use yarvis_core::actions::{
    list_answered_questions, list_open_actions, mark_question_processed, upsert_action_item,
    upsert_question, UpsertActionItemInput, UpsertQuestionInput,
};
use yarvis_core::calendar::{
    add_event_update, upsert_calendar_event, upsert_conflict, upsert_deep_brief,
    AddEventUpdateInput, UpsertCalendarEventInput, UpsertConflictInput, UpsertDeepBriefInput,
};
use yarvis_core::db::{db_status, open_and_migrate};
use yarvis_core::docs::{register_document, RegisterDocumentInput};
use yarvis_core::tags::{list_tags, upsert_tag, UpsertTagInput};

const OVERVIEW_DOC: &str = r#"# Yarvis Dashboard v2 — MCP Overview

- **Storage:** SQLite in WAL mode (`journal_mode = WAL`, `foreign_keys = ON`).
- **Timestamp invariant:** ALL timestamps must be canonical UTC RFC 3339 ending in `Z` (e.g. `2026-12-01T14:30:00Z`). Offset-bearing ISO-8601 strings are normalized to UTC; naive datetimes are rejected.
- **User-state invariant:** Routine briefing upserts never overwrite user-owned state (`action_items.status/completed_at`, `questions.answer/answered_at`, `tags.pinned`, `tags.color`, `event_conflicts.resolved`).
- **Resources:**
  - `yarvis://docs/overview` — Core system invariants
  - `yarvis://docs/tagging-conventions` — Namespaces, slug hygiene, and multi-namespace filter semantics
  - `yarvis://docs/data-model` — Calendar, attendees, conflicts, deep briefs, event updates, documents
  - `yarvis://docs/workflows/update-run` — How midday update runs attach live Slack summaries and deep briefs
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

const DATA_MODEL_DOC: &str = r#"# Yarvis Dashboard v2 — Data Model (Calendar, Documents & Deep Briefs)

## 1. Timestamps & Logical Dates
- `date` columns use logical `YYYY-MM-DD` strings.
- All instant columns (`start_at`, `end_at`, `conflict_time`, `created_at`, `updated_at`) are stored in **canonical UTC RFC 3339 (`...Z`)**. You may pass offset-bearing ISO-8601 timestamps (e.g. `+01:00`); the server normalizes them to UTC and rejects naive datetimes.

## 2. Hybrid Markdown Documents (`documents`)
Register Markdown files via `register_document` before linking their `id` to events (`prep_doc_id`) or deep briefs (`doc_id`):
- `ownership = "managed"`: Dashboard-owned files under `~/.yarvis/docs/`.
- `ownership = "external"`: Files that belong elsewhere (e.g. Obsidian vault, shared deep briefs) referenced by full path.
- `kind`: `prep | deep_brief | memory | note`.

## 3. Calendar Entities
- **`calendar_events`**: Keyed idempotently by `(date, external_id)`. Carries `objective`, `talking_points[]`, `prior_recap`, `prep_doc_id`, `meeting_url`, `doc_url`, `calendar_url`, `location`, `urgency` (`low|normal|high|critical`), nested `attendees[]` (`rsvp_status`: `accepted|tentative|declined|needs_action`, `is_external`, `is_organizer`, `role`, `company`), and `tags[]` (`namespace:slug`).
- **`event_conflicts`**: Linked to `(event_a_id, event_b_id)` with `conflict_time`, `description`, and `action_needed`. User `resolved` state is preserved across upserts.
- **`deep_briefs`**: Keyed by `(subject_type, subject_name)` where `subject_type` is `company | candidate | person`. Holds a concise inline `summary`, optional `doc_id` (registered `.md`), and optional `external_url`. Linked to events via `event_deep_briefs`.
- **`event_updates`**: Chronological append-only context updates attached to an event (`source`: `slack | email | calendar | note`). Ideal for midday Slack summaries relevant to an upcoming call.

## 4. Durable User-Interactive Entities (`action_items` & `questions`)
- **`action_items`**: Durable cross-day tasks keyed by optional `external_key`. Routine `upsert_action_item` updates title/details/urgency/due_date but **never overwrites** user-owned `status` (`done` / `dismissed`), `completed_at`, or `things_dedup_key`. Call `list_open_actions` to inspect what is still open before generating new tasks.
- **`questions`**: Durable briefing Q&A (`pending` → `answered` → `processed`) keyed by optional `external_key`. Routine `upsert_question` **never overwrites** user `answer` or `status`. At the start of each run, call `list_answered_questions` (with `include_processed: false`), incorporate the user's answers into memory/planning, and call `mark_question_processed(question_id)` once consumed.
"#;

const UPDATE_RUN_WORKFLOW_DOC: &str = r#"# Yarvis Dashboard v2 — Incremental Update Run Workflow

Use this contract for midday / pre-meeting update runs so live context lands directly in the user's open Dashboard without clobbering their work:

1. **Attach relevant Slack or Email context to upcoming meetings:**
   - Call `add_event_update` targeting the meeting by `event_id` OR `(date, event_external_id)`.
   - Set `source: "slack"` (or `"email"` / `"calendar"` / `"note"`), a short `title` (e.g. `#deal-acme-corp`), a concise 1–3 sentence `summary`, and `link_url` to the exact Slack thread.
   - Yarvis watches the SQLite WAL file and pushes the update live into the open Detail Inspector within ~1 second.
2. **Add or refresh a Company / Candidate Deep Brief:**
   - If a `.md` brief exists on disk, call `register_document` (`kind: "deep_brief"`, `ownership: "managed"` or `"external"`).
   - Call `upsert_deep_brief` with `subject_type` (`company` | `candidate` | `person`), `subject_name`, concise inline `summary`, `doc_id` / `external_url`, and `event_id` to link it directly onto the meeting.
3. **Patch schedule changes safely:**
   - Call `upsert_calendar_event` with the same `(date, external_id)` to update times, RSVP attendees, or talking points; omit fields you didn't change so existing metadata is preserved.
   - Call `upsert_conflict` if a new overlap appeared — already-resolved conflicts stay resolved.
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

fn parse_args<T: serde::de::DeserializeOwned>(args: Value) -> Result<T, (i64, String)> {
    serde_json::from_value(args).map_err(|e| (-32602, format!("Invalid arguments: {e}")))
}

fn tools_list() -> Value {
    let tools: Vec<Value> = vec![
        json!({
            "name": "get_db_status",
            "description": "Inspect SQLite WAL health, schema version, latest briefing date, and row counts.",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_tags",
            "description": "List unified namespaced tags (deal, topic, person, category, custom) with per-day and total item counts. Call this before upserting to reuse existing slugs.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "Optional YYYY-MM-DD date for per-day counts." },
                    "namespace": { "type": "string", "enum": ["deal", "topic", "person", "category", "custom"] },
                    "include_archived": { "type": "boolean", "default": false }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_tag",
            "description": "Create or update a namespaced tag. Preserves user-owned pinned and color values when omitted.",
            "inputSchema": {
                "type": "object",
                "required": ["namespace", "slug", "label"],
                "properties": {
                    "namespace": { "type": "string", "enum": ["deal", "topic", "person", "category", "custom"] },
                    "slug": { "type": "string" },
                    "label": { "type": "string" },
                    "color": { "type": "string" },
                    "metadata": { "type": "object" },
                    "pinned": { "type": "boolean" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "register_document",
            "description": "Register a managed (~/.yarvis/docs/) or external Markdown document so it can be linked to calendar preps or deep briefs.",
            "inputSchema": {
                "type": "object",
                "required": ["kind", "title", "path", "ownership"],
                "properties": {
                    "kind": { "type": "string", "enum": ["prep", "deep_brief", "memory", "note"] },
                    "title": { "type": "string" },
                    "path": { "type": "string" },
                    "ownership": { "type": "string", "enum": ["managed", "external"] },
                    "summary": { "type": "string" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_calendar_event",
            "description": "Create or update a calendar event keyed by (date, external_id). All timestamps must be offset-bearing RFC 3339 and are normalized to UTC.",
            "inputSchema": {
                "type": "object",
                "required": ["date", "external_id", "title", "start_at", "end_at"],
                "properties": {
                    "date": { "type": "string", "description": "YYYY-MM-DD" },
                    "external_id": { "type": "string" },
                    "series_id": { "type": "string" },
                    "title": { "type": "string" },
                    "start_at": { "type": "string", "description": "RFC 3339 with offset or Z" },
                    "end_at": { "type": "string", "description": "RFC 3339 with offset or Z" },
                    "event_type": { "type": "string" },
                    "urgency": { "type": "string", "enum": ["low", "normal", "high", "critical"] },
                    "location": { "type": "string" },
                    "meeting_url": { "type": "string" },
                    "doc_url": { "type": "string" },
                    "calendar_url": { "type": "string" },
                    "objective": { "type": "string" },
                    "talking_points": { "type": "array", "items": { "type": "string" } },
                    "prior_recap": { "type": "string" },
                    "prep_doc_id": { "type": "integer" },
                    "notes": { "type": "string" },
                    "attendees": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["name"],
                            "properties": {
                                "name": { "type": "string" },
                                "email": { "type": "string" },
                                "rsvp_status": { "type": "string", "enum": ["accepted", "tentative", "declined", "needs_action"] },
                                "is_external": { "type": "boolean" },
                                "is_organizer": { "type": "boolean" },
                                "role": { "type": "string" },
                                "company": { "type": "string" },
                                "notes": { "type": "string" }
                            }
                        }
                    },
                    "tags": { "type": "array", "items": { "type": "string", "description": "namespace:slug" } },
                    "deep_brief_ids": { "type": "array", "items": { "type": "integer" } }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_conflict",
            "description": "Record or update a schedule conflict between two events. Preserves user resolved state.",
            "inputSchema": {
                "type": "object",
                "required": ["date", "conflict_time", "description"],
                "properties": {
                    "date": { "type": "string" },
                    "event_a_id": { "type": "integer" },
                    "event_b_id": { "type": "integer" },
                    "conflict_time": { "type": "string", "description": "RFC 3339 with offset or Z" },
                    "description": { "type": "string" },
                    "action_needed": { "type": "string" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_deep_brief",
            "description": "Create or update a company, candidate, or person deep brief (inline summary + doc_id/external_url) and optionally link it to a calendar event.",
            "inputSchema": {
                "type": "object",
                "required": ["subject_type", "subject_name", "summary"],
                "properties": {
                    "subject_type": { "type": "string", "enum": ["company", "candidate", "person"] },
                    "subject_name": { "type": "string" },
                    "summary": { "type": "string" },
                    "doc_id": { "type": "integer" },
                    "external_url": { "type": "string" },
                    "event_id": { "type": "integer" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "add_event_update",
            "description": "Attach an incremental context update (e.g. a midday Slack message summary) to a calendar event by event_id or (date + event_external_id).",
            "inputSchema": {
                "type": "object",
                "required": ["source", "title", "summary"],
                "properties": {
                    "event_id": { "type": "integer" },
                    "date": { "type": "string" },
                    "event_external_id": { "type": "string" },
                    "run_id": { "type": "integer" },
                    "source": { "type": "string", "enum": ["slack", "email", "calendar", "note"] },
                    "title": { "type": "string" },
                    "summary": { "type": "string" },
                    "link_url": { "type": "string" },
                    "created_at": { "type": "string", "description": "Optional RFC 3339 timestamp; defaults to now UTC." }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_action_item",
            "description": "Create or update a durable cross-day action item keyed by external_key. Never overwrites user done/dismissed status or Things dedup key.",
            "inputSchema": {
                "type": "object",
                "required": ["title"],
                "properties": {
                    "external_key": { "type": "string", "description": "Stable idempotency key across runs." },
                    "title": { "type": "string" },
                    "details": { "type": "string" },
                    "source": { "type": "string", "description": "e.g. email, slack, calendar, briefing" },
                    "urgency": { "type": "string", "enum": ["low", "normal", "high", "critical"] },
                    "due_date": { "type": "string", "description": "Optional YYYY-MM-DD" },
                    "event_id": { "type": "integer", "description": "Optional linked calendar_events.id" },
                    "first_seen_date": { "type": "string", "description": "Optional YYYY-MM-DD (defaults to today UTC)" },
                    "tags": { "type": "array", "items": { "type": "string", "description": "namespace:slug" } }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_open_actions",
            "description": "List all currently open durable action items across days (excluding done/dismissed).",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_question",
            "description": "Create or update a briefing question keyed by external_key. Preserves user answer and answered/processed status.",
            "inputSchema": {
                "type": "object",
                "required": ["title"],
                "properties": {
                    "external_key": { "type": "string" },
                    "title": { "type": "string" },
                    "context": { "type": "string" },
                    "asked_date": { "type": "string", "description": "Optional YYYY-MM-DD (defaults to today UTC)" },
                    "tags": { "type": "array", "items": { "type": "string", "description": "namespace:slug" } }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_answered_questions",
            "description": "Read back user-answered questions for the briefing harness to consume.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_processed": { "type": "boolean", "default": false }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "mark_question_processed",
            "description": "Mark an answered question as processed once the harness has incorporated the user's answer.",
            "inputSchema": {
                "type": "object",
                "required": ["question_id"],
                "properties": {
                    "question_id": { "type": "integer" }
                },
                "additionalProperties": false
            }
        }),
    ];
    json!({ "tools": tools })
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
        "tools/list" => Ok(tools_list()),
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
                "register_document" => parse_args::<RegisterDocumentInput>(args).and_then(|input| {
                    open_and_migrate(db_path)
                        .and_then(|c| register_document(&c, &input))
                        .map_err(|e| (-32602, e.to_string()))
                        .and_then(|doc| text_result(&doc))
                }),
                "upsert_calendar_event" => {
                    parse_args::<UpsertCalendarEventInput>(args).and_then(|input| {
                        open_and_migrate(db_path)
                            .and_then(|c| upsert_calendar_event(&c, &input))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|ev| text_result(&ev))
                    })
                }
                "upsert_conflict" => parse_args::<UpsertConflictInput>(args).and_then(|input| {
                    open_and_migrate(db_path)
                        .and_then(|c| upsert_conflict(&c, &input))
                        .map_err(|e| (-32602, e.to_string()))
                        .and_then(|conf| text_result(&conf))
                }),
                "upsert_deep_brief" => {
                    parse_args::<UpsertDeepBriefInput>(args).and_then(|input| {
                        open_and_migrate(db_path)
                            .and_then(|c| upsert_deep_brief(&c, &input))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|brief| text_result(&brief))
                    })
                }
                "add_event_update" => parse_args::<AddEventUpdateInput>(args).and_then(|input| {
                    open_and_migrate(db_path)
                        .and_then(|c| add_event_update(&c, &input))
                        .map_err(|e| (-32602, e.to_string()))
                        .and_then(|upd| text_result(&upd))
                }),
                "upsert_action_item" => {
                    parse_args::<UpsertActionItemInput>(args).and_then(|input| {
                        open_and_migrate(db_path)
                            .and_then(|c| upsert_action_item(&c, &input))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|act| text_result(&act))
                    })
                }
                "list_open_actions" => open_and_migrate(db_path)
                    .and_then(|c| list_open_actions(&c))
                    .map_err(|e| (-32000, e.to_string()))
                    .and_then(|items| text_result(&items)),
                "upsert_question" => parse_args::<UpsertQuestionInput>(args).and_then(|input| {
                    open_and_migrate(db_path)
                        .and_then(|c| upsert_question(&c, &input))
                        .map_err(|e| (-32602, e.to_string()))
                        .and_then(|q| text_result(&q))
                }),
                "list_answered_questions" => {
                    let include_processed = args
                        .get("include_processed")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    open_and_migrate(db_path)
                        .and_then(|c| list_answered_questions(&c, include_processed))
                        .map_err(|e| (-32000, e.to_string()))
                        .and_then(|items| text_result(&items))
                }
                "mark_question_processed" => {
                    let qid = args
                        .get("question_id")
                        .and_then(Value::as_i64)
                        .ok_or_else(|| (-32602, "Missing integer question_id".to_string()));
                    qid.and_then(|id| {
                        open_and_migrate(db_path)
                            .and_then(|c| mark_question_processed(&c, id))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|q| text_result(&q))
                    })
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
                },
                {
                    "uri": "yarvis://docs/data-model",
                    "name": "Yarvis Data Model (Calendar, Documents & Deep Briefs)",
                    "mimeType": "text/markdown",
                    "description": "Schema contract for calendar events, attendees, conflicts, deep_briefs, event_updates, and hybrid documents."
                },
                {
                    "uri": "yarvis://docs/workflows/update-run",
                    "name": "Incremental Update Run Workflow",
                    "mimeType": "text/markdown",
                    "description": "How midday runs attach Slack summaries and deep briefs live without clobbering user state."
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
                    "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": OVERVIEW_DOC }]
                })),
                "yarvis://docs/tagging-conventions" => Ok(json!({
                    "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": TAGGING_CONVENTIONS_DOC }]
                })),
                "yarvis://docs/data-model" => Ok(json!({
                    "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": DATA_MODEL_DOC }]
                })),
                "yarvis://docs/workflows/update-run" => Ok(json!({
                    "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": UPDATE_RUN_WORKFLOW_DOC }]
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

        for uri in [
            "yarvis://docs/tagging-conventions",
            "yarvis://docs/data-model",
            "yarvis://docs/workflows/update-run",
        ] {
            let doc = handle_request(
                &json!({"jsonrpc":"2.0","id":2,"method":"resources/read","params":{"uri": uri}}),
                &dummy,
            )
            .unwrap();
            assert!(doc["result"]["contents"][0]["text"].as_str().unwrap().len() > 50);
        }
    }

    #[test]
    fn mcp_calendar_event_deep_brief_and_slack_update_flow() {
        let tmp = std::env::temp_dir().join(format!(
            "yarvis-mcp-cal-test-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);

        let ev_resp = handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 20,
                "method": "tools/call",
                "params": {
                    "name": "upsert_calendar_event",
                    "arguments": {
                        "date": "2026-12-01",
                        "external_id": "gcal-123",
                        "title": "Acme Corp Security Review",
                        "start_at": "2026-12-01T11:00:00+01:00",
                        "end_at": "2026-12-01T12:00:00+01:00",
                        "urgency": "high",
                        "tags": ["deal:acme-corp", "topic:security-review"],
                        "attendees": [
                            { "name": "Elena Rostova", "rsvp_status": "accepted", "is_external": true, "role": "VP Platform", "company": "Acme Corp" }
                        ]
                    }
                }
            }),
            &tmp,
        )
        .unwrap();
        let ev_json: Value = serde_json::from_str(
            ev_resp["result"]["content"][0]["text"].as_str().unwrap(),
        )
        .unwrap();
        let ev_id = ev_json["id"].as_i64().unwrap();
        assert_eq!(ev_json["start_at"], "2026-12-01T10:00:00Z");

        let brief_resp = handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 21,
                "method": "tools/call",
                "params": {
                    "name": "upsert_deep_brief",
                    "arguments": {
                        "subject_type": "company",
                        "subject_name": "Acme Corp",
                        "summary": "Series D fintech expanding in EU.",
                        "event_id": ev_id
                    }
                }
            }),
            &tmp,
        )
        .unwrap();
        assert!(brief_resp.get("result").is_some());

        let upd_resp = handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 22,
                "method": "tools/call",
                "params": {
                    "name": "add_event_update",
                    "arguments": {
                        "date": "2026-12-01",
                        "event_external_id": "gcal-123",
                        "source": "slack",
                        "title": "#deal-acme-corp",
                        "summary": "InfoSec signed off on VPC peering."
                    }
                }
            }),
            &tmp,
        )
        .unwrap();
        assert!(upd_resp.get("result").is_some());

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));
    }

    #[test]
    fn mcp_actions_and_questions_roundtrip() {
        let tmp = std::env::temp_dir().join(format!(
            "yarvis-mcp-actq-test-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);

        let act = handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 30,
                "method": "tools/call",
                "params": {
                    "name": "upsert_action_item",
                    "arguments": {
                        "external_key": "act-mcp-1",
                        "title": "Follow up with Acme Legal",
                        "urgency": "high",
                        "tags": ["deal:acme-corp"]
                    }
                }
            }),
            &tmp,
        )
        .unwrap();
        assert!(act.get("result").is_some());

        let open = handle_request(
            &json!({"jsonrpc":"2.0","id":31,"method":"tools/call","params":{"name":"list_open_actions","arguments":{}}}),
            &tmp,
        )
        .unwrap();
        assert!(open["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Follow up with Acme Legal"));

        let q = handle_request(
            &json!({
                "jsonrpc": "2.0",
                "id": 32,
                "method": "tools/call",
                "params": {
                    "name": "upsert_question",
                    "arguments": {
                        "external_key": "q-mcp-1",
                        "title": "Approve 10% ramp discount?",
                        "context": "Globex procurement asked."
                    }
                }
            }),
            &tmp,
        )
        .unwrap();
        let q_json: Value =
            serde_json::from_str(q["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        let qid = q_json["id"].as_i64().unwrap();

        // User answers in UI
        let conn = open_and_migrate(&tmp).unwrap();
        yarvis_core::actions::answer_question(&conn, qid, "Approved for 3-year commit.").unwrap();
        drop(conn);

        // Harness reads answered questions and marks processed
        let answered = handle_request(
            &json!({"jsonrpc":"2.0","id":33,"method":"tools/call","params":{"name":"list_answered_questions","arguments":{}}}),
            &tmp,
        )
        .unwrap();
        assert!(answered["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Approved for 3-year commit."));

        let proc = handle_request(
            &json!({"jsonrpc":"2.0","id":34,"method":"tools/call","params":{"name":"mark_question_processed","arguments":{"question_id":qid}}}),
            &tmp,
        )
        .unwrap();
        assert!(proc["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("\"processed\""));

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));
    }
}
