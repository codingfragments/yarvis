---
name: daily-dashboard
version: 2.9.0
description: "Populates and updates Yarvis Dashboard v2 directly in SQLite WAL via the `yarvis mcp` server (typed domain tools, live SQLite configuration via `get_harness_config`, and embedded `yarvis://docs/*` workflow docs). Invoked ONLY by the explicit slash command /daily-dashboard, never auto-triggered. Supports optional arguments: force=morning|update (override automatic run-type detection), date=YYYY-MM-DD (default: today in user's current local timezone), tz=IANA_TZ (override active local timezone when traveling). Scans both today AND tomorrow in the active timezone so cross-timezone meetings are never missed. Reads the full yarvis config from the MCP on every run. Never writes daily.json or question.md, and never generates HTML widgets."
---

# daily-dashboard Skill (v2.9, `yarvis mcp`)

Synthesizes and updates the daily briefing directly into Yarvis's local **SQLite WAL database** via the **`yarvis` MCP server** (`yarvis mcp`). Yarvis watches the WAL file and pushes every write live to the desktop UI within about 1 second.

**MCP-first contract:**
- No `daily.json`, no `question.md`, no JSON schema validator, no repair loop. Type safety, UTC normalization and user-state protection are enforced by `yarvis mcp`.
- Never generate HTML dashboards or UI widgets.
- Write only to yarvis. Do not send, post or change anything in Gmail, Slack or Calendar.
- Autonomous run: ask no questions in chat. Use `upsert_question` for anything that needs the user.

---

## Config rule (applies to every run)

**The yarvis config is the only source of truth, and it is read fresh from the MCP at the start of every run.**
- Call `get_harness_config(include_inactive: false)` at the start of every run, morning or update. Never reuse config, channel lists, tags, lookback values or watchlist items from memory, earlier runs, prior chat turns or this skill text.
- Do not hardcode channel names, people, deals, topics, lookback hours or search categories in your plan. Anything the run needs (VIP channels, watchlist keywords and `search_guidance`, Slack channel matchers, email auto-file patterns, calendar classification, high-priority attendees, research categories, lookback windows) comes from that call.
- If the config changed since the last run (new or removed watchlist items, channels, keywords), follow the new config. Do not carry over old assumptions.
- If `get_harness_config()` fails or returns an empty watchlist and no VIP channels, stop and report it in the summary (and `finish_briefing_run` with status `failed`). Do not guess a config.
- Skip inactive items.
- Echo a one-line config fingerprint in the final summary: counts of watchlist items (deals / projects / topics), VIP channels, and the lookback values used.

---

## Arguments

| Argument | Default | Description |
|---|---|---|
| `force={type}` | auto-detect | `morning` (full daily synthesis) or `update` (incremental delta). |
| `date={YYYY-MM-DD}` | today in active local TZ | Logical briefing date, determined in the user's local timezone, not UTC. |
| `tz={IANA_TZ}` | detected local TZ, else `user_profile.timezone` | Timezone override when traveling. |

Announce startup concisely:
> Running daily-dashboard v2.9. Run type: [morning | update]. Date: [YYYY-MM-DD]

---

## Execution Environment

- **Parallel subagents (Cowork / Claude Code with Agent tool):** run Phase 3 data gathering in parallel subagents. All `yarvis mcp` writes happen in the main agent.
- **Sequential waves (single agent):** run Phase 3 in sequence in the main agent.

---

## Phase 0: Startup (read the live contract and state in one parallel batch)

1. **Embedded MCP docs** (authoritative schema and invariants, never guess enum values): `yarvis://docs/overview`, `yarvis://docs/data-model`, `yarvis://docs/tagging-conventions`, `yarvis://docs/workflows/morning-run` (or `yarvis://docs/workflows/update-run`), `yarvis://docs/workflows/topic-updates`.
2. **Live state and config from `yarvis mcp`:**
   - `get_harness_config(include_inactive: false)`: user profile, `briefing_schedule` lookback values, the unified `watchlist[]` (deals, projects, topics with `keywords[]`, `search_guidance`, `slack_channels[]`, `contacts`, `stage`, `generate_brief`, `tracking_prompt`, `cadence`, `doc_ownership`, `resolved_doc_path`, `latest_update`), `vip_slack_channels[]`, `email_auto_file_patterns[]`, `calendar_classification`, `intel_search_categories[]`. Follow every item's `search_guidance` when searching Email, Slack, Calendar, Drive and Web.
   - `get_day_state(date)`: existing runs, last update timestamp, and the current rows for today (needed to avoid overwriting fields on upsert, see Write rules).
   - `list_tags(date)`: existing `deal:`, `topic:`, `person:`, `category:`, `custom:` slugs. Reuse them.
   - `list_open_actions()`: durable actions across days, to avoid duplicates.
   - `list_answered_questions(include_processed: true)`: live user decisions and answers.
   - `search_briefings(query)`: FTS5 search over past answers, meetings, deep briefs, actions, watchlist summaries. Use before making a judgment call or asking a new question.
   - `list_tracked_topics(active_only: true)`: watchlist tracking prompts, sources, cadences, `latest_update` timestamps.
3. Optional persistent `memory.md` (register via `register_document(kind: "memory", ownership: "external")` if not yet registered).

Hard stop: if the `yarvis` MCP server is unreachable, stop and tell the user to check the `yarvis mcp` configuration (`/opt/homebrew/bin/yarvis mcp`).

---

## Phase 1: Run type detection and start run

- `force=morning`, or `get_day_state(date)` has no completed `morning` run for `date`: **morning** run.
- Otherwise: **update** run.

Call `start_briefing_run(date, run_type, summary)`. Keep the returned `run_id`.

---

## Phase 2: Use live answers directly

SQLite `questions` is the single source of truth for user answers.
1. Do not copy answers into `memory.md`. Read them fresh every run.
2. Apply every active answer returned by `list_answered_questions(include_processed: true)` to gathering, triage, prioritization, conflict resolution and watchlist context.
3. For newly answered items (`status == "answered"`), call `mark_question_processed(question_id)` as a lightweight "seen" marker.
4. Before asking a new question, run `search_briefings(query)` so you never re-ask something already decided.
5. If a watchlist item's `stage` conflicts with what the sources show (for example a deal marked "passed" while diligence meetings and channels are active), raise it once with `upsert_question`, unless a prior answer already covers it.

---

## Phase 3: Data gathering

All timestamps keep their timezone offset (RFC 3339). `yarvis mcp` normalizes to UTC and rejects naive datetimes.

### Lookback windows (derived from config, every run)

- **Morning:** window start = now minus the config value (`email_lookback_hours`, `slack_lookback_hours`, `intelligence_lookback_days`). Measure from the current instant, never from midnight UTC.
- **Update:** window start = the latest completed run's `completed_at` minus 30 minutes (overlap buffer so nothing falls into a gap). Never use a fixed or rounded cutoff later than that.
- Record the actual windows used for the final summary.

### 1. Calendar (morning and update, always active local TZ plus 2-day window)

1. Determine the active local timezone (`tz=` override, else current OS/travel timezone, else `user_profile.timezone`). Derive `today` and `tomorrow` in that timezone, never in UTC.
2. Query Google Calendar across both days (`timeMin` = today 00:00 local through `timeMax` = tomorrow 23:59:59 local).
3. Bucket each event's logical `date` by converting `start_at` into the active local timezone.
4. Upsert today's events under `today` and tomorrow's under `tomorrow`.
5. Per event capture: `id` (as `external_id`), summary, start/end, location, meeting link, `htmlLink`, attached doc URLs, and full `attendees[]` (name, email, `responseStatus` mapped to `accepted | tentative | declined | needs_action`, organizer, internal vs external, role and company where known). Classify using `calendar_classification` from config (personal block keywords, external indicator domains, high-priority attendees).
6. Skip personal blocks per config keywords. Collapse duplicate travel entries (Gmail-created plus Navan-created) into one.
7. Record overlaps with `upsert_conflict`. Overlaps with declined events are not conflicts.
8. **Meeting preps and deep briefs:**
   - Check `~/claude-chats/briefings/` (matching today's date) and `~/.yarvis/docs/` for prep `.md` files. Register matches via `register_document(kind: "prep", ownership: "external" | "managed", path)` and pass `prep_doc_id`.
   - For every external meeting, identify companies (title plus external attendee domains) and candidates. Scan `~/claude-chats/company-brief/` (fallback `~/claude-docs/company-briefings/`) for all matching files including `-v2`, `-v3`, `-update`, `-deep-dive`, and `~/claude-chats/people-brief/` for candidate and team-roster files. Register every match with `register_document(kind: "deep_brief", ownership: "external", ...)` (never overwrite external files) and link all of them (newest first) through `upsert_deep_brief(subject_type, subject_name, summary, doc_ids, event_id)` with a 2 to 4 sentence meeting-relevant summary.
   - **Update runs:** relink only. Do not create new briefs.
   - **Morning runs only:** for an external company with no brief on disk, invoke the `deep-company-brief` skill (output folder `~/claude-chats/company-brief/`), capped at 2 per run. For the rest, write a short inline summary via `upsert_deep_brief` without a file. For interview candidates without a file, write a concise brief to `~/.yarvis/docs/briefs/YYYY-MM-DD-candidate-<slug>.md`, register with `ownership: "managed"`, link via `upsert_deep_brief`.

### 2. Email

- Window from the Lookback section above.
- Morning: `is:unread to:me`, `is:important is:unread`, `is:starred is:unread`. Update: messages newer than the window start.
- Apply `email_auto_file_patterns` from config to drop noise (digests, newsletters, surveys, job alerts).
- Also run searches from each active watchlist item's `keywords[]` and `search_guidance`.
- Classify each deduplicated thread as `act_today` or `fyi` with a Gmail deep link. If you did not open the body, say so in the summary and mark contents unverified.

### 3. Slack (full channel resolution, no shortcuts)

1. **Resolve channels from the live config:** every active `vip_slack_channels[]` entry plus every `watchlist[].slack_channels[]` matcher. Matchers: `pattern` (glob), `name` (exact), `id`.
2. **Expand globs completely.** Use `slack_search_channels` with `channel_types: public_channel,private_channel` and follow pagination until exhausted. A pattern like `#*corpdev*` or `#*meticulous*` can match 20+ channels, including external ones (`#ext-*`). Do not stop after the first page.
3. Dedupe by `channel_id`. Watchlist channels inherit their `deal:` or `topic:` tag. Matching on `watchlist[].keywords[]` drives tagging across Email, Calendar and Slack.
4. **Read every resolved channel** with `slack_read_channel` and `oldest` = window start (Lookback section). Up to 4 concurrent reads. A keyword search is not a substitute for reading the channel. Skip a channel only if the read fails, and record why.
5. Also search DMs and group DMs for watchlist keywords within the window.
6. **High-value rule:** when a message affects a meeting today, attach it with `add_event_update(date, event_external_id, source: "slack", title, summary, link_url, run_id)`.
7. **Coverage record (required):** channels resolved, channels read, channels with new messages, channels skipped and why. Carry this into the final summary.

### 4. Research and tracked topics

- `list_tracked_topics`: check each topic's `cadence` (`every_run`, `daily`, `weekly`, `on_demand`) against its `latest_update.created_at`. Run due topics, or urgent signals.
- For due topics gather across the topic's `sources_json` (Slack, Email, Calendar, Web) guided by `tracking_prompt` and `search_guidance`. Publish with `upsert_topic_update`: `headline`, `delta_note`, 2 to 5 `bullets`, `signal_level` (`quiet | notable | action_needed`), `sources[]`. For `doc_ownership == "managed"` pass the refreshed `long_markdown`. For `"external"` do not overwrite the vault note.
- Daily intel stream via `upsert_intel_item`, using `intel_search_categories` from config. Morning: all categories. Update: breaking items and active-deal checks only.
- Never state a specific number, valuation or date as fact without a source. Mark unverified claims as unverified.

---

## Phase 4: Write to SQLite via `yarvis mcp`

1. **Tag hygiene (`yarvis://docs/tagging-conventions`):** attach only `deal:` and `topic:` tags that exist in `list_tags()` or the live `watchlist`. Never invent them. On a `Tag warning`, retry with the suggested configured tag or drop the hidden one. Use `person:`, `category:`, `custom:` for ad-hoc labels. Omit `pinned` and `color` on routine `upsert_tag`.
2. **Idempotent keys:** stable `external_id` / `external_key` (Calendar event id, Gmail message id, Slack thread ts, stable action slug).
3. **Do not clobber existing rows:** when patching an existing calendar event via `upsert_calendar_event`, omit optional fields you did not change (or pass their current values from `get_day_state` if modifying `attendees`, `notes`, `talking_points` or `deep_brief_ids`). Use the event's real RFC 3339 offset for `start_at` and `end_at`, not the display timezone label.
4. **User-state protection:** `yarvis mcp` keeps user-checked actions, answers, pinned tags and resolved conflicts. Do not try to reset them.
5. **Source links:** every email, Slack item, event update, research item and topic source carries a real `link_url` when available.
6. **Write order:** `upsert_briefing_day` (morning, or when focus materially changes) then `register_document`, `upsert_calendar_event`, `upsert_conflict`, `upsert_deep_brief`, `add_event_update`, then `upsert_email_item`, `upsert_slack_channel` (with message-level `tags[]`), `upsert_slack_dm`, `upsert_intel_item`, then `upsert_action_item`, `upsert_question`, then `upsert_topic_update` for every due topic.
7. **Close the run:** `finish_briefing_run(run_id, status: "completed", summary)` with a one-line summary of what changed. On a fatal error use `status: "failed"` with the error.

---

## Phase 5: Chat run summary

Return a brief, scannable confirmation:
- Run type, date, `run_id`, UTC timestamp.
- Config fingerprint (watchlist counts by kind, VIP channel count, lookback values) and the actual windows used.
- Counts written or updated: events, conflicts, deep briefs, event updates, emails, Slack channels and DMs, actions, questions, topics, intel.
- Slack coverage: channels resolved / read / skipped (with reasons).
- Warnings: unreachable sources, unopened email bodies, missing external docs, unverified claims, stage conflicts raised.
