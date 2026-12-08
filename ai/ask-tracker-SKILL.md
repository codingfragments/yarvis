---
name: ask-tracker
version: 3.2.0
description: Refresh one or all Executive Ask Trackers (Oli, Bharat, Alexis, Sesh, Erhan, or any principal configured in Yarvis Settings) directly into Yarvis SQLite via yarvis mcp. Covers Gmail, Slack, and Granola with strict write safety, closed-ask audit support, and post-write verification.
---

# Executive Ask Tracker (Yarvis Native Multi-Principal)

Refresh asks, follow-ups, responses, and progress updates from any tracked executive (Oli, Bharat, Alexis, Sesh, Erhan, or any principal added in Yarvis Settings) directly into Yarvis SQLite (`~/.yarvis/yarvis.db`) via `yarvis mcp`. Yarvis watches the database and updates `/trackers` and `/trackers/<slug>` live in real time.

No Python scripts, no JSON files on disk, no HTML builds, and no file writes required.

## Parameters & Target Selection

The caller may pass:
- `tracker`: a single tracker slug (`oli`, `bharat`, `alexis`, `sesh`, `erhan`, ...), a comma-separated list (`oli,bharat`), or `all` (every active tracker returned by `ask_tracker_list(active_only=true)`). Default if unspecified: `oli`.
- `mode`: `incremental` (default), `sweep` (full re-check of stale open/in-progress asks + wider lookback), or `audit` (inspect & patch missing dates, unresolved groups, or stale states including closed asks).
  - If running on an **even ISO week Monday** and mode is unspecified, default to `sweep`; otherwise `incremental`.
  - If a tracker has **zero asks and no cursors yet** (first-time bootstrap), automatically run an initial 60-day `sweep` lookback so the tracker starts populated.

If `tracker=all` or multiple slugs are requested, call `ask_tracker_list(active_only=true)` first, then process each target tracker cleanly (sequentially or via parallel subagents, one per tracker slug). Never mix asks or updates across tracker slugs.

## Core Write & Data Integrity Rules

1. **Canonical `snake_case` field names everywhere:** Always use `ask_date`, `source_link`, `owner_group`, `owner_title`, `ask_type`, `last_activity`, `next_step`, `followup_notes`, `source_id` on both `upserts[]` and `patches[].set`. (Yarvis also accepts `url` and legacy aliases, and flags any unknown patch key in `problems[]`.)
2. **Always include `source_link` when available (optional, highly recommended):** Populate `source_link` on every ask pointing directly to the originating Slack message/thread permalink (`https://dd.enterprise.slack.com/archives/<channel>/p<ts>`), Gmail thread (`https://mail.google.com/mail/u/0/#all/<thread_id>`), or Granola meeting (`https://notes.granola.ai/d/<meeting_id>`) so the user can jump straight to the exact source context.
3. **Use `patches[]` to edit existing asks; never re-upsert blindly:** `upserts[]` is for brand-new asks. To fix an existing ask's `ask_date`, `source_link`, `owner_group`, `state`, `topic`, `summary`, `next_step`, or `responses`, inspect it first with `ask_tracker_list_asks` and send a targeted entry in `patches[]`.
4. **Auto-wake on new activity:** Whenever new activity (`add_responses`, `add_followup_notes`, or a newer `last_activity`) is merged onto an ask that was manually marked answered, silenced/muted, or snoozed, Yarvis automatically wakes it back to active and reports the count in `woken`. Always report new thread activity even on asks that were previously answered or silenced.
3. **Inspect closed asks before auditing or repairing:** `ask_tracker_get_recheck` returns live asks (`open`, `in_progress`, recent `fyi`). Whenever repairing missing fields or checking closed asks (`answered`, `passed`, `fyi`), call `ask_tracker_list_asks({ tracker, include_closed: true, only_missing_fields: true })` (or pass `ids: [...]`) so existing summaries and response details are preserved.
4. **State transitions on replied threads:** Whenever an ask has team replies (`responses.length > 0`), never leave `state = "open"`. Set `"in_progress"` if follow-up work remains, or `"answered"` once substantively resolved.
5. **Team-lead principals (e.g. Bharat, Erhan):** Count only **direct requests or explicit questions** from the principal as asks. Routine status reports, newsletters, and passive FYIs belong in `updates[]` or `state: "fyi"`.
6. **Cursor integrity:** Advance `cursors.<source>` (`gmail`, `slack`, `granola`) to **today's date (`YYYY-MM-DD`)** ONLY when that source was fully read through the window (even if 0 new asks were found). Never write the lookback start date (e.g. `today - 60d`) into a cursor, and leave a source's cursor untouched (logging the gap in `problems[]`) if collection was truncated or skipped. To intentionally rewind a cursor, pass `reset_cursors: true` with the desired earlier date.

## Step 0: Startup & Identity Resolution via `yarvis mcp`

For each target `tracker` slug, call **one** tool first:

```json
ask_tracker_get_recheck({ "tracker": "<slug>", "include_stale": <true on sweep, false otherwise> })
```

This returns:
- `identity`: `{ slug, display_name, person_name, role_label, email, slack_user_id, aliases[], exclude_names[] }`
- `cursors`: `{ gmail, slack, granola }` (last synced dates, empty on first run)
- `window`: `{ from, to }`
- `live`: active asks (`open` / `in_progress` within 30 days, or all stale asks on `sweep`)
- `unseen_notes`: Stefan's new triage notes on asks or topics since last run
- `known_ids` and `aliases`: deduplication set for this tracker
- `existing_topics`: reuse exact topic names where possible
- `unknown_people`: names in the shared people directory missing a group

### Auto-resolve missing identity once
If `identity.slack_user_id` or `identity.email` is empty:
1. Look up `identity.person_name` in Slack (`slack_search_users`) and/or Gmail (`gmail_search_messages` for `identity.person_name`).
2. Verify it is the right person (check `identity.role_label` and reject anyone in `identity.exclude_names`).
3. Immediately cache the resolved identity in Yarvis so future runs skip lookup:
   ```json
   ask_tracker_update_identity({
     "tracker": "<slug>",
     "email": "<resolved email>",
     "slack_user_id": "<resolved U... id>"
   })
   ```

## Step 1: Collect New Activity for This Principal

Use `identity.email`, `identity.slack_user_id`, `identity.aliases`, and `identity.exclude_names` strictly. Never conflate namesakes listed in `identity.exclude_names`.

1. **Gmail:**
   - Search messages from/to `identity.email` (or `identity.person_name` if email unavailable) after `cursors.gmail` (or last 60 days on initial bootstrap).
   - If a search returns no page token or hits result caps, split by month using `after:` / `before:` date windows so nothing is silently truncated.
   - Read huge threads message-by-message via `get_message`. Skip automated alerts, calendar invite noise, and threads where the principal was merely CC'd without asking or commenting.
2. **Slack:**
   - Always request **detailed** output (concise output omits channel IDs and timestamps) and paginate until the end.
   - Search `from:<@slack_user_id>` after `cursors.slack` (or last 60 days on initial bootstrap), plus messages mentioning the principal's aliases if relevant to open asks.
   - Read parent threads (`slack_read_thread`) for any hit so you capture team replies, owner handoffs, and whether the principal later acknowledged or followed up. Remember the Unix `ts` in `s:<channel>:<ts>` gives the true `ask_date`.
   - Skip casual emoji-only reactions unless the principal explicitly asked a question or requested follow-up.
3. **Granola (Meetings & Progress Updates):**
   - Paginate `search_meetings` via `next_cursor` until complete for the window, and fetch in-window meetings via `get_meetings` in batches of 10.
   - Extract concrete progress updates (`updates[]`) and any direct asks the principal made in the meeting.
   - **Privacy boundary:** Skip private people-management, HR, compensation, and performance-review content.
4. **Live Re-Check & Stefan's Notes:**
   - For asks in `live`, check whether the thread has new team responses, a new follow-up from the principal, or resolution (`answered` / `passed`).
   - Read every item in `unseen_notes` from Stefan: apply his guidance into `patches[]`, and include every processed ask/topic ID in `notes_seen[]`.

## Step 2: Classify & Structure the Delta

For every new or changed ask:
- **Stable ID:**
  - Gmail: `g:<thread_id>#1` (increment `#2`, `#3` only if distinct asks live in the same thread)
  - Slack: `s:<channel_id>:<ts_clean>`
  - Granola: `m:<meeting_id>#1`
  - Reuse existing IDs from `known_ids` / `aliases` rather than creating duplicates.
- **Required fields on new upserts:** Always provide `ask_date` (`YYYY-MM-DD`), `owner`, `owner_group` (`corpdev|product|eng|sales|other`), `topic`, `theme`, `state`, `interest`, `summary`, and `last_activity`. **Strongly recommended:** include `source_link` pointing to the originating Slack thread, Gmail thread, or Granola meeting.
- **Topic & Theme:** Reuse an exact string from `existing_topics` whenever it fits. Themes: `M&A deal`, `Strategy`, `Product`, `Competitive`, `Partner / GTM`, `Org / Team`, `Operations`, `Other`.
- **State:** `open` (no team reply yet), `in_progress` (acknowledged/replied/working, not closed), `answered` (substantively answered or resolved), `passed` (declined/dropped), `fyi` (informational, no action expected).
- **Interest:** `high` (urgent, repeated follow-up, or explicit strategic priority), `medium` (standard ask), `low` (lightweight question/FYI).
- **Follow-up Notes:** Prefix each entry with the ISO date (`YYYY-MM-DD: <concise note>`) so the Yarvis chronological timeline renders accurate `+Nd` markers.
- **Quotes & Summaries:** Keep `quote` verbatim and concise (1-2 sentences max). Write `summary` as crisp executive prose.

## Step 3: Merge Atomically into Yarvis SQLite

Call **one** tool per tracker to persist everything atomically:

```json
ask_tracker_merge_delta({
  "tracker": "<slug>",
  "delta": {
    "kind": "incremental",
    "cursors": { "gmail": "YYYY-MM-DD", "slack": "YYYY-MM-DD", "granola": "YYYY-MM-DD" },
    "upserts": [
      {
        "id": "g:...",
        "source": "gmail",
        "source_link": "https://mail.google.com/mail/u/0/#all/...",
        "subject": "...",
        "topic": "Exact Topic",
        "theme": "M&A deal",
        "ask_date": "YYYY-MM-DD",
        "ask_type": "request",
        "summary": "...",
        "quote": "...",
        "owner": "Jane Doe",
        "owner_group": "corpdev",
        "state": "open",
        "interest": "high",
        "last_activity": "YYYY-MM-DD"
      }
    ],
    "patches": [
      {
        "id": "g:...",
        "set": {
          "state": "answered",
          "ask_date": "YYYY-MM-DD",
          "owner_group": "product",
          "next_step": "...",
          "last_activity": "YYYY-MM-DD"
        },
        "add_responses": [{ "who": "Name", "group": "corpdev", "date": "YYYY-MM-DD", "summary": "..." }],
        "add_followup_notes": ["YYYY-MM-DD: Principal followed up asking for timeline."],
        "add_aliases": []
      }
    ],
    "updates": [
      {
        "topic": "Exact Topic",
        "company": "Company or null",
        "update_date": "YYYY-MM-DD",
        "who": "Name",
        "owner_group": "corpdev",
        "summary": "What moved.",
        "url": "https://...",
        "source": "slack",
        "meeting": null
      }
    ],
    "notes_seen": ["g:...", "topic:Topic Name"],
    "problems": []
  }
})
```

Inspect the returned `problems[]` array immediately; if any unknown field or missing date warning was returned, fix it with a follow-up patch before finishing.

## Step 4: Verify & Classify Unknown People (After Final Merge)

Always run this step **after** all `ask_tracker_merge_delta` calls finish:
1. Call `ask_tracker_list_unknown_people()` to see every unassigned owner/responder across all trackers.
2. For each unknown person, look up their real title/department via Slack user search/profile (`slack_search_users` / `slack_read_user_profile`) rather than guessing solely from thread context.
3. Batch-save assignments (`corpdev` | `product` | `eng` | `sales` | `other` | `exec`) with verified `title` and `basis`:
   ```json
   ask_tracker_set_people({
     "people": [
       { "name": "Jane Doe", "group": "product", "title": "VP Product", "basis": "Slack profile" }
     ]
   })
   ```
   Yarvis automatically backfills `owner_group` (and missing `owner_title`) on existing asks currently set to `other` and returns `{ saved, asks_backfilled }`.

## Step 5: Mandatory Post-Write Verification & Concise Report

Before finishing, run a quick verification call for each refreshed tracker:

```json
ask_tracker_list_asks({
  "tracker": "<slug>",
  "include_closed": true,
  "only_missing_fields": true
})
```

If any ask is returned with a blank `ask_date`, unresolved `owner_group`, blank `summary`, or `state="open"` despite having `responses`, send a targeted `patches[]` call to resolve it.

Output a short summary per refreshed tracker:
- Tracker name & mode (`incremental`, `sweep`, or `audit`)
- Counts: `added`, `changed`, `updates_added`, `woken`, `notes_seen_marked`, `asks_backfilled`
- Cursor state (`gmail`, `slack`, `granola`) and whether any source gap remains
- Verification result (0 missing-field asks remaining, or exact list of any unresolvable items)
- Top 3-5 notable new or changed items (with owner and state)
