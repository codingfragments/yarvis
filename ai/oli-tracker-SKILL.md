---
name: oli-tracker
version: 2.0.1
description: "Refreshes the Oli Ask Tracker directly in Yarvis SQLite WAL via `yarvis mcp` (`oli_get_recheck`, `oli_merge_delta`, `oli_list_unknown_people`, `oli_set_people`). Invoked by /oli-tracker (manual or scheduled). Supports optional mode=incremental|sweep (auto-detects even-ISO-week Monday 21-day sweep vs incremental refresh)."
---

# oli-tracker Skill (v2.0.1, `yarvis mcp`)

Refresh the Oli ask tracker for Stefan Marx (Datadog Corp Dev) directly in Yarvis's local SQLite WAL database via the **`yarvis` MCP server** (`yarvis mcp`). Yarvis watches SQLite WAL and updates the native `/oli` workspace live within 1 second.

Oli = Olivier Pomel, Datadog CEO, `oli@datadoghq.com`, Slack `U02R6K50W`. Timezone for every date: `Europe/Berlin`.

## Arguments

| Argument | Default | Description |
|---|---|---|
| `mode={type}` | auto-detect | `incremental` (since last cursor minus 1 day) or `sweep` (full 21-day window + stale open/in_progress recheck). |

## Hard rules

- Read only on external sources. Never send, draft, label, react or post anything in Gmail, Slack or Granola.
- No web searches and no web fetches. Internal sources only.
- Never overwrite Stefan's triage flags or notes manually. Report acted-on notes through `notes_seen` in `oli_merge_delta`.
- Never change existing ask ids. New ask ids use exact formats:
  - Gmail: `g:<Oli Gmail message id>#<n>` (n = 1, 2, ... for separate asks in one email)
  - Slack: `s:<channel id>:<message ts>#<n>`
  - Granola: `m:<meeting id>#<n>` (`m:not_<id>#<n>` is the canonical format from the local Granola MCP; when checking older pre-migration UUID asks `m:<uuid>#<n>`, match by meeting date and title so you patch rather than duplicate)
- Codenames: Scuba = Upwind, Aspen = Adaptive ML. Put the real name in `company` and keep the codename in `topic` (e.g. `"Scuba (Upwind)"`). Reuse existing topics from `oli_get_recheck.existing_topics`.
- Write plain prose, with no em dashes and no typographic quotes.

## Mode detection

Run `date +%V` (or derive ISO week from today's date in `Europe/Berlin`):
- **Monday of an even ISO week:** full **SWEEP** (`kind: "sweep"`, 21-day window ignoring cursors, `oli_get_recheck(include_stale: true)`, re-check every open/in_progress ask including stale ones, patches only for existing asks so corrected summaries stay intact).
- **Thursday, odd-week Monday, or manual refresh:** **INCREMENTAL** (`kind: "incremental"`, `oli_get_recheck(include_stale: false)`, start each source 1 day before its cursor).
- If a Monday sweep fires late on Tuesday, still run it as a sweep.

## Step 0: Startup via `yarvis mcp`

Call `oli_get_recheck(include_stale: <true for sweep, false for incremental>)`.
It returns in one call:
- `cursors`: per-source date (`gmail`, `slack`, `granola`)
- `live`: asks to re-check (with `source_id`, `subject`, `responses` as `[who, date]`, `followups`)
- `unseen_notes`: Stefan's notes from `/oli` since the last run (`ask id` or `topic:<name>`)
- `known_ids`: every ask id and alias already tracked (including `g:<msgid>#fu`)
- `existing_topics` and `unknown_people`.

## Step 1 to 3: Gather (Parallel Subagents when > 25 threads or during a sweep)

Load connectors via ToolSearch: Gmail (`search_threads`, `get_thread`), Slack (`slack_search_public_and_private`, `slack_read_thread`, `slack_search_users`), Granola (`search_meetings`, `get_meetings`, `search_transcripts`).
- **Gmail new Oli messages:** `from:oli@datadoghq.com after:YYYY/MM/DD -subject:"Closed Won"`. Check `METADATA_ONLY`, read only Oli's own new text for unseen `g:<id>#` messages. Exclude Closed Won, social, congrats-only, and bare acks (except investment approvals -> `request`). If Oli pushes on an existing ask, patch with `add_followup_notes: ["YYYY-MM-DD: short note"]` and `add_aliases: ["g:<msg_id>#fu"]`.
- **Gmail live asks:** Group by `source_id`, read only responses whose `(sender, Berlin date)` is not already in `responses`, patch `add_responses` and changed `set: {state, last, next, reaction}`.
- **Slack & Granola:** Search since cursor - 1d (or 21d in sweep) for Oli / `<@U02R6K50W>` / Pomel / Ollie (ignore "OP" and Olivier Bonnet in Scuba meetings). Record progress traces in `updates[]`, cross-source state changes in `patches[]`, and second-hand new asks (`s:`/`m:`) only when not already in Gmail.
- **Stefan's `unseen_notes`:** Apply each correction as a patch and list its key in `notes_seen[]`.

## Step 4: Merge & Assign People via `yarvis mcp`

1. Combine ALL `upserts`, `patches`, `updates`, and `notes_seen` into **ONE single `oli_merge_delta(delta: { kind, cursors, upserts, patches, updates, notes_seen })` call** (do not split asks and updates into separate calls, so `oli_runs` records one clean run entry).
   - If `problems` is non-empty, fix only those items and merge again.
   - If a source failed, keep its old cursor and report it.
2. Call `oli_list_unknown_people()`. For any returned name, determine group (`corpdev`, `product`, `eng`, `sales`, `other`, `exec`) using Slack user search if needed, and commit in one call via `oli_set_people(people: [...])`.

## Step 5: Report

Return at most 8 lines starting with `"Incremental"` or `"Sweep"`: added, changed, updates, notes seen, unknown people assigned, and (on a sweep) one line on what the sweep caught that incremental runs missed.
