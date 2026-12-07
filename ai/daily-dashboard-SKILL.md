---
name: daily-dashboard
version: 2.14.0
description: "Populates and updates Yarvis Dashboard v2 directly in SQLite WAL via `yarvis mcp` using deterministic local Google Calendar sync (`sync_calendar_gws`), deterministic reply-safe Gmail pre-collection (`fetch_gmail_delta_gws`), single-call bootstrap (`get_run_bootstrap`), full-schema batch write tools (`upsert_*_batch`), race-free Phase 4 event updates (`attach_event_updates_batch`), and persistent Slack channel ID caching. Invoked ONLY by /daily-dashboard, never auto-triggered. Supports force=morning|update, date=YYYY-MM-DD, tz=IANA_TZ. Never writes daily.json or question.md, and never generates HTML widgets."
---

# daily-dashboard Skill (v2.14, `yarvis mcp`)

Synthesizes and updates the daily briefing directly into Yarvis's local **SQLite WAL database** via the **`yarvis` MCP server** (`yarvis mcp`). Yarvis watches the WAL file and pushes every write live to the desktop UI within about 1 second.

**MCP-first & deterministic-pipes contract:**
- No `daily.json`, no `question.md`, no HTML widgets. Write only to yarvis.
- Autonomous run: ask no questions in chat. Use `upsert_question` for anything that needs the user.
- **Deterministic pipes, LLM brain:** Let `yarvis mcp` do all raw Google Calendar fetching, conflict clustering, brief/prep matching (`sync_calendar_gws`), and raw Gmail fetching, HTML/quote stripping, noise filtering, and reply-safe dedup (`fetch_gmail_delta_gws`). Spend LLM tokens ONLY on synthesis, triage, Slack, and Watchlist research!
- **Direct subagent writes:** Every gathering subagent writes its own domain directly to `yarvis mcp` batch tools and returns only a short receipt (<= 15 lines) to the main agent.

---

## Arguments

| Argument | Default | Description |
|---|---|---|
| `force={type}` | auto-detect | `morning` (full daily synthesis) or `update` (incremental delta). Only `morning` and `update` are valid. |
| `date={YYYY-MM-DD}` | today in active local TZ | Logical briefing date in the user's active local timezone, not UTC. |
| `tz={IANA_TZ}` | detected local TZ, else `user_profile.timezone` | Timezone override when traveling. |

Announce startup concisely:
> Running daily-dashboard v2.14. Run type: [morning | update]. Date: [YYYY-MM-DD]

---

## Phase 0 & Phase 1: Single-Call Bootstrap + Instant Local Calendar Sync + Start Run

1. Call **`get_run_bootstrap(date, tz, force_run_type?)`** as your FIRST startup read.
   - Returns: `run_type` (`morning` | `update`), `date` (`today`), `tomorrow`, `active_timezone`, pre-computed RFC 3339 `lookback_windows` (with automatic Tue-Fri weekday clamp), `config_fingerprint`, pre-filtered `due_topics[]`, `vip_slack_channels[]` with pre-cached `resolved_channel_id`s, `slack_channel_cache`, `valid_tags[]`, `open_actions[]`, `answered_questions[]`, `email_auto_file_patterns[]`, `calendar_classification`, `intel_search_categories[]`, `user_profile`.
   - Hard stop: if `get_run_bootstrap` fails or returns 0 watchlist items and 0 VIP channels, stop and report it (`finish_briefing_run` with `status: "failed"`).
2. Call `start_briefing_run(date, run_type, summary)` and keep `run_id`.
3. **Run `sync_calendar_gws(date, tz)` right here in Phase 1 (takes ~1.5s, 0 raw Calendar JSON tokens!):**
   - Deterministically syncs `today` + `tomorrow` events, maps attendees/RSVPs, drops personal blocks/working locations, collapses duplicate travel, clusters conflicts, auto-links `prep_doc_id`, and returns `brief_matches` (with top excerpts) + compact `events[]`.
   - Because Calendar events are ALREADY in SQLite before Phase 3 starts, there is ZERO race condition for Slack `add_event_update` or topic lookups!
   - *(Fallback: only if `sync_calendar_gws` errors, e.g. expired `gws` token, note the error in warnings and let Subagent 1 fall back to cloud Google Calendar `list_events` + `upsert_calendar_events_batch` + `match_briefs_for_events`.)*
4. Mark newly answered questions (`status == "answered"`) seen via `mark_question_processed(question_id)`. Never copy answers into `memory.md`.

---

## Execution Environment (Direct-Write Parallel Subagents + Model Tiering)

Each subagent writes its own domain directly via `yarvis mcp` batch tools and returns ONLY a compact receipt (<= 15 lines). When your Agent tool supports `model`, use **`sonnet`** for mechanical triage/sweep subagents and keep **default/opus** for deal synthesis and the main agent.

### Morning Run Fan-Out (4 Parallel Subagents)
Spawn in parallel right after `sync_calendar_gws` completes:
- **Subagent 1 (Deep Briefs & Meeting Prep Polish, `model: sonnet`):** Using `sync_calendar_gws`'s `brief_matches` (and `read_local_document` only if more context is needed), call `upsert_deep_brief` for every matched external company/candidate (and optionally run `deep-company-brief` for up to 2 high-priority unmatched external companies, saving to `~/claude-chats/company-brief/`). Only touch `upsert_calendar_events_batch` if adding `talking_points`/`objective` or if `sync_calendar_gws` failed.
- **Subagent 2 (Gmail Pre-Collected Triage, `model: sonnet`):** Call **`fetch_gmail_delta_gws(since: bootstrap.lookback_windows.email_since, max_threads: 25)`** in 1 call! Rust already filtered out noise, skipped unchanged threads, preserved `new` and `new_reply` threads, fetched ONLY the latest message per thread (zero oversized failures!), and stripped HTML & quoted chains. Summarize and classify directly into **`upsert_email_items_batch`** + **`upsert_actions_batch`**! *(Fallback to Gmail MCP `search_threads` + `filter_candidates` + `get_thread`/`get_message` only if `fetch_gmail_delta_gws` errors.)*
- **Subagent 3 (Slack Tiered Sweep + DMs, `model: sonnet`):** Jump straight to `slack_read_channel(channel_id)` using cached IDs from `bootstrap.vip_slack_channels` / `slack_channel_cache`, persist any newly discovered IDs via `cache_slack_channels`, sweep Tier 1 + active Tier 2 + DMs, commit via `upsert_slack_channels_batch`, `upsert_slack_dm`, and `upsert_actions_batch`. Return meeting-relevant Slack updates as `pending_event_updates[]` (`date`, `event_title_hint`, `title`, `summary`, `link_url`) in your receipt.
- **Subagent 4a (Active Deal Topics, default/opus) + Subagent 4b (Project/Topic Watchlist & Daily Intel, default/opus):**
  - 4a checks **BOTH Slack AND Gmail** (using `fetch_gmail_delta_gws` with deal `extra_queries` or Gmail search, plus Granola if connected) for every `due_topics` item with `kind == "deal"`, then calls `upsert_topic_update`. Never call Calendar `search_events`.
  - 4b updates due non-deal topics via `upsert_topic_update` and commits all daily intel in one `upsert_intel_items_batch`.

### Update Run Fan-Out (2 Mandatory Parallel Subagents, `model: sonnet`)
Calendar is ALREADY synced in Phase 1 via `sync_calendar_gws`! Now run both subagents in parallel:
- **Subagent A (Gmail Delta + Brief Relink):** Call `fetch_gmail_delta_gws(since: bootstrap.lookback_windows.email_since)` -> if `kept_count > 0`, commit via `upsert_email_items_batch` + `upsert_actions_batch`; relink any newly matched `brief_matches` via `upsert_deep_brief`.
- **Subagent B (Tier 1 Slack + DMs + Breaking Topics):** Read Tier 1 Slack channels (using cached IDs!) + DMs since `slack_since` -> `upsert_slack_channels_batch`, `upsert_slack_dm`, return `pending_event_updates[]` in receipt + `upsert_topic_update` for `every_run` topics or breaking deal signals.

---

## Domain Rules

### 1. Calendar & Deep Briefs
- Primary path: `sync_calendar_gws(date, tz)` in Phase 1 handles Today + Tomorrow fetch, personal-block filtering, travel dedup, attendee RSVP mapping, clustered conflict detection, and `match_briefs_for_events` (auto-linking `prep_doc_id`).
- For each matched external company/candidate, call `upsert_deep_brief(subject_type, subject_name, summary, doc_ids, event_id)` grounded in `top_excerpt` (or `read_local_document`).
- Fallback path (only if `sync_calendar_gws` fails): two separate `list_events` calls (today + tomorrow, half-day split on overflow) -> `upsert_calendar_events_batch(events, auto_detect_conflicts: true)` -> `match_briefs_for_events(date, include_tomorrow: true)`.

### 2. Email
- Primary path: `fetch_gmail_delta_gws(since, max_threads: 25)` returns pre-filtered, reply-safe, quote-stripped latest messages with direct Gmail links (`link_url`) and accurate `received_at`.
- Classify every kept thread into `act_today` or `fyi`, preserve `received_at` verbatim so future reply checks stay accurate, and commit in 1 call via `upsert_email_items_batch` (plus follow-up commitments via `upsert_actions_batch`).
- Fallback path (only if `fetch_gmail_delta_gws` fails): Gmail `search_threads` -> `filter_candidates(kind: "email", ...)` -> `get_thread` (with `search_messages` -> `get_message` fallback on oversized threads).

### 3. Slack
- Use cached `resolved_channel_id`s first (zero redundant `slack_search_channels` calls!). Persist any newly resolved IDs via `cache_slack_channels`.
- Tier 1 (100% direct read, morning and update): all active watchlist channels, all `critical`/`high` VIP channels, and DMs/group DMs (`is:dm`, `is:mpim`, plus high-priority attendees and active deals).
- Tier 2 (`normal` thematic channels, morning runs): read in parallel batches; 0-message channels count as verified quiet.
- Commit active channels in 1 call via `upsert_slack_channels_batch` (always include required `external_ts`, `author`, `summary`, `posted_at` on each nested `messages[]` item!), notable DMs via `upsert_slack_dm`, follow-ups via `upsert_actions_batch`, and return meeting-relevant Slack items as `pending_event_updates[]` in your receipt.

### 4. Watchlist Topics & Daily Intel
- Process `bootstrap.due_topics[]`. Deal topics (4a) MUST check BOTH Slack and Gmail (plus Granola if connected). Never call Calendar `search_events`.
- Write each due topic via `upsert_topic_update` (including a concise `signal_level: "quiet"` check-in if checked with no new signal). Pass `long_markdown` only when `doc_ownership == "managed"` and `generate_brief == true`.
- Commit all daily intel in 1 call via `upsert_intel_items_batch(items)`. Use configured `deal:`/`topic:` slugs from `bootstrap.valid_tags` (bare ad-hoc tags auto-normalize to `custom:<slug>`). Mark unverified claims explicitly as unverified.

---

## Phase 4 & 4.5: Main-Agent Synthesis, Event Updates, Completeness Gate & Close

1. Commit all `pending_event_updates[]` from subagent receipts in **1 call** via **`attach_event_updates_batch(updates)`**.
2. Write `upsert_briefing_day(date, greeting, focus_text, calendar_summary, fun_fact, fun_joke)` (morning, or on update when focus materially changes) and any cross-domain `upsert_question` (check `search_briefings` first; raise deal stage mismatches once if uncovered).
3. Verify all 6 gate checks:
   - Calendar Today + Tomorrow synced (`sync_calendar_gws`), conflicts clustered, preps auto-linked, deep briefs linked?
   - Gmail delta fetched (`fetch_gmail_delta_gws`), all kept `new`/`new_reply` threads triaged & written?
   - Slack Tier 1 + DMs + active Tier 2 read (using cached IDs), written with nested `messages[]`, and `attach_event_updates_batch` applied?
   - All `due_topics[]` updated (with Slack + Gmail checked for deals) & intel written on morning runs?
   - Open actions & answered questions processed?
4. Close honestly with `finish_briefing_run(run_id, status, summary)` (`completed` | `partial` | `failed`).

---

## Phase 5: Concise Chat Summary

Report: run type, date, `run_id`, status, `config_fingerprint`, lookback windows used (note if clamped), whether `sync_calendar_gws` and `fetch_gmail_delta_gws` ran deterministically (with skipped noise/unchanged counts), counts written per domain, Slack coverage, and only genuine warnings.
