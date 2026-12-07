# Dashboard v2.1 — Polish & Multi-Day Review Plan

> **Status:** Complete — All 3 Sprints Shipped!  
> **Scope:** Three focused follow-up sprints on top of Dashboard v2 (`v0.9.0`)

---

## Sprint 1 — Calendar Day Grid & Multi-Day / Weekly Review

### 1.1 Calendar `Agenda | Day Grid` Toggle
- Keep **Agenda** as default; add a persisted **`Agenda | Day Grid`** toggle (`localStorage`) in `V2CalendarTab.svelte`.
- Proportional vertical **Day Grid** (`V2CalendarGrid.svelte`):
  - Converts all canonical UTC instants (`start_at`, `end_at`) into the active **Local / Pinned Display TZ**.
  - Baseline `08:00`–`18:00` hour grid, auto-expanding to encompass any earlier or later meetings cleanly.
  - Automatic **side-by-side overlap lanes** for concurrent / conflicting events.
  - Live horizontal **`NOW`** bar positioned to the exact minute (30s tick).
  - Clicking any block opens the full **Right-Hand Event Inspector**.
- *Boundary:* No per-meeting note box inside Yarvis — Granola & Obsidian remain the home for meeting notes.

### 1.2 Multi-Day / Weekly Review (`/dashboard/review`) + MCP & CLI
- **Core (`crates/yarvis-core/src/review.rs`):** `get_period_summary(from_date, to_date, tag_ids)` applying the unified OR-within / AND-across tag filter engine across a date range:
  - **KPI Strip:** days covered, meetings held + total meeting hours, actions completed vs open carried-over, questions answered, Watchlist Executive Delta count.
  - **By Deal / Project / Topic Breakdown:** meeting count, hours spent, open & completed actions, and delta count per tag.
  - **Completed vs Carried-Over Actions** (inline checkable/reopenable).
  - **Watchlist Executive Delta Timeline** (all `topic_updates` in range, with 1-click open of rolling `.md` summary in `MarkdownViewer`).
  - **Answered Questions Log** & **Key Meetings Held**.
- **MCP & CLI:** `get_period_summary` tool in `yarvis mcp` (for `weeklysummary` skill integration) + `yarvis review [--days 7 | --from YYYY-MM-DD --to YYYY-MM-DD] [--json]`.
- **UI (`src/routes/dashboard/review/+page.svelte`):** Linked from `V2Header`; presets (`This Week`, `Last 7d`, `Last 14d`, `Last 30d`, `Custom`), `◀ / ▶` week stepping, and `V2TagFilterBar`.

---

## Sprint 2 — Inline Actions Quick-Add & Tag / Watchlist Ergonomics

### 2.1 Inline Manual Actions Quick-Add
- Fast 1-line **`+ Add action`** input at the top of `V2ActionsRail` (auto-inheriting active tag filters, optional urgency & due date, `source = 'manual'`) AND inside `V2EventInspector` (auto-linked to that meeting’s `event_id` & tags).
- Persisted straight to SQLite and immediately exportable to Things.

### 2.2 Saved Filter Presets (migration `0005_filter_presets.sql`)
- `filter_presets(id, name, tag_ids_json, sort_order, created_at)` in SQLite.
- Inside `V2TagFilterBar`: save active multi-tag combinations as 1-click named presets (`"CorpDev Deals"`, `"Hiring"`, etc.) and apply/delete in one click.

### 2.3 Watchlist Color Picker & Reorder (`/dashboard/config`)
- Catppuccin swatch palette + custom hex color picker per Watchlist item (persisted to `tags.color` so colors flow across Tag Bar, pills, Calendar, and Review).
- **↑ / ↓** reorder controls for Watchlist items.

---

## Sprint 3 — Visual & Desktop Polish *(Complete)*

- [x] Header **Memory Viewer** button (`memory.md` in `MarkdownViewer`, auto-discovering registered or local `memory.md`).
- [x] App-wide `lucide-svelte` & v2 surface unification (`AppTile`, `StatusBar`, `MarkdownViewer`).
- [x] Keyboard shortcuts on `/dashboard` (`1`–`5`, `[` / `]`, `T`, `R`, `A`, `?` cheat sheet).
- [x] Built-in 15-minute zero-LLM-cost background Google Calendar sync (`gws`) inside `Yarvis.app`.
