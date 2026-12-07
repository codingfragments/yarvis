---
name: daily-dashboard
version: 2.13.0
description: "Populates and updates Yarvis Dashboard v2 directly in SQLite WAL via `yarvis mcp` using deterministic single-call bootstrap (`get_run_bootstrap`), reply-safe candidate pre-filtering (`filter_candidates`), full-schema batch write tools (`upsert_*_batch`), race-free Phase 4 event updates (`attach_event_updates_batch`), persistent Slack channel ID caching (`cache_slack_channels`), automatic brief/prep matching (`match_briefs_for_events`), and clustered conflict detection. Invoked ONLY by /daily-dashboard, never auto-triggered. Supports force=morning|update, date=YYYY-MM-DD, tz=IANA_TZ. Direct-write parallel subagents with Sonnet model tiering on mechanical subagents keep token load and cost low. Never writes daily.json or question.md, and never generates HTML widgets."
---

# daily-dashboard Skill (v2.13, `yarvis mcp`)

Synthesizes and updates the daily briefing directly into Yarvis's local **SQLite WAL database** via the **`yarvis` MCP server** (`yarvis mcp`). Yarvis watches the WAL file and pushes every write live to the desktop UI within about 1 second.

**MCP-first & token-efficiency contract:**
- No `daily.json`, no `question.md`, no HTML widgets. Write only to yarvis.
- Autonomous run: ask no questions in chat. Use `upsert_question` for anything that needs the user.
- **Deterministic pipes, LLM brain:** Use `get_run_bootstrap`, `filter_candidates`, `match_briefs_for_events`, `cache_slack_channels`, `upsert_*_batch`, and `attach_event_updates_batch` so Rust handles bootstrapping, cadence math, lookback clamping, noise/reply pre-filtering, brief & prep linking, conflict clustering, and compact write receipts.
- **Direct subagent writes:** Every gathering subagent writes its own domain directly to `yarvis mcp` (preferring batch tools!) and returns only a short receipt (<= 15 lines) to the main agent.

---

## Arguments

| Argument | Default | Description |
|---|---|---|
| `force={type}` | auto-detect | `morning` (full daily synthesis) or `update` (incremental delta). Only `morning` and `update` are valid. |
| `date={YYYY-MM-DD}` | today in active local TZ | Logical briefing date in the user's active local timezone, not UTC. |
| `tz={IANA_TZ}` | detected local TZ, else `user_profile.timezone` | Timezone override when traveling. |

Announce startup concisely:
> Running daily-dashboard v2.13. Run type: [morning | update]. Date: [YYYY-MM-DD]

---

## Phase 0 & Phase 1: Single-Call Bootstrap + Start Run

1. Call **`get_run_bootstrap(date, tz, force_run_type?)`** as your FIRST and ONLY startup read.
   - Replaces 7 separate config/state/tag/action/question/topic calls with one compact JSON containing:
     - `run_type` (`morning` | `update`), `date` (`today`), `tomorrow`, `active_timezone`
     - Pre-computed RFC 3339 `lookback_windows` (`email_since`, `slack_since`, `intel_since`, plus `full_email_since`/`full_slack_since` for newly added watchlist items with `use_full_lookback == true`; on Tue-Fri mornings after a recent completed morning run, lookbacks are clamped automatically)
     - `config_fingerprint` (echo verbatim in your final summary)
     - Pre-filtered `due_topics[]` and `quiet_not_due_topics[]`
     - `vip_slack_channels[]` with pre-cached `resolved_channel_id`s (`C0...`/`G0...`) + `slack_channel_cache` map
     - `valid_tags[]` (configured `deal:` and `topic:` slugs), `open_actions[]`, `answered_questions[]`, `email_auto_file_patterns[]`, `calendar_classification`, `intel_search_categories[]`, `user_profile`.
   - Only read `yarvis://docs/*` resources if you hit a schema uncertainty; do not load all 5 docs every run.
2. Hard stop: if `get_run_bootstrap` fails or returns 0 watchlist items and 0 VIP channels, stop and report it (`finish_briefing_run` with `status: "failed"`).
3. Call `start_briefing_run(date, run_type, summary)` and keep `run_id`.
4. Mark any newly answered questions (`status == "answered"`) seen via `mark_question_processed(question_id)`. Never copy answers into `memory.md`; SQLite `questions` is the live source of truth.

---

## Execution Environment (Direct-Write Parallel Subagents + Model Tiering)

Each subagent writes its own domain directly via `yarvis mcp` batch tools and returns ONLY a compact receipt (<= 15 lines: counts written, key highlights/conflicts, `pending_event_updates[]`, warnings). When your Agent tool supports a `model` parameter, use **`sonnet`** for the mechanical gathering/triage subagents and keep **default/opus** for deal synthesis and the main agent.

### Morning Run Fan-Out (4 or 5 Parallel Subagents)
Spawn in parallel right after `start_briefing_run`:
- **Subagent 1 (Calendar, Conflicts & Briefs/Preps, `model: sonnet`):** Separate Today + Tomorrow `list_events`, single call to `upsert_calendar_events_batch(events, auto_detect_conflicts: true)`, single call to `match_briefs_for_events(date, include_tomorrow: true)` (which auto-links `prep_doc_id` on events!), then `upsert_deep_brief` for matched meetings.
- **Subagent 2 (Gmail Deep Triage, `model: sonnet`):** Search window + watchlist keywords, call **`filter_candidates(kind: "email", ...)`** to drop noise and unchanged threads (while always keeping new threads and `new_reply` threads!), open full bodies for `keep[]` (with `search_messages` -> `get_message` fallback on oversized threads), single `upsert_email_items_batch`, plus `upsert_actions_batch`.
- **Subagent 3 (Slack Tiered Sweep + DMs, `model: sonnet`):** Jump straight to `slack_read_channel(channel_id)` using cached IDs from `bootstrap.vip_slack_channels` / `slack_channel_cache`, persist any newly discovered IDs via `cache_slack_channels`, sweep Tier 1 + active Tier 2 + DMs, commit via `upsert_slack_channels_batch`, `upsert_slack_dm`, and `upsert_actions_batch`. Return any meeting-relevant Slack items as `pending_event_updates[]` (`date`, `event_title_hint`, `title`, `summary`, `link_url`) in your receipt so the Main Agent attaches them in Phase 4 after Calendar finishes!
- **Subagent 4a (Active Deal Topics, default/opus):** For every `due_topics` item with `kind == "deal"`, check **BOTH Slack AND Gmail** (plus Granola if connected; respect `use_full_lookback`), then call `upsert_topic_update`. Never call Calendar `search_events`; use `get_day_state` if needed.
- **Subagent 4b (Project/Topic Watchlist & Daily Intel, default/opus):** Gather & call `upsert_topic_update` for due non-deal topics, and commit all intel in one `upsert_intel_items_batch`. Never call Calendar `search_events`.

### Update Run Fan-Out (2 Mandatory Parallel Subagents, `model: sonnet`)
Always run both subagents across the incremental window (`bootstrap.lookback_windows`), even if a prior run finished recently:
- **Subagent A (Calendar Delta + Brief Relink + Gmail Delta):** Separate Today + Tomorrow `list_events` -> `upsert_calendar_events_batch(auto_detect_conflicts: true)` -> `match_briefs_for_events` relink -> Gmail search -> `filter_candidates` -> body reads on `keep[]` -> `upsert_email_items_batch` + `upsert_actions_batch`.
- **Subagent B (Tier 1 Slack + DMs + Breaking Topics):** Read Tier 1 Slack channels (using cached IDs!) + DMs since `slack_since` -> `upsert_slack_channels_batch`, `upsert_slack_dm`, return `pending_event_updates[]` in receipt + `upsert_topic_update` for `every_run` topics or breaking deal signals.

---

## Domain Rules

### 1. Calendar, Conflicts & Deep Briefs / Preps
1. **Two separate `list_events` calls:** Call 1 for `today` (00:00 to 23:59:59 local), Call 2 for `tomorrow` (00:00 to 23:59:59 local). If a single day overflows, split into `00:00-13:00` and `13:00-23:59` local. Never skip `tomorrow`.
2. Bucket each event's logical `date` in `active_timezone` while keeping offset-bearing RFC 3339 `start_at`/`end_at`. Skip personal blocks per `calendar_classification`, collapse duplicate travel entries.
3. Commit all today + tomorrow events in **1 call** via `upsert_calendar_events_batch(events, auto_detect_conflicts: true)`.
   - Follow the exact item schema (`attendees[]` must be objects `{ name, email?, rsvp_status?, is_external?, is_organizer?, role?, company? }`).
   - `auto_detect_conflicts: true` runs deterministic conflict clustering in Rust: skips declined events and broadcasts (All Hands, Town Hall, Global Sales Call) and collapses N-way overlaps into 1 clean conflict per slot.
4. **One-call brief & auto-prep matching:** Call **`match_briefs_for_events(date, include_tomorrow: true)`**.
   - Automatically matches all `today` + `tomorrow` events against `company-brief/`, `people-brief/`, `briefings/`, and `~/.yarvis/docs/` (ignoring old `YYYY-MM-DD-` prefixes), registers canonical macOS paths, **auto-links `prep_doc_id` on matching events**, and returns `matched_events[]` (with `doc_id`s + `top_excerpt`) and `unmatched_external_events[]`.
   - For each matched external company/candidate, call `upsert_deep_brief(subject_type, subject_name, summary, doc_ids, event_id)` grounded in `top_excerpt` (or `read_local_document`).
   - **Morning runs only:** For up to 2 high-priority companies in `unmatched_external_events[]`, optionally run `deep-company-brief` (saving to `~/claude-chats/company-brief/`), register, and link. On update runs, relink only.

### 2. Email (Reply-Safe Pre-Filter + Full Bodies + Oversized Fallback + Batch Write)
1. Search Gmail using `bootstrap.lookback_windows.email_since` (and `full_email_since` only for `use_full_lookback: true` watchlist items).
2. Immediately pass all candidate `{ external_id, subject, sender, latest_at }` from `search_threads` into **`filter_candidates(kind: "email", candidates)`**:
   - Rust drops configured auto-file noise and unchanged already-stored threads, while **always keeping** brand-new threads, threads with a newer reply (`reason: "new_reply"`), and threads with missing timestamps (fail-open).
3. **Mandatory body read rule (for `keep[]` only):** Open full thread bodies (`get_thread`) for every `act_today`, `[Response Required]`, starred, important, `new_reply`, or active-watchlist thread in `keep[]` (cap at 20 per run).
   - **Oversized-thread fallback (never drop a thread on size!):** When `get_thread` errors on payload size, run `search_messages` (or `list_messages`) for that subject/thread to get individual message IDs, then call `get_message` on just the latest 1 to 2 message IDs and summarize from those!
4. Commit all emails in **1 call** via `upsert_email_items_batch(items)` (always include required `date`, `external_id`, `bucket`, `subject`, `sender`, `summary`, plus `received_at` = RFC 3339 latest message time so future `filter_candidates` reply checks stay accurate!) and extracted commitments in **1 call** via `upsert_actions_batch(items)`.

### 3. Slack (Cached Channel IDs + Tiered Sweep + Race-Free Event Updates)
1. **Use cached IDs first:** Call `slack_read_channel(channel_id, oldest: slack_since)` directly for every channel with a `resolved_channel_id` in `bootstrap.vip_slack_channels` or `bootstrap.slack_channel_cache`.
2. Only call `slack_search_channels` for uncached names/globs (`#*meticulous*`, `#*tensorlake*`, etc.), and persist any newly discovered IDs immediately via **`cache_slack_channels(channels)`**.
3. **Tier 1 (100% direct read, morning and update):** All active watchlist `slack_channels[]`, all `vip_slack_channels[]` with `priority` in `["critical", "high"]`, and **DMs / group DMs** (`is:dm`, `is:mpim`, plus targeted searches for high-priority attendees and active deals).
4. **Tier 2 (`normal` thematic channels, morning runs):** Read in parallel batches; channels with 0 messages inside the window count as **verified quiet** (not a gate failure).
5. Commit active channels in **1 call** via `upsert_slack_channels_batch` (always include required `external_ts`, `author`, `summary`, `posted_at` on each nested `messages[]` item!), notable DMs via `upsert_slack_dm`, and follow-ups via `upsert_actions_batch`.
6. **Do NOT call `add_event_update` inside Subagent 3** (Calendar may still be running in parallel!). Instead, return every meeting-relevant Slack item as `pending_event_updates[]` (`{ date, event_title_hint, source: "slack", title, summary, link_url }`) in your receipt for the Main Agent to commit in Phase 4!

### 4. Watchlist Topics & Daily Intel
1. Process `bootstrap.due_topics[]` (split into 4a deals and 4b projects/topics + intel when > 6 topics are due).
2. **Deal topics (4a) MUST check BOTH Slack AND Gmail** (plus Granola if connected) for every active `kind == "deal"` item. Never call Google Calendar `search_events`; use `get_day_state` if calendar context is needed.
3. Write each due topic via `upsert_topic_update` (including a concise `signal_level: "quiet"` check-in if checked with no new signal). Pass `long_markdown` only when `doc_ownership == "managed"` and `generate_brief == true`.
4. Commit all daily intel in **1 call** via `upsert_intel_items_batch(items)`. Use configured `deal:`/`topic:` slugs from `bootstrap.valid_tags` (bare ad-hoc tags are normalized to `custom:<slug>` automatically).
5. Mark unverified external numbers/claims explicitly as unverified.

---

## Phase 4 & 4.5: Main-Agent Synthesis, Event Updates, Completeness Gate & Close

1. **Attach all `pending_event_updates[]`** returned by Subagent 3 (Slack) and Subagent 2 (Email) in **1 single call** via **`attach_event_updates_batch(updates)`** (Calendar is now guaranteed written; `event_title_hint` resolves each event cleanly!).
2. Write `upsert_briefing_day(date, greeting, focus_text, calendar_summary, fun_fact, fun_joke)` (morning, or on update when focus materially changes) and any cross-domain `upsert_question` (check `search_briefings` first; if a deal's `stage` contradicts live sources and no question covers it, raise it once).
3. Verify all 6 gate checks from subagent receipts:
   - Calendar Today + Tomorrow written & conflicts clustered?
   - `match_briefs_for_events` run, preps auto-linked & deep briefs linked?
   - `filter_candidates` run, high-signal emails opened (with `search_messages` -> `get_message` fallback on oversized threads) & written?
   - Slack Tier 1 + DMs + active Tier 2 read (using cached IDs), written with nested `messages[]`, and `attach_event_updates_batch` applied?
   - All `due_topics[]` updated (with Slack + Gmail checked for deals) & intel written on morning runs?
   - Open actions & answered questions processed?
4. Close honestly with `finish_briefing_run(run_id, status, summary)`:
   - `"completed"` when all 6 checks pass.
   - `"partial"` when real data was written but a domain hit a genuine external tool error.
   - `"failed"` only on fatal startup/config failure.

---

## Phase 5: Concise Chat Summary

Report: run type, date, `run_id`, status, `config_fingerprint`, lookback windows used (note if clamped), counts written per domain (including `filter_candidates` skipped counts, auto-linked preps, and attached event updates), Slack coverage (Tier 1 read, Tier 2 active / quiet verified, DMs checked), and only genuine warnings.
