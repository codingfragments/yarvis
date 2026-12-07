---
name: daily-dashboard
version: 2.11.0
description: "Populates and updates Yarvis Dashboard v2 directly in SQLite WAL via the `yarvis mcp` server (typed domain tools, live SQLite configuration via `get_harness_config`, native host brief discovery via `scan_local_briefs`/`read_local_document`, and embedded `yarvis://docs/*` workflow docs). Invoked ONLY by the explicit slash command /daily-dashboard, never auto-triggered. Supports optional arguments: force=morning|update (override automatic run-type detection), date=YYYY-MM-DD (default: today in user's current local timezone), tz=IANA_TZ (override active local timezone when traveling). Uses parallel subagents that each write their own domain directly to `yarvis mcp` (preventing main-agent context compaction), separate per-day Calendar queries, mandatory full-body reads for high-signal emails, tiered Slack + DM sweeps, and a pre-finish completeness gate with completed/partial/failed status. Never writes daily.json or question.md, and never generates HTML widgets."
---

# daily-dashboard Skill (v2.11, `yarvis mcp`)

Synthesizes and updates the daily briefing directly into Yarvis's local **SQLite WAL database** via the **`yarvis` MCP server** (`yarvis mcp`). Yarvis watches the WAL file and pushes every write live to the desktop UI within about 1 second.

**MCP-first contract:**
- No `daily.json`, no `question.md`, no JSON schema validator, no repair loop. Type safety, UTC normalization and user-state protection are enforced by `yarvis mcp`.
- Never generate HTML dashboards or UI widgets.
- Write only to yarvis. Do not send, post or change anything in Gmail, Slack or Calendar.
- Autonomous run: ask no questions in chat. Use `upsert_question` for anything that needs the user.
- Direct subagent writes: SQLite WAL (`busy_timeout = 5000ms`) + `yarvis mcp` is designed for independent domain writes. Every gathering subagent writes its own domain directly to `yarvis mcp` and returns only a short receipt (counts, IDs, conflicts, warnings) to the main agent so the main agent never hits context compaction mid-write.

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
| `force={type}` | auto-detect | `morning` (full daily synthesis) or `update` (incremental delta). Only `morning` and `update` are valid. |
| `date={YYYY-MM-DD}` | today in active local TZ | Logical briefing date, determined in the user's local timezone, not UTC. |
| `tz={IANA_TZ}` | detected local TZ, else `user_profile.timezone` | Timezone override when traveling. |

Announce startup concisely:
> Running daily-dashboard v2.11. Run type: [morning | update]. Date: [YYYY-MM-DD]

---

## Execution Environment (Direct-Write Parallel Subagents)

**CRITICAL ARCHITECTURE RULE:** Never dump raw Calendar JSON, 20 email threads, 30 Slack channels, and 13 topic research reports back into the main agent to write sequentially. That pushes the main agent past context compaction and wipes un-written data. Instead, **each subagent gathers AND writes its own domain directly via `yarvis mcp`**, returning ONLY a compact receipt (<= 15 lines: counts written, key highlights/conflicts, warnings) to the main agent.

### Morning Run Fan-Out (4 or 5 Parallel Subagents)
Spawn in parallel as soon as `start_briefing_run` returns `run_id`:
- **Subagent 1 (Calendar, Conflicts & Deep Briefs/Preps):** Separate Today + Tomorrow Calendar reads, `upsert_calendar_event` (both days), `upsert_conflict`, `scan_local_briefs`, `read_local_document`, `register_document`, `upsert_deep_brief`.
- **Subagent 2 (Gmail Deep Triage):** Search window + watchlist keywords, mandatory full body opens for high-signal threads, `upsert_email_item`, plus email-sourced `upsert_action_item`.
- **Subagent 3 (Slack Tiered Sweep + DMs):** Tier 1 mandatory reads (watchlist + high/critical VIP + DMs/group DMs), Tier 2 active-filtered thematic channels, `upsert_slack_channel` (with nested `messages[]`), `upsert_slack_dm`, `add_event_update` (for meeting-relevant Slack), plus Slack-sourced `upsert_action_item`.
- **Subagent 4a (Active Deal Topics):** Gather & call `upsert_topic_update` for all active `kind == "deal"` topics (plus refreshed `long_markdown` when `generate_brief == true`). Never call Calendar `search_events`; use `get_day_state` if calendar context is needed.
- **Subagent 4b (Project/Topic Watchlist & Daily Intel):** Gather & call `upsert_topic_update` for all due non-deal topics, and call `upsert_intel_item` for configured `intel_search_categories`. Never call Calendar `search_events`.

### Update Run Fan-Out (2 Mandatory Parallel Subagents)
Even if a prior run finished recently, an update run MUST still run both subagents across the incremental window (`last_completed_at - 30m` to now):
- **Subagent A (Calendar Delta + Brief Relink + Gmail Delta):** Separate Today + Tomorrow Calendar delta (`upsert_calendar_event` for changed times/RSVPs, `upsert_conflict`, `scan_local_briefs` relink for any unlinked external meeting) + Gmail since window start with mandatory full body reads (`upsert_email_item`, `upsert_action_item`).
- **Subagent B (Tier 1 Slack + DMs + Breaking Topics):** Read all Tier 1 Slack channels (watchlist + `critical`/`high` VIP) and DMs/group DMs since window start (`upsert_slack_channel`, `upsert_slack_dm`, `add_event_update` for upcoming meetings) + `upsert_topic_update` for any `every_run` topic or breaking deal signal.

Pass every subagent: `run_id`, `date` (`today`), `tomorrow`, active IANA timezone, exact RFC 3339 lookback timestamps, the valid configured `deal:`/`topic:` tag slugs from `list_tags`, active `list_answered_questions`, open action keys from `list_open_actions`, and its exact slice of `get_harness_config`.

If subagents are unavailable (single-agent environment), execute the exact same domain slices in sequence, writing each domain to `yarvis mcp` immediately after gathering it (never accumulate all domains in memory before writing).

---

## Phase 0: Startup (read the live contract and state in one parallel batch)

1. **Embedded MCP docs** (authoritative schema and invariants, never guess enum values): `yarvis://docs/overview`, `yarvis://docs/data-model`, `yarvis://docs/tagging-conventions`, `yarvis://docs/workflows/morning-run` (or `yarvis://docs/workflows/update-run`), `yarvis://docs/workflows/topic-updates`.
2. **Live state and config from `yarvis mcp`:**
   - `get_harness_config(include_inactive: false)`: user profile, `briefing_schedule` lookback values, unified `watchlist[]` (`keywords[]`, `search_guidance`, `slack_channels[]`, `contacts`, `stage`, `generate_brief`, `tracking_prompt`, `cadence`, `doc_ownership`, `resolved_doc_path`, `latest_update`), `vip_slack_channels[]`, `email_auto_file_patterns[]`, `calendar_classification`, `intel_search_categories[]`.
   - `get_day_state(date)`: existing runs, last update timestamp, and current rows for today.
   - `list_tags(date)`: existing `deal:`, `topic:`, `person:`, `category:`, `custom:` slugs.
   - `list_open_actions()`: durable actions across days, to avoid duplicates.
   - `list_answered_questions(include_processed: true)`: live user decisions and answers.
   - `search_briefings(query)`: FTS5 search over past answers, meetings, deep briefs, actions, watchlist summaries.
   - `list_tracked_topics(active_only: true)`: watchlist tracking prompts, sources, cadences, `latest_update` timestamps.
3. Optional persistent `memory.md`: discover via `scan_local_briefs(query: "memory", kind: "memory")`, read via `read_local_document`, and register via `register_document(kind: "memory", ownership: "external")` if not yet registered.

Hard stop: if the `yarvis` MCP server is unreachable, stop and tell the user to check `/opt/homebrew/bin/yarvis mcp`.

---

## Phase 1: Run type detection and start run

- `force=morning`, or `get_day_state(date)` has no `completed` `morning` run for `date`: **morning** run. (If the only earlier morning run for `date` is `failed` or `partial` with major missing domains, treat as **morning** unless `force=update` was explicitly passed.)
- Otherwise: **update** run.

Call `start_briefing_run(date, run_type, summary)`. Keep the returned `run_id`.

---

## Phase 2: Use live answers directly

SQLite `questions` is the single source of truth for user answers.
1. Do not copy answers into `memory.md`. Read them fresh every run.
2. Pass every active answer from `list_answered_questions(include_processed: true)` to subagents so gathering, triage, conflict handling, and watchlist context honor user decisions.
3. For newly answered items (`status == "answered"`), call `mark_question_processed(question_id)` as a lightweight "seen" marker.
4. Before asking a new question, run `search_briefings(query)` so you never re-ask something already decided.
5. If a watchlist item's `stage` conflicts with live sources (for example a deal marked "passed" while diligence meetings and channels are active), raise it once with `upsert_question`, unless a prior answer or open question already covers it.

---

## Phase 3: Domain Rules (Each Subagent Gathers + Writes Directly)

All timestamps keep their timezone offset (RFC 3339). `yarvis mcp` normalizes to UTC and rejects naive datetimes.

### Lookback windows (derived from config, every run)

- **Morning:** window start = now minus the config value (`email_lookback_hours`, `slack_lookback_hours`, `intelligence_lookback_days`). Measure from the current instant, never from midnight UTC.
- **Update:** window start = the latest `completed` (or `partial`) run's `completed_at` minus 30 minutes (overlap buffer). Never use a fixed or rounded cutoff later than that.
- Record the actual RFC 3339 windows used for the final summary.

### Domain 1: Calendar, Conflicts & Deep Briefs / Preps

1. Determine the active local timezone (`tz=` override, else current OS/travel timezone, else `user_profile.timezone`). Derive `today` and `tomorrow` in that timezone, never in UTC.
2. **Always issue TWO separate Google Calendar `list_events` queries:**
   - Call 1: `today 00:00:00` local through `today 23:59:59` local.
   - Call 2: `tomorrow 00:00:00` local through `tomorrow 23:59:59` local.
   - **Overflow recovery rule:** If either single-day call still returns too much data or gets truncated, immediately split that day into two half-day calls (`00:00:00` to `13:00:00` local and `13:00:00` to `23:59:59` local). Never skip `tomorrow` because of payload size.
3. Bucket each event's logical `date` by converting `start_at` into the active local timezone. Call `upsert_calendar_event` directly for **every** event on both `today` and `tomorrow` (using Google's event `id` as `external_id`).
4. **Safe partial updates:** `upsert_calendar_event` preserves every omitted optional field (`event_type`, `urgency`, `location`, `meeting_url`, `doc_url`, `calendar_url`, `objective`, `talking_points`, `prior_recap`, `prep_doc_id`, `notes`, `attendees`) via SQLite `COALESCE`. Always refresh changed times, changed RSVPs (`accepted | tentative | declined | needs_action`), new attendees, conflicts, and prep/deep-brief links.
5. Per event capture: `id` (as `external_id`), summary, start/end, location, meeting link, `htmlLink`, attached doc URLs, and full `attendees[]` (name, email, `responseStatus`, organizer, internal vs external, role and company where known). Classify using `calendar_classification` from config.
6. Skip personal blocks per config keywords. Collapse duplicate travel entries (Gmail-created plus Navan-created) into one.
7. Record all non-declined overlapping slots via `upsert_conflict` (both `today` and `tomorrow`). Overlaps with declined events are not conflicts.
8. **Meeting preps and deep briefs (use `yarvis mcp` native host discovery):**
   - Call `scan_local_briefs(query: today, kind: "prep")` to discover today's prep `.md` files with canonical macOS host paths. Register any unregistered match via `register_document(kind: "prep", ownership: "external" | "managed", path)` and pass `prep_doc_id` on `upsert_calendar_event`.
   - For **every** external meeting (both `today` and `tomorrow`), extract company name(s) and candidate name(s) and call `scan_local_briefs(query: "<company or candidate>")`.
   - Call `read_local_document(doc_id or path)` on the newest brief for each matched subject to ground your 2 to 4 sentence meeting-relevant summary.
   - Register every unregistered match with `register_document(kind: "deep_brief", ownership: "external", path)` and link **all** versions (newest first) via `upsert_deep_brief(subject_type, subject_name, summary, doc_ids, event_id OR date + event_external_id)`.
   - **Update runs:** relink all existing briefs on disk; do not generate new brief files.
   - **Morning runs only:** for an external company with no brief on disk, invoke `deep-company-brief` (output folder `~/claude-chats/company-brief/`), capped at 2 per run. For the rest, write a concise inline summary via `upsert_deep_brief`. For interview candidates without a file, write a concise brief to `~/.yarvis/docs/briefs/YYYY-MM-DD-candidate-<slug>.md`, register with `ownership: "managed"`, and link via `upsert_deep_brief`.

### Domain 2: Email (Mandatory Full-Body Reads + Direct Writes)

1. Use the exact Lookback window above.
2. Morning searches: `is:unread to:me`, `is:important is:unread`, `is:starred is:unread`, plus searches from every active watchlist item's `keywords[]` and `search_guidance`. Update searches: messages newer than the window start plus watchlist checks.
3. Apply `email_auto_file_patterns` from config to drop noise (digests, newsletters, surveys, job alerts).
4. **Mandatory body read rule:** Open and read the full thread/message body (`get_thread` / `get_message`) for **every** email that is:
   - classified as `act_today`, OR
   - contains `[Response Required]`, `Action Required`, `Urgent`, or a direct request to Stefan, OR
   - starred or marked important, OR
   - matches an active watchlist deal, project, or VIP contact.
   Cap full thread opens at 20 per run, prioritized by urgency and recency. Only skip a body if the Gmail tool itself errors (log in warnings).
5. Write every deduplicated thread immediately via `upsert_email_item` (`act_today` or `fyi`, Gmail deep link, RFC 3339 `received_at`, matching `deal:`/`topic:` tags). Write explicit follow-up commitments via `upsert_action_item` using stable `external_key`s.

### Domain 3: Slack (Tiered Full Sweep + Mandatory DMs + Direct Writes)

1. **Resolve channels from live config:** collect every active `vip_slack_channels[]` entry plus every `watchlist[].slack_channels[]` matcher (`pattern`, `name`, `id`).
2. **Tier 1 (Mandatory 100% direct read, morning and update):**
   - Every active `watchlist[].slack_channels[]` channel (all deal/project/topic channels).
   - Every `vip_slack_channels[]` rule with `priority` in `["critical", "high"]`.
   - **DMs and Group DMs:** always search `is:dm` and `is:mpim` within the window (plus targeted DM searches for active watchlist keywords and VIP contacts). Never skip DMs.
   - Read every Tier 1 channel directly via `slack_read_channel` with `oldest` = exact window start (up to 4 concurrent reads).
3. **Tier 2 (`normal` thematic channels & any broad glob > 20 non-archived matches, morning runs):**
   - For explicit `name` thematic channels (`priority == "normal"`): run scoped Slack message searches (`in:#channel after:YYYY-MM-DD` or batched searches by theme) OR read directly in parallel batches; always call `slack_read_channel` on **every** channel that has messages inside the window.
   - For any broad glob expanding to > 20 non-archived channels: paginate `slack_search_channels` completely, drop archived channels, pre-filter with message search (`after:YYYY-MM-DD`), and call `slack_read_channel` on every active channel.
   - Channels confirmed to have 0 messages inside the window count as **verified quiet** (report their count; do not treat quiet channels as a completeness-gate failure).
4. **Direct writes:**
   - Call `upsert_slack_channel` with nested `messages[]` (`external_ts`, `author`, `summary`, `urgency`, `link_url`, `posted_at`, message-level `tags[]`) for every channel with notable activity.
   - Call `upsert_slack_dm` for notable DMs.
   - When a Slack message affects a meeting today or tomorrow, call `add_event_update(date, event_external_id, source: "slack", title, summary, link_url, run_id)`.
   - Write concrete Slack follow-ups via `upsert_action_item`.
5. **Coverage receipt (required):** Tier 1 channels read, Tier 2 active channels read + quiet channels verified, DMs checked, and any channels skipped due to tool errors.

### Domain 4: Watchlist Topics & Daily Intel (Direct Writes, No Calendar `search_events`)

1. Inspect **every** active topic returned by `list_tracked_topics(active_only: true)`:
   - **Morning run:** refresh **every** topic with `cadence == "every_run"`, `cadence == "daily"` (if last updated before today), or `cadence == "weekly"` (if last updated >= 7 days ago), plus any topic with fresh signals. Split into Subagent 4a (deals) and Subagent 4b (projects/topics + daily intel) whenever > 6 topics are due.
   - **Update run:** refresh `every_run` topics and any topic with new breaking signals.
2. For each due topic, gather across its `sources_json` (Slack, Email, Web; use `get_day_state` for calendar context instead of calling Google Calendar `search_events`) guided by `tracking_prompt` and `search_guidance`.
3. Write immediately via `upsert_topic_update` (`headline`, `delta_note`, 2 to 5 grounded `bullets`, `signal_level`: `quiet | notable | action_needed`, `sources[]`). Pass refreshed `long_markdown` only when `doc_ownership == "managed"` and `generate_brief == true`. Never overwrite `"external"` vault notes.
4. For due topics with genuinely no new signal, still publish a concise `signal_level: "quiet"` check-in so Yarvis reflects that the topic was verified today.
5. **Daily Intel (`upsert_intel_item`):** cover all `intel_search_categories` on morning runs; breaking items and active-deal checks on update runs.
6. Never state a specific number, valuation or date as fact without a source. Mark unverified claims as unverified.

---

## Phase 4: Main-Agent Synthesis & Tag Hygiene

1. **Tag hygiene (`yarvis://docs/tagging-conventions`):** attach only `deal:` and `topic:` tags that exist in `list_tags()` or the live `watchlist`. Never invent them. On a `Tag warning`, retry immediately with the suggested configured tag or drop the hidden one. Use `person:`, `category:`, `custom:` for ad-hoc labels. Omit `pinned` and `color` on routine `upsert_tag`.
2. **User-state protection:** `yarvis mcp` preserves user-checked actions, answers, pinned tags and resolved conflicts. Never reset them.
3. After all subagents return their compact receipts, the main agent writes:
   - `upsert_briefing_day(date, greeting, focus_text, calendar_summary, fun_fact, fun_joke)` (morning, or on update when focus materially changes)
   - Any cross-domain `upsert_question` (after checking `search_briefings` so nothing already answered is re-asked)

---

## Phase 4.5: Pre-Finish Completeness Gate (Required Before `finish_briefing_run`)

Verify all 6 checks from the subagent receipts (or call `get_day_state(date)` to confirm DB counts). If any domain was missed without a hard tool error, dispatch one targeted follow-up call to complete it before closing:

1. **Calendar (Today + Tomorrow):** Both `today` and `tomorrow` queried separately, all events written with Google `external_id`, changed RSVPs/times synced, non-declined overlaps recorded via `upsert_conflict`.
2. **Deep Briefs & Preps:** `scan_local_briefs` checked for today's prep docs and every external company/candidate on today's and tomorrow's calendar; matching briefs read via `read_local_document`, registered with canonical host paths, and linked via `upsert_deep_brief`.
3. **High-Signal Emails Opened & Written:** Full bodies opened for every `act_today`, `[Response Required]`, starred, and active-watchlist email (up to 20) and written via `upsert_email_item`.
4. **Slack Tier 1 + DMs + Active Tier 2 Written:** 100% of Tier 1 channels and DMs read for the true window; active Tier 2 thematic channels read and written via `upsert_slack_channel` (with `messages[]`) / `upsert_slack_dm`; quiet channels verified.
5. **Watchlist Topics & Intel Written:** Every due `tracked_topics` item updated via `upsert_topic_update` (including quiet check-ins) and `intel_search_categories` written on morning runs.
6. **Open Actions & Answers:** New follow-ups written via `upsert_action_item`; newly answered questions marked processed via `mark_question_processed`.

Close the run honestly with `finish_briefing_run(run_id, status, summary)`:
- `status: "completed"` when all 6 checks pass.
- `status: "partial"` when real data was written but one or more domains were genuinely blocked by an external tool/API error (list the exact blocked items in `summary`).
- `status: "failed"` only on fatal startup, MCP, or config failure.

---

## Phase 5: Chat run summary

Return a brief, scannable confirmation:
- Run type, date, `run_id`, status (`completed` / `partial` / `failed`), UTC timestamp.
- Config fingerprint (watchlist counts by kind, VIP channel count, lookback values) and actual RFC 3339 windows used.
- Counts written/updated: events (today + tomorrow), conflicts, deep briefs linked, prep docs linked, event updates, emails (and full bodies opened), Slack channels + messages + DMs, actions, questions, due topics updated/checked, intel items.
- Slack coverage: Tier 1 read, Tier 2 active read + quiet verified, DMs checked, errors.
- Warnings (only genuine errors or unverified external claims).
