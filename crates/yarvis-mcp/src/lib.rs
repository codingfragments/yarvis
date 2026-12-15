#![recursion_limit = "256"]

use serde_json::{json, Value};
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;
use yarvis_core::activity_log::{
    append_event, new_event_id, new_session_id, now_utc_millis, record_event_for_db,
    sanitize_json_value, ActivityLogEvent,
};
use yarvis_core::actions::{
    close_question, list_answered_questions, list_open_actions, mark_question_processed,
    upsert_action_item, upsert_question, UpsertActionItemInput, UpsertQuestionInput,
};
use yarvis_core::bootstrap::{
    cache_slack_channels, filter_candidates, get_run_bootstrap, CandidateItemInput,
    SlackChannelCacheInput,
};
use yarvis_core::calendar::{
    add_event_update, attach_event_updates_batch, detect_and_upsert_conflicts, get_event_detail,
    upsert_calendar_event, upsert_conflict, upsert_deep_brief_with_docs, AddEventUpdateInput,
    AttachEventUpdateBatchItem, UpsertCalendarEventInput, UpsertConflictInput,
    UpsertDeepBriefInput,
};
use yarvis_core::config::get_harness_config;
use yarvis_core::db::{db_status, default_managed_docs_dir, open_and_migrate};
use yarvis_core::docs::{
    match_briefs_for_events, read_local_document_snippet, register_document, scan_local_briefs,
    RegisterDocumentInput,
};
use yarvis_core::doctor::run_doctor_with_sessions;
use yarvis_core::instructions::{list_instructions, mark_instruction_applied};
use yarvis_core::trackers::{
    get_tracker_recheck, get_tracker_status, list_ask_trackers, list_tracker_asks_filtered,
    list_tracker_unknown_people, merge_tracker_delta, set_tracker_people_with_backfill,
    update_ask_tracker_identity, ListTrackerAsksFilter, TrackerPersonInput, DEFAULT_TRACKER_SLUG,
};
use yarvis_core::sync::{fetch_gmail_delta_gws, sync_calendar_gws};
use yarvis_core::queries::get_day_overview;
use yarvis_core::review::get_period_summary;
use yarvis_core::search::search_fts;
use yarvis_core::streams::{
    finish_briefing_run, reconcile_slack_carryovers, start_briefing_run, upsert_briefing_day,
    upsert_email_item, upsert_intel_item, upsert_slack_channel, upsert_slack_dm,
    ReconcileSlackCarryoversInput, UpsertBriefingDayInput, UpsertEmailItemInput,
    UpsertIntelItemInput, UpsertSlackChannelInput, UpsertSlackDmInput,
};
use yarvis_core::tags::{list_tags, upsert_tag, UpsertTagInput};
use yarvis_core::feedback::{list_feedback, update_feedback, UpdateFeedbackInput};
use yarvis_core::topics::{
    apply_answered_topic_stage, list_tracked_topics, upsert_topic_update,
    ApplyAnsweredTopicStageInput, UpsertTopicUpdateInput,
};

const OVERVIEW_DOC: &str = r#"# Yarvis Dashboard v2 — MCP Overview

- **Storage:** SQLite in WAL mode (`journal_mode = WAL`, `foreign_keys = ON`).
- **Timestamp invariant:** ALL timestamps must be canonical UTC RFC 3339 ending in `Z` (e.g. `2026-12-01T14:30:00Z`). Offset-bearing ISO-8601 strings are normalized to UTC; naive datetimes are rejected.
- **User-state invariant:** Routine briefing upserts never overwrite user-owned state (`action_items.status/completed_at`, `questions.answer/answered_at`, `tags.pinned`, `tags.color`, `event_conflicts.resolved`).
- **Resources:**
  - `yarvis://docs/overview` — Core system invariants
  - `yarvis://docs/tagging-conventions` — Namespaces, slug hygiene, and multi-namespace filter semantics
  - `yarvis://docs/data-model` — Complete schema contract across all 5 tabs, actions, questions & documents
  - `yarvis://docs/workflows/morning-run` — Canonical step-by-step sequence for a full morning briefing
  - `yarvis://docs/workflows/update-run` — How midday update runs attach live Slack summaries and deep briefs
  - `yarvis://docs/workflows/topic-updates` — How scheduled runs update Tracked Topics (short Executive Delta + living `.md` brief)
  - `yarvis://docs/formatting-guidelines` — Markdown capabilities per UI surface (Right Rail sidebar vs preview cards vs `.md` modal) and field formatting standards
"#;

const FORMATTING_GUIDELINES_DOC: &str = r#"# Yarvis Dashboard v2 — Content & Markdown Formatting Guidelines

## 1. Surface Capabilities & Viewport Constraints
Yarvis renders content across three distinct layouts. Format strictly for the target surface:

| Surface | Width | Allowed Markdown | Forbidden |
|---|---|---|---|
| **Right Rail Inspectors** (`V2EventInspector`, `V2TopicInspector`, `V2EmailInspector`, `V2SlackInspector`) | 380px default (260–960px resizable; ~330px inner card) | **Bold**, *italic*, `inline code`, compact bullet/numbered lists, **2-column compact tables max** (`\| Metric \| Value \|` or `\| Loop \| Status \|`), inline `[label](https://...)` links **only** in `prior_recap` and `deep_brief.summary` | `#`/`##` headings (inspector has section headers), >2-col tables, fenced code blocks, images, raw HTML |
| **List & Tab Preview Cards** (`V2CalendarTab`, `V2EmailTab`, `V2SlackTab`, `V2ResearchTab`, `V2ActionsRail`, Home, Review) | 1–3 line rows | Plain scannable text (Yarvis strips Markdown syntax on preview cards so raw `**` never leaks) | Lists, line breaks, tables, headings, raw URLs |
| **Full Markdown Documents** (`MarkdownViewer` modal: `prep_doc`, `deep_brief` docs, `tracked_topics` living briefs) | ~800px+ modal | Full GFM: `##`/`###` headings, tables (3–5 cols), blockquotes, checklists, links, fenced blocks | Unstructured prose walls |

## 2. Field-by-Field Formatting Rules

### Calendar Event Inspector (`upsert_calendar_event` / `upsert_calendar_events_batch`)
- **`objective`** (*Summary & Objective*): 2–3 sentences max. **Bold** the #1 goal, decision, or immediate blocker (e.g. `**Settle timing first**`). No lists or headings.
- **`talking_points[]`** (*Talking Points*): 3–5 concise items. Start each with a **bold 2–4 word lead-in** (`**Fugu trial:** Name an owner to claim the Sep 9 credits this week.`). Never prefix with `-` or `1.` (UI renders bullets).
- **`prior_recap`** (*Background & History*): **Never a single paragraph.** Use a reverse-chronological bullet list (newest first, ~6–10 bullets max), 1 bullet per interaction:
  - Start every bullet with a **bold date** (`**Dec 8**`, `**Sep 24**`; add year only if not current year), then `—`, a crisp 1–2 line takeaway, optional inline `[link](https://...)`, and an italic bracketed source (`*[Gmail]*`, `*[Slack #channel]*`, `*[Granola]*`).
  - Example:
    - **Dec 8** — Ai Fujiki asked to move call to Dec 9 (sudden external visit); no reply yet *[Gmail]*
    - **Sep 28** — Erhan asked in `#corpdev-backroom` if investment delivered value; Ignacio flagged Japan UX friction *[Slack]*
  - Use a **compact 2-column table** (`| Metric | Value |` or `| Open Loop | Status |`) only when summarizing 3+ structured metrics or open loops; otherwise prefer bullets.
  - Put full multi-page history in the linked `.md` deep brief doc.

### Live Updates & Deep Briefs (`add_event_update`, `attach_event_updates_batch`, `upsert_deep_brief`)
- **`event_updates.summary`**: 1–3 crisp lines (or 2–3 tight bullets); **bold** key deltas, numbers, or actions (`**+17 errors**`, `**Reschedule requested**`). Put the URL in `link_url`, not inline.
- **`deep_brief.summary`**: 2–4 lines or 3 compact bullets (relationship, current state, open loops); inline `[links](https://...)` allowed when helpful. Put full tables/sections in `quick_brief_markdown` / linked `.md` docs.

### Tracked Topics (`upsert_topic_update`)
- **`headline`**: Plain text, <= 12 words, no Markdown.
- **`delta_note`**: 1–2 crisp sentences naming what changed since `latest_update`. **Bold** the core change.
- **`bullets[]`**: 2–5 bullets with **bold lead-ins** and inline dates/channels (`**#deal-acme (Dec 8):** ...`). No leading `-`.
- **`long_markdown`** (managed `.md` brief): Full GFM — open with a compact **Snapshot table** (`| Field | Current |`), then `## Recent Deltas` (bold-dated bullets), `## Open Questions & Risks`, and `## Key Contacts & Links`.

### Daily Streams & Narrative (`email`, `slack`, `intel`, `briefing_day`)
- **`email.summary` / `slack.summary` / `intel.summary`**: 1–2 tight sentences; **bold** the ask, deadline, or key figure. Put URLs in `link_url`.
- **`action_needed`**: Plain imperative phrase (<= 12 words), no Markdown.
- **`focus_text` / `calendar_summary`**: Concise; **bold** key anchors/times; max 3–5 short bullets if listing items.

## 3. Cross-Cutting Hygiene
- **Dates:** `**Dec 8**` / `**Sep 24**` (include year only when different from current year).
- **Uncertainty:** Tag unverified or conflicting figures as `*(unverified)*` — never invent precision.
- **Scannability:** Bold 2–5 key words per item, never entire sentences. Use `` `backticks` `` for Slack channels (`#corpdev-backroom`), flags, and slugs.
- **No decorative clutter:** Avoid decorative emoji in sidebar fields; rely on bold + structure.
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

## 4. Strict Config-Backed Validation & User-State Preservation
- **`deal:` and `topic:` tags are strictly config-backed:** Entity writers (`upsert_calendar_event`, `upsert_email_item`, `upsert_slack_channel`, `upsert_action_item`, `upsert_question`, `upsert_intel_item`) will **NOT** silently create unknown `deal:`/`topic:` tags or silently move them across namespaces. If you pass an unconfigured or wrong-namespace tag (e.g. `topic:meticulous` when `deal:meticulous` exists), the tool returns an explicit **Tag warning** naming the closest valid alternative so you can immediately retry with the right configured tag.
- **Hidden/archived tags** are refused cleanly — omit them and retry.
- Open ad-hoc namespaces (`person:`, `category:`, `custom:`) can be attached freely.
- When calling `upsert_tag`, omit `pinned` and `color` during routine runs so user customizations are preserved.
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
- **`deep_briefs` & `deep_brief_docs`**: Keyed by `(subject_type, subject_name)` where `subject_type` is `company | candidate | person`. Holds a concise inline `summary`, optional `external_url`, and **one or more** linked Markdown briefs (`doc_ids[]` / `doc_id` via `deep_brief_docs` — e.g. both a quick brief and a `-v2` deep dive for the same company!). Linked to events via `event_deep_briefs`.
- **`event_updates`**: Chronological append-only context updates attached to an event (`source`: `slack | email | calendar | note`). Ideal for midday Slack summaries relevant to an upcoming call.

## 4. Durable User-Interactive Entities (`action_items` & `questions`)
- **`action_items`**: Durable cross-day tasks keyed by optional `external_key`. Routine `upsert_action_item` updates title/details/urgency/due_date but **never overwrites** user-owned `status` (`done` / `dismissed`), `completed_at`, or `things_dedup_key`. Call `list_open_actions` to inspect what is still open before generating new tasks.
- **`questions`**: Durable briefing Q&A (`pending` → `answered` → `processed`) keyed by optional `external_key`. SQLite `questions` is the **live, authoritative source of truth** for user answers/decisions — do NOT copy answers into `memory.md` (the user can edit, delete, or purge any answer at any time in Yarvis). Routine `upsert_question` **never overwrites** user `answer` or `status`. At the start of each run, call `list_answered_questions(include_processed: true)` so both new and past live answers inform your decisions, and call `mark_question_processed(question_id)` on newly seen answers as a lightweight seen-marker.

## 5. Daily Streams (`email_items`, `slack_*`, `intel_items`) & Runs
- **`briefing_days` & `briefing_runs`**: Every run brackets its writes with `start_briefing_run` and `finish_briefing_run` and writes day-level narrative (`greeting`, `focus_text`, `calendar_summary`, `fun_fact`, `fun_joke`) via `upsert_briefing_day`.
- **`email_items`**: Keyed by `(date, external_id)` with `bucket` (`act_today | fyi`), `urgency`, optional `action_needed`, `link_url`, `received_at` (UTC), and `tags[]`.
- **`slack_channels` & `slack_messages` & `slack_dms`**: Channels keyed by `(date, channel_name)` with `activity_level` (`quiet|normal|busy|urgent`), nested `messages[]` carrying message-level `tags[]` and `posted_at` (UTC); DMs keyed by `(date, external_id)`.
- **`intel_items`**: Keyed by `(date, external_id)` with `category_slug`, optional `category_label`, `source_name`, `link_url`, `published_at` (UTC), and `tags[]`.
"#;

const MORNING_RUN_WORKFLOW_DOC: &str = r#"# Yarvis Dashboard v2 — Morning Briefing Run Workflow

Follow this canonical sequence for a full daily morning briefing into SQLite via `yarvis mcp`:

1. **Read current state, configuration & live user decisions first:**
   - Call `get_harness_config()` to load your live SQLite configuration: active Deals/Projects/Topics (`watchlist[]` with `keywords`, free-form `search_guidance`, stages, linked Slack channel matchers, contacts), VIP Slack channels, lookback hours, email auto-file patterns, calendar classification rules, and research search categories. Follow every item's `search_guidance` when querying Email, Slack, Calendar, and Web!
   - Call `list_answered_questions(include_processed: true)` to read ALL live answers directly from SQLite. **Do NOT copy answers into `memory.md`** — SQLite `questions` is the live source of truth so any edits or deletions the user makes in Yarvis take effect immediately. Call `mark_question_processed(question_id)` on newly answered (`status == "answered"`) items as a lightweight seen-marker, and call `search_briefings(query)` whenever you want deeper historical lookup.
   - Call `list_open_actions`, `list_tags`, and `list_tracked_topics(active_only: true)` so you ONLY use configured `deal:`/`topic:` tags and avoid duplicating still-open tasks. If any write returns a `Tag warning` suggesting an alternative tag, retry immediately with the suggested configured tag.
2. **Start the run & populate day shell:**
   - Call `start_briefing_run(date, run_type: "morning")` → save `run_id`.
   - Call `upsert_briefing_day(date, greeting, focus_text, calendar_summary, fun_fact, fun_joke)`.
3. **Populate Calendar (Today + Tomorrow in Active Local TZ), Meeting Preps & Deep Briefs:**
   - Determine `today` and `tomorrow` (`YYYY-MM-DD`) in the user's **active local timezone** (never UTC) and query Google Calendar in **two separate calls** (`today` alone, then `tomorrow` alone; if a single day overflows tool output, split into `00:00–13:00` and `13:00–23:59`).
   - Assign each event's logical `date` from its start time in the user's active local timezone, while passing offset-bearing RFC 3339 `start_at`/`end_at` (which `yarvis mcp` normalizes to canonical UTC `Z`). Upsert events for both `today` and `tomorrow`.
   - Call `upsert_calendar_event` for each meeting, including structured `attendees[]`, `objective`, `talking_points[]`, `prep_doc_id`, and `tags[]`. Omitted optional fields (`event_type`, `urgency`, `location`, `meeting_url`, `doc_url`, `calendar_url`, `objective`, `talking_points`, `prior_recap`, `prep_doc_id`, `notes`, `attendees`) are preserved automatically via `COALESCE`.
   - Call `upsert_conflict` for overlapping slots.
   - For every external company, interview candidate, or prep doc on today's and tomorrow's schedule: call `scan_local_briefs(query)` (native macOS scan of `~/claude-chats/company-brief/`, `~/claude-chats/people-brief/`, `~/claude-chats/briefings/`, and `~/.yarvis/docs/` returning canonical host paths + existing `doc_id`s), call `read_local_document(path or doc_id)` to read the brief, register any unregistered files with `register_document(ownership: "external")`, and pass ALL `doc_ids` (newest/highest `-vN` first) to `upsert_deep_brief(..., doc_ids: [...], event_id OR date+event_external_id)`. Only when no company brief exists yet on a morning run, invoke `deep-company-brief` (saving to `~/claude-chats/company-brief/`, capped at 2 per morning run), then register and link it.
4. **Populate Streams & Durable Entities:**
   - Call `upsert_email_item` (`act_today` / `fyi`), `upsert_slack_channel` (with message-level `tags[]`), `upsert_slack_dm`, and `upsert_intel_item`.
   - Call `upsert_action_item` and `upsert_question` using stable `external_key` values (user `done` / `answer` state is automatically preserved).
5. **Finish the run:**
   - Call `finish_briefing_run(run_id, status: "completed", summary: "...")`. Yarvis's WAL watcher refreshes the desktop UI automatically.
"#;

const UPDATE_RUN_WORKFLOW_DOC: &str = r#"# Yarvis Dashboard v2 — Incremental Update Run Workflow

Use this contract for midday / pre-meeting update runs so live context lands directly in the user's open Dashboard without clobbering their work:

1. **Attach relevant Slack or Email context to upcoming meetings:**
   - Call `add_event_update` targeting the meeting by `event_id` OR `(date, event_external_id)`.
   - Set `source: "slack"` (or `"email"` / `"calendar"` / `"note"`), a short `title` (e.g. `#deal-acme-corp`), a concise 1–3 sentence `summary`, and `link_url` to the exact Slack thread.
   - Yarvis watches the SQLite WAL file and pushes the update live into the open Detail Inspector within ~1 second.
2. **Relink ALL existing Company / Candidate Deep Briefs & Preps (do NOT create new brief files on update runs):**
   - Call `scan_local_briefs(query)` for every external meeting/company/candidate on today's and tomorrow's schedule to find **ALL** existing `.md` briefs on disk (including `-v2`, `-v3`, `-update`, and `-deep-dive` companion files) with canonical macOS host paths.
   - Use `read_local_document(path or doc_id)` if needed for summary context, register any unregistered file via `register_document` (`kind: "deep_brief"`, `ownership: "external"`), and pass all `doc_ids` (newest / highest `-vN` first) to `upsert_deep_brief(..., doc_ids: [...], event_id OR date+event_external_id)`. Do **not** generate new deep brief files during the update/relink phase.
3. **Patch schedule changes safely (Today + Tomorrow in Active Local TZ):**
   - Re-scan Google Calendar in **two separate calls** (`today` alone, then `tomorrow` alone) in the user's active local timezone.
   - Call `upsert_calendar_event` with the same `(date, external_id)` to update times, RSVP attendees, or talking points; omitted optional fields are safely preserved via `COALESCE`.
   - Call `upsert_conflict` if a new overlap appeared — already-resolved conflicts stay resolved.
"#;

const TOPIC_UPDATES_WORKFLOW_DOC: &str = r#"# Yarvis Dashboard v2 — Tracked Topics Update Workflow

Tracked Topics are configured by the user in Yarvis (`/dashboard/topics`) and stored in SQLite (`tracked_topics`). Each topic has a `tracking_prompt`, watched source hints, a `cadence`, and **1 canonical living Markdown brief**.

## Step-by-Step Contract
1. **Read the active watchlist first:**
   - Call `list_tracked_topics(active_only: true)` (optionally filtered by `cadence`: `every_run | daily | weekly | on_demand`).
   - Inspect each topic's `tracking_prompt`, `sources_json`, `doc_ownership`, `resolved_doc_path`, and **`latest_update`** (`headline`, `delta_note`, `created_at` UTC).
2. **Check cadence & synthesize what changed:**
   - Skip topics whose `cadence` is not due yet (e.g. a `weekly` topic updated 2 days ago) unless an urgent signal occurred.
   - Write a **delta-focused** short summary: what actually changed since `latest_update.created_at` (`delta_note`), a crisp `headline`, 2–5 `bullets`, `signal_level` (`quiet | notable | action_needed`), and `sources[]` (`{label, url}`).
3. **Publish via `upsert_topic_update`:**
   - **Managed topics (`doc_ownership == "managed"`):** Pass the updated full living brief in `long_markdown`. `yarvis mcp` atomically writes `~/.yarvis/docs/topics/<slug>.md`, updates `documents`, and refreshes FTS5 — no filesystem path juggling required.
   - **External topics (`doc_ownership == "external"`):** `yarvis mcp` links and indexes the configured external path (`resolved_doc_path`) and **will not overwrite** external vault files.
"#;

/// Tracks session identity and optional explicit log destination across an MCP connection.
#[derive(Debug, Clone)]
pub struct McpSessionContext {
    pub session_id: String,
    pub client: Option<String>,
    /// When `Some`, always appends directly to this file (used by tests / custom log paths).
    /// When `None`, logs to `<db_dir>/logs/update-log.jsonl` when `update_log_enabled` is true.
    pub log_path: Option<PathBuf>,
}

impl McpSessionContext {
    pub fn new() -> Self {
        Self {
            session_id: new_session_id("mcp"),
            client: None,
            log_path: None,
        }
    }
}

impl Default for McpSessionContext {
    fn default() -> Self {
        Self::new()
    }
}

fn classify_mcp_tool_category(tool_name: &str) -> &'static str {
    if tool_name.starts_with("sync_") || tool_name.starts_with("fetch_") {
        return "sync";
    }
    if tool_name.starts_with("upsert_")
        || tool_name.starts_with("add_")
        || tool_name.starts_with("attach_")
        || tool_name.starts_with("create_")
        || tool_name.starts_with("delete_")
        || tool_name.starts_with("mark_")
        || tool_name.starts_with("start_")
        || tool_name.starts_with("finish_")
        || tool_name.starts_with("set_")
        || tool_name.starts_with("merge_")
        || tool_name.starts_with("update_")
        || tool_name.starts_with("register_")
        || tool_name.starts_with("cache_")
        || tool_name.starts_with("detect_")
    {
        return "write";
    }
    "read"
}

fn summarize_mcp_args(tool_name: &str, args: &Value) -> Option<String> {
    let obj = args.as_object()?;
    let mut parts: Vec<String> = Vec::new();
    for key in [
        "date",
        "tracker_slug",
        "slug",
        "title",
        "channel_name",
        "subject_name",
        "query",
        "run_type",
        "status",
    ] {
        if let Some(v) = obj.get(key).and_then(Value::as_str) {
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                let short: String = trimmed.chars().take(60).collect();
                parts.push(format!("{key}={short}"));
            }
        }
    }
    for arr_key in ["events", "updates", "items", "people", "channels", "candidates"] {
        if let Some(arr) = obj.get(arr_key).and_then(Value::as_array) {
            parts.push(format!("{arr_key}={}", arr.len()));
        }
    }
    if parts.is_empty() {
        Some(tool_name.to_string())
    } else {
        Some(parts.join(" · "))
    }
}

/// Dispatch one JSON-RPC MCP request while capturing session metadata and appending a JSONL
/// activity log event.
pub fn handle_request_logged(
    req: &Value,
    db_path: &Path,
    managed_docs_dir: &Path,
    ctx: &mut McpSessionContext,
) -> Option<Value> {
    let method = req.get("method").and_then(Value::as_str).unwrap_or("");
    if method == "initialize" {
        if let Some(ci) = req.pointer("/params/clientInfo") {
            let name = ci.get("name").and_then(Value::as_str).unwrap_or("").trim();
            let ver = ci.get("version").and_then(Value::as_str).unwrap_or("").trim();
            if !name.is_empty() {
                ctx.client = Some(if ver.is_empty() {
                    name.to_string()
                } else {
                    format!("{name} {ver}")
                });
            }
        }
    }

    let started = Instant::now();
    let resp = handle_request_with_docs(req, db_path, managed_docs_dir);
    let duration_ms = started.elapsed().as_millis() as u64;

    // Only log actual requests (with an id) or non-trivial notifications
    if req.get("id").is_none() {
        return resp;
    }

    let (kind, name, category, args, summary) = match method {
        "tools/call" => {
            let tool_name = req
                .pointer("/params/name")
                .and_then(Value::as_str)
                .unwrap_or("unknown");
            let raw_args = req
                .pointer("/params/arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            let cat = classify_mcp_tool_category(tool_name);
            let summary = summarize_mcp_args(tool_name, &raw_args);
            let sanitized = sanitize_json_value(&raw_args, 280, 16);
            (
                "tool_call".to_string(),
                tool_name.to_string(),
                cat.to_string(),
                Some(sanitized),
                summary,
            )
        }
        "resources/read" => {
            let uri = req
                .pointer("/params/uri")
                .and_then(Value::as_str)
                .unwrap_or("");
            (
                "resource_read".to_string(),
                uri.to_string(),
                "read".to_string(),
                Some(json!({ "uri": uri })),
                Some(format!("Read {uri}")),
            )
        }
        "initialize" => (
            "session_start".to_string(),
            "initialize".to_string(),
            "protocol".to_string(),
            req.pointer("/params/clientInfo")
                .map(|v| sanitize_json_value(v, 120, 8)),
            ctx.client
                .as_ref()
                .map(|c| format!("MCP session started ({c})"))
                .or_else(|| Some("MCP session started".to_string())),
        ),
        other => (
            "protocol".to_string(),
            other.to_string(),
            "protocol".to_string(),
            None,
            Some(other.to_string()),
        ),
    };

    let (status, error) = match resp.as_ref().and_then(|r| r.get("error")) {
        Some(err_obj) => {
            let msg = err_obj
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("Unknown MCP error")
                .to_string();
            ("error".to_string(), Some(msg))
        }
        None => ("ok".to_string(), None),
    };

    let event = ActivityLogEvent {
        id: new_event_id(),
        ts: now_utc_millis(),
        session_id: ctx.session_id.clone(),
        source: "mcp".to_string(),
        client: ctx.client.clone(),
        kind,
        name,
        category,
        status,
        duration_ms: Some(duration_ms),
        summary,
        args,
        error,
    };

    if let Some(ref lp) = ctx.log_path {
        let _ = append_event(lp, &event);
    } else {
        record_event_for_db(db_path, &event);
    }

    resp
}

/// Run a line-delimited JSON-RPC 2.0 MCP server over stdin/stdout.
pub fn run_stdio_server(db_path: &Path, managed_docs_dir: Option<&Path>) -> io::Result<()> {
    let default_docs = default_managed_docs_dir();
    let docs_dir = managed_docs_dir.unwrap_or(&default_docs);
    let mut ctx = McpSessionContext::new();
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

        if let Some(resp) = handle_request_logged(&req, db_path, docs_dir, &mut ctx) {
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
            "name": "get_harness_config",
            "description": "Read the user's live briefing configuration from SQLite: user profile, lookback hours, active deals/projects/initiatives (with keywords & Slack channel matchers), VIP Slack channels, email auto-file rules, calendar classification, and research search categories. Replaces briefing_config.yaml.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "include_inactive": { "type": "boolean", "default": false }
                },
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
                    "objective": { "type": "string", "description": "2-3 sentences max; **bold** the #1 goal, decision, or blocker. No lists/headings." },
                    "talking_points": { "type": "array", "items": { "type": "string" }, "description": "3-5 items starting with a **bold 2-4 word lead-in** (no leading '-' or numbers)." },
                    "prior_recap": { "type": "string", "description": "Reverse-chronological Markdown bullets starting with **bold date** ('- **Dec 8** — takeaway *[Gmail]*'), newest first (~6-10 max). Never a single prose wall. Optional 2-col table for 3+ metrics/loops; inline [links](url) allowed; no headings." },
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
            "description": "Create or update a company, candidate, or person deep brief (inline summary + one or more doc_ids + optional managed quick_brief_markdown + optional external_url) and link it to a calendar event by event_id or (date + event_external_id). When quick_brief_markdown is provided, yarvis mcp atomically writes ~/.yarvis/docs/briefs/<date>-<type>-<slug>.md, registers it as managed, indexes it in FTS5, and links it directly to the meeting.",
            "inputSchema": {
                "type": "object",
                "required": ["subject_type", "subject_name", "summary"],
                "properties": {
                    "subject_type": { "type": "string", "enum": ["company", "candidate", "person"] },
                    "subject_name": { "type": "string" },
                    "summary": { "type": "string", "description": "2-4 lines or 3 compact bullets (relationship, state, open loops); **bold** key facts; inline [links](url) allowed. No headings." },
                    "doc_id": { "type": "integer", "description": "Single primary registered document ID (optional; can also use doc_ids)." },
                    "doc_ids": { "type": "array", "items": { "type": "integer" }, "description": "All registered document IDs for this subject (newest/primary first). All are linked and shown in Yarvis." },
                    "external_url": { "type": "string" },
                    "event_id": { "type": "integer", "description": "Optional numeric calendar event ID to link to." },
                    "date": { "type": "string", "description": "Optional YYYY-MM-DD when linking via event_external_id or naming a managed quick_brief_markdown file." },
                    "event_external_id": { "type": "string", "description": "Optional calendar event external_id alternative to numeric event_id." },
                    "quick_brief_markdown": { "type": "string", "description": "Optional concise 1-page quick brief Markdown written atomically to ~/.yarvis/docs/briefs/<date>-<type>-<slug>.md, registered as managed, indexed in FTS5, and linked to the event." }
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
                    "summary": { "type": "string", "description": "1-3 crisp lines or 2-3 tight bullets; **bold** key deltas/numbers. Put URLs in link_url, not inline." },
                    "link_url": { "type": "string" },
                    "created_at": { "type": "string", "description": "Optional RFC 3339 timestamp; defaults to now UTC." }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_action_item",
            "description": "Create or update a durable cross-day action item by id or external_key. When updating an existing task in place (e.g. adding source_url/source_label), pass its id (or external_key) and only the fields to change. Never overwrites user done/dismissed status or Things dedup key.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "id": { "type": "integer", "description": "Optional existing action_items.id to update in place (title optional when id is provided)." },
                    "external_key": { "type": "string", "description": "Stable idempotency key across runs." },
                    "title": { "type": "string" },
                    "details": { "type": "string" },
                    "source": { "type": "string", "description": "e.g. email, slack, calendar, briefing, doc, tracker" },
                    "source_url": { "type": "string", "description": "Optional (highly recommended): direct permalink to the originating Slack message/channel, Gmail thread, Google Doc, Granola meeting, or tracker ask." },
                    "source_label": { "type": "string", "description": "Optional short label for the source link, e.g. '#corpdev-deals', 'Gmail', 'Google Doc', 'Granola'." },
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
            "description": "Create or update a briefing question keyed by a stable semantic external_key (e.g. 'q:v1:watch:xbow', 'q:v1:schedule:<id>', 'q:v1:stance:<slug>:<episode>'). Preserves user answer, answered/processed status, and FTS answer text. Always pass asked_date = bootstrap.date (local logical date).",
            "inputSchema": {
                "type": "object",
                "required": ["title"],
                "properties": {
                    "external_key": { "type": "string", "description": "Stable semantic decision key (e.g. q:v1:<category>:<subject>) to prevent duplicate questions across runs." },
                    "title": { "type": "string" },
                    "context": { "type": "string", "description": "Concrete options, brief evidence/source, and what the user's answer changes." },
                    "asked_date": { "type": "string", "description": "Logical local date YYYY-MM-DD (pass bootstrap.date)." },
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
            "description": "Mark an answered question as processed ONLY AFTER its answer has been incorporated into this run (and any confirmed config/stage updates applied).",
            "inputSchema": {
                "type": "object",
                "required": ["question_id"],
                "properties": {
                    "question_id": { "type": "integer" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "close_question",
            "description": "Retire a pending question without fabricating an answer: 'expired' when a time-bound scheduling/conflict window has passed, or 'dismissed' when no longer relevant. Refuses to overwrite answered/processed decisions.",
            "inputSchema": {
                "type": "object",
                "required": ["question_id", "status"],
                "properties": {
                    "question_id": { "type": "integer" },
                    "status": { "type": "string", "enum": ["dismissed", "expired"] }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "apply_answered_topic_stage",
            "description": "Apply a user-confirmed deal/topic stage change from an answered question directly to tracked_topics.stage (preserving all other watchlist config, tags, and docs). Requires an answered/processed question with non-empty answer and checks expected_current_stage before writing.",
            "inputSchema": {
                "type": "object",
                "required": ["question_id", "topic_slug", "new_stage"],
                "properties": {
                    "question_id": { "type": "integer", "description": "ID of the answered question authorizing this stage update." },
                    "topic_slug": { "type": "string", "description": "Slug in tracked_topics (e.g. 'meticulous', 'tensorlake')." },
                    "expected_current_stage": { "type": ["string", "null"], "description": "Current stage seen in bootstrap.watchlist_stages (null or empty if currently unset)." },
                    "new_stage": { "type": "string", "description": "Confirmed stage value (e.g. 'active', 'diligence', 'post_loi', 'late_stage_ma', 'passed', 'closed')." }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "start_briefing_run",
            "description": "Record the start of a morning, update, or manual briefing run for a YYYY-MM-DD date.",
            "inputSchema": {
                "type": "object",
                "required": ["date", "run_type"],
                "properties": {
                    "date": { "type": "string", "description": "YYYY-MM-DD" },
                    "run_type": { "type": "string", "enum": ["morning", "update", "manual"] },
                    "summary": { "type": "string" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "finish_briefing_run",
            "description": "Mark a briefing run completed, partial (real data written, some domains skipped/errored), or failed with a concise summary.",
            "inputSchema": {
                "type": "object",
                "required": ["run_id"],
                "properties": {
                    "run_id": { "type": "integer" },
                    "status": { "type": "string", "enum": ["completed", "partial", "failed"], "default": "completed" },
                    "summary": { "type": "string" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_briefing_day",
            "description": "Create or update day-level narrative fields (greeting, focus_text, calendar_summary, fun_fact, fun_joke).",
            "inputSchema": {
                "type": "object",
                "required": ["date"],
                "properties": {
                    "date": { "type": "string", "description": "YYYY-MM-DD" },
                    "greeting": { "type": "string" },
                    "focus_text": { "type": "string", "description": "Concise day focus; **bold** key anchors/times; max 3-5 short bullets if listing items." },
                    "calendar_summary": { "type": "string", "description": "Concise schedule overview; **bold** key meetings/times." },
                    "fun_fact": { "type": "string" },
                    "fun_joke": { "type": "string" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "get_day_state",
            "description": "Read the current aggregated state for a briefing date (or latest day) including runs, counts, events, actions, and questions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "Optional YYYY-MM-DD (defaults to latest day)" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "get_event_detail",
            "description": "Read the full detail of a single calendar event by numeric event_id, including objective, talking_points, prior_recap, notes, attendees, prep_doc, deep_briefs, conflicts, updates, tags, and related context.",
            "inputSchema": {
                "type": "object",
                "required": ["event_id"],
                "properties": {
                    "event_id": { "type": "integer", "description": "Numeric calendar event ID." }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "get_period_summary",
            "description": "Aggregate multi-day / weekly review metrics across [from_date, to_date]: meetings & hours, per-tag breakdown, completed vs open carried-over actions, answered questions, and Watchlist Executive Deltas. Ideal for weekly summary skills.",
            "inputSchema": {
                "type": "object",
                "required": ["from_date", "to_date"],
                "properties": {
                    "from_date": { "type": "string", "description": "Inclusive start date YYYY-MM-DD" },
                    "to_date": { "type": "string", "description": "Inclusive end date YYYY-MM-DD" },
                    "tag_ids": { "type": "array", "items": { "type": "integer" }, "description": "Optional tag IDs (OR within namespace, AND across namespaces)" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "search_briefings",
            "description": "Full-text SQLite FTS5 search across past answered questions/decisions, meetings, attendees, deep briefs, actions, emails, Slack, and Watchlist summaries. Use this to look up past user decisions or context before asking a question or making a classification call.",
            "inputSchema": {
                "type": "object",
                "required": ["query"],
                "properties": {
                    "query": { "type": "string" },
                    "date": { "type": "string", "description": "Optional YYYY-MM-DD to scope to one day; omit to search full history." },
                    "limit": { "type": "integer", "default": 20 }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_email_item",
            "description": "Create or update a daily email digest item keyed by (date, external_id).",
            "inputSchema": {
                "type": "object",
                "required": ["date", "external_id", "bucket", "subject", "sender", "summary"],
                "properties": {
                    "date": { "type": "string" },
                    "external_id": { "type": "string" },
                    "bucket": { "type": "string", "enum": ["act_today", "fyi"] },
                    "subject": { "type": "string" },
                    "sender": { "type": "string" },
                    "summary": { "type": "string", "description": "1-2 tight sentences; **bold** the ask, deadline, or key figure. Put URLs in link_url." },
                    "action_needed": { "type": "string", "description": "Plain imperative phrase (<=12 words), no Markdown." },
                    "urgency": { "type": "string", "enum": ["low", "normal", "high", "critical"] },
                    "link_url": { "type": "string" },
                    "thread_id": { "type": "string" },
                    "received_at": { "type": "string", "description": "Optional RFC 3339 with offset or Z" },
                    "tags": { "type": "array", "items": { "type": "string" } }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_slack_channel",
            "description": "Create or update a Slack channel digest for a date, optionally including tagged child messages.",
            "inputSchema": {
                "type": "object",
                "required": ["date", "channel_name"],
                "properties": {
                    "date": { "type": "string" },
                    "channel_name": { "type": "string" },
                    "activity_level": { "type": "string", "enum": ["quiet", "normal", "busy", "urgent"] },
                    "summary": { "type": "string", "description": "1-2 tight sentences; **bold** key decisions or asks. Put URLs in link_url." },
                    "message_count": { "type": "integer" },
                    "link_url": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "messages": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["external_ts", "author", "summary", "posted_at"],
                            "properties": {
                                "external_ts": { "type": "string" },
                                "author": { "type": "string" },
                                "summary": { "type": "string" },
                                "urgency": { "type": "string", "enum": ["low", "normal", "high", "critical"] },
                                "bucket": {
                                    "type": "string",
                                    "enum": ["recent", "rolling", "unanswered", "saved"],
                                    "description": "Message origin bucket: recent (default, last slack_since), rolling (older VIP/deal window), unanswered (awaiting user reply/reaction), saved (Slack is:saved / is:todos)."
                                },
                                "link_url": { "type": "string" },
                                "posted_at": { "type": "string", "description": "RFC 3339 with offset or Z" },
                                "tags": { "type": "array", "items": { "type": "string" } }
                            }
                        }
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_slack_dm",
            "description": "Create or update a Slack direct message highlight keyed by (date, external_id). Use canonical `dm:<conv_id>:<message_ts>` as external_id so hourly carryover reconciliation can jump straight to the conversation.",
            "inputSchema": {
                "type": "object",
                "required": ["date", "external_id", "sender", "summary", "posted_at"],
                "properties": {
                    "date": { "type": "string" },
                    "external_id": { "type": "string", "description": "Canonical stable DM key: dm:<conv_id>:<message_ts> (e.g. dm:D01234567:1733645123.000100)." },
                    "sender": { "type": "string" },
                    "summary": { "type": "string", "description": "1-2 tight sentences; **bold** the ask, deadline, or key figure. Put URLs in link_url." },
                    "action_needed": { "type": "string", "description": "Plain imperative phrase (<=12 words), no Markdown." },
                    "urgency": { "type": "string", "enum": ["low", "normal", "high", "critical"] },
                    "bucket": {
                        "type": "string",
                        "enum": ["recent", "rolling", "unanswered", "saved"],
                        "description": "DM origin bucket: recent (default), rolling, unanswered (awaiting user reply/reaction), saved (Slack is:saved / is:todos)."
                    },
                    "link_url": { "type": "string" },
                    "posted_at": { "type": "string", "description": "RFC 3339 with offset or Z" },
                    "tags": { "type": "array", "items": { "type": "string" } }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_intel_item",
            "description": "Create or update a Research / intelligence item keyed by (date, external_id).",
            "inputSchema": {
                "type": "object",
                "required": ["date", "external_id", "category_slug", "title", "summary"],
                "properties": {
                    "date": { "type": "string" },
                    "external_id": { "type": "string" },
                    "category_slug": { "type": "string" },
                    "category_label": { "type": "string" },
                    "title": { "type": "string" },
                    "summary": { "type": "string", "description": "1-2 tight sentences; **bold** key signal or metric. Put URLs in link_url." },
                    "source_name": { "type": "string" },
                    "link_url": { "type": "string" },
                    "published_at": { "type": "string", "description": "Optional RFC 3339 with offset or Z" },
                    "tags": { "type": "array", "items": { "type": "string" } }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_tracked_topics",
            "description": "List unified Watchlist items (Deals, Projects & Topics) with keywords, Slack matchers, tracking_prompt, cadence, doc_ownership, resolved_doc_path, and latest_update. Defaults to briefs_only=true (items with living brief generation enabled).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "active_only": { "type": "boolean", "default": true },
                    "briefs_only": { "type": "boolean", "default": true },
                    "cadence": { "type": "string", "enum": ["every_run", "daily", "weekly", "on_demand"] }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_topic_update",
            "description": "Publish a short-structured Executive Delta update for a tracked topic. For managed topics, optional long_markdown is written atomically to ~/.yarvis/docs/topics/<slug>.md and indexed in FTS5.",
            "inputSchema": {
                "type": "object",
                "required": ["topic_slug", "headline"],
                "properties": {
                    "topic_slug": { "type": "string" },
                    "date": { "type": "string", "description": "Optional YYYY-MM-DD (defaults to today UTC)" },
                    "headline": { "type": "string", "description": "Plain scannable phrase (<=12 words), no Markdown." },
                    "delta_note": { "type": "string", "description": "1-2 crisp sentences on what changed since latest_update; **bold** the core change." },
                    "bullets": { "type": "array", "items": { "type": "string" }, "description": "2-5 bullets with **bold lead-ins** and inline dates/channels (no leading '-')." },
                    "signal_level": { "type": "string", "enum": ["quiet", "notable", "action_needed"], "default": "notable" },
                    "sources": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["label", "url"],
                            "properties": {
                                "label": { "type": "string" },
                                "url": { "type": "string" }
                            }
                        }
                    },
                    "long_markdown": { "type": "string", "description": "Updated living Markdown brief (written atomically for managed topics; ignored for external topics)." },
                    "run_id": { "type": "integer" },
                    "created_at": { "type": "string", "description": "Optional RFC 3339 timestamp; defaults to now UTC." }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_feedback",
            "description": "Pull in-app contextual feedback & feature requests captured by the user inside Yarvis (including screen route, structured UI context JSON, and optional screenshot paths). Filter by status (e.g. 'approved' or 'new') and/or kind.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "status": { "type": "string", "enum": ["new", "approved", "in_progress", "shipped", "dismissed", "all"] },
                    "kind": { "type": "string", "enum": ["feature", "bug", "polish", "idea", "all"] },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 500 }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "update_feedback_status",
            "description": "Update a captured Yarvis feedback item's status (e.g. 'in_progress' or 'shipped') and optional resolution_note (PR link / commit / decision).",
            "inputSchema": {
                "type": "object",
                "required": ["id", "status"],
                "properties": {
                    "id": { "type": "integer" },
                    "status": { "type": "string", "enum": ["new", "approved", "in_progress", "shipped", "dismissed"] },
                    "resolution_note": { "type": "string" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "scan_local_briefs",
            "description": "Scan native macOS host brief and prep directories (~/claude-chats/company-brief, ~/claude-chats/people-brief, ~/claude-chats/briefings, ~/claude-docs/company-briefings, ~/.yarvis/docs) for matching Markdown files. Always returns canonical host paths plus whether each file is already registered in SQLite (with its doc_id).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Optional company, candidate, date, or filename search string (token-matched, case-insensitive). Omit to list newest files." },
                    "kind": { "type": "string", "enum": ["deep_brief", "prep", "memory", "note", "all"] },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200, "default": 40 }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "read_local_document",
            "description": "Read up to max_chars of a local Markdown document (by registered doc_id OR canonical host path inside the allowlisted brief/docs directories) so the harness can synthesize grounded summaries for deep briefs or read memory.md without container path issues.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "doc_id": { "type": "integer" },
                    "path": { "type": "string" },
                    "max_chars": { "type": "integer", "minimum": 200, "maximum": 32000, "default": 8000 }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "get_run_bootstrap",
            "description": "Single-call compact startup bootstrap replacing 6-7 verbose Phase 0 calls. Deterministically computes run_type (morning|update), today/tomorrow, tiered RFC 3339 lookback windows (slack_since, vip_slack_since, slack_carryover_since, email_since with Smart Weekday Lookback Clamp), cadence-filtered due_topics + full watchlist_stages, compact valid_tags, cached Slack channel IDs, open_slack_carryovers, open_actions, pending_questions + answered_questions + question_counts, pending_instructions, and compact formatting_guidelines.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "Logical briefing date YYYY-MM-DD in active local timezone." },
                    "tz": { "type": "string", "description": "Active IANA timezone (e.g. Europe/Berlin)." },
                    "force_run_type": { "type": "string", "enum": ["morning", "update"] }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "cache_slack_channels",
            "description": "Persist resolved Slack channel IDs (C0.../G0...) into SQLite slack_channel_cache and vip_slack_channels so future runs jump directly to slack_read_channel without slack_search_channels.",
            "inputSchema": {
                "type": "object",
                "required": ["channels"],
                "properties": {
                    "channels": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["channel_name", "channel_id"],
                            "properties": {
                                "channel_name": { "type": "string" },
                                "channel_id": { "type": "string" },
                                "is_private": { "type": "boolean" }
                            }
                        }
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "match_briefs_for_events",
            "description": "Deterministically match all calendar events on date (and optionally tomorrow) against local company briefs, candidate briefs, and recurring prep docs (ignoring old YYYY-MM-DD prefixes). Auto-registers canonical macOS paths in documents and returns matched docs, top excerpts, and unmatched external events in one call.",
            "inputSchema": {
                "type": "object",
                "required": ["date"],
                "properties": {
                    "date": { "type": "string" },
                    "include_tomorrow": { "type": "boolean", "default": true }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "detect_conflicts_for_date",
            "description": "Deterministically detect overlapping timed meetings for date, skipping declined events and company-wide broadcasts (All Hands, Town Hall, etc.), and collapsing N-way stacks into 1 clean conflict per slot while preserving user-resolved conflicts.",
            "inputSchema": {
                "type": "object",
                "required": ["date"],
                "properties": {
                    "date": { "type": "string" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_calendar_events_batch",
            "description": "Batch-upsert multiple calendar events in one call and return a compact receipt (~80 bytes per batch instead of 3.8 KB per event). Optionally runs deterministic conflict clustering across all touched dates.",
            "inputSchema": {
                "type": "object",
                "required": ["events"],
                "properties": {
                    "events": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["date", "external_id", "title", "start_at", "end_at"],
                            "properties": {
                                "date": { "type": "string", "description": "YYYY-MM-DD in active local timezone" },
                                "external_id": { "type": "string", "description": "Google Calendar event id" },
                                "series_id": { "type": "string" },
                                "title": { "type": "string" },
                                "start_at": { "type": "string", "description": "RFC 3339 with offset or Z" },
                                "end_at": { "type": "string", "description": "RFC 3339 with offset or Z" },
                                "event_type": { "type": "string", "enum": ["meeting", "external", "interview", "1on1", "all_day", "focus", "personal", "travel"] },
                                "urgency": { "type": "string", "enum": ["low", "normal", "high", "critical"] },
                                "location": { "type": "string" },
                                "meeting_url": { "type": "string" },
                                "doc_url": { "type": "string" },
                                "calendar_url": { "type": "string" },
                                "objective": { "type": "string", "description": "2-3 sentences max; **bold** the #1 goal, decision, or blocker. No lists/headings." },
                                "talking_points": { "type": "array", "items": { "type": "string" }, "description": "3-5 items starting with a **bold 2-4 word lead-in** (no leading '-' or numbers)." },
                                "prior_recap": { "type": "string", "description": "Reverse-chronological Markdown bullets starting with **bold date** ('- **Dec 8** — takeaway *[Gmail]*'), newest first (~6-10 max). Never a single prose wall. Optional 2-col table for 3+ metrics/loops; inline [links](url) allowed; no headings." },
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
                                            "company": { "type": "string" }
                                        }
                                    }
                                },
                                "tags": { "type": "array", "items": { "type": "string" } },
                                "deep_brief_ids": { "type": "array", "items": { "type": "integer" } }
                            }
                        }
                    },
                    "auto_detect_conflicts": { "type": "boolean", "default": true }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_email_items_batch",
            "description": "Batch-upsert multiple email items in one call and return a compact receipt { written, ids, errors }.",
            "inputSchema": {
                "type": "object",
                "required": ["items"],
                "properties": {
                    "items": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["date", "external_id", "bucket", "subject", "sender", "summary"],
                            "properties": {
                                "date": { "type": "string" },
                                "external_id": { "type": "string", "description": "Gmail thread or message id" },
                                "bucket": { "type": "string", "enum": ["act_today", "fyi"] },
                                "subject": { "type": "string" },
                                "sender": { "type": "string" },
                                "summary": { "type": "string", "description": "1-2 tight sentences; **bold** the ask, deadline, or key figure. Put URLs in link_url." },
                                "action_needed": { "type": "string", "description": "Plain imperative phrase (<=12 words), no Markdown." },
                                "urgency": { "type": "string", "enum": ["low", "normal", "high", "critical"] },
                                "link_url": { "type": "string" },
                                "thread_id": { "type": "string" },
                                "received_at": { "type": "string", "description": "RFC 3339 with offset or Z" },
                                "tags": { "type": "array", "items": { "type": "string" } }
                            }
                        }
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_slack_channels_batch",
            "description": "Batch-upsert multiple Slack channel digests (with nested messages[]) in one call and return a compact receipt { written, ids, messages_written, errors }.",
            "inputSchema": {
                "type": "object",
                "required": ["channels"],
                "properties": {
                    "channels": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["date", "channel_name", "summary"],
                            "properties": {
                                "date": { "type": "string" },
                                "channel_name": { "type": "string" },
                                "activity_level": { "type": "string", "enum": ["quiet", "normal", "busy", "urgent"] },
                                "summary": { "type": "string", "description": "1-2 tight sentences; **bold** key decisions or asks. Put URLs in link_url." },
                                "message_count": { "type": "integer" },
                                "link_url": { "type": "string" },
                                "tags": { "type": "array", "items": { "type": "string" } },
                                "messages": {
                                    "type": "array",
                                    "items": {
                                        "type": "object",
                                        "required": ["external_ts", "author", "summary", "posted_at"],
                                        "properties": {
                                            "external_ts": { "type": "string", "description": "Slack message_ts" },
                                            "author": { "type": "string" },
                                            "summary": { "type": "string" },
                                            "urgency": { "type": "string", "enum": ["low", "normal", "high", "critical"] },
                                            "bucket": {
                                                "type": "string",
                                                "enum": ["recent", "rolling", "unanswered", "saved"],
                                                "description": "recent (default), rolling (older VIP/deal window), unanswered (no reply/reaction from user), or saved (Slack is:saved / is:todos)."
                                            },
                                            "link_url": { "type": "string" },
                                            "posted_at": { "type": "string", "description": "RFC 3339 with offset or Z" },
                                            "tags": { "type": "array", "items": { "type": "string" } }
                                        }
                                    }
                                }
                            }
                        }
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "reconcile_slack_carryovers",
            "description": "Reconcile carried-over Slack items ('unanswered' / 'saved') on hourly update runs. Compares posted_at in `tz` against logical `date`: older carryovers are soft-resolved and removed from today's view + FTS; same-day items are demoted to 'recent' and marked notified so handled items never alert. `resolved_*` only clears 'unanswered' items (confirmed `active_saved_*` bookmarks survive replies/reactions). Omit `active_saved_*` whenever Slack pagination or search coverage was incomplete; pass `[]` only when confirmed zero saved items exist. Never touches 'recent' or 'rolling' rows.",
            "inputSchema": {
                "type": "object",
                "required": ["date"],
                "properties": {
                    "date": { "type": "string", "description": "Logical briefing date YYYY-MM-DD in active local timezone." },
                    "tz": { "type": "string", "description": "Active IANA timezone (e.g. bootstrap.active_timezone) used to determine whether posted_at falls on `date` or an earlier day. Defaults to user_profile.timezone, else UTC." },
                    "resolved_messages": {
                        "type": "array",
                        "description": "Channel messages (bucket='unanswered') the user replied or reacted to in Slack. Reuse `{channel_name, external_ts: external_key}` from bootstrap.open_slack_carryovers[].",
                        "items": {
                            "type": "object",
                            "required": ["channel_name", "external_ts"],
                            "properties": {
                                "channel_name": { "type": "string" },
                                "external_ts": { "type": "string" }
                            },
                            "additionalProperties": false
                        }
                    },
                    "resolved_dm_external_ids": {
                        "type": "array",
                        "description": "DM external_ids (bucket='unanswered') the user replied or reacted to in Slack. Reuse `external_key` verbatim from bootstrap.open_slack_carryovers[].",
                        "items": { "type": "string" }
                    },
                    "active_saved_messages": {
                        "type": "array",
                        "description": "Optional authoritative FULL paginated snapshot of currently saved Slack channel messages (is:saved / is:todos). OMIT if search errored or pagination was incomplete; pass [] only when confirmed empty. Blank keys are rejected.",
                        "items": {
                            "type": "object",
                            "required": ["channel_name", "external_ts"],
                            "properties": {
                                "channel_name": { "type": "string" },
                                "external_ts": { "type": "string" }
                            },
                            "additionalProperties": false
                        }
                    },
                    "active_saved_dm_external_ids": {
                        "type": "array",
                        "description": "Optional authoritative FULL paginated snapshot of currently saved Slack DM external_ids (is:saved / is:todos). OMIT if search errored or pagination was incomplete; pass [] only when confirmed empty. Blank keys are rejected.",
                        "items": { "type": "string" }
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_intel_items_batch",
            "description": "Batch-upsert multiple daily intelligence items in one call and return a compact receipt { written, ids, errors }.",
            "inputSchema": {
                "type": "object",
                "required": ["items"],
                "properties": {
                    "items": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["date", "external_id", "category_slug", "title", "summary"],
                            "properties": {
                                "date": { "type": "string" },
                                "external_id": { "type": "string" },
                                "category_slug": { "type": "string" },
                                "category_label": { "type": "string" },
                                "title": { "type": "string" },
                                "summary": { "type": "string" },
                                "source_name": { "type": "string" },
                                "link_url": { "type": "string" },
                                "published_at": { "type": "string", "description": "RFC 3339 with offset or Z" },
                                "tags": { "type": "array", "items": { "type": "string" } }
                            }
                        }
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "upsert_actions_batch",
            "description": "Batch-upsert multiple durable action items in one call (create by title/external_key, or update existing rows in place by id or external_key) and return a compact receipt { written, ids, errors }.",
            "inputSchema": {
                "type": "object",
                "required": ["items"],
                "properties": {
                    "items": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "properties": {
                                "id": { "type": "integer", "description": "Optional existing action_items.id to update in place (e.g. backfilling source_url/source_label)." },
                                "external_key": { "type": "string", "description": "Stable idempotency slug (recommended)" },
                                "title": { "type": "string" },
                                "details": { "type": "string" },
                                "source": { "type": "string", "enum": ["email", "slack", "calendar", "manual", "research", "doc", "tracker"] },
                                "source_url": { "type": "string", "description": "Optional (highly recommended): direct permalink to the source Slack message/channel, Gmail thread, doc, or meeting." },
                                "source_label": { "type": "string", "description": "Optional short display label (e.g. '#corpdev-deals', 'Gmail', 'Doc', 'Granola')." },
                                "urgency": { "type": "string", "enum": ["low", "normal", "high", "critical"] },
                                "due_date": { "type": "string" },
                                "event_id": { "type": "integer" },
                                "first_seen_date": { "type": "string" },
                                "tags": { "type": "array", "items": { "type": "string" } }
                            }
                        }
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "filter_candidates",
            "description": "Reply-safe deterministic pre-filter for Gmail threads or Slack DMs. Drops configured auto-file noise and unchanged already-stored items, while ALWAYS keeping new items, threads with a newer reply (latest_at > stored), and items with missing timestamps (fail-open).",
            "inputSchema": {
                "type": "object",
                "required": ["kind", "candidates"],
                "properties": {
                    "kind": { "type": "string", "enum": ["email", "slack_dm"] },
                    "candidates": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["external_id"],
                            "properties": {
                                "external_id": { "type": "string" },
                                "subject": { "type": "string" },
                                "sender": { "type": "string" },
                                "latest_at": { "type": "string", "description": "RFC 3339 timestamp of the newest message on the thread (omit if unknown to fail-open)" }
                            }
                        }
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "attach_event_updates_batch",
            "description": "Batch-attach meeting-relevant Slack/Email updates to calendar events in Phase 4 (after Calendar has written all events). Targets each event by event_id, (date + event_external_id), or fuzzy case-insensitive event_title_hint.",
            "inputSchema": {
                "type": "object",
                "required": ["updates"],
                "properties": {
                    "updates": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["source", "title", "summary"],
                            "properties": {
                                "date": { "type": "string" },
                                "event_id": { "type": "integer" },
                                "event_external_id": { "type": "string" },
                                "event_title_hint": { "type": "string", "description": "Fuzzy meeting title hint (e.g. 'Wiz', 'Timberlake') when event_id is unknown" },
                                "run_id": { "type": "integer" },
                                "source": { "type": "string", "enum": ["slack", "email", "calendar", "note"] },
                                "title": { "type": "string" },
                                "summary": { "type": "string", "description": "1-3 crisp lines or 2-3 tight bullets; **bold** key deltas/numbers. Put URLs in link_url, not inline." },
                                "link_url": { "type": "string" },
                                "created_at": { "type": "string" }
                            }
                        }
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "sync_calendar_gws",
            "description": "Deterministic local Google Calendar sync via read-only `gws` CLI ($0 LLM cost for Calendar JSON). Fetches today + tomorrow, maps attendees/RSVPs, filters personal blocks, collapses duplicate travel, writes straight to SQLite, runs clustered conflict detection, and runs match_briefs_for_events (auto-linking prep_doc_id) — returning a compact ~2 KB summary.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "date": { "type": "string", "description": "Logical date YYYY-MM-DD in active local timezone" },
                    "tz": { "type": "string", "description": "Active IANA timezone (e.g. Europe/Berlin)" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "fetch_gmail_delta_gws",
            "description": "Deterministic local Gmail pre-collector via read-only `gws` CLI. Fetches threads since watermark, applies reply-safe filter_candidates (drops auto-file noise & unchanged threads, keeps new & new_reply threads), reads ONLY the latest message body per thread (zero oversized-thread failures), strips HTML & quoted reply chains, and returns a compact clean text digest ready for LLM triage.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "since": { "type": "string", "description": "RFC 3339 lower bound (defaults to bootstrap email_since)" },
                    "max_threads": { "type": "integer", "minimum": 1, "maximum": 50, "default": 25 },
                    "extra_queries": { "type": "array", "items": { "type": "string" }, "description": "Optional extra Gmail search queries (e.g. active deal names)" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "run_doctor",
            "description": "Run full Yarvis environment health checks PLUS Cowork session diagnostics: binary/app version alignment, SQLite WAL & cached Slack ID coverage, gws OAuth & scopes (optional live API probe), Claude Desktop MCP config & stale process check, skill/schedule version alignment, brief folders, and recent Cowork session errors/compactions/token trends so Claude can diagnose skill issues.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "live": { "type": "boolean", "default": false, "description": "Also run live read-only Calendar & Gmail API probes via gws" },
                    "include_sessions": { "type": "boolean", "default": true, "description": "Analyze recent Cowork daily-dashboard session logs for tool errors, compactions, warnings & skill drift" },
                    "session_limit": { "type": "integer", "minimum": 1, "maximum": 15, "default": 5 }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "list_claude_instructions",
            "description": "List user-entered per-item or global instructions for Claude (next_run one-shots and recurring preferences). Also returned automatically in get_run_bootstrap.pending_instructions.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "entity_type": { "type": "string", "enum": ["calendar_event", "email_item", "slack_channel", "slack_message", "slack_dm", "tracked_topic", "action_item", "global", "all"] },
                    "entity_id": { "type": "integer" },
                    "status": { "type": "string", "enum": ["pending", "applied", "dismissed", "all"] }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "mark_instruction_applied",
            "description": "Mark a user Claude instruction applied after acting on it during the run. One-shot (next_run) instructions transition to status='applied'; recurring instructions record applied_at and applied_note while staying active for future runs.",
            "inputSchema": {
                "type": "object",
                "required": ["id"],
                "properties": {
                    "id": { "type": "integer" },
                    "note": { "type": "string", "description": "Short summary of what was added or changed" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "ask_tracker_list",
            "description": "List all configured Executive Ask Trackers (slug, display_name, person_name, role_label, email, slack_user_id, aliases, exclude_names, ask_count, open_count).",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "active_only": { "type": "boolean", "default": true }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "ask_tracker_get_recheck",
            "description": "Single-call startup for any Executive Ask Tracker (oli, bharat, alexis, sesh, ...). Returns principal identity (person_name, email, slack_user_id, aliases, exclude_names), cursors, window, live asks, unseen_notes, known_ids, existing_topics & unknown_people.",
            "inputSchema": {
                "type": "object",
                "required": ["tracker"],
                "properties": {
                    "tracker": { "type": "string", "description": "Tracker slug (e.g. 'oli', 'bharat', 'alexis', 'sesh')" },
                    "include_stale": { "type": "boolean", "default": false }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "ask_tracker_list_asks",
            "description": "Read full stored asks for a tracker (including closed answered/passed/fyi asks, summaries, responses, and follow-up notes). Use only_missing_fields=true to audit blank ask_date, unresolved owner_group='other', blank summary, or replied-but-open asks before patching.",
            "inputSchema": {
                "type": "object",
                "required": ["tracker"],
                "properties": {
                    "tracker": { "type": "string", "description": "Tracker slug (e.g. 'oli', 'bharat', 'alexis', 'sesh', 'erhan')" },
                    "include_closed": { "type": "boolean", "default": true, "description": "Include answered, passed, and fyi asks (default true)." },
                    "only_missing_fields": { "type": "boolean", "default": false, "description": "If true, return only asks missing ask_date, with owner_group='other', missing summary, or open with existing responses." },
                    "ids": { "type": "array", "items": { "type": "string" }, "description": "Optional list of specific ask IDs to fetch." },
                    "limit": { "type": "integer", "default": 100, "maximum": 500 }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "ask_tracker_merge_delta",
            "description": "Atomically merge an incremental or sweep delta for a specific Executive Ask Tracker. Accepts canonical snake_case (ask_date, owner_group, owner_title, ask_type, last_activity, next_step, followup_notes) as well as camelCase and short legacy aliases. Never wipes existing responses/summary/quote on partial upsert; reports unknown patch keys in problems[]. Cursors advance monotonically unless reset_cursors=true.",
            "inputSchema": {
                "type": "object",
                "required": ["tracker", "delta"],
                "properties": {
                    "tracker": { "type": "string" },
                    "delta": {
                        "type": "object",
                        "properties": {
                            "kind": { "type": "string", "enum": ["incremental", "sweep"], "default": "incremental" },
                            "cursors": { "type": "object", "description": "Source dates (YYYY-MM-DD) for sources fully scanned through today: { gmail, slack, granola }." },
                            "reset_cursors": { "type": "boolean", "default": false, "description": "Set true ONLY when intentionally rewinding a source cursor to an earlier date." },
                            "upserts": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "required": ["id"],
                                    "properties": {
                                        "id": { "type": "string" },
                                        "source": { "type": "string", "enum": ["gmail", "slack", "granola"] },
                                        "source_id": { "type": "string" },
                                        "source_link": { "type": "string", "description": "Optional (highly recommended): direct permalink to the source message, Slack thread, Gmail thread, or Granola meeting (also accepts url / sourceLink; auto-derived for Slack/Gmail/Granola IDs when omitted)." },
                                        "url": { "type": "string", "description": "Alias for source_link." },
                                        "subject": { "type": "string" },
                                        "topic": { "type": "string" },
                                        "theme": { "type": "string" },
                                        "company": { "type": "string" },
                                        "ask_date": { "type": "string", "description": "YYYY-MM-DD (also accepts date / askDate)" },
                                        "ask_type": { "type": "string", "description": "request | question | fyi (also accepts type)" },
                                        "summary": { "type": "string" },
                                        "quote": { "type": "string" },
                                        "to": { "type": "array", "items": { "type": "string" } },
                                        "owner": { "type": "string" },
                                        "owner_title": { "type": "string" },
                                        "owner_group": { "type": "string", "enum": ["corpdev", "product", "eng", "sales", "other"], "description": "Also accepts group / ownerGroup" },
                                        "state": { "type": "string", "enum": ["open", "in_progress", "answered", "passed", "fyi"] },
                                        "interest": { "type": "string", "enum": ["high", "medium", "low"] },
                                        "last_activity": { "type": "string", "description": "YYYY-MM-DD (also accepts last / lastActivity)" },
                                        "next_step": { "type": "string" },
                                        "responses": { "type": "array", "items": { "type": "object" } },
                                        "followups": { "type": "array", "items": { "type": "string" } },
                                        "followup_notes": { "type": "array", "items": { "type": "string" } },
                                        "aliases": { "type": "array", "items": { "type": "string" } }
                                    }
                                }
                            },
                            "patches": {
                                "type": "array",
                                "items": {
                                    "type": "object",
                                    "required": ["id"],
                                    "properties": {
                                        "id": { "type": "string" },
                                        "set": { "type": "object", "description": "Any of: state, ask_date, subject, quote, ask_type, topic, theme, company, summary, owner, owner_title, owner_group, interest, last_activity, next_step, reaction, source_link (or url)." },
                                        "add_responses": { "type": "array", "items": { "type": "object" } },
                                        "add_followup_notes": { "type": "array", "items": { "type": "string" } },
                                        "add_aliases": { "type": "array", "items": { "type": "string" } }
                                    }
                                }
                            },
                            "updates": { "type": "array", "items": { "type": "object" } },
                            "notes_seen": { "type": "array", "items": { "type": "string" } },
                            "problems": { "type": "array", "items": { "type": "string" } }
                        }
                    }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "ask_tracker_get_status",
            "description": "Show status counts, cursors, unknown people count, unseen notes, and last run for a specific Executive Ask Tracker (defaults to 'oli').",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "tracker": { "type": "string", "default": "oli" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "ask_tracker_update_identity",
            "description": "Cache a newly resolved email and/or Slack user ID (U...) onto an existing Executive Ask Tracker so future runs skip user lookup.",
            "inputSchema": {
                "type": "object",
                "required": ["tracker"],
                "properties": {
                    "tracker": { "type": "string" },
                    "email": { "type": "string" },
                    "slack_user_id": { "type": "string" }
                },
                "additionalProperties": false
            }
        }),
        json!({
            "name": "ask_tracker_list_unknown_people",
            "description": "List names referenced across any Executive Ask Tracker that do not yet have a group assignment in the shared people directory.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        }),
        json!({
            "name": "ask_tracker_set_people",
            "description": "Batch-assign groups (corpdev|product|eng|sales|other|exec) and optional titles/basis/notes in the shared Executive Ask Tracker people directory.",
            "inputSchema": {
                "type": "object",
                "required": ["people"],
                "properties": {
                    "people": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["name", "group"],
                            "properties": {
                                "name": { "type": "string" },
                                "group": { "type": "string", "enum": ["corpdev", "product", "eng", "sales", "other", "exec"] },
                                "title": { "type": "string" },
                                "basis": { "type": "string" },
                                "notes": { "type": "string" }
                            }
                        }
                    }
                },
                "additionalProperties": false
            }
        }),
    ];
    json!({ "tools": tools })
}

pub fn handle_request(req: &Value, db_path: &Path) -> Option<Value> {
    let default_docs = default_managed_docs_dir();
    handle_request_with_docs(req, db_path, &default_docs)
}

pub fn handle_request_with_docs(
    req: &Value,
    db_path: &Path,
    managed_docs_dir: &Path,
) -> Option<Value> {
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
                "get_harness_config" => {
                    let include_inactive = args
                        .get("include_inactive")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    open_and_migrate(db_path)
                        .and_then(|c| get_harness_config(&c, managed_docs_dir, !include_inactive))
                        .map_err(|e| (-32000, e.to_string()))
                        .and_then(|cfg| text_result(&cfg))
                }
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
                            .and_then(|c| upsert_deep_brief_with_docs(&c, managed_docs_dir, &input))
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
                "close_question" => {
                    let qid = args
                        .get("question_id")
                        .and_then(Value::as_i64)
                        .ok_or_else(|| (-32602, "Missing integer question_id".to_string()));
                    let status = args
                        .get("status")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    qid.and_then(|id| {
                        open_and_migrate(db_path)
                            .and_then(|c| close_question(&c, id, status))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|q| text_result(&q))
                    })
                }
                "apply_answered_topic_stage" => {
                    parse_args::<ApplyAnsweredTopicStageInput>(args).and_then(|input| {
                        open_and_migrate(db_path)
                            .and_then(|c| apply_answered_topic_stage(&c, &input))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|res| text_result(&res))
                    })
                }
                "start_briefing_run" => {
                    let date = args.get("date").and_then(Value::as_str).unwrap_or("");
                    let run_type = args.get("run_type").and_then(Value::as_str).unwrap_or("");
                    let summary = args.get("summary").and_then(Value::as_str);
                    open_and_migrate(db_path)
                        .and_then(|c| start_briefing_run(&c, date, run_type, summary))
                        .map_err(|e| (-32602, e.to_string()))
                        .and_then(|r| text_result(&r))
                }
                "finish_briefing_run" => {
                    let run_id = args
                        .get("run_id")
                        .and_then(Value::as_i64)
                        .ok_or_else(|| (-32602, "Missing integer run_id".to_string()));
                    let status = args.get("status").and_then(Value::as_str);
                    let summary = args.get("summary").and_then(Value::as_str);
                    run_id.and_then(|id| {
                        open_and_migrate(db_path)
                            .and_then(|c| finish_briefing_run(&c, id, status, summary))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|r| text_result(&r))
                    })
                }
                "upsert_briefing_day" => {
                    parse_args::<UpsertBriefingDayInput>(args).and_then(|input| {
                        open_and_migrate(db_path)
                            .and_then(|c| upsert_briefing_day(&c, &input))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|d| text_result(&d))
                    })
                }
                "get_day_state" => {
                    let date = args.get("date").and_then(Value::as_str);
                    open_and_migrate(db_path)
                        .and_then(|c| get_day_overview(&c, date, &[]))
                        .map_err(|e| (-32000, e.to_string()))
                        .and_then(|ov| text_result(&ov))
                }
                "get_event_detail" => {
                    let event_id = args
                        .get("event_id")
                        .and_then(Value::as_i64)
                        .ok_or_else(|| (-32602, "event_id (integer) is required".to_string()));
                    event_id.and_then(|eid| {
                        open_and_migrate(db_path)
                            .and_then(|c| get_event_detail(&c, eid))
                            .map_err(|e| (-32000, e.to_string()))
                            .and_then(|detail| match detail {
                                Some(d) => text_result(&d),
                                None => Err((-32602, format!("Calendar event {eid} not found"))),
                            })
                    })
                }
                "get_period_summary" => {
                    let from_date = args.get("from_date").and_then(Value::as_str).unwrap_or("");
                    let to_date = args.get("to_date").and_then(Value::as_str).unwrap_or("");
                    let tag_ids: Vec<i64> = args
                        .get("tag_ids")
                        .and_then(Value::as_array)
                        .map(|arr| arr.iter().filter_map(Value::as_i64).collect())
                        .unwrap_or_default();
                    open_and_migrate(db_path)
                        .and_then(|c| {
                            get_period_summary(&c, managed_docs_dir, from_date, to_date, &tag_ids)
                        })
                        .map_err(|e| (-32602, e.to_string()))
                        .and_then(|sum| text_result(&sum))
                }
                "search_briefings" => {
                    let query = args.get("query").and_then(Value::as_str).unwrap_or("");
                    let date = args.get("date").and_then(Value::as_str);
                    let limit = args
                        .get("limit")
                        .and_then(Value::as_u64)
                        .unwrap_or(20) as usize;
                    open_and_migrate(db_path)
                        .and_then(|c| search_fts(&c, query, date, limit))
                        .map_err(|e| (-32000, e.to_string()))
                        .and_then(|hits| text_result(&hits))
                }
                "upsert_email_item" => {
                    parse_args::<UpsertEmailItemInput>(args).and_then(|input| {
                        open_and_migrate(db_path)
                            .and_then(|c| upsert_email_item(&c, &input))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|em| text_result(&em))
                    })
                }
                "upsert_slack_channel" => {
                    parse_args::<UpsertSlackChannelInput>(args).and_then(|input| {
                        open_and_migrate(db_path)
                            .and_then(|c| upsert_slack_channel(&c, &input))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|ch| text_result(&ch))
                    })
                }
                "upsert_slack_dm" => parse_args::<UpsertSlackDmInput>(args).and_then(|input| {
                    open_and_migrate(db_path)
                        .and_then(|c| upsert_slack_dm(&c, &input))
                        .map_err(|e| (-32602, e.to_string()))
                        .and_then(|dm| text_result(&dm))
                }),
                "upsert_intel_item" => {
                    parse_args::<UpsertIntelItemInput>(args).and_then(|input| {
                        open_and_migrate(db_path)
                            .and_then(|c| upsert_intel_item(&c, &input))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|it| text_result(&it))
                    })
                }
                "list_tracked_topics" => {
                    let active_only = args
                        .get("active_only")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let briefs_only = args
                        .get("briefs_only")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let cadence = args.get("cadence").and_then(Value::as_str);
                    open_and_migrate(db_path)
                        .and_then(|c| {
                            list_tracked_topics(
                                &c,
                                managed_docs_dir,
                                active_only,
                                briefs_only,
                                cadence,
                                &[],
                            )
                        })
                        .map_err(|e| (-32000, e.to_string()))
                        .and_then(|items| text_result(&items))
                }
                "upsert_topic_update" => {
                    parse_args::<UpsertTopicUpdateInput>(args).and_then(|input| {
                        open_and_migrate(db_path)
                            .and_then(|c| upsert_topic_update(&c, managed_docs_dir, &input))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|rec| text_result(&rec))
                    })
                }
                "list_feedback" => {
                    #[derive(serde::Deserialize)]
                    struct ListFeedbackArgs {
                        status: Option<String>,
                        kind: Option<String>,
                        limit: Option<i64>,
                    }
                    parse_args::<ListFeedbackArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| {
                                list_feedback(&c, a.status.as_deref(), a.kind.as_deref(), a.limit)
                            })
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|items| text_result(&items))
                    })
                }
                "update_feedback_status" => {
                    #[derive(serde::Deserialize)]
                    struct UpdateFeedbackStatusArgs {
                        id: i64,
                        status: String,
                        resolution_note: Option<String>,
                    }
                    parse_args::<UpdateFeedbackStatusArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| {
                                update_feedback(
                                    &c,
                                    a.id,
                                    &UpdateFeedbackInput {
                                        status: Some(a.status),
                                        resolution_note: a.resolution_note,
                                        ..Default::default()
                                    },
                                )
                            })
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|rec| text_result(&rec))
                    })
                }
                "scan_local_briefs" => {
                    #[derive(serde::Deserialize)]
                    struct ScanLocalBriefsArgs {
                        query: Option<String>,
                        kind: Option<String>,
                        limit: Option<usize>,
                    }
                    parse_args::<ScanLocalBriefsArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| {
                                scan_local_briefs(
                                    &c,
                                    managed_docs_dir,
                                    a.query.as_deref(),
                                    a.kind.as_deref(),
                                    a.limit.unwrap_or(40),
                                )
                            })
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|items| text_result(&items))
                    })
                }
                "read_local_document" => {
                    #[derive(serde::Deserialize)]
                    struct ReadLocalDocumentArgs {
                        doc_id: Option<i64>,
                        path: Option<String>,
                        max_chars: Option<usize>,
                    }
                    parse_args::<ReadLocalDocumentArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| {
                                read_local_document_snippet(
                                    &c,
                                    managed_docs_dir,
                                    a.doc_id,
                                    a.path.as_deref(),
                                    a.max_chars.unwrap_or(8000),
                                )
                            })
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|snippet| text_result(&snippet))
                    })
                }
                "get_run_bootstrap" => {
                    #[derive(serde::Deserialize)]
                    struct BootstrapArgs {
                        date: Option<String>,
                        tz: Option<String>,
                        force_run_type: Option<String>,
                    }
                    parse_args::<BootstrapArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| {
                                get_run_bootstrap(
                                    &c,
                                    managed_docs_dir,
                                    a.date.as_deref(),
                                    a.tz.as_deref(),
                                    a.force_run_type.as_deref(),
                                )
                            })
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|b| text_result(&b))
                    })
                }
                "cache_slack_channels" => {
                    #[derive(serde::Deserialize)]
                    struct CacheArgs {
                        channels: Vec<SlackChannelCacheInput>,
                    }
                    parse_args::<CacheArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| cache_slack_channels(&c, &a.channels))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|saved| text_result(&json!({ "cached": saved })))
                    })
                }
                "match_briefs_for_events" => {
                    #[derive(serde::Deserialize)]
                    struct MatchArgs {
                        date: String,
                        include_tomorrow: Option<bool>,
                    }
                    parse_args::<MatchArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| {
                                match_briefs_for_events(
                                    &c,
                                    managed_docs_dir,
                                    &a.date,
                                    a.include_tomorrow.unwrap_or(true),
                                )
                            })
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|rep| text_result(&rep))
                    })
                }
                "detect_conflicts_for_date" => args
                    .get("date")
                    .and_then(Value::as_str)
                    .ok_or_else(|| (-32602, "Missing required string 'date'".to_string()))
                    .and_then(|date| {
                        open_and_migrate(db_path)
                            .and_then(|c| detect_and_upsert_conflicts(&c, date))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|conflicts| {
                                text_result(&json!({
                                    "date": date,
                                    "conflicts_detected": conflicts.len(),
                                    "conflicts": conflicts
                                }))
                            })
                    }),
                "upsert_calendar_events_batch" => {
                    #[derive(serde::Deserialize)]
                    struct BatchEventsArgs {
                        events: Vec<UpsertCalendarEventInput>,
                        auto_detect_conflicts: Option<bool>,
                    }
                    parse_args::<BatchEventsArgs>(args).and_then(|a| {
                        let conn = open_and_migrate(db_path)
                            .map_err(|e| (-32000, e.to_string()))?;
                        let mut ids = Vec::new();
                        let mut touched_dates = std::collections::BTreeSet::new();
                        let mut errors = Vec::new();
                        for (idx, ev) in a.events.iter().enumerate() {
                            match upsert_calendar_event(&conn, ev) {
                                Ok(rec) => {
                                    ids.push(rec.id);
                                    touched_dates.insert(rec.date);
                                }
                                Err(e) => {
                                    errors.push(json!({
                                        "index": idx,
                                        "title": ev.title,
                                        "error": e.to_string()
                                    }));
                                }
                            }
                        }
                        let mut conflicts_detected = 0usize;
                        if a.auto_detect_conflicts.unwrap_or(true) {
                            for d in &touched_dates {
                                match detect_and_upsert_conflicts(&conn, d) {
                                    Ok(c) => conflicts_detected += c.len(),
                                    Err(e) => errors.push(json!({
                                        "date": d,
                                        "error": format!("conflict detection failed: {e}")
                                    })),
                                }
                            }
                        }
                        text_result(&json!({
                            "written": ids.len(),
                            "ids": ids,
                            "dates": touched_dates.into_iter().collect::<Vec<_>>(),
                            "conflicts_detected": conflicts_detected,
                            "errors": errors
                        }))
                    })
                }
                "upsert_email_items_batch" => {
                    #[derive(serde::Deserialize)]
                    struct BatchEmailsArgs {
                        items: Vec<UpsertEmailItemInput>,
                    }
                    parse_args::<BatchEmailsArgs>(args).and_then(|a| {
                        let conn = open_and_migrate(db_path)
                            .map_err(|e| (-32000, e.to_string()))?;
                        let mut ids = Vec::new();
                        let mut errors = Vec::new();
                        for (idx, item) in a.items.iter().enumerate() {
                            match upsert_email_item(&conn, item) {
                                Ok(rec) => ids.push(rec.id),
                                Err(e) => errors.push(json!({
                                    "index": idx,
                                    "subject": item.subject,
                                    "error": e.to_string()
                                })),
                            }
                        }
                        text_result(&json!({
                            "written": ids.len(),
                            "ids": ids,
                            "errors": errors
                        }))
                    })
                }
                "upsert_slack_channels_batch" => {
                    #[derive(serde::Deserialize)]
                    struct BatchSlackArgs {
                        channels: Vec<UpsertSlackChannelInput>,
                    }
                    parse_args::<BatchSlackArgs>(args).and_then(|a| {
                        let conn = open_and_migrate(db_path)
                            .map_err(|e| (-32000, e.to_string()))?;
                        let mut ids = Vec::new();
                        let mut messages_written = 0usize;
                        let mut errors = Vec::new();
                        for (idx, ch) in a.channels.iter().enumerate() {
                            match upsert_slack_channel(&conn, ch) {
                                Ok(rec) => {
                                    ids.push(rec.id);
                                    messages_written += rec.messages.len();
                                }
                                Err(e) => errors.push(json!({
                                    "index": idx,
                                    "channel_name": ch.channel_name,
                                    "error": e.to_string()
                                })),
                            }
                        }
                        text_result(&json!({
                            "written": ids.len(),
                            "ids": ids,
                            "messages_written": messages_written,
                            "errors": errors
                        }))
                    })
                }
                "reconcile_slack_carryovers" => {
                    parse_args::<ReconcileSlackCarryoversInput>(args).and_then(|input| {
                        open_and_migrate(db_path)
                            .and_then(|c| reconcile_slack_carryovers(&c, &input))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|rep| text_result(&rep))
                    })
                }
                "upsert_intel_items_batch" => {
                    #[derive(serde::Deserialize)]
                    struct BatchIntelArgs {
                        items: Vec<UpsertIntelItemInput>,
                    }
                    parse_args::<BatchIntelArgs>(args).and_then(|a| {
                        let conn = open_and_migrate(db_path)
                            .map_err(|e| (-32000, e.to_string()))?;
                        let mut ids = Vec::new();
                        let mut errors = Vec::new();
                        for (idx, item) in a.items.iter().enumerate() {
                            match upsert_intel_item(&conn, item) {
                                Ok(rec) => ids.push(rec.id),
                                Err(e) => errors.push(json!({
                                    "index": idx,
                                    "title": item.title,
                                    "error": e.to_string()
                                })),
                            }
                        }
                        text_result(&json!({
                            "written": ids.len(),
                            "ids": ids,
                            "errors": errors
                        }))
                    })
                }
                "upsert_actions_batch" => {
                    #[derive(serde::Deserialize)]
                    struct BatchActionsArgs {
                        items: Vec<UpsertActionItemInput>,
                    }
                    parse_args::<BatchActionsArgs>(args).and_then(|a| {
                        let conn = open_and_migrate(db_path)
                            .map_err(|e| (-32000, e.to_string()))?;
                        let mut ids = Vec::new();
                        let mut errors = Vec::new();
                        for (idx, item) in a.items.iter().enumerate() {
                            match upsert_action_item(&conn, item) {
                                Ok(rec) => ids.push(rec.id),
                                Err(e) => errors.push(json!({
                                    "index": idx,
                                    "title": item.title,
                                    "error": e.to_string()
                                })),
                            }
                        }
                        text_result(&json!({
                            "written": ids.len(),
                            "ids": ids,
                            "errors": errors
                        }))
                    })
                }
                "filter_candidates" => {
                    #[derive(serde::Deserialize)]
                    struct FilterArgs {
                        kind: String,
                        candidates: Vec<CandidateItemInput>,
                    }
                    parse_args::<FilterArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| {
                                filter_candidates(&c, managed_docs_dir, &a.kind, &a.candidates)
                            })
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|rep| text_result(&rep))
                    })
                }
                "attach_event_updates_batch" => {
                    #[derive(serde::Deserialize)]
                    struct AttachArgs {
                        updates: Vec<AttachEventUpdateBatchItem>,
                    }
                    parse_args::<AttachArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| attach_event_updates_batch(&c, &a.updates))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|rep| text_result(&rep))
                    })
                }
                "sync_calendar_gws" => {
                    #[derive(serde::Deserialize)]
                    struct SyncCalArgs {
                        date: Option<String>,
                        tz: Option<String>,
                    }
                    parse_args::<SyncCalArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| {
                                sync_calendar_gws(
                                    &c,
                                    managed_docs_dir,
                                    a.date.as_deref(),
                                    a.tz.as_deref(),
                                )
                            })
                            .map_err(|e| (-32000, e.to_string()))
                            .and_then(|rep| text_result(&rep))
                    })
                }
                "fetch_gmail_delta_gws" => {
                    #[derive(serde::Deserialize)]
                    struct GmailDeltaArgs {
                        since: Option<String>,
                        max_threads: Option<usize>,
                        #[serde(default)]
                        extra_queries: Vec<String>,
                    }
                    parse_args::<GmailDeltaArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| {
                                fetch_gmail_delta_gws(
                                    &c,
                                    managed_docs_dir,
                                    a.since.as_deref(),
                                    a.max_threads.unwrap_or(25),
                                    &a.extra_queries,
                                )
                            })
                            .map_err(|e| (-32000, e.to_string()))
                            .and_then(|rep| text_result(&rep))
                    })
                }
                "run_doctor" => {
                    let live = args.get("live").and_then(Value::as_bool).unwrap_or(false);
                    let include_sessions = args
                        .get("include_sessions")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    let session_limit = args
                        .get("session_limit")
                        .and_then(Value::as_u64)
                        .unwrap_or(5) as usize;
                    let rep = run_doctor_with_sessions(
                        db_path,
                        managed_docs_dir,
                        live,
                        include_sessions,
                        session_limit,
                    );
                    text_result(&rep)
                }
                "list_claude_instructions" => {
                    #[derive(serde::Deserialize)]
                    struct ListInstArgs {
                        entity_type: Option<String>,
                        entity_id: Option<i64>,
                        status: Option<String>,
                    }
                    parse_args::<ListInstArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| {
                                list_instructions(
                                    &c,
                                    a.entity_type.as_deref(),
                                    a.entity_id,
                                    a.status.as_deref(),
                                )
                            })
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|items| text_result(&items))
                    })
                }
                "mark_instruction_applied" => {
                    #[derive(serde::Deserialize)]
                    struct ApplyInstArgs {
                        id: i64,
                        note: Option<String>,
                    }
                    parse_args::<ApplyInstArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| mark_instruction_applied(&c, a.id, a.note.as_deref()))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|rec| text_result(&rec))
                    })
                }
                "ask_tracker_get_recheck" => {
                    let tracker = args
                        .get("tracker")
                        .and_then(Value::as_str)
                        .unwrap_or(DEFAULT_TRACKER_SLUG);
                    let include_stale = args
                        .get("include_stale")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    open_and_migrate(db_path)
                        .and_then(|c| get_tracker_recheck(&c, tracker, include_stale))
                        .map_err(|e| (-32602, e.to_string()))
                        .and_then(|rec| text_result(&rec))
                }
                "ask_tracker_merge_delta" => {
                    let tracker = args
                        .get("tracker")
                        .and_then(Value::as_str)
                        .unwrap_or(DEFAULT_TRACKER_SLUG);
                    let delta = args
                        .get("delta")
                        .ok_or_else(|| (-32602, "Missing required 'delta' object".to_string()));
                    delta.and_then(|d| {
                        open_and_migrate(db_path)
                            .and_then(|c| merge_tracker_delta(&c, tracker, d))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|rep| text_result(&rep))
                    })
                }
                "ask_tracker_list_unknown_people" => open_and_migrate(db_path)
                    .and_then(|c| list_tracker_unknown_people(&c))
                    .map_err(|e| (-32000, e.to_string()))
                    .and_then(|ppl| text_result(&ppl)),
                "ask_tracker_list_asks" => {
                    let tracker = args
                        .get("tracker")
                        .and_then(Value::as_str)
                        .ok_or_else(|| (-32602, "Missing required 'tracker'".to_string()));
                    tracker.and_then(|slug| {
                        let filter = ListTrackerAsksFilter {
                            tracker_slug: slug.to_string(),
                            include_closed: args
                                .get("include_closed")
                                .and_then(Value::as_bool)
                                .unwrap_or(true),
                            only_missing_fields: args
                                .get("only_missing_fields")
                                .and_then(Value::as_bool)
                                .unwrap_or(false),
                            ids: args
                                .get("ids")
                                .and_then(Value::as_array)
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(Value::as_str)
                                        .map(str::to_string)
                                        .collect()
                                })
                                .unwrap_or_default(),
                            limit: args
                                .get("limit")
                                .and_then(Value::as_u64)
                                .map(|n| n as usize)
                                .unwrap_or(100),
                        };
                        open_and_migrate(db_path)
                            .and_then(|c| list_tracker_asks_filtered(&c, &filter))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|list| text_result(&list))
                    })
                }
                "ask_tracker_set_people" => {
                    #[derive(serde::Deserialize)]
                    struct SetPeopleArgs {
                        people: Vec<TrackerPersonInput>,
                    }
                    parse_args::<SetPeopleArgs>(args).and_then(|a| {
                        open_and_migrate(db_path)
                            .and_then(|c| set_tracker_people_with_backfill(&c, &a.people))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|rep| text_result(&rep))
                    })
                }
                "ask_tracker_get_status" => {
                    let tracker = args.get("tracker").and_then(Value::as_str);
                    open_and_migrate(db_path)
                        .and_then(|c| get_tracker_status(&c, tracker))
                        .map_err(|e| (-32602, e.to_string()))
                        .and_then(|st| text_result(&st))
                }
                "ask_tracker_list" => {
                    let active_only = args
                        .get("active_only")
                        .and_then(Value::as_bool)
                        .unwrap_or(true);
                    open_and_migrate(db_path)
                        .and_then(|c| list_ask_trackers(&c, active_only))
                        .map_err(|e| (-32000, e.to_string()))
                        .and_then(|list| text_result(&list))
                }
                "ask_tracker_update_identity" => {
                    let tracker = args
                        .get("tracker")
                        .and_then(Value::as_str)
                        .ok_or_else(|| (-32602, "Missing required 'tracker'".to_string()));
                    let email = args.get("email").and_then(Value::as_str);
                    let slack_user_id = args.get("slack_user_id").and_then(Value::as_str);
                    tracker.and_then(|slug| {
                        open_and_migrate(db_path)
                            .and_then(|c| update_ask_tracker_identity(&c, slug, email, slack_user_id))
                            .map_err(|e| (-32602, e.to_string()))
                            .and_then(|rec| text_result(&rec))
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
                    "name": "Yarvis Data Model (Complete 5-Tab Schema)",
                    "mimeType": "text/markdown",
                    "description": "Schema contract for briefing days/runs, calendar, deep_briefs, actions, questions, email, slack, research, and hybrid documents."
                },
                {
                    "uri": "yarvis://docs/workflows/morning-run",
                    "name": "Morning Briefing Run Workflow",
                    "mimeType": "text/markdown",
                    "description": "Canonical step-by-step sequence for populating a full daily briefing via yarvis mcp."
                },
                {
                    "uri": "yarvis://docs/workflows/update-run",
                    "name": "Incremental Update Run Workflow",
                    "mimeType": "text/markdown",
                    "description": "How midday runs attach Slack summaries and deep briefs live without clobbering user state."
                },
                {
                    "uri": "yarvis://docs/workflows/topic-updates",
                    "name": "Tracked Topics Update Workflow",
                    "mimeType": "text/markdown",
                    "description": "How scheduled runs read active tracked_topics and publish Executive Delta updates + living Markdown briefs."
                },
                {
                    "uri": "yarvis://docs/formatting-guidelines",
                    "name": "Yarvis Content & Markdown Formatting Guidelines",
                    "mimeType": "text/markdown",
                    "description": "Sidebar vs card vs .md modal Markdown capabilities, viewport widths, bold dates, 2-col tables, and field-by-field formatting rules."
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
                "yarvis://docs/workflows/morning-run" => Ok(json!({
                    "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": MORNING_RUN_WORKFLOW_DOC }]
                })),
                "yarvis://docs/workflows/update-run" => Ok(json!({
                    "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": UPDATE_RUN_WORKFLOW_DOC }]
                })),
                "yarvis://docs/workflows/topic-updates" => Ok(json!({
                    "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": TOPIC_UPDATES_WORKFLOW_DOC }]
                })),
                "yarvis://docs/formatting-guidelines" => Ok(json!({
                    "contents": [{ "uri": uri, "mimeType": "text/markdown", "text": FORMATTING_GUIDELINES_DOC }]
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
            "yarvis://docs/overview",
            "yarvis://docs/tagging-conventions",
            "yarvis://docs/data-model",
            "yarvis://docs/workflows/morning-run",
            "yarvis://docs/workflows/update-run",
            "yarvis://docs/workflows/topic-updates",
            "yarvis://docs/formatting-guidelines",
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

        // Pre-create configured tags (strict config-backed deal/topic validation)
        for (ns, slug, label) in [
            ("deal", "acme-corp", "Acme Corp"),
            ("topic", "security-review", "Security Review"),
        ] {
            handle_request(
                &json!({"jsonrpc":"2.0","id":19,"method":"tools/call","params":{"name":"upsert_tag","arguments":{"namespace":ns,"slug":slug,"label":label}}}),
                &tmp,
            )
            .unwrap();
        }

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

        handle_request(
            &json!({"jsonrpc":"2.0","id":29,"method":"tools/call","params":{"name":"upsert_tag","arguments":{"namespace":"deal","slug":"acme-corp","label":"Acme Corp"}}}),
            &tmp,
        )
        .unwrap();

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

    #[test]
    fn mcp_full_five_tab_morning_run() {
        let tmp = std::env::temp_dir().join(format!(
            "yarvis-mcp-morning-test-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);

        for (ns, slug, label) in [
            ("deal", "acme-corp", "Acme Corp"),
            ("topic", "ai-agents", "AI Agents"),
        ] {
            handle_request(
                &json!({"jsonrpc":"2.0","id":39,"method":"tools/call","params":{"name":"upsert_tag","arguments":{"namespace":ns,"slug":slug,"label":label}}}),
                &tmp,
            )
            .unwrap();
        }

        let run_resp = handle_request(
            &json!({"jsonrpc":"2.0","id":40,"method":"tools/call","params":{"name":"start_briefing_run","arguments":{"date":"2026-12-01","run_type":"morning"}}}),
            &tmp,
        )
        .unwrap();
        let run_json: Value = serde_json::from_str(
            run_resp["result"]["content"][0]["text"].as_str().unwrap(),
        )
        .unwrap();
        let run_id = run_json["id"].as_i64().unwrap();

        assert!(handle_request(
            &json!({"jsonrpc":"2.0","id":41,"method":"tools/call","params":{"name":"upsert_briefing_day","arguments":{"date":"2026-12-01","focus_text":"Ship Slice 4 cleanly."}}}),
            &tmp,
        )
        .unwrap()
        .get("result")
        .is_some());

        assert!(handle_request(
            &json!({"jsonrpc":"2.0","id":42,"method":"tools/call","params":{"name":"upsert_email_item","arguments":{"date":"2026-12-01","external_id":"em-1","bucket":"act_today","subject":"KMS SLA","sender":"jonas@acme.example","summary":"Confirm 90-day rotation","tags":["deal:acme-corp"]}}}),
            &tmp,
        )
        .unwrap()
        .get("result")
        .is_some());

        assert!(handle_request(
            &json!({"jsonrpc":"2.0","id":43,"method":"tools/call","params":{"name":"upsert_slack_channel","arguments":{"date":"2026-12-01","channel_name":"#deal-acme","activity_level":"busy","summary":"InfoSec update","messages":[{"external_ts":"1700.1","author":"Priya","summary":"VPC peering signed off","posted_at":"2026-12-01T08:00:00Z","tags":["deal:acme-corp"]}]}}}),
            &tmp,
        )
        .unwrap()
        .get("result")
        .is_some());

        assert!(handle_request(
            &json!({"jsonrpc":"2.0","id":44,"method":"tools/call","params":{"name":"upsert_slack_dm","arguments":{"date":"2026-12-01","external_id":"dm-1","sender":"David","summary":"Panel check-in","posted_at":"2026-12-01T08:15:00Z"}}}),
            &tmp,
        )
        .unwrap()
        .get("result")
        .is_some());

        assert!(handle_request(
            &json!({"jsonrpc":"2.0","id":45,"method":"tools/call","params":{"name":"upsert_intel_item","arguments":{"date":"2026-12-01","external_id":"in-1","category_slug":"ai-infra","category_label":"AI Infra","title":"SQLite FTS5","summary":"Fast local search","tags":["topic:ai-agents"]}}}),
            &tmp,
        )
        .unwrap()
        .get("result")
        .is_some());

        assert!(handle_request(
            &json!({"jsonrpc":"2.0","id":46,"method":"tools/call","params":{"name":"finish_briefing_run","arguments":{"run_id":run_id,"status":"completed","summary":"Morning run complete"}}}),
            &tmp,
        )
        .unwrap()
        .get("result")
        .is_some());

        let state = handle_request(
            &json!({"jsonrpc":"2.0","id":47,"method":"tools/call","params":{"name":"get_day_state","arguments":{"date":"2026-12-01"}}}),
            &tmp,
        )
        .unwrap();
        let body = state["result"]["content"][0]["text"].as_str().unwrap();
        assert!(body.contains("Ship Slice 4 cleanly."));
        assert!(body.contains("KMS SLA"));
        assert!(body.contains("#deal-acme"));
        assert!(body.contains("SQLite FTS5"));

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));
    }

    #[test]
    fn mcp_tracked_topics_list_and_update_writes_managed_md() {
        let tmp = std::env::temp_dir().join(format!(
            "yarvis-mcp-topics-test-{}.db",
            std::process::id()
        ));
        let docs_dir = std::env::temp_dir().join(format!(
            "yarvis-mcp-topics-docs-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_dir_all(&docs_dir);

        let conn = open_and_migrate(&tmp).unwrap();
        yarvis_core::topics::upsert_tracked_topic(
            &conn,
            &docs_dir,
            &yarvis_core::topics::UpsertTrackedTopicInput {
                slug: Some("ai-policy".into()),
                title: "AI Policy".into(),
                kind: Some("topic".into()),
                description: Some("Watch regulatory updates".into()),
                tracking_prompt: Some("Track AI policy shifts".into()),
                cadence: Some("daily".into()),
                active: Some(true),
                generate_brief: Some(true),
                doc_ownership: Some("managed".into()),
                ..Default::default()
            },
        )
        .unwrap();
        drop(conn);

        let listed = handle_request_with_docs(
            &json!({"jsonrpc":"2.0","id":50,"method":"tools/call","params":{"name":"list_tracked_topics","arguments":{"active_only":true}}}),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(listed["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("ai-policy"));

        let updated = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 51,
                "method": "tools/call",
                "params": {
                    "name": "upsert_topic_update",
                    "arguments": {
                        "topic_slug": "ai-policy",
                        "date": "2026-12-01",
                        "headline": "New guidance published",
                        "delta_note": "Clearer compliance checklist released",
                        "bullets": ["Checklist live", "Applies Q2"],
                        "signal_level": "notable",
                        "long_markdown": "# AI Policy Brief\n\nUpdated via MCP."
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let body = updated["result"]["content"][0]["text"].as_str().unwrap();
        assert!(body.contains("\"doc_exists\": true"));
        let md_path = docs_dir.join("topics/ai-policy.md");
        assert!(std::fs::read_to_string(&md_path)
            .unwrap()
            .contains("Updated via MCP."));

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));
        let _ = std::fs::remove_dir_all(&docs_dir);
    }

    #[test]
    fn mcp_scan_read_local_docs_and_link_deep_brief_by_external_id() {
        let tmp = std::env::temp_dir().join(format!("yarvis_mcp_briefs_{}.db", std::process::id()));
        let docs_dir =
            std::env::temp_dir().join(format!("yarvis_mcp_briefs_docs_{}", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_dir_all(&docs_dir);
        std::fs::create_dir_all(docs_dir.join("briefs")).unwrap();

        let brief_file = docs_dir.join("briefs/2026-12-07-deep-brief-rizz.md");
        std::fs::write(&brief_file, "# Rizz Corp\nFast-growing AI infra startup.").unwrap();

        // Upsert calendar event first
        let ev_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 60,
                "method": "tools/call",
                "params": {
                    "name": "upsert_calendar_event",
                    "arguments": {
                        "date": "2026-12-07",
                        "external_id": "gcal-rizz-1",
                        "title": "Rizz / Datadog Intro",
                        "start_at": "2026-12-07T15:30:00Z",
                        "end_at": "2026-12-07T16:00:00Z",
                        "event_type": "external"
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(ev_res["result"]["content"][0]["text"].is_string());

        // Scan local briefs for "rizz"
        let scanned = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 61,
                "method": "tools/call",
                "params": {
                    "name": "scan_local_briefs",
                    "arguments": { "query": "rizz", "limit": 10 }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let scan_txt = scanned["result"]["content"][0]["text"].as_str().unwrap();
        assert!(scan_txt.contains("2026-12-07-deep-brief-rizz.md"));

        // Read local document snippet
        let read_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 62,
                "method": "tools/call",
                "params": {
                    "name": "read_local_document",
                    "arguments": { "path": brief_file.to_string_lossy(), "max_chars": 2000 }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(read_res["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Fast-growing AI infra startup."));

        // Register doc and link via (date + event_external_id)
        let reg_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 63,
                "method": "tools/call",
                "params": {
                    "name": "register_document",
                    "arguments": {
                        "kind": "deep_brief",
                        "title": "Rizz Deep Brief",
                        "path": brief_file.to_string_lossy(),
                        "ownership": "managed"
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let doc_val: Value =
            serde_json::from_str(reg_res["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        let doc_id = doc_val["id"].as_i64().unwrap();

        let db_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 64,
                "method": "tools/call",
                "params": {
                    "name": "upsert_deep_brief",
                    "arguments": {
                        "subject_type": "company",
                        "subject_name": "Rizz",
                        "summary": "Fast-growing AI infra startup meeting today.",
                        "doc_ids": [doc_id],
                        "date": "2026-12-07",
                        "event_external_id": "gcal-rizz-1",
                        "quick_brief_markdown": "# Rizz Quick Brief\n\n- Product: AI infra\n- Questions: ask about enterprise traction"
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let db_txt = db_res["result"]["content"][0]["text"].as_str().unwrap();
        assert!(db_txt.contains("Fast-growing AI infra startup"));
        let managed_quick = docs_dir.join("briefs/2026-12-07-company-rizz.md");
        assert!(managed_quick.is_file());
        assert!(std::fs::read_to_string(&managed_quick)
            .unwrap()
            .contains("enterprise traction"));

        // Verify event now shows deep_brief_count == 1
        let day_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 65,
                "method": "tools/call",
                "params": {
                    "name": "get_day_state",
                    "arguments": { "date": "2026-12-07" }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let day_txt = day_res["result"]["content"][0]["text"].as_str().unwrap();
        assert!(day_txt.contains("\"deep_brief_count\": 1"));

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));
        let _ = std::fs::remove_dir_all(&docs_dir);
    }

    #[test]
    fn mcp_bootstrap_batch_writes_and_conflict_clustering() {
        let tmp = std::env::temp_dir().join(format!("yarvis_mcp_batch_{}.db", std::process::id()));
        let docs_dir =
            std::env::temp_dir().join(format!("yarvis_mcp_batch_docs_{}", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_dir_all(&docs_dir);
        std::fs::create_dir_all(&docs_dir).unwrap();

        // Batch calendar events: 3 overlapping real meetings + 1 All Hands broadcast
        let batch_ev = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 70,
                "method": "tools/call",
                "params": {
                    "name": "upsert_calendar_events_batch",
                    "arguments": {
                        "auto_detect_conflicts": true,
                        "events": [
                            { "date": "2026-12-07", "external_id": "e1", "title": "Rizz/Datadog", "start_at": "2026-12-07T16:00:00Z", "end_at": "2026-12-07T16:45:00Z" },
                            { "date": "2026-12-07", "external_id": "e2", "title": "Adaptive ML Monthly", "start_at": "2026-12-07T16:15:00Z", "end_at": "2026-12-07T16:45:00Z" },
                            { "date": "2026-12-07", "external_id": "e3", "title": "Meticulous Wiz", "start_at": "2026-12-07T16:15:00Z", "end_at": "2026-12-07T16:45:00Z" },
                            { "date": "2026-12-07", "external_id": "e4", "title": "Global Sales Call ALL HANDS", "start_at": "2026-12-07T16:00:00Z", "end_at": "2026-12-07T17:00:00Z" }
                        ]
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let ev_body: Value = serde_json::from_str(
            batch_ev["result"]["content"][0]["text"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(ev_body["written"], 4);
        // All Hands excluded, 3-way stack collapsed to 1 clean conflict!
        assert_eq!(ev_body["conflicts_detected"], 1);

        // Batch intel with bare ad-hoc tags ("mcp", "cursor") -> auto-normalized to custom:*, 0 errors!
        let batch_intel = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 71,
                "method": "tools/call",
                "params": {
                    "name": "upsert_intel_items_batch",
                    "arguments": {
                        "items": [
                            {
                                "date": "2026-12-07",
                                "external_id": "int-1",
                                "category_slug": "ai_agents",
                                "title": "MCP adoption report",
                                "summary": "Rising enterprise adoption.",
                                "tags": ["mcp", "cursor"]
                            }
                        ]
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let intel_body: Value = serde_json::from_str(
            batch_intel["result"]["content"][0]["text"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(intel_body["written"], 1);
        assert_eq!(intel_body["errors"].as_array().unwrap().len(), 0);

        // Cache Slack channel + verify get_run_bootstrap returns it
        let cached = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 72,
                "method": "tools/call",
                "params": {
                    "name": "cache_slack_channels",
                    "arguments": {
                        "channels": [{ "channel_name": "#corpdev-backroom", "channel_id": "G010P3AFD2M", "is_private": true }]
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(cached["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("\"cached\": 1"));

        let boot = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 73,
                "method": "tools/call",
                "params": {
                    "name": "get_run_bootstrap",
                    "arguments": { "date": "2026-12-07", "tz": "Europe/Berlin" }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let boot_txt = boot["result"]["content"][0]["text"].as_str().unwrap();
        assert!(boot_txt.contains("G010P3AFD2M"));
        assert!(boot_txt.contains("\"run_type\": \"morning\""));
        assert!(boot_txt.contains("\"formatting_guidelines\""));
        assert!(boot_txt.contains("yarvis://docs/formatting-guidelines"));

        // Verify get_event_detail returns full event fields (prior_recap, objective, talking_points)
        let first_ev_id = ev_body["ids"][0].as_i64().unwrap();
        let enriched = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 731,
                "method": "tools/call",
                "params": {
                    "name": "upsert_calendar_event",
                    "arguments": {
                        "date": "2026-12-07",
                        "external_id": "e1",
                        "title": "Rizz/Datadog",
                        "start_at": "2026-12-07T16:00:00Z",
                        "end_at": "2026-12-07T16:45:00Z",
                        "objective": "**Align on scope** before Q1.",
                        "talking_points": ["**Pricing:** Confirm tier assumptions."],
                        "prior_recap": "- **Dec 5** — Intro call went well *[Granola]*"
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(enriched["result"]["content"][0]["text"].as_str().is_some());

        let detail = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 732,
                "method": "tools/call",
                "params": {
                    "name": "get_event_detail",
                    "arguments": { "event_id": first_ev_id }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let detail_body: Value = serde_json::from_str(
            detail["result"]["content"][0]["text"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(detail_body["id"], first_ev_id);
        assert_eq!(detail_body["objective"], "**Align on scope** before Q1.");
        assert_eq!(
            detail_body["prior_recap"],
            "- **Dec 5** — Intro call went well *[Granola]*"
        );
        assert_eq!(detail_body["talking_points"][0], "**Pricing:** Confirm tier assumptions.");

        // Non-existent event_id returns -32602 error
        let missing = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 733,
                "method": "tools/call",
                "params": {
                    "name": "get_event_detail",
                    "arguments": { "event_id": 999999 }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert_eq!(missing["error"]["code"], -32602);

        // Attach event update via fuzzy title hint ("Wiz" -> "Meticulous Wiz")
        let attached = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 74,
                "method": "tools/call",
                "params": {
                    "name": "attach_event_updates_batch",
                    "arguments": {
                        "updates": [
                            {
                                "date": "2026-12-07",
                                "event_title_hint": "Wiz",
                                "source": "slack",
                                "title": "#int-corpdev-meticulous-prodeng",
                                "summary": "Brian shared updated margin questions before the Wiz call."
                            }
                        ]
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let att_body: Value = serde_json::from_str(
            attached["result"]["content"][0]["text"].as_str().unwrap(),
        )
        .unwrap();
        assert_eq!(att_body["written"], 1);
        assert_eq!(att_body["errors"].as_array().unwrap().len(), 0);

        // Reply-safe filter_candidates check via MCP
        let fc = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 75,
                "method": "tools/call",
                "params": {
                    "name": "filter_candidates",
                    "arguments": {
                        "kind": "email",
                        "candidates": [
                            { "external_id": "new-1", "subject": "Urgent", "sender": "vp@co.com", "latest_at": "2026-12-07T09:00:00Z" }
                        ]
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(fc["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("\"reason\": \"new\""));

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));
        let _ = std::fs::remove_dir_all(&docs_dir);
    }

    #[test]
    fn mcp_multi_principal_ask_trackers_contract() {
        let tmp = std::env::temp_dir().join(format!("yarvis_mcp_trackers_{}.db", std::process::id()));
        let docs_dir =
            std::env::temp_dir().join(format!("yarvis_mcp_trackers_docs_{}", std::process::id()));
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_dir_all(&docs_dir);
        std::fs::create_dir_all(&docs_dir).unwrap();

        // 1. ask_tracker_list returns pre-seeded principals
        let list_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 80,
                "method": "tools/call",
                "params": { "name": "ask_tracker_list", "arguments": { "active_only": true } }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let list_txt = list_res["result"]["content"][0]["text"].as_str().unwrap();
        assert!(list_txt.contains("\"slug\": \"oli\""));
        assert!(list_txt.contains("\"slug\": \"bharat\""));
        assert!(list_txt.contains("\"slug\": \"alexis\""));
        assert!(list_txt.contains("\"slug\": \"sesh\""));

        // 2. ask_tracker_update_identity caches Slack ID on bharat
        let id_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 81,
                "method": "tools/call",
                "params": {
                    "name": "ask_tracker_update_identity",
                    "arguments": { "tracker": "bharat", "slack_user_id": "U999BHARAT" }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(id_res["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("U999BHARAT"));

        // 3. Merge ask into bharat via ask_tracker_merge_delta
        let merge_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 82,
                "method": "tools/call",
                "params": {
                    "name": "ask_tracker_merge_delta",
                    "arguments": {
                        "tracker": "bharat",
                        "delta": {
                            "kind": "incremental",
                            "cursors": { "gmail": "2026-12-08" },
                            "upserts": [
                                {
                                    "id": "g:bharat1#1",
                                    "source": "gmail",
                                    "subject": "Meticulous deck",
                                    "topic": "Meticulous",
                                    "theme": "M&A deal",
                                    "date": "2026-12-08",
                                    "type": "request",
                                    "summary": "Bharat asked for updated Meticulous valuation comps.",
                                    "owner": "Stefan Marx",
                                    "group": "corpdev",
                                    "state": "open",
                                    "interest": "high"
                                }
                            ]
                        }
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let merge_txt = merge_res["result"]["content"][0]["text"].as_str().unwrap();
        assert!(merge_txt.contains("\"added\": 1"));
        assert!(merge_txt.contains("\"tracker_slug\": \"bharat\""));

        // 4. ask_tracker_get_recheck(bharat) sees bharat's ask & identity; legacy oli_get_recheck stays isolated (0 live)
        let b_rec = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 83,
                "method": "tools/call",
                "params": { "name": "ask_tracker_get_recheck", "arguments": { "tracker": "bharat" } }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let b_txt = b_rec["result"]["content"][0]["text"].as_str().unwrap();
        assert!(b_txt.contains("g:bharat1#1"));
        assert!(b_txt.contains("U999BHARAT"));

        let o_rec = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 84,
                "method": "tools/call",
                "params": { "name": "ask_tracker_get_recheck", "arguments": { "tracker": "oli" } }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let o_txt = o_rec["result"]["content"][0]["text"].as_str().unwrap();
        assert!(!o_txt.contains("g:bharat1#1"));
        assert!(o_txt.contains("U02R6K50W"));

        // 5. tools/list advertises uniform ask_tracker_* family and hides legacy oli_* aliases
        let tools_res = handle_request_with_docs(
            &json!({ "jsonrpc": "2.0", "id": 85, "method": "tools/list" }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let names: Vec<&str> = tools_res["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        for expected in [
            "ask_tracker_list",
            "ask_tracker_list_asks",
            "ask_tracker_get_recheck",
            "ask_tracker_merge_delta",
            "ask_tracker_get_status",
            "ask_tracker_update_identity",
            "ask_tracker_list_unknown_people",
            "ask_tracker_set_people",
        ] {
            assert!(names.contains(&expected), "missing {expected} in tools/list");
        }
        assert!(
            !names.iter().any(|n| n.starts_with("oli_")),
            "legacy oli_* aliases should not clutter tools/list"
        );

        // 5b. ask_tracker_list_asks returns full asks (including closed & audit filtering)
        let list_asks = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 850,
                "method": "tools/call",
                "params": {
                    "name": "ask_tracker_list_asks",
                    "arguments": { "tracker": "bharat", "include_closed": true }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let la_txt = list_asks["result"]["content"][0]["text"].as_str().unwrap();
        assert!(la_txt.contains("g:bharat1#1"));
        assert!(la_txt.contains("Meticulous valuation comps"));

        // 6. ask_tracker_list_unknown_people & ask_tracker_set_people work (and legacy alias still routes)
        let unk = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 86,
                "method": "tools/call",
                "params": { "name": "ask_tracker_list_unknown_people", "arguments": {} }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(unk["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("Stefan Marx"));

        let set_p = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 87,
                "method": "tools/call",
                "params": {
                    "name": "ask_tracker_set_people",
                    "arguments": {
                        "people": [{ "name": "Stefan Marx", "group": "corpdev", "title": "VP CorpDev" }]
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(set_p["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("\"saved\": 1"));

        // Legacy oli_* tools are cleanly removed (unknown tool error)
        let legacy_call = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 88,
                "method": "tools/call",
                "params": { "name": "oli_list_unknown_people", "arguments": {} }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(legacy_call.get("error").is_some());

        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::remove_file(format!("{}-wal", tmp.display()));
        let _ = std::fs::remove_file(format!("{}-shm", tmp.display()));
        let _ = std::fs::remove_dir_all(&docs_dir);
    }

    #[test]
    fn mcp_logged_session_records_calls_and_errors_in_jsonl() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("logged.db");
        let docs_dir = dir.path().join("docs");
        let log_path = dir.path().join("logs/update-log.jsonl");

        let mut ctx = McpSessionContext {
            session_id: "mcp-test-session-1".into(),
            client: None,
            log_path: Some(log_path.clone()),
        };

        let init = handle_request_logged(
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "clientInfo": { "name": "claude-code", "version": "1.0" } }
            }),
            &db_path,
            &docs_dir,
            &mut ctx,
        )
        .unwrap();
        assert!(init.get("result").is_some());
        assert_eq!(ctx.client.as_deref(), Some("claude-code 1.0"));

        let status = handle_request_logged(
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": { "name": "get_db_status", "arguments": {} }
            }),
            &db_path,
            &docs_dir,
            &mut ctx,
        )
        .unwrap();
        assert!(status.get("result").is_some());

        let bad = handle_request_logged(
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "nonexistent_tool", "arguments": {} }
            }),
            &db_path,
            &docs_dir,
            &mut ctx,
        )
        .unwrap();
        assert!(bad.get("error").is_some());

        let res = yarvis_core::activity_log::query_activity_log(
            &log_path,
            &yarvis_core::activity_log::ActivityLogQuery::default(),
        )
        .unwrap();
        assert_eq!(res.stats.total_entries, 3);
        assert_eq!(res.stats.total_sessions, 1);
        assert_eq!(res.stats.error_entries, 1);
        assert_eq!(res.sessions[0].client.as_deref(), Some("claude-code 1.0"));
        assert_eq!(res.sessions[0].events[0].category, "protocol");
        assert_eq!(res.sessions[0].events[1].category, "read");
        assert_eq!(res.sessions[0].events[2].status, "error");
    }

    #[test]
    fn mcp_slack_carryover_buckets_and_reconcile_tool() {
        let tmp = std::env::temp_dir().join(format!(
            "yarvis-mcp-carryover-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);
        let docs_dir = std::env::temp_dir().join(format!(
            "yarvis-mcp-carryover-docs-{}",
            std::process::id()
        ));

        // 1. tools/list includes reconcile_slack_carryovers
        let tools_res = handle_request_with_docs(
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let names: Vec<&str> = tools_res["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(names.contains(&"reconcile_slack_carryovers"));

        // 2. Write carried-over unanswered + saved messages and DM via MCP batch/dm tools
        let batch_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "upsert_slack_channels_batch",
                    "arguments": {
                        "channels": [{
                            "date": "2026-12-08",
                            "channel_name": "#deal-zen",
                            "activity_level": "busy",
                            "summary": "Zen diligence",
                            "messages": [
                                {
                                    "external_ts": "1700100.0001",
                                    "author": "Sam",
                                    "summary": "Need sign-off on LOI",
                                    "urgency": "high",
                                    "bucket": "unanswered",
                                    "posted_at": "2026-12-05T10:00:00Z"
                                },
                                {
                                    "external_ts": "1700100.0002",
                                    "author": "Alex",
                                    "summary": "Saved comp benchmark",
                                    "urgency": "normal",
                                    "bucket": "saved",
                                    "posted_at": "2026-12-04T15:00:00Z"
                                }
                            ]
                        }]
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(batch_res.get("error").is_none());

        let dm_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "upsert_slack_dm",
                    "arguments": {
                        "date": "2026-12-08",
                        "external_id": "dm:D01234567:1700100.0003",
                        "sender": "Pat",
                        "summary": "Quick question on timeline",
                        "bucket": "unanswered",
                        "posted_at": "2026-12-06T12:00:00Z"
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(dm_res.get("error").is_none());

        // 3. get_run_bootstrap returns open_slack_carryovers + tiered windows + DM resolved_channel_id
        let boot_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "get_run_bootstrap",
                    "arguments": { "date": "2026-12-08", "tz": "Europe/Berlin" }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let boot_json: Value =
            serde_json::from_str(boot_res["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert!(boot_json["lookback_windows"]["vip_slack_since"].is_string());
        assert!(boot_json["lookback_windows"]["slack_carryover_since"].is_string());
        let carryovers = boot_json["open_slack_carryovers"].as_array().unwrap();
        assert_eq!(carryovers.len(), 3);
        let dm_co = carryovers.iter().find(|c| c["kind"] == "dm").unwrap();
        assert_eq!(dm_co["resolved_channel_id"], "D01234567");

        // 4. Reconcile via MCP tool with explicit tz: Sam + Pat answered, Alex unsaved
        let rec_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": {
                    "name": "reconcile_slack_carryovers",
                    "arguments": {
                        "date": "2026-12-08",
                        "tz": "Europe/Berlin",
                        "resolved_messages": [{ "channel_name": "#deal-zen", "external_ts": "1700100.0001" }],
                        "resolved_dm_external_ids": ["dm:D01234567:1700100.0003"],
                        "active_saved_messages": []
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let rec_json: Value =
            serde_json::from_str(rec_res["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(rec_json["resolved_messages"], 2);
        assert_eq!(rec_json["resolved_dms"], 1);
        assert_eq!(rec_json["updated_channels"], 1);

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn mcp_question_bootstrap_close_and_apply_answered_topic_stage() {
        use yarvis_core::actions::answer_question;
        use yarvis_core::topics::{upsert_tracked_topic, UpsertTrackedTopicInput};

        let tmp = std::env::temp_dir().join(format!(
            "yarvis-mcp-questions-{}.db",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&tmp);
        let docs_dir = std::env::temp_dir().join(format!(
            "yarvis-mcp-questions-docs-{}",
            std::process::id()
        ));

        // 1. tools/list advertises close_question and apply_answered_topic_stage
        let tools_res = handle_request_with_docs(
            &json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let names: Vec<&str> = tools_res["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(names.contains(&"close_question"));
        assert!(names.contains(&"apply_answered_topic_stage"));

        // 2. Seed a tracked deal with stage = "passed" (and weekly cadence so it's in watchlist_stages even when quiet)
        {
            let conn = open_and_migrate(&tmp).unwrap();
            upsert_tracked_topic(
                &conn,
                &docs_dir,
                &UpsertTrackedTopicInput {
                    id: None,
                    slug: Some("meticulous".into()),
                    title: "Meticulous".into(),
                    kind: Some("deal".into()),
                    stage: Some("passed".into()),
                    description: Some("Frontend testing startup".into()),
                    search_guidance: Some("Check #corpdev-backroom".into()),
                    keywords: Some(vec!["meticulous".into()]),
                    slack_channels: None,
                    key_contacts: None,
                    internal_leads: None,
                    show_in_lens: Some(true),
                    generate_brief: Some(false),
                    tag_id: None,
                    tracking_prompt: None,
                    sources_json: None,
                    color: None,
                    cadence: Some("weekly".into()),
                    active: Some(true),
                    sort_order: None,
                    doc_ownership: None,
                    doc_path_override: None,
                },
            )
            .unwrap();
        }

        // 3. Upsert two questions via MCP (one stage question + one time-bound scheduling question)
        let q1_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "upsert_question",
                    "arguments": {
                        "external_key": "q:v1:stage:meticulous",
                        "title": "Confirm Meticulous deal stage",
                        "context": "Active POC & LOI traffic while DB stage is passed.",
                        "asked_date": "2026-12-15"
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let q1_id = serde_json::from_str::<Value>(q1_res["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()["id"]
            .as_i64()
            .unwrap();

        let q2_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": {
                    "name": "upsert_question",
                    "arguments": {
                        "external_key": "q:v1:schedule:scaleops",
                        "title": "ScaleOps slot: Dec 21 vs Dec 22?",
                        "context": "Dec 21 overrides sec pod sync.",
                        "asked_date": "2026-12-15"
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let q2_id = serde_json::from_str::<Value>(q2_res["result"]["content"][0]["text"].as_str().unwrap())
            .unwrap()["id"]
            .as_i64()
            .unwrap();

        // 4. apply_answered_topic_stage MUST reject unanswered question
        let reject_unans = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 4,
                "method": "tools/call",
                "params": {
                    "name": "apply_answered_topic_stage",
                    "arguments": {
                        "question_id": q1_id,
                        "topic_slug": "meticulous",
                        "expected_current_stage": "passed",
                        "new_stage": "active"
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(reject_unans.get("error").is_some());

        // 5. User answers q1; bootstrap exposes pending_questions, answered_questions (with external_key), question_counts, watchlist_stages
        {
            let conn = open_and_migrate(&tmp).unwrap();
            answer_question(&conn, q1_id, "Meticulous is an active deal.").unwrap();
        }
        let boot_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 5,
                "method": "tools/call",
                "params": { "name": "get_run_bootstrap", "arguments": { "date": "2026-12-15" } }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let boot: Value =
            serde_json::from_str(boot_res["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(boot["pending_questions"].as_array().unwrap().len(), 1);
        assert_eq!(boot["pending_questions"][0]["external_key"], "q:v1:schedule:scaleops");
        assert_eq!(boot["answered_questions"].as_array().unwrap().len(), 1);
        assert_eq!(boot["answered_questions"][0]["external_key"], "q:v1:stage:meticulous");
        assert_eq!(boot["question_counts"]["created_today"], 2);
        assert_eq!(boot["question_counts"]["pending_total"], 1);
        assert_eq!(boot["watchlist_stages"][0]["slug"], "meticulous");
        assert_eq!(boot["watchlist_stages"][0]["stage"], "passed");

        // 6. Stage mismatch guard rejects wrong expected_current_stage
        let reject_mismatch = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 6,
                "method": "tools/call",
                "params": {
                    "name": "apply_answered_topic_stage",
                    "arguments": {
                        "question_id": q1_id,
                        "topic_slug": "meticulous",
                        "expected_current_stage": "diligence",
                        "new_stage": "active"
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(reject_mismatch.get("error").is_some());

        // 7. Valid apply_answered_topic_stage updates ONLY stage and preserves search_guidance/description
        let apply_ok = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 7,
                "method": "tools/call",
                "params": {
                    "name": "apply_answered_topic_stage",
                    "arguments": {
                        "question_id": q1_id,
                        "topic_slug": "meticulous",
                        "expected_current_stage": "passed",
                        "new_stage": "active"
                    }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(apply_ok.get("error").is_none());
        let apply_json: Value =
            serde_json::from_str(apply_ok["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(apply_json["previous_stage"], "passed");
        assert_eq!(apply_json["new_stage"], "active");

        // 8. Expire q2 via close_question -> pending_total drops to 0 and created_today excludes expired
        let exp_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 8,
                "method": "tools/call",
                "params": {
                    "name": "close_question",
                    "arguments": { "question_id": q2_id, "status": "expired" }
                }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        assert!(exp_res.get("error").is_none());

        let boot2_res = handle_request_with_docs(
            &json!({
                "jsonrpc": "2.0",
                "id": 9,
                "method": "tools/call",
                "params": { "name": "get_run_bootstrap", "arguments": { "date": "2026-12-15" } }
            }),
            &tmp,
            &docs_dir,
        )
        .unwrap();
        let boot2: Value =
            serde_json::from_str(boot2_res["result"]["content"][0]["text"].as_str().unwrap())
                .unwrap();
        assert_eq!(boot2["question_counts"]["pending_total"], 0);
        assert_eq!(boot2["watchlist_stages"][0]["stage"], "active");

        let _ = std::fs::remove_file(&tmp);
    }
}
