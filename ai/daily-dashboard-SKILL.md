---
name: daily-dashboard
version: 2.8.0
description: "Populates and updates Yarvis Dashboard v2 directly in SQLite WAL via the `yarvis mcp` server (typed domain tools, live SQLite configuration via `get_harness_config`, and embedded `yarvis://docs/*` workflow docs). Invoked ONLY by the explicit slash command /daily-dashboard — never auto-triggered. Supports optional arguments: force=morning|update (override automatic run-type detection), date=YYYY-MM-DD (default: today in user's current local timezone), tz=IANA_TZ (override active local timezone when traveling). Scans both today AND tomorrow in the active timezone so cross-timezone meetings are never missed. Never writes daily.json or question.md, and never generates HTML widgets."
---

# daily-dashboard Skill (v2 — `yarvis mcp`)

Synthesizes and updates your daily briefing directly into Yarvis’s local **SQLite WAL database** via the **`yarvis` MCP server** (`yarvis mcp`). Yarvis watches the WAL file and pushes every write live to the desktop UI within ~1 second.

**MCP-first contract:**
- **No `daily.json`, no `question.md`, no JSON schema validator, no repair loop.** Type safety, UTC normalization, and user-state protection are enforced by `yarvis mcp`.
- **Never generate HTML dashboards or UI widgets** as part of this skill.

---

## Arguments

| Argument | Default | Description |
|---|---|---|
| `force={type}` | *(auto-detect)* | Override run type: `morning` (full daily synthesis) or `update` (midday/incremental delta). |
| `date={YYYY-MM-DD}` | *(today in active local TZ)* | Logical briefing date to populate (determined in the user’s current local timezone, **not** UTC). |
| `tz={IANA_TZ}` | *(detected local TZ / `user_profile.timezone`)* | Optional timezone override when traveling (e.g. `America/Los_Angeles`, `Europe/Berlin`). |

Example invocations:
```
/daily-dashboard
/daily-dashboard force=morning
/daily-dashboard force=update
```

---

## Execution Environment

Detect execution mode at startup:
- **Parallel subagents (Cowork / Claude Code with Agent tool):** Run Phase 3 data-gathering sources in parallel subagents; all `yarvis mcp` writes happen in the main agent.
- **Sequential waves (claude.ai / single-agent):** Run Phase 3 waves sequentially in the main agent.

Announce startup concisely:
> 🔄 **Running daily-dashboard v2** · Run type: **[morning | update]** · Date: **[YYYY-MM-DD]**

---

## Phase 0 — Startup: Load MCP Docs & Live State in Parallel

Before gathering external data, read the live contract and state from **`yarvis mcp`** in one parallel batch:

1. **Read embedded MCP docs** (authoritative schema & invariants — never guess enum values):
   - `yarvis://docs/overview`
   - `yarvis://docs/data-model`
   - `yarvis://docs/tagging-conventions`
   - `yarvis://docs/workflows/morning-run` *(or `yarvis://docs/workflows/update-run` for updates)*
   - `yarvis://docs/workflows/topic-updates`
2. **Read live DB state & configuration from `yarvis mcp`:**
   - `get_harness_config()` → user profile, lookback windows (`email_lookback_hours`, `slack_lookback_hours`, `intelligence_lookback_days`), the unified **`watchlist[]`** (all active Deals, Projects & Topics with `keywords[]`, free-form **`search_guidance`**, `slack_channels[]`, `contacts`, `stage`, and optional `generate_brief: true` items with `tracking_prompt`, `cadence`, `doc_ownership`, `resolved_doc_path`, `latest_update`), **VIP Slack channels**, email auto-file patterns, calendar classification rules, and research search categories (**replaces `briefing_config.yaml`** — configured directly in Yarvis at `/dashboard/config`!). Follow every item’s `search_guidance` when searching Email, Slack, Calendar, Drive, and Web!
   - `get_day_state(date)` → checks existing runs & last update timestamp for today
   - `list_tags(date)` → existing `deal:`, `topic:`, `person:`, `category:`, `custom:` slugs (reuse them!)
   - `list_open_actions()` → open durable actions across days (avoid duplicates)
   - `list_answered_questions(include_processed: true)` → **live authoritative Decisions & Answers** directly from SQLite (never copy answers into `memory.md`; always reflect the current answers in Yarvis!)
   - `search_briefings(query)` → SQLite FTS5 search across past answered questions/decisions, meetings, deep briefs, actions, and Watchlist summaries whenever you need deeper context before making a decision or asking a new question.
   - `list_tracked_topics(active_only: true)` → user-configured watchlist, tracking prompts, sources, cadences, and `latest_update` timestamps
3. **Read optional persistent `memory.md`** (if present; register via `register_document(kind: "memory", ownership: "external")` if not yet registered).

⛔ **Hard stop:** If the `yarvis` MCP server is unreachable, stop immediately and tell the user to check their `yarvis mcp` configuration (`~/.local/bin/yarvis mcp`).

---

## Phase 1 — Run Type Detection & Start Run

- If `force=morning` or `get_day_state(date)` has no completed `morning` run for `date` → **`morning`** run.
- Otherwise → **`update`** run (incremental / midday delta since the latest run’s `completed_at` UTC timestamp).

Call:
```
start_briefing_run(date, run_type: "morning" | "update", summary: "...")
```
Keep the returned `run_id` for `finish_briefing_run` and any `add_event_update` / `upsert_topic_update` calls.

---

## Phase 2 — Use Live User Answers Directly (Never Copy to `memory.md`)

**SQLite `questions` is the single live source of truth for user answers and decisions:**
1. **Do NOT copy answers into `memory.md`.** The user edits, deletes, and purges past answers directly in Yarvis (`/dashboard/config` → Answers). Reading them fresh from SQLite on every run guarantees your decisions always reflect the user’s *current* answers with zero stale duplicates.
2. **Apply all live answers returned by `list_answered_questions(include_processed: true)`:**
   - Apply every active answer to today’s gathering, triage, prioritization, conflict resolution, and deal/project context.
   - For newly answered items (`status == "answered"`), call `mark_question_processed(question_id)` strictly as a lightweight "seen by harness" marker (the user can still edit or delete them anytime).
3. **Check `search_briefings(query)` before asking a new question:** If you encounter an ambiguous deal, conflict, or recurring policy, search past answers first so you never re-ask something the user already decided.

---

## Phase 3 — Data Gathering

Gather external signals (in parallel subagents when available, otherwise sequential waves). **All timestamps extracted from external tools must retain their timezone offset (RFC 3339)** — `yarvis mcp` normalizes them to canonical UTC (`Z`) and rejects naive datetimes.

### 1. Calendar (Morning & Update — Always Active Local TZ + 2-Day Window!)
- **Timezone & 2-day scan rule (CRITICAL — prevents missed meetings when traveling):**
  1. Determine the user’s **active local timezone** (`tz=` override if supplied, else current OS/travel timezone, falling back to `get_harness_config().user_profile.timezone`). Derive logical `today` (`YYYY-MM-DD`) and `tomorrow` (`today + 1d`) in that **active local timezone** — NEVER in UTC.
  2. Query Google Calendar across **BOTH today AND tomorrow** in the active local timezone (`timeMin = <today>T00:00:00<local_offset>` through `timeMax = <tomorrow>T23:59:59<local_offset>`, a full 48-hour window so evening US / early EU meetings never fall off a UTC date boundary).
  3. Bucket each event’s logical **`date`** field (`YYYY-MM-DD`) by converting its `start_at` into the **active local timezone** (e.g. a `19:00 PST` dinner on Dec 3 gets `date = "2026-12-03"` even though its normalized UTC `start_at` is `"2026-12-04T03:00:00Z"`).
  4. Upsert **today’s events under `today`** AND **tomorrow’s events under `tomorrow`** (including conflicts and relinked deep briefs for both days) so late-evening meetings are never dropped and tomorrow is already staged in the Yarvis Date Picker!
- Extract for every event: `id` (use as `external_id`), `summary`, `start`/`end` (offset-bearing RFC 3339 — `yarvis mcp` normalizes to UTC `Z`), `location`, `hangoutLink`/Zoom URL, `htmlLink`, attached doc URLs, and **full `attendees[]`** (`displayName`, `email`, `responseStatus` → `accepted | tentative | declined | needs_action`, `organizer`, external vs internal domain, role/company from memory or context).
- Detect overlapping events → record via `upsert_conflict`.
- **Meeting Preps & Deep Briefs (Company / Candidate Meetings):**
  1. **Meeting Preps:** Check `~/claude-chats/briefings/` (matching today’s date) and `~/.yarvis/docs/` for prep `.md` files. Register any match via `register_document(kind: "prep", ownership: "external" | "managed", path: "<full-path>")` and pass `prep_doc_id` on `upsert_calendar_event`.
  2. **Discover & Relink ALL Existing Deep Briefs (BOTH `morning` AND `update` runs — never creates new files):**
     - For every external meeting on today’s calendar, identify external **companies** (from title + external attendee email domains) and **candidates / external VIPs**.
     - Scan `~/claude-chats/company-brief/` (and `~/claude-docs/company-briefings/` fallback) for **ALL** matching `.md` files for each company (e.g. `*<company>*.md`, including `-v2`, `-v3`, `-update`, and `-deep-dive` companion files — do NOT stop at a single file!), and `~/claude-chats/people-brief/` for `*-candidate-*<name>*.md` and `*-team-roster-*<company>*.md`.
     - Sort matches newest / highest `-vN` first. Register **every** matching file on disk via `register_document(kind: "deep_brief", ownership: "external", title: "<descriptive title incl. version/date>", path: "<full-path>")` (**never overwrite external files**).
     - Craft a 2–4 sentence meeting-relevant summary from the newest brief + fresh Slack/Email context, and pass **all** matching `doc_ids` (newest/primary first) to `upsert_deep_brief(subject_type: "company" | "candidate" | "person", subject_name, summary, doc_ids: [...], event_id)` so every version (e.g. quick brief + `-v2` deep dive) is linked and readable on both the company entry and today’s calendar event(s).
     - **On `update` runs, STOP here for deep briefs:** relink every existing brief on disk to new/updated calendar events and company entries, and **do NOT create new deep briefs** during the relink/update phase.
  3. **Generate Missing Company Briefs via `deep-company-brief` (`morning` runs ONLY, cap 2 per run):**
     - On **`morning`** runs only, if an external company on today’s schedule has **no existing brief on disk**, explicitly invoke the **`deep-company-brief`** skill (passing the company name, meeting context, and explicit output folder `~/claude-chats/company-brief/`), **capped at 2 new briefs per morning run** (prioritize highest-stakes calls; for any remaining unbriefed companies, write a short inline summary via `upsert_deep_brief` without a file and optionally add a pending question).
     - Once `deep-company-brief` writes `[YYYY-MM-DD]-deep-company-brief-[slug].md`, call `register_document(kind: "deep_brief", ownership: "external", path: "<saved-path>")` and `upsert_deep_brief(subject_type: "company", subject_name, summary, doc_id, event_id)`.
     - If an interview candidate has no file in `~/claude-chats/people-brief/` on a `morning` run, synthesize a concise brief into `~/.yarvis/docs/briefs/YYYY-MM-DD-candidate-<slug>.md`, register with `ownership: "managed"`, and link via `upsert_deep_brief`.

### 2. Email (Morning & Update)
- Anchor lookback windows strictly to the current instant (`now - email_lookback_hours`, never midnight UTC) so timezone shifts never clip messages.
- Morning: `is:unread to:me`, `is:important is:unread`, `is:starred is:unread` (lookback window from `get_harness_config().briefing_schedule.email_lookback_hours`, default 24h).
- Update: fetch only messages newer than the latest run’s `completed_at`.
- Classify each deduplicated thread into `bucket: "act_today" | "fyi"` with a direct Gmail deep link (`https://mail.google.com/mail/u/0/#all/<message_id>`).

### 3. Slack (Morning & Update)
- **Channel Resolution Algorithm:** Resolve channels from `get_harness_config()` (`vip_slack_channels[]` + `watchlist[].slack_channels[]`) supporting `pattern` (glob via `slack_search_channels`), `name` (exact), and explicit `id`. Deduplicate by `channel_id`; watchlist channels inherit their `deal:<slug>` or `topic:<slug>` tag, and `watchlist[].keywords[]` drive dynamic tagging across Email, Calendar, and Slack!
- Read resolved channels (cap 4 concurrent reads; on `update` runs use `oldest = latest_run.completed_at` and skip quiet non-critical channels) plus relevant DMs.
- **High-value Update Rule:** Whenever a Slack message or thread directly affects an upcoming meeting today (e.g. customer feedback, InfoSec clearance, agenda shift), attach it straight to that meeting with `add_event_update(date, event_external_id, source: "slack", title: "#channel", summary, link_url, run_id)`!

### 4. Research & Tracked Topics
- **Tracked Topics (`list_tracked_topics`):**
  - Check each active topic’s `cadence` (`every_run`, `daily`, `weekly`, `on_demand`) against its `latest_update.created_at`.
  - For due topics (or urgent signals), gather updates across the topic’s configured `sources_json` (Slack, Email, Calendar, Web) guided by `tracking_prompt`.
  - Publish both:
    - **Short-structured Executive Delta:** `headline`, `delta_note` (what actually changed since `latest_update`), 2–5 concise `bullets`, `signal_level` (`quiet | notable | action_needed`), `sources[]`.
    - **Living Markdown Brief:** For `doc_ownership == "managed"`, pass the refreshed full living brief in `long_markdown` (`yarvis mcp` writes `~/.yarvis/docs/topics/<slug>.md` atomically and indexes FTS5). For `doc_ownership == "external"`, do **not** clobber the external vault note unless the user explicitly asked.
- **Daily Intel Stream (Morning: full categories; Update: breaking/active-deal checks only):** Surface concise items with direct source URLs via `upsert_intel_item`.

---

## Phase 4 — Write to SQLite via `yarvis mcp`

Follow these invariants on every write:
1. **Strict Tag Hygiene (`yarvis://docs/tagging-conventions`):**
   - **`deal:` and `topic:` tags are strictly config-backed:** ONLY attach `deal:` / `topic:` tags that already exist in `list_tags()` / `get_harness_config().watchlist`. Never invent new `deal:` or `topic:` tags on the fly.
   - **Retry on Tag Warnings:** If any MCP write returns a `Tag warning` (for example: *“Tag warning: 'topic:meticulous' is not a configured tag. Did you mean deal:meticulous?”* or *“Tag is hidden/archived”*), **immediately retry the tool call** using the suggested configured tag (or omitting the hidden tag).
   - Use `person:`, `category:`, or `custom:` for ad-hoc labels. Omit `pinned` and `color` on routine `upsert_tag` calls.
2. **Idempotent Keys:** Use stable `external_id` / `external_key` values (e.g. Google Calendar event ID, Gmail message ID, Slack thread ts, stable action/question slug) so reruns patch cleanly without duplicates.
3. **User-State Protection:** `yarvis mcp` preserves user-checked actions, user question answers, pinned tags, and resolved conflicts automatically — never try to reset them.
4. **Source Link Policy:** Every email, Slack message/DM, event update, research item, and topic source should carry a real clickable `link_url` whenever available.
5. **Typed Writes Order:**
   - `upsert_briefing_day` (on `morning` runs, or when focus/calendar summary materially changes on `update` runs)
   - `register_document` → `upsert_calendar_event` → `upsert_conflict` → `upsert_deep_brief` → `add_event_update`
   - `upsert_email_item`, `upsert_slack_channel` (with message-level `tags[]`), `upsert_slack_dm`, `upsert_intel_item`
   - `upsert_action_item`, `upsert_question`
   - `upsert_topic_update` for every due Tracked Topic
6. **Close the Run:**
   ```
   finish_briefing_run(run_id, status: "completed", summary: "Concise 1-line summary of what changed")
   ```
   If a fatal error prevented writing, call `finish_briefing_run(run_id, status: "failed", summary: "<error>")`.

---

## Phase 5 — Chat Run Summary

Return a brief, scannable confirmation in chat:
- Run type (`morning` / `update`), date, `run_id`, and UTC timestamp.
- Counts written/updated (events, conflicts, deep briefs, live event updates, emails, Slack channels/DMs, actions, questions, tracked topics).
- Any warnings (unreachable source, missing external doc, skipped Slack channel).
