---
name: ask-tracker
version: 3.0.1
description: Refresh one or all Executive Ask Trackers (Oli, Bharat, Alexis, Sesh, or any principal configured in Yarvis Settings) directly into Yarvis SQLite via yarvis mcp. Covers Gmail, Slack, and Granola without legacy Python scripts or HTML builds.
---

# Executive Ask Tracker (Yarvis Native Multi-Principal)

Refresh asks, follow-ups, responses, and progress updates from any tracked executive (Oli, Bharat, Alexis, Sesh, or any principal added in Yarvis Settings) directly into Yarvis SQLite (`~/.yarvis/yarvis.db`) via `yarvis mcp`. Yarvis watches the database and updates `/trackers` and `/trackers/<slug>` live in real time.

No Python scripts, no JSON files on disk, no HTML builds, and no file writes required.

## Parameters & Target Selection

The caller may pass:
- `tracker`: a single tracker slug (`oli`, `bharat`, `alexis`, `sesh`, ...), a comma-separated list (`oli,bharat`), or `all` (every active tracker returned by `ask_tracker_list(active_only=true)`). Default if unspecified: `oli`.
- `mode`: `incremental` (default) or `sweep` (full re-check of stale open/in-progress asks + wider lookback).
  - If running on an **even ISO week Monday** and mode is unspecified, default to `sweep`; otherwise `incremental`.
  - If a tracker has **zero asks and no cursors yet** (first-time bootstrap), automatically run an initial 60-day `sweep` lookback so the tracker starts populated.

If `tracker=all` or multiple slugs are requested, call `ask_tracker_list(active_only=true)` first, then process each target tracker cleanly (sequentially or via parallel subagents, one per tracker slug). Never mix asks or updates across tracker slugs.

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
   - For any message matching an ask in `live` or introducing a new ask, read the full thread so you capture both the principal's ask/follow-ups and team responses.
   - Ignore automated notifications, calendar invite noise, and threads where the principal was merely CC'd without asking or commenting.
2. **Slack:**
   - Search `from:<@slack_user_id>` after `cursors.slack` (or last 60 days on initial bootstrap), plus messages mentioning the principal's aliases if relevant to open asks.
   - Read parent threads (`slack_read_thread`) for any hit so you capture team replies, owner handoffs, and whether the principal later acknowledged or followed up.
   - Skip casual emoji-only reactions unless the principal explicitly asked a question or requested follow-up.
3. **Granola (Meetings & Progress Updates):**
   - Check recent Granola meetings since `cursors.granola` involving `identity.person_name` or touching topics in `live` / `existing_topics`.
   - Extract concrete progress updates (`updates[]`) and any direct asks the principal made in the meeting.
4. **Live Re-Check:**
   - For asks in `live`, check whether the thread has new team responses, a new follow-up from the principal, or resolution (`answered` / `passed`).
   - Also read every item in `unseen_notes` from Stefan: incorporate his guidance (e.g. "answered offline", "owned by X", "re-file under topic Y") into your patches, and list every processed ask/topic ID in `notes_seen`.

## Step 2: Classify & Structure the Delta

For every new or changed ask:
- **Stable ID:**
  - Gmail: `g:<thread_id>#1` (increment `#2`, `#3` only if distinct asks live in the same thread)
  - Slack: `s:<channel_id>:<ts_clean>`
  - Granola: `m:<meeting_id>#1`
  - Reuse existing IDs from `known_ids` / `aliases` rather than creating duplicates.
- **Topic & Theme:** Reuse an exact string from `existing_topics` whenever it fits. Themes: `M&A deal`, `Strategy`, `Product`, `Competitive`, `Partner / GTM`, `Org / Team`, `Operations`, `Other`.
- **State:** `open` (no meaningful reply yet), `in_progress` (acknowledged/working, not closed), `answered` (substantively answered or resolved), `passed` (declined/dropped), `fyi` (informational, no action expected).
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
    "upserts": [ /* new or full ask objects */ ],
    "patches": [
      {
        "id": "g:...",
        "set": { "state": "answered", "nextStep": "...", "lastActivity": "YYYY-MM-DD" },
        "add_responses": [{ "who": "Name", "group": "corpdev", "date": "YYYY-MM-DD", "summary": "..." }],
        "add_followup_notes": ["YYYY-MM-DD: Principal followed up asking for timeline."],
        "add_aliases": []
      }
    ],
    "updates": [
      {
        "topic": "Exact Topic",
        "company": "Company or null",
        "date": "YYYY-MM-DD",
        "who": "Name",
        "group": "corpdev",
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

User triage state (`triage_state`, `triage_pinned`, `triage_note`) is automatically protected by Yarvis. If the principal posts a new follow-up on a snoozed or muted ask, Yarvis automatically wakes it.

## Step 4: Classify Unknown People (Shared Directory)

If `unknown_people` from Step 0 or newly added owners/responders have no group in the shared people directory:
1. Call `ask_tracker_list_unknown_people()` to see remaining unassigned names across all trackers.
2. Assign groups (`corpdev` | `product` | `eng` | `sales` | `other` | `exec`) with optional title & basis via:
   ```json
   ask_tracker_set_people({
     "people": [
       { "name": "Jane Doe", "group": "product", "title": "VP Product", "basis": "Slack profile" }
     ]
   })
   ```

## Step 5: Concise Report

Output a short summary per refreshed tracker:
- Tracker name & mode (`incremental` or `sweep`)
- Counts: `added`, `changed`, `updates_added`, `woken` (snoozed/muted asks woken by a principal follow-up), `notes_seen_marked`
- Top 3-5 notable new or changed items (with owner and state)
- Any collection issues recorded in `problems[]`
