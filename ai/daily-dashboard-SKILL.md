---
name: daily-dashboard
version: 2.10.0
description: "Populates and updates Yarvis Dashboard v2 directly in SQLite WAL via the `yarvis mcp` server (typed domain tools, live SQLite configuration via `get_harness_config`, native host brief discovery via `scan_local_briefs`/`read_local_document`, and embedded `yarvis://docs/*` workflow docs). Invoked ONLY by the explicit slash command /daily-dashboard, never auto-triggered. Supports optional arguments: force=morning|update (override automatic run-type detection), date=YYYY-MM-DD (default: today in user's current local timezone), tz=IANA_TZ (override active local timezone when traveling). Uses parallel gathering subagents, separate per-day Calendar queries, mandatory full-body reads for high-signal emails, tiered full Slack + DM sweeps, and a pre-finish completeness gate. Never writes daily.json or question.md, and never generates HTML widgets."
---

# daily-dashboard Skill (v2.10, `yarvis mcp`)

Synthesizes and updates the daily briefing directly into Yarvis's local **SQLite WAL database** via the **`yarvis` MCP server** (`yarvis mcp`). Yarvis watches the WAL file and pushes every write live to the desktop UI within about 1 second.

**MCP-first contract:**
- No `daily.json`, no `question.md`, no JSON schema validator, no repair loop. Type safety, UTC normalization and user-state protection are enforced by `yarvis mcp`.
- Never generate HTML dashboards or UI widgets.
- Write only to yarvis. Do not send, post or change anything in Gmail, Slack or Calendar.
- Autonomous run: ask no questions in chat. Use `upsert_question` for anything that needs the user.
- Completeness first: do not take shortcuts, do not skip domains because a payload was large, and do not close the run until the Phase 4.5 completeness gate passes.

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
> Running daily-dashboard v2.10. Run type: [morning | update]. Date: [YYYY-MM-DD]

---

## Execution Environment (Mandatory Parallel Fan-Out)

- **When the Agent / Subagent tool is available (Cowork, Claude Code):** ALWAYS fan out Phase 3 data gathering across **4 parallel subagents** (or **5** when more than 6 watchlist topics are due). Never try to gather Calendar + Gmail + Slack + 13 Watchlist Topics inside a single main context window, because large responses trigger truncation and early bailout.
  - **Subagent 1 (Calendar, Conflicts & Deep Briefs/Preps):** Separate Today + Tomorrow Calendar reads, conflict detection, and `scan_local_briefs` + `read_local_document` matching for every external meeting and candidate.
  - **Subagent 2 (Gmail Deep Triage):** Search window + watchlist keywords, then mandatory full thread/message body opens for every `act_today`, `[Response Required]`, starred, or active-watchlist email.
  - **Subagent 3 (Slack Tiered Full Sweep + DMs):** Tier 1 mandatory read of all watchlist channels, explicit VIP channels, and DMs/group DMs; Tier 2 complete pagination + active filtering of broad glob patterns (such as `#*corpdev*`).
  - **Subagent 4 (Watchlist Topics & Daily Intel):** Check every due `tracked_topics` item (split into Subagent 4a + 4b if more than 6 topics are due) and run configured `intel_search_categories`.
  - Pass each subagent its exact slice of the live `get_harness_config` output, the exact `today`/`tomorrow` dates, active timezone, and exact RFC 3339 lookback timestamps.
  - All `yarvis mcp` writes happen in the main agent after collecting all subagent outputs.
- **When subagents are unavailable (single-agent environment):** Run the exact same 4 domains in 4 clean sequential waves, completing every domain before moving on.

---

## Phase 0: Startup (read the live contract and state in one parallel batch)

1. **Embedded MCP docs** (authoritative schema and invariants, never guess enum values): `yarvis://docs/overview`, `yarvis://docs/data-model`, `yarvis://docs/tagging-conventions`, `yarvis://docs/workflows/morning-run` (or `yarvis://docs/workflows/update-run`), `yarvis://docs/workflows/topic-updates`.
2. **Live state and config from `yarvis mcp`:**
   - `get_harness_config(include_inactive: false)`: user profile, `briefing_schedule` lookback values, the unified `watchlist[]` (deals, projects, topics with `keywords[]`, `search_guidance`, `slack_channels[]`, `contacts`, `stage`, `generate_brief`, `tracking_prompt`, `cadence`, `doc_ownership`, `resolved_doc_path`, `latest_update`), `vip_slack_channels[]`, `email_auto_file_patterns[]`, `calendar_classification`, `intel_search_categories[]`. Follow every item's `search_guidance` when searching Email, Slack, Calendar, Drive and Web.
   - `get_day_state(date)`: existing runs, last update timestamp, and the current rows for today.
   - `list_tags(date)`: existing `deal:`, `topic:`, `person:`, `category:`, `custom:` slugs. Reuse them.
   - `list_open_actions()`: durable actions across days, to avoid duplicates and spot completed/stale tasks.
   - `list_answered_questions(include_processed: true)`: live user decisions and answers.
   - `search_briefings(query)`: FTS5 search over past answers, meetings, deep briefs, actions, watchlist summaries. Use before making a judgment call or asking a new question.
   - `list_tracked_topics(active_only: true)`: watchlist tracking prompts, sources, cadences, `latest_update` timestamps.
3. Optional persistent `memory.md`: discover via `scan_local_briefs(query: "memory", kind: "memory")`, read via `read_local_document`, and register via `register_document(kind: "memory", ownership: "external")` if not yet registered.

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
5. If a watchlist item's `stage` conflicts with what the sources show (for example a deal marked "passed" while diligence meetings and channels are active), raise it once with `upsert_question`, unless a prior answer or open question already covers it.

---

## Phase 3: Data gathering (4 Parallel Subagents)

All timestamps keep their timezone offset (RFC 3339). `yarvis mcp` normalizes to UTC and rejects naive datetimes.

### Lookback windows (derived from config, every run)

- **Morning:** window start = now minus the config value (`email_lookback_hours`, `slack_lookback_hours`, `intelligence_lookback_days`). Measure from the current instant, never from midnight UTC.
- **Update:** window start = the latest completed run's `completed_at` minus 30 minutes (overlap buffer so nothing falls into a gap). Never use a fixed or rounded cutoff later than that.
- Record the actual RFC 3339 windows used for the final summary.

### Domain 1 (Subagent 1): Calendar, Conflicts & Deep Briefs / Preps

1. Determine the active local timezone (`tz=` override, else current OS/travel timezone, else `user_profile.timezone`). Derive `today` and `tomorrow` in that timezone, never in UTC.
2. **Always issue TWO separate Google Calendar queries:**
   - Call 1: `today 00:00:00` local through `today 23:59:59` local.
   - Call 2: `tomorrow 00:00:00` local through `tomorrow 23:59:59` local.
   - **Overflow recovery rule:** If either single-day call still returns too much data or gets truncated, immediately split that day into two half-day calls (`00:00:00` to `13:00:00` local and `13:00:00` to `23:59:59` local). Never skip `tomorrow` because of payload size.
3. Bucket each event's logical `date` by converting `start_at` into the active local timezone. Upsert today's events under `today` and tomorrow's under `tomorrow`.
4. **Always sync changes cleanly:** `upsert_calendar_event` preserves every omitted optional field (`event_type`, `urgency`, `location`, `meeting_url`, `doc_url`, `calendar_url`, `objective`, `talking_points`, `prior_recap`, `prep_doc_id`, `notes`, `attendees`) via SQLite `COALESCE`. Never skip calendar upserts just because the event count matches: refresh changed times, changed RSVPs (`accepted | tentative | declined | needs_action`), new attendees, conflicts, and prep/deep-brief links.
5. Per event capture: `id` (as `external_id`), summary, start/end, location, meeting link, `htmlLink`, attached doc URLs, and full `attendees[]` (name, email, `responseStatus`, organizer, internal vs external, role and company where known). Classify using `calendar_classification` from config.
6. Skip personal blocks per config keywords. Collapse duplicate travel entries (Gmail-created plus Navan-created) into one.
7. Record all non-declined overlapping slots with `upsert_conflict` (both `today` and `tomorrow`). Overlaps with declined events are not conflicts.
8. **Meeting preps and deep briefs (use `yarvis mcp` native host discovery, never rely on sandbox paths):**
   - Call `scan_local_briefs(query: today, kind: "prep")` to discover today's prep `.md` files with canonical macOS host paths. Register any unregistered match via `register_document(kind: "prep", ownership: "external" | "managed", path)` and pass `prep_doc_id` on `upsert_calendar_event`.
   - For **every** external meeting (both `today` and `tomorrow`), extract the company name(s) (from title and external attendee domains) and candidate name(s).
   - Call `scan_local_briefs(query: "<company or candidate>")` for each external subject. This natively scans `~/claude-chats/company-brief/`, `~/claude-docs/company-briefings/`, `~/claude-chats/people-brief/`, and `~/.yarvis/docs/`, returning all versions (`-v2`, `-v3`, `-update`, `-deep-dive`) with canonical macOS paths and existing `doc_id`s.
   - Call `read_local_document(doc_id or path)` on the newest brief for each matched subject to ground your 2 to 4 sentence meeting-relevant summary.
   - Register every unregistered match with `register_document(kind: "deep_brief", ownership: "external", path)` (never overwrite external files) and link **all** versions (newest first) through `upsert_deep_brief(subject_type, subject_name, summary, doc_ids, event_id OR date + event_external_id)`.
   - **Update runs:** relink all existing briefs on disk; do not generate new brief files.
   - **Morning runs only:** for an external company with no brief on disk, invoke `deep-company-brief` (output folder `~/claude-chats/company-brief/`), capped at 2 per run. For the rest, write a concise inline summary via `upsert_deep_brief`. For interview candidates without a file, write a concise brief to `~/.yarvis/docs/briefs/YYYY-MM-DD-candidate-<slug>.md`, register with `ownership: "managed"`, and link via `upsert_deep_brief`.

### Domain 2 (Subagent 2): Email (Mandatory Full-Body Reads for High-Signal Mail)

1. Use the exact Lookback window above.
2. Morning searches: `is:unread to:me`, `is:important is:unread`, `is:starred is:unread`, plus searches from every active watchlist item's `keywords[]` and `search_guidance`. Update searches: messages newer than the window start plus watchlist checks.
3. Apply `email_auto_file_patterns` from config to drop noise (digests, newsletters, surveys, job alerts).
4. **Mandatory body read rule (no snippet-only shortcuts):** Open and read the full message or thread body for **every** email that is:
   - classified as `act_today`, OR
   - contains `[Response Required]`, `Action Required`, `Urgent`, or a direct question/request to Stefan, OR
   - starred or marked important, OR
   - matches an active watchlist deal, project, or VIP contact.
   Cap full thread opens at 20 per run, prioritized by urgency and recency. Only skip opening a body if the Gmail tool itself errors (and log that error in Warnings). Never leave an `act_today` or active-deal email unopened just to save turns.
5. Classify each deduplicated thread as `act_today` or `fyi` with a Gmail deep link, accurate `received_at` (RFC 3339), and matching `deal:`/`topic:` tags. Extract any explicit follow-up commitments into `upsert_action_item`.

### Domain 3 (Subagent 3): Slack (Tiered Full Sweep + Mandatory DMs)

1. **Resolve channels from the live config:** collect every active `vip_slack_channels[]` entry plus every `watchlist[].slack_channels[]` matcher (`pattern`, `name`, `id`).
2. **Tier 1 (Mandatory 100% read, never skip):**
   - Every active `watchlist[].slack_channels[]` channel (all deal/project/topic channels).
   - Every explicit `vip_slack_channels[]` rule with `matcher_type == "name"` or `"id"`, or `priority == "critical"` or `"high"`.
   - **DMs and Group DMs:** always search `is:dm` and `is:mpim` within the window (plus targeted DM searches for active watchlist keywords and VIP contacts). Never skip DMs.
   - Read every Tier 1 channel directly via `slack_read_channel` with `oldest` = exact window start (up to 4 concurrent reads).
3. **Tier 2 (Broad glob patterns like `#*corpdev*` or `#*meticulous*`):**
   - Call `slack_search_channels` with `channel_types: public_channel,private_channel` and **paginate until exhausted** (never stop arbitrarily after page 1). Drop archived channels (`is_archived == true`) and dedupe by `channel_id` against Tier 1.
   - If the remaining non-archived glob list has **20 or fewer channels:** read every single one via `slack_read_channel` (`oldest` = window start) in parallel batches of 6 to 8.
   - If a broad glob expands to **more than 20 non-archived channels:** run a scoped Slack message search (`after:YYYY-MM-DD` matching the prefix/keywords) first to identify every channel with actual traffic inside the window, then call `slack_read_channel` on **every active channel** (plus any channel matching an active deal or today's meetings). Record total glob matches, active channels read, and quiet channels skipped.
4. **High-value rule:** when a Slack message affects a meeting today or tomorrow, attach it with `add_event_update(date, event_external_id, source: "slack", title, summary, link_url, run_id)`.
5. Always populate nested `messages[]` on `upsert_slack_channel` for every notable thread (with `external_ts`, `author`, `summary`, `urgency`, `link_url`, `posted_at`, and message-level `tags[]`) instead of writing an empty digest with 0 messages.
6. **Coverage record (required):** Tier 1 channels resolved/read, Tier 2 glob matches total/active/read, DMs checked, and any channels skipped with exact error reasons.

### Domain 4 (Subagent 4, split into 4a + 4b if > 6 due topics): Watchlist Topics & Daily Intel

1. Inspect **every** active topic returned by `list_tracked_topics(active_only: true)` (do not stop after the first 1 or 2 deals):
   - Compare each topic's `cadence` (`every_run`, `daily`, `weekly`, `on_demand`) against its `latest_update.created_at`.
   - **Morning run:** refresh **every** topic with `cadence == "every_run"`, `cadence == "daily"` (if last updated before today), or `cadence == "weekly"` (if last updated >= 7 days ago), plus any topic with fresh Slack/Email/Calendar signals.
   - **Update run:** refresh every topic with `cadence == "every_run"`, plus any topic with new breaking signals since the last run.
2. For each due topic, gather across its `sources_json` (Slack, Email, Calendar, Web) guided by `tracking_prompt` and `search_guidance`. Publish with `upsert_topic_update`: `headline`, `delta_note`, 2 to 5 grounded `bullets`, `signal_level` (`quiet | notable | action_needed`), and `sources[]`.
   - For `doc_ownership == "managed"`, pass refreshed `long_markdown` when `generate_brief == true`.
   - For `doc_ownership == "external"`, never overwrite the vault note.
   - If a due topic genuinely had no new signal, still publish a concise `signal_level: "quiet"` check-in (or record it explicitly as "checked, no delta" in the summary) so nothing appears silently forgotten.
3. **Daily Intel (`upsert_intel_item`):** cover all `intel_search_categories` from config on morning runs; breaking items and active-deal checks on update runs.
4. Never state a specific number, valuation or date as fact without a source. Mark unverified claims as unverified.

---

## Phase 4: Write to SQLite via `yarvis mcp`

1. **Tag hygiene (`yarvis://docs/tagging-conventions`):** attach only `deal:` and `topic:` tags that exist in `list_tags()` or the live `watchlist`. Never invent them. On a `Tag warning`, retry immediately with the suggested configured tag or drop the hidden one. Use `person:`, `category:`, `custom:` for ad-hoc labels. Omit `pinned` and `color` on routine `upsert_tag`.
2. **Idempotent keys:** stable `external_id` / `external_key` (Calendar event id, Gmail message id, Slack thread ts, stable action slug).
3. **Safe partial updates:** `upsert_calendar_event` preserves omitted optional fields (`event_type`, `urgency`, `location`, `meeting_url`, `doc_url`, `calendar_url`, `objective`, `talking_points`, `prior_recap`, `prep_doc_id`, `notes`, `attendees`) automatically via `COALESCE`. Pass `attendees` whenever RSVPs or guests changed; omit optional fields you did not re-read. Deep briefs are linked via `upsert_deep_brief` (by `event_id` or `date` + `event_external_id`), not via `upsert_calendar_event`.
4. **User-state protection:** `yarvis mcp` keeps user-checked actions, answers, pinned tags and resolved conflicts. Never try to reset them.
5. **Review `list_open_actions()`:** add new concrete follow-ups from Email/Slack/Calendar with stable `external_key`s, and raise a question if an old open action appears resolved or stale.
6. **Source links:** every email, Slack item, event update, research item and topic source carries a real `link_url` when available.
7. **Write order:** `upsert_briefing_day` (morning, or when focus materially changes) then `register_document`, `upsert_calendar_event` (today + tomorrow), `upsert_conflict`, `upsert_deep_brief`, `add_event_update`, then `upsert_email_item`, `upsert_slack_channel` (with nested `messages[]` and message-level `tags[]`), `upsert_slack_dm`, `upsert_intel_item`, then `upsert_action_item`, `upsert_question`, then `upsert_topic_update` for every due topic.

---

## Phase 4.5: Pre-Finish Completeness Gate (Required Before `finish_briefing_run`)

Before calling `finish_briefing_run`, verify every item below. If any item was missed without a hard tool error, **go back and complete it now** instead of logging a warning and exiting:

1. **Calendar (Today + Tomorrow):** Both `today` and `tomorrow` queried separately (split by half-day if needed), changed RSVPs/times synced, and non-declined overlaps recorded via `upsert_conflict`.
2. **Deep Briefs & Preps:** `scan_local_briefs` called for today's prep docs and for every external company/candidate on today's and tomorrow's calendar; all matching briefs read via `read_local_document`, registered with canonical host paths, and linked via `upsert_deep_brief`.
3. **High-Signal Emails Opened:** Full bodies read for every `act_today`, `[Response Required]`, starred, and active-watchlist email (up to 20 threads).
4. **Slack Tier 1 + DMs + Active Globs:** 100% of watchlist channels, explicit VIP channels, and DMs/group DMs read for the true lookback window; broad globs paginated past page 1 with all active non-archived channels read and `messages[]` populated.
5. **Watchlist Topics & Intel:** Every due `tracked_topics` item evaluated (updated or explicitly verified quiet) and `intel_search_categories` covered.
6. **Open Actions & Answers:** `list_open_actions()` checked for new follow-ups; `list_answered_questions()` applied and newly answered items marked processed.

Then close the run:
- Call `finish_briefing_run(run_id, status: "completed", summary)` with a concise one-line summary of what changed (and any genuine tool errors). On a fatal error use `status: "failed"`.

---

## Phase 5: Chat run summary

Return a brief, scannable confirmation:
- Run type, date, `run_id`, UTC timestamp.
- Config fingerprint (watchlist counts by kind, VIP channel count, lookback values) and the actual RFC 3339 windows used.
- Counts written or updated: events (today + tomorrow), conflicts, deep briefs linked, prep docs linked, event updates, emails (and how many full bodies opened), Slack channels + messages + DMs, actions, questions, due topics updated/checked, intel items.
- Slack coverage: Tier 1 read, Tier 2 glob matches total / active / read, DMs checked, skipped with exact reasons.
- Warnings (only genuine errors or external gaps): unreachable sources, missing external docs, unverified claims, stage conflicts raised.
