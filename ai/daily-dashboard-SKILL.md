---
name: daily-dashboard
version: 2.21.0
description: "Populates and updates Yarvis Dashboard v2 directly in SQLite WAL via `yarvis mcp` using deterministic local Google Calendar sync (`sync_calendar_gws`), deterministic reply-safe Gmail pre-collection (`fetch_gmail_delta_gws`), single-call bootstrap (`get_run_bootstrap` incl. tiered Slack lookbacks, `open_slack_carryovers[]`, `pending_questions[]`, `question_counts`, `watchlist_stages[]`, `pending_instructions[]`, and `formatting_guidelines`), 3-layer Slack sweep with hourly `reconcile_slack_carryovers`, structured 6-category Question discovery + answer application (`apply_answered_topic_stage`, `close_question`), dedicated 7-day 1:1 prep synthesis, managed 1-page quick briefs, full-schema batch writers, `get_event_detail` read-back verification, race-free Phase 4 event updates, bounded retries, and self-diagnosing `run_doctor`. Invoked ONLY by /daily-dashboard, never auto-triggered. Supports force=morning|update, date=YYYY-MM-DD, tz=IANA_TZ. Never writes daily.json or question.md, and never generates HTML widgets."
---

# daily-dashboard Skill (v2.21, `yarvis mcp`)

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
> Running daily-dashboard v2.21. Run type: [morning | update]. Date: [YYYY-MM-DD]

---

## Transient Error & Retry Policy (Mandatory)

- **Transient errors (request timed out, HTTP 429 rate limit, 5xx, temporary connector blip):** Retry up to **2 times** before skipping or logging a warning. If a call failed due to payload size/truncation, narrow the scope on retry (smaller `limit`, half-day calendar window, or `search_messages` -> `get_message` for the latest 1 to 2 messages on oversized Gmail threads).
- **Hard auth errors (HTTP 401/403 expired OAuth):** Do NOT loop. Fall back immediately to the alternate connector (`sync_calendar_gws` <-> Google Calendar MCP, `fetch_gmail_delta_gws` <-> Gmail MCP) and record a single actionable fix hint in Warnings.
- **Self-diagnostics:** Whenever asked to inspect run health or recurring failures, call `run_doctor(live: false, include_sessions: true, session_limit: 5)` to inspect environment health plus recent Cowork session errors, compactions, and token trends.

---

## Phase 0 & Phase 1: Single-Call Bootstrap + Instant Local Calendar Sync + Start Run

1. Call **`get_run_bootstrap(date, tz, force_run_type?)`** as your FIRST startup read.
   - Returns: `run_type` (`morning` | `update`), `date` (`today`), `tomorrow`, `active_timezone`, pre-computed RFC 3339 `lookback_windows` (`slack_since`, `vip_slack_since`, `slack_carryover_since`, `email_since`, with automatic Tue-Fri weekday clamp), `config_fingerprint`, pre-filtered `due_topics[]`, `watchlist_stages[]` (stage snapshot for ALL active watchlist items), `vip_slack_channels[]` with pre-cached `resolved_channel_id`s, `slack_channel_cache`, **`open_slack_carryovers[]`** (today's active `unanswered`/`saved` Slack items to reconcile on update runs), `valid_tags[]`, `open_actions[]`, **`pending_questions[]`**, **`answered_questions[]`** (with `external_key`, `context`, `answered_at`), **`question_counts`** (`{ created_today, pending_total }`), **`pending_instructions[]`** (user-entered per-item or recurring instructions from Yarvis!), **`formatting_guidelines`** (binding Yarvis UI/Markdown rules for sidebar vs card vs `.md` surfaces), `email_auto_file_patterns[]`, `calendar_classification`, `intel_search_categories[]`, `user_profile` (incl. `slack_user_id`).
   - Hard stop: if `get_run_bootstrap` fails or returns 0 watchlist items and 0 VIP channels, stop and report it (`finish_briefing_run` with `status: "failed"`).
   - **Formatting contract (Mandatory on every run):** Treat `bootstrap.formatting_guidelines` as active session memory rules for all writes (full reference: `yarvis://docs/formatting-guidelines`). Pass `bootstrap.formatting_guidelines` verbatim into every subagent prompt so every writer formats for Yarvis's 380px Right Rail (`prior_recap` as reverse-chronological bold-dated bullets, bold lead-ins on `talking_points`/`bullets`, max 2-col tables in sidebar fields, no `#`/`##` headings in sidebar fields).
2. Call `start_briefing_run(date, run_type, summary)` and keep `run_id`.
3. **Honor `bootstrap.pending_instructions[]` (Closed Review Loop):**
   - Pass every matching instruction to the responsible subagent (or handle directly in the Main Agent) so every user-requested addition, correction, or recurring preference is applied on this run.
   - After applying an instruction, call **`mark_instruction_applied(id, note)`** with a concise 1-line summary of what changed (`next_run` instructions transition to `applied`; `recurring` instructions record `applied_at` and stay active).
4. **Run `sync_calendar_gws(date, tz)` right here in Phase 1 (takes ~1.5s, 0 raw Calendar JSON tokens!):**
   - Deterministically syncs `today` + `tomorrow` events, maps attendees/RSVPs, drops personal blocks/working locations, collapses duplicate travel, clusters conflicts, auto-links `prep_doc_id`, and returns `brief_matches` (with top excerpts) + compact `events[]`.
   - Because Calendar events are ALREADY in SQLite before Phase 3 starts, there is ZERO race condition for Slack `add_event_update` or topic lookups!
   - *(Fallback: only if `sync_calendar_gws` errors, e.g. expired `gws` token, note the error in warnings and let Subagent 1 fall back to cloud Google Calendar `list_events` + `upsert_calendar_events_batch` + `match_briefs_for_events`.)*
5. **Consume & apply `bootstrap.answered_questions[]` BEFORE marking processed (Closed Decision Loop):**
   - Pass all relevant `answered_questions[]` (both `answered` and `processed`) into the matching subagents so every domain reflects Stefan's live decisions.
   - If an answered question clearly confirms a deal/topic stage change that differs from `bootstrap.watchlist_stages[]`, apply it deterministically via **`apply_answered_topic_stage(question_id, topic_slug, expected_current_stage, new_stage)`**! (If the answer implies a broader config change not supported via MCP, surface it explicitly in Phase 5 Warnings rather than pretending it was applied.)
   - **Do NOT** call `mark_question_processed(question_id)` at startup — call it in **Phase 4** ONLY AFTER the answer has been incorporated into this run's synthesis and any confirmed stage update has succeeded. Never copy answers into `memory.md`.

---

## Execution Environment (Direct-Write Parallel Subagents + Model Tiering)

Each subagent writes its own domain directly via `yarvis mcp` batch tools and returns ONLY a compact receipt (<= 15 lines), which MUST end with a **`question_candidates[]`** line: either `none` or `1–2` compact candidates (`category | q:v1:... | title | evidence | consequence | deadline?`). Subagents do **NOT** call `upsert_question` directly — the Main Agent deduplicates, ranks against the daily budget, and writes selected questions in Phase 4! When your Agent tool supports `model`, use **`sonnet`** for mechanical triage/sweep subagents and keep **default/opus** for deal synthesis and the main agent.

### Morning Run Fan-Out (5 Parallel Subagents)
Spawn in parallel right after `sync_calendar_gws` completes:
- **Subagent 1 (Meeting Background, History & Quick Briefs, default/opus):** ALWAYS spawn this subagent on morning runs! Its job is to make every substantive meeting on today's and tomorrow's calendar immediately useful when clicked in Yarvis's Calendar view (not thin public-only stubs!):
  1. **ALWAYS search internal sources FIRST** (before `WebSearch`!) for every substantive meeting (external company calls, diligence syncs, 3/6/9 reviews, key 1:1s, CorpDev Team/Pod syncs):
     - **Slack history (`slack_search_public_and_private`):** Search the company name, email domain, attendee names, and topic across `#corpdev-backroom`, `#corpdev-eng-backroom`, `#corpdev-sec-pod`, `#corpdev-vc-chats`, deal channels, and DMs (do not limit history lookups to 7 days when researching a stealth/returning startup!).
     - **Gmail history (`fetch_gmail_delta_gws(extra_queries: [...])` or Gmail `search_threads`):** Pull intro emails, forwarded decks, prior threads, and invite context.
     - **Yarvis history (`search_briefings(query)`):** Pull past meetings, decisions, open actions, and answers on the same company, topic, or person.
     - **Public `WebSearch` (secondary):** Only after checking internal Slack + Gmail + Yarvis, fill public product/funding/team context for external companies.
  2. **Dedicated 1:1 Prep Recipe (`event_type == "1on1"` or 2-person internal syncs like `Stefan / Gabriel`, `Boyan / Stefan`, `Stefan / Ignacio`, `Erhan x Stefan`, `Stefan / Brian`):**
     - **Never** reuse old prep docs for 1:1s!
     - Gather the **last 7 days** of: (a) DMs/group DMs and shared internal Slack channels (`#corpdev-backroom`, `#corpdev-eng-backroom`, `#corpdev-sec-pod`, active deal channels) involving that person, (b) recent Gmail threads exchanged with or CC'ing that person, (c) the latest **Corp Dev sync / weekly / bi-weekly artifact** (`search_briefings("corpdev")` + `#corpdev-org-all` / `#corpdev-backroom` / linked doc), and (d) shared open actions and active deals/projects.
     - Synthesize fresh, grounded `objective`, 7-day `prior_recap`, and 3 to 5 concrete `talking_points` directly onto the 1:1 event.
  3. **Write a rich in-event summary directly onto every substantive calendar event** in 1 call via `upsert_calendar_events_batch(events, auto_detect_conflicts: false)`:
     - `objective`: crisp 2 to 3 sentence summary of what the meeting is about and why it is happening now (**bold** the #1 goal, decision, or blocker; grounded in invite notes + email + Slack).
     - `prior_recap`: concrete meeting history and background formatted per `bootstrap.formatting_guidelines` — **never a single prose wall**; use reverse-chronological Markdown bullets starting with a **bold date** (`- **Dec 8** — takeaway *[Gmail]*`), optional 2-col table for 3+ metrics/open loops, and inline `[links](url)` when helpful.
     - `talking_points`: 3 to 5 specific questions, decisions, or points Stefan should bring into the room, each starting with a **bold 2–4 word lead-in** (no leading `-`).
     - *(To verify or inspect any event's stored `objective`, `prior_recap`, `talking_points`, deep briefs, or updates, call `get_event_detail(event_id)` — `get_day_state` only returns compact previews.)*
  3. **Deep Briefs & Managed Quick Briefs (`upsert_deep_brief`):**
     - For every meeting in `sync_calendar_gws.brief_matches.matched_events[]`, link its real evergreen `company-brief/` / `people-brief/` `doc_ids` via `upsert_deep_brief(subject_type, subject_name, summary, doc_ids, event_id)` grounded in `top_excerpt` (or `read_local_document`).
     - For **every** external company or candidate in `unmatched_external_events[]`, call **`upsert_deep_brief(..., date, event_id, summary, quick_brief_markdown)`** with a **grounded** 1-page quick brief incorporating **internal Slack/Gmail intro, deck & `#corpdev-backroom` history FIRST**, plus public web info (marking only genuinely unfound facts as `[unverified]`). `yarvis mcp` atomically writes `~/.yarvis/docs/briefs/<date>-<type>-<slug>.md` (`ownership: managed`), indexes it in FTS5, and attaches it straight to Yarvis's Event Inspector!
- **Subagent 2 (Gmail Pre-Collected Triage, `model: sonnet`):** Call **`fetch_gmail_delta_gws(since: bootstrap.lookback_windows.email_since, max_threads: 25)`** in 1 call! Rust already filtered out noise, skipped unchanged threads, preserved `new` and `new_reply` threads, fetched ONLY the latest message per thread (zero oversized failures!), and stripped HTML & quoted chains. Summarize and classify directly into **`upsert_email_items_batch`** + **`upsert_actions_batch`**! *(Fallback to Gmail MCP `search_threads` + `filter_candidates` + `get_thread`/`get_message` only if `fetch_gmail_delta_gws` errors.)*
- **Subagent 3 (Slack 3-Layer Sweep + DMs, `model: sonnet`):** Jump straight to `slack_read_channel(channel_id, response_format: "detailed")` using cached IDs from `bootstrap.vip_slack_channels` / `slack_channel_cache`, persist newly discovered IDs via `cache_slack_channels`, sweep all 3 layers (Layer 1: `normal` since `slack_since` as `bucket: "recent"`, `critical`/`high` VIP & active deal channels since `vip_slack_since` with older items as `bucket: "rolling"`; Layer 2: unanswered DMs/`@mentions`/asks back to `slack_carryover_since` where the user has neither replied nor reacted as `bucket: "unanswered"`; Layer 3: `is:saved` / `is:todos` back to `slack_carryover_since` as `bucket: "saved"`), and commit via `upsert_slack_channels_batch`, `upsert_slack_dm`, and `upsert_actions_batch`. Return meeting-relevant Slack updates as `pending_event_updates[]` (`date`, `event_title_hint`, `title`, `summary`, `link_url`) in your receipt.
- **Subagent 4a (Active Deal Topics, default/opus) + Subagent 4b (Project/Topic Watchlist & Daily Intel, default/opus):**
  - 4a checks **BOTH Slack AND Gmail** (using `fetch_gmail_delta_gws` with deal `extra_queries` or Gmail search, plus Granola if connected) for every `due_topics` item with `kind == "deal"`, then calls `upsert_topic_update`. Never call Calendar `search_events`.
  - 4b MUST update **every** non-deal topic in `bootstrap.due_topics[]`, including due `weekly` topics (such as `code-review` and `corpdev-weekly`), via `upsert_topic_update` (even if `signal_level: "quiet"`), and commit all daily intel in one `upsert_intel_items_batch`.

### Update Run Fan-Out (2 Mandatory Parallel Subagents, `model: sonnet`)
Calendar is ALREADY synced in Phase 1 via `sync_calendar_gws`! Now run both subagents in parallel:
- **Subagent A (Gmail Delta + Brief Relink):** Call `fetch_gmail_delta_gws(since: bootstrap.lookback_windows.email_since)` -> if `kept_count > 0`, commit via `upsert_email_items_batch` + `upsert_actions_batch`; relink any newly matched `brief_matches` via `upsert_deep_brief`.
- **Subagent B (Tier 1 Slack + Carryover Reconciliation + Breaking Topics):** Read Tier 1 Slack channels (using cached IDs!) + DMs since `slack_since` (`bucket: "recent"`), paginate `is:saved` / `is:todos` completely (omit `active_saved_*` if truncated/errored!), and check only the open `unanswered` items in `bootstrap.open_slack_carryovers[]` (using `resolved_channel_id` + `external_key`) for a reply or reaction from the user -> `upsert_slack_channels_batch`, `upsert_slack_dm` (canonical `dm:<conv_id>:<ts>`), **`reconcile_slack_carryovers(date, tz: bootstrap.active_timezone, ...)`**, return `pending_event_updates[]` in receipt + `upsert_topic_update` for `every_run` topics or breaking deal signals.

---

## Domain Rules

### 1. Calendar Background, History & Quick Meeting Briefs
- Primary path: `sync_calendar_gws(date, tz)` in Phase 1 handles Today + Tomorrow fetch (including cleaned Google Calendar invite descriptions in `notes`), personal-block filtering, travel dedup, attendee RSVP mapping, clustered conflict detection, and `match_briefs_for_events` (date-scoped for `briefings/` preps; evergreen across dates for `company-brief/` and `people-brief/`).
- Enrich **every substantive meeting** (today + tomorrow) directly on the event row via `upsert_calendar_events_batch(auto_detect_conflicts: false)` with `objective` (concise summary), `prior_recap` (background & history from Slack `#corpdev-backroom`/deal channels, Gmail, and `search_briefings`), and `talking_points` (3 to 5 concrete points/questions).
- For every matched external company/candidate, call `upsert_deep_brief(subject_type, subject_name, summary, doc_ids, event_id)` grounded in `top_excerpt` (or `read_local_document`). Never overwrite external full deep dives in `~/claude-chats/company-brief/`.
- For every unmatched external company/candidate on morning runs (`unmatched_external_events[]`), ALWAYS search **Slack + Gmail + `search_briefings` FIRST** (before WebSearch!) and pass a rich, internally grounded 1-page **`quick_brief_markdown`** directly to `upsert_deep_brief` so every external meeting gets a useful clickable brief inside Yarvis's Event Inspector. On update runs, relink existing briefs only.
- Fallback path (only if `sync_calendar_gws` fails): two separate `list_events` calls (today + tomorrow, half-day split on overflow) -> `upsert_calendar_events_batch(events, auto_detect_conflicts: true)` -> `match_briefs_for_events(date, include_tomorrow: true)`.

### 2. Email
- Primary path: `fetch_gmail_delta_gws(since, max_threads: 25)` returns pre-filtered, reply-safe, quote-stripped latest messages with direct Gmail links (`link_url`) and accurate `received_at`.
- Classify every kept thread into `act_today` or `fyi`, preserve `received_at` verbatim so future reply checks stay accurate, and commit in 1 call via `upsert_email_items_batch` (plus follow-up commitments via `upsert_actions_batch`, always passing the thread's `link_url` as `source_url` and `"Gmail"` or sender context as `source_label`).
- Fallback path (only if `fetch_gmail_delta_gws` fails): Gmail `search_threads` -> `filter_candidates(kind: "email", ...)` -> `get_thread` (with `search_messages` -> `get_message` fallback on oversized threads).

### 3. Slack (3-Layer Sweep + Hourly Reconciliation)
- Use cached `resolved_channel_id`s first (zero redundant `slack_search_channels` calls!). Persist any newly resolved IDs via `cache_slack_channels`. Use `bootstrap.user_profile.slack_user_id` (falling back to one `slack_search_users` lookup on `user_profile.email` if empty) to detect whether the user has replied or reacted.
- **Layer 1 — Tiered Channel Lookback:**
  - **Tier 1 (`critical`/`high` VIP + active deal/watchlist channels):** On morning runs, read back to `lookback_windows.vip_slack_since` (`response_format: "detailed"`); tag messages at/after `slack_since` with `bucket: "recent"` and older messages in `[vip_slack_since, slack_since)` with `bucket: "rolling"`. On update runs, read incrementally since `slack_since` (`bucket: "recent"`).
  - **Tier 2 (`normal` thematic channels, morning runs):** Read since `slack_since` (`bucket: "recent"`) in parallel batches; 0-message channels count as verified quiet.
- **Layer 2 — Unanswered Items (up to `lookback_windows.slack_carryover_since`):**
  - On morning runs, check DMs/group DMs (`is:dm`, `is:mpim`), direct `@mentions` (`<@slack_user_id>`), and direct asks in Tier 1 channels back to `slack_carryover_since`.
  - Surface older messages with **`bucket: "unanswered"`** ONLY when the user has **neither replied** (posted after the message in that DM or in the thread) **nor reacted** with any emoji (`response_format: "detailed"` includes reactions and thread info).
- **Layer 3 — Native Slack Saved / Later (`is:saved` / `is:todos`):**
  - Run `slack_search_public_and_private` with `filters: "is:saved"` (and `is:todos` when supported) bounded by `slack_carryover_since`, **paginating via `next_cursor` until exhausted**, and write kept items with **`bucket: "saved"`**.
- **Canonical DM Identity Contract (Mandatory):**
  - Always use **`dm:<conv_id>:<message_ts>`** (e.g. `dm:D01234567:1733645123.000100`, using the immutable Slack DM/MPIM conversation ID or user ID + message `ts`) as `external_id` on `upsert_slack_dm`, and always pass the real Slack DM permalink as `link_url`.
- **Hourly `update` Reconciliation (`reconcile_slack_carryovers`):**
  - Pass **`tz: bootstrap.active_timezone`** so logical-date comparisons match the user's local day (not UTC).
  - Paginate `is:saved` (and `is:todos` when supported) to completion before supplying `active_saved_messages` / `active_saved_dm_external_ids`. **Omit** an `active_saved_*` snapshot (do NOT pass a partial list or `[]`) if search errored, hit result caps, or pagination was incomplete, and log a warning — omitted means "unknown / preserve existing saves", while `[]` means "confirmed zero saved items".
  - For each open `unanswered` entry in `bootstrap.open_slack_carryovers[]`, jump straight to `resolved_channel_id` (both channels and canonical DMs) to check whether the user replied (in DM or thread) or added a reaction; reuse `external_key` verbatim in `resolved_dm_external_ids` and `{ channel_name, external_ts: external_key }` in `resolved_messages`. Confirmed `active_saved_*` bookmarks always survive reply/reaction resolution.
  - If a previously `saved` direct ask was unsaved in Slack AND still has no reply/reaction from the user, re-upsert it with `bucket: "unanswered"` right after `reconcile_slack_carryovers` so it reopens cleanly as `unanswered`.
  - Call **`reconcile_slack_carryovers(date, tz: bootstrap.active_timezone, ...)`** once; older carryovers disappear live via WAL, same-day ones demote cleanly to `recent` (without re-firing notifications), and normal `recent` messages are never pruned.
- Commit active channels in 1 call via `upsert_slack_channels_batch` (always include `external_ts`, `author`, `summary`, `posted_at`, and `bucket` on each nested `messages[]` item!), notable DMs via `upsert_slack_dm` (canonical `dm:<conv_id>:<ts>`, `bucket`, and Slack permalink `link_url`), follow-ups via `upsert_actions_batch` (always pass the originating Slack message/channel permalink as `source_url` and `#channel` or `Slack DM` as `source_label`, or doc URL + label for doc tasks!), and return meeting-relevant Slack items as `pending_event_updates[]` in your receipt.

### 4. Watchlist Topics & Daily Intel
- Process **EVERY** topic in `bootstrap.due_topics[]` (do not skip due `weekly` topics like `code-review` or `corpdev-weekly`!). Deal topics (4a) MUST check BOTH Slack and Gmail (plus Granola if connected). Never call Calendar `search_events`.
- Write each due topic via `upsert_topic_update` (including a concise `signal_level: "quiet"` check-in if checked with no new signal). Pass `long_markdown` only when `doc_ownership == "managed"` and `generate_brief == true`.
- Commit all daily intel in 1 call via `upsert_intel_items_batch(items)`. Use configured `deal:`/`topic:` slugs from `bootstrap.valid_tags` (bare ad-hoc tags auto-normalize to `custom:<slug>`). Mark unverified claims explicitly as unverified.

### 5. Questions & Decision Discovery (Mandatory Subagent Evaluation + Centralized Selection)
- **Governing rule:** Ask when Stefan holds missing judgment, preference, or context that would materially change what Yarvis tracks, prioritizes, frames, or recommends. **Do NOT ask** merely because someone asked Stefan to perform a routine task (routine execution stays an `action_item`). Questions and actions may coexist when distinct (e.g., Question = which slot/stance to pick; Action = reply once decided).
- **6 Qualifying Trigger Categories** (every subagent evaluates its domain and emits `0–2` `question_candidates[]` or explicit `none`):
  - **A. Watchlist / stage / config calibration:** Credible fresh evidence contradicts `bootstrap.watchlist_stages[]`, or an emerging deal/topic appears repeatedly and isn't tracked (check `bootstrap.watchlist_stages` / `list_tracked_topics(active_only: false, briefs_only: false)` first; nullable `stage: null` alone is NOT a trigger).
  - **B. Ambiguous external meetings / people:** Internal Slack + Gmail + Yarvis research could not establish identity, purpose, or relevance AND that uncertainty materially changes prep.
  - **C. Scheduling / conflict tradeoffs (time-bound):** Two viable commitments compete and priorities/RSVPs don't resolve it. Never ask retrospectively after the meeting passed.
  - **D. Executive / deal stance & judgment:** Conflicting internal signals (e.g. team vs exec view) or an explicit request for Stefan's subjective position on a consequential call/disclosure.
  - **E. Triage / noise calibration (low frequency, <= 1/week):** Repeated misclassification or recurring blast pattern where one rule improves future runs (never ask 3 separate questions for 3 similar OKR emails).
  - **F. Ownership & delegation:** Genuinely unclear whether Stefan or another lead owns an ongoing thread/follow-up so Yarvis tracks the right owner.
- **Anti-Fatigue Guardrails (enforced centrally by Main Agent in Phase 4):**
  - **Daily budget (cap, never a quota):** `0–3` new on morning runs, `0–1` new on update runs, max **3/day** total (check `bootstrap.question_counts.created_today`). Suppress non-urgent additions when `bootstrap.question_counts.pending_total >= 5`.
  - **One decision per question:** Never bundle two companies/decisions into one question; include concrete options, brief evidence, and what the answer changes in `context`.
  - **Stable semantic `external_key` + local date:** Always pass `external_key` (`q:v1:<category>:<subject>`, e.g. `q:v1:watch:xbow`, `q:v1:stage:meticulous`, `q:v1:stance:<slug>:<episode>`, `q:v1:schedule:<id>`, `q:v1:triage:<pattern>`) and `asked_date: bootstrap.date`. Check both `bootstrap.pending_questions[]` and `bootstrap.answered_questions[]` (including legacy unkeyed answers semantically) — never re-ask an already-answered decision without materially new evidence, and never repurpose an answered key for a new decision.
  - **Retire expired pending questions:** If an entry in `bootstrap.pending_questions[]` is a time-bound scheduling/conflict question whose window has already passed (or whose underlying conflict/stage mismatch is now resolved), call **`close_question(question_id, status: "expired")`** instead of leaving it rotting.

---

## Phase 4 & 4.5: Main-Agent Synthesis, Event Updates, Question Selection, Completeness Gate & Close

1. Commit all `pending_event_updates[]` from subagent receipts in **1 call** via **`attach_event_updates_batch(updates)`**.
2. Write `upsert_briefing_day(date, greeting, focus_text, calendar_summary, fun_fact, fun_joke)` (morning, or on update when focus materially changes).
3. **Centralized Question Selection & Closed Decision Loop:**
   - Collect `question_candidates[]` from every subagent receipt, deduplicate against `bootstrap.pending_questions[]` and `bootstrap.answered_questions[]` (plus `search_briefings`), rank by urgency/consequence/reusability under the daily budget (`created_today <= 3`, `pending_total < 5` for non-urgent), and call **`upsert_question(external_key, title, context, asked_date: bootstrap.date, tags)`** for selected candidates only.
   - Expire any past-deadline scheduling questions in `bootstrap.pending_questions[]` via `close_question(id, "expired")`.
   - Call **`mark_question_processed(question_id)`** on newly answered (`status == "answered"`) questions ONLY AFTER their answers were applied to this run (and any confirmed stage change succeeded via `apply_answered_topic_stage`).
4. Verify all 6 gate checks:
   - Calendar Today + Tomorrow synced (`sync_calendar_gws`), conflicts clustered, preps auto-linked, deep briefs linked?
   - Gmail delta fetched (`fetch_gmail_delta_gws`), all kept `new`/`new_reply` threads triaged & written?
   - Slack coverage verified for run type (Morning: Tier 1 VIP rolling + Tier 2 recent + unanswered + fully paginated `is:saved`; Update: incremental Tier 1 + DMs + `reconcile_slack_carryovers(date, tz)` with incomplete-snapshot warnings if any), written with nested `messages[]` + `bucket`, and `attach_event_updates_batch` applied?
   - All `due_topics[]` updated (with Slack + Gmail checked for deals) & intel written on morning runs?
   - Every gathering subagent evaluated Question triggers (`question_candidates[]` reported), Main Agent applied daily budget/dedup, expired stale pending questions, and incorporated `answered_questions[]` + `pending_instructions[]` before marking processed/applied?
5. Close honestly with `finish_briefing_run(run_id, status, summary)` (`completed` | `partial` | `failed`).

---

## Phase 5: Concise Chat Summary

Report: run type, date, `run_id`, status, `config_fingerprint`, lookback windows used (note if clamped), whether `sync_calendar_gws` and `fetch_gmail_delta_gws` ran deterministically (with skipped noise/unchanged counts), counts written per domain, Slack coverage, Questions summary (candidates considered / created / expired / suppressed + reason, and any answered stage updates applied), and only genuine warnings.
