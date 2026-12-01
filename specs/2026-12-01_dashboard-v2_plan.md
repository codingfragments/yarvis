# Dashboard v2 — Architecture & Vertical Prototype Plan

> **Status:** Draft plan for review before implementation  
> **Scope:** SQLite WAL data layer + Rust workspace (`yarvis-core`, `yarvis-cli`, `yarvis-mcp`) + modernized Dashboard UI (high-scale tagging, rich Calendar/Schedule + Detail Inspector, live updates)

---

## 1. Goals & Motivation

The current dashboard reads flat `daily.json`, `question.md`, and `briefing_config.yaml` files directly from disk. That creates three compounding pain points:

1. **Fragile data exchange** — rewriting full JSON/Markdown files across runs forces fingerprint heuristics, risks clobbering user state (checked actions, answered questions), and prevents clean multi-day history or incremental updates.
2. **Heavy UI & unscalable tagging** — stacked two-row Deal + Topic chip walls eat vertical space once tag counts grow; a fixed left sidebar squeezes tabs and separates meeting preps from their calendar events; emoji-only chrome and uniform `text-xs` density flatten hierarchy.
3. **Under-detailed Calendar view** — events currently expose only title, time, short notes, and flat attendee names, without RSVP states, external/internal signals, inline prep goals, company/candidate deep briefs, or midday Slack context updates.

### High-Level Goals Kept
- Preserve the five core dashboard tabs: **Summary**, **Calendar**, **Email**, **Slack**, **Research**.
- Keep Yarvis local-first on macOS with Catppuccin (`macchiato` / `latte`) theming and the pixel `YARVIS` brand mark.
- Clean start on the new database — no legacy `daily.json` / `question.md` importer or dual-read fallback.

### Delivery Principle: Vertical, Testable Prototypes Early
Rather than building backend, CLI, MCP, and UI in horizontal silos (where nothing is visible until late), we ship **eight vertical slices (Slice 0 → Slice 7)**. Slices 0–6 run end-to-end against real SQLite WAL data using a **deterministic v2-native fixture/mockup generator** (`yarvis db seed`), while MCP tools and their embedded docs (`yarvis://docs/*`) ship incrementally alongside each slice — culminating in **Slice 7 (Live LLM Harness Cutover)** where your real Claude briefing harness takes over from mock fixtures.

Mockup fixtures may draw realism from existing daily workflows (multi-deal days, conflicts, prep docs, 40+ tags, candidate/company meetings, tracked topic updates), **without** mirroring or locking us into the old `daily.json` schema.

---

## 2. System Topology (Rust Workspace + SQLite WAL)

Consolidate schema, migrations, domain types, and queries into a single Cargo workspace inside the Yarvis repository so the desktop app, CLI, and MCP server can never drift.

```
Yarvis/
├── Cargo.toml                     # Cargo workspace root
├── crates/
│   ├── yarvis-core/               # SQLite (WAL) pool/conn, migrations, domain structs,
│   │                              # typed queries, filter engine, FTS5, fixture generator
│   ├── yarvis-mcp/                # MCP server library: typed domain write/read tools
│   │                              # + embedded schema & workflow documentation resources
│   └── yarvis-cli/                # Single headless CLI binary (`yarvis`):
│                                  # `yarvis db|query|tags|docs ...` + `yarvis mcp` (stdio)
├── src-tauri/                     # Tauri v2 GUI app (`Yarvis.app`): embeds yarvis-core,
│                                  # watches SQLite DB/WAL via `notify` → live UI events
└── src/                           # Svelte 5 UI: modernized Dashboard + Lucide icons +
                                   # compact tag bar + collapsible right rail/inspector
```

### Packaging Desktop App + Single `yarvis` CLI/MCP Binary
- **Two distinct binaries with zero GUI overhead for agents:** `src-tauri` builds the macOS GUI app (`Yarvis.app`), while `crates/yarvis-cli` builds the single headless `yarvis` executable (exposing both CLI subcommands and `yarvis mcp` for Claude / MCP clients).
- **Single Homebrew install:** `yarvis` is bundled inside `Yarvis.app/Contents/MacOS/yarvis` (or as a Tauri external binary) and exposed on `PATH` via Homebrew Cask’s `binary` stanza (same pattern as VS Code’s `code` or Ghostty’s `ghostty`), so `brew install --cask yarvis` installs both the desktop app and `yarvis` CLI/MCP in one step.

### Concurrency & Live Updates
- **SQLite WAL mode:** Opened with `PRAGMA journal_mode = WAL`, `PRAGMA foreign_keys = ON`, and `PRAGMA busy_timeout = 5000`. `Yarvis.app` (read/light writes) and `yarvis` CLI / `yarvis mcp` (harness writes) operate concurrently across processes without DuckDB-style single-writer lock contention.
- **Default paths (both configurable in Settings):**
  - SQLite database: `~/.yarvis/yarvis.db`
  - Managed Markdown docs: `~/.yarvis/docs/` (external briefings/vault notes stay wherever they live and are referenced by full path)
- **Live push updates:** `src-tauri` watches the DB + `-wal` file with `notify` and emits a debounced `dashboard:updated` Tauri event (~300–500ms debounce) so MCP midday updates appear automatically in the open dashboard within ~1 second. Manual refresh stays available as fallback.

---

## 3. Data Model (Multi-Day, Durable Entities, Hybrid Docs)

### 3.1 Hybrid Document Ownership
Structured entities, tags, config, questions, actions, deep brief summaries, and incremental updates live in SQLite. Long-form Markdown files stay on disk in **two explicit ownership modes**:

- **`managed`** — dashboard-only `.md` files (e.g. auto-generated meeting preps, dashboard-specific briefs) stored inside a configurable Yarvis-managed directory (`managed_docs_dir`).
- **`external`** — `.md` files that have broader life outside Yarvis (e.g. Obsidian vault notes, shared `memory.md`, external company/candidate deep briefs) stay where they belong on disk and are **referenced by path** in SQLite.

Both open identically in Yarvis’s `MarkdownViewer` (with Reveal in Finder / Open in default app) and can be indexed into FTS5 for search.

### 3.2 Core Relational Schema (Conceptual)

| Table | Purpose & Key Columns |
|---|---|
| `briefing_days` | One row per calendar day: `date (PK)`, `greeting`, `focus_text`, `calendar_summary`, `fun_fact`, `fun_joke`, `updated_at`. |
| `briefing_runs` | Audit log of harness runs: `id (PK)`, `date (FK)`, `run_type` (`morning` / `update` / `manual`), `started_at`, `completed_at`, `status`, `summary`. |
| `tags` | Unified namespaced tags: `id (PK)`, `namespace` (`deal` / `topic` / `person` / `category` / `custom`), `slug`, `label`, `color`, `metadata_json` (e.g. deal stage), `pinned`, `archived`. Unique `(namespace, slug)`. |
| `entity_tags` | Polymorphic M:N join: `(entity_type, entity_id, tag_id FK)` with composite indexes for fast day + tag filtering and per-day tag counts. |
| `documents` | Managed & external `.md` registry: `id (PK)`, `kind` (`prep` / `deep_brief` / `memory` / `note`), `title`, `path`, `ownership` (`managed` / `external`), `summary`, `updated_at`. |
| `calendar_events` | Rich schedule records: `id (PK)`, `date (FK)`, `external_id` (unique per date for idempotent upserts), `series_id`, `title`, `start_at`, `end_at`, `event_type`, `urgency`, `location`, `meeting_url`, `doc_url`, `calendar_url`, `objective`, `talking_points_json`, `prior_recap`, `prep_doc_id (FK → documents)`, `notes`, `updated_at`. |
| `event_attendees` | Structured participants: `id (PK)`, `event_id (FK)`, `name`, `email`, `rsvp_status` (`accepted` / `tentative` / `declined` / `needs_action`), `is_external`, `is_organizer`, `role`, `company`, `notes`. |
| `event_conflicts` | Explicit overlaps: `id (PK)`, `date (FK)`, `event_a_id (FK)`, `event_b_id (FK)`, `conflict_time`, `description`, `action_needed`, `resolved`. |
| `deep_briefs` | Company or candidate deep briefs: `id (PK)`, `subject_type` (`company` / `candidate` / `person`), `subject_name`, `summary`, `doc_id (FK → documents)`, `external_url`, `updated_at`. Linked to events via `event_deep_briefs(event_id, deep_brief_id)`. |
| `event_updates` | Incremental context attached by update runs (e.g. midday Slack summaries): `id (PK)`, `event_id (FK)`, `run_id (FK)`, `source` (`slack` / `email` / `calendar` / `note`), `title`, `summary`, `link_url`, `created_at`. |
| `action_items` | Durable cross-day tasks: `id (PK)`, `external_key` (optional idempotency key), `title`, `details`, `source`, `urgency`, `status` (`open` / `done` / `dismissed`), `due_date`, `completed_at`, `event_id (nullable FK)`, `things_dedup_key`, `first_seen_date`, `updated_at`. |
| `questions` | Durable briefing Q&A: `id (PK)`, `external_key`, `title`, `context`, `status` (`pending` / `answered` / `processed`), `answer`, `asked_date`, `answered_at`, `processed_at`. |
| `email_items` | Daily email digest: `id (PK)`, `date (FK)`, `external_id`, `bucket` (`act_today` / `fyi`), `subject`, `sender`, `summary`, `action_needed`, `urgency`, `link_url`, `thread_id`. |
| `slack_channels` / `slack_messages` / `slack_dms` | Daily Slack digest with message-level tagging (`entity_tags` on both channels and messages) and activity levels. |
| `intel_categories` / `intel_items` | Research tab categories (sort order, label, description) and daily intelligence items. |
| `tracked_topics` | User-configured topic watchlist (added in Slice 5 migration): `id (PK)`, `tag_id (FK → tags)`, `slug (UNIQUE)`, `title`, `description`, `tracking_prompt`, `sources_json`, `cadence`, `active`, `doc_ownership`, `doc_path_override`, `sort_order`, `created_at`, `updated_at`. |
| `topic_updates` | Scheduled LLM topic summaries (added in Slice 5 migration): `id (PK)`, `topic_id (FK)`, `run_id (FK)`, `date`, `headline`, `summary`, `bullets_json`, `delta_note`, `urgency`, `sources_json`, `doc_id (FK → documents)` (long-form `.md`), `created_at` (UTC `Z`). |
| `search_fts` | SQLite FTS5 virtual table indexing titles, summaries, attendees, deep briefs, tracked topic summaries, actions, questions, and doc excerpts for instant `⌘K` search. |

### 3.3 Timestamp & Timezone Invariant (UTC Everywhere in DB)
- **All timestamps stored in SQLite MUST be UTC** in canonical RFC 3339 format ending in `Z` (e.g. `2026-12-01T14:30:00Z`) — covering `calendar_events.start_at/end_at`, `briefing_runs`, `event_updates.created_at`, `action_items.completed_at/updated_at`, `questions`, `intel_items.published_at`, and `documents.updated_at`.
- `yarvis-core` and `yarvis-mcp` validate and normalize any incoming offset-bearing ISO-8601 timestamp to UTC on write, and reject naive (offset-less) datetimes so timezone drift never enters the database.
- Calendar day grouping (`date`) represents the logical briefing date, while event ordering, live `"now"` comparisons, and display conversion always operate on the canonical UTC instants.

### 3.4 User-State Protection Invariant
Routine briefing upserts from MCP **never overwrite user-owned state**:
- `action_items.status` / `completed_at` once marked `done` or `dismissed`
- `questions.answer` / `answered_at` once answered by the user
- `tags.pinned` and user-customized colors/archive flags
- `event_conflicts.resolved`

---

## 4. CLI & MCP Design

### 4.1 `yarvis-cli` (Admin, Testing & Maintenance)
- **Lifecycle:** `yarvis db init`, `yarvis db migrate`, `yarvis db status`
- **Mockup / Fixture Generator:**
  - `yarvis db seed --preset demo [--days 5] [--tags 40] [--write-sample-docs]`
  - `yarvis db seed --scenario midday-update [--date today]` (appends a live Slack summary update to an upcoming meeting + adds a new urgent email/action to test live WAL push)
  - `yarvis db seed --scenario tag-stress --tags 80` (verifies tag picker ergonomics at scale)
- **Maintenance & Retention:**
  - `yarvis db purge --older-than 30d [--keep-open-actions] [--keep-unprocessed-questions] [--dry-run]`
  - `yarvis db vacuum` (WAL checkpoint + SQLite vacuum)
  - `yarvis docs prune-broken` (flags external `.md` references whose path no longer exists)
- **Inspection & Admin:** `yarvis query <domain> [--date ...] [--tag ...] [--json]`, `yarvis tags list|add|pin|archive`, `yarvis topics list|add|pause`, `yarvis docs list|register`.

### 4.2 `yarvis mcp` (Agent Harness Surface via `yarvis-mcp` crate)
Designed so the external briefing harness stays thin, type-safe, and self-guided without raw SQL mutations:

- **Embedded Documentation (MCP Resources & Prompts):**
  - `yarvis://docs/data-model` — tables, enums, required vs optional fields, natural idempotency keys.
  - `yarvis://docs/workflows/morning-run` — canonical sequence for populating a day’s briefing cleanly.
  - `yarvis://docs/workflows/update-run` — how midday runs attach `event_updates` (e.g. Slack summaries), patch calendar changes, or add `deep_briefs` without clobbering user state.
  - `yarvis://docs/workflows/topic-updates` — how scheduled runs read active `tracked_topics` and publish both short-structured `topic_updates` and long-form Markdown topic briefs.
  - `yarvis://docs/tagging-conventions` — namespace rules (`deal`, `topic`, `person`, `category`, `custom`) and naming hygiene.
- **Typed Domain Tools (Strict JSON Schemas, No Arbitrary Write SQL):**
  - **Runs & Day:** `start_briefing_run`, `finish_briefing_run`, `upsert_briefing_day`
  - **Calendar:** `upsert_calendar_event` (accepts nested attendees, tags, prep/deep-brief refs), `upsert_conflict`, `upsert_deep_brief`, `add_event_update`
  - **Tabs:** `upsert_email_item`, `upsert_slack_channel`, `upsert_slack_dm`, `upsert_intel_item`
  - **Tracked Topics:** `list_tracked_topics` (returns active topics, tracking prompts, cadence, and last update timestamp), `upsert_topic_update` (short-structured summary + linked long-form `.md` doc)
  - **Durable User-Interactive Entities:** `upsert_action_item`, `upsert_question`, `mark_question_processed`
  - **Shared:** `upsert_tag`, `register_document`
  - **Readback for Harness Context:** `get_day_state`, `list_open_actions`, `list_answered_questions`, `list_tags`

---

## 5. Modernized Dashboard UI Specification

### 5.1 Visual System
- **Iconography:** Introduce `lucide-svelte` for all UI chrome (calendar, mail, message-square, sparkles, filter, check, external-link, panel-right, file-text, alert-triangle, etc.). Keep emojis only inside optional user-authored text or the Fun card.
- **Hierarchy & Surfaces:**
  - Primary titles at `text-sm font-medium`, body/meta at `text-xs`.
  - Replace heavy card borders and bright accent rails on every row with calmer surface elevation (`bg-base-200/50`), subtle hairline dividers, and selective semantic accents (conflicts, "now", high urgency).
  - Keep Catppuccin (`macchiato` / `latte`) palette and pixel `YARVIS` brand logo.

### 5.2 Workspace Layout
```
┌─────────────────────────────────────────────────────────────────────────┐
│ Header: [◀ Tue, Dec 1 ▶ Today] [TZ: Local ▾] [Run] [⌘K] [Memory] [Rail] │
│ Tabs:   [Summary]  [Calendar (6)]  [Email (4)]  [Slack (3)]  [Research] │
│ Filter: [+ Filter (F)] [● deal:Acme ×] [# topic:Q2 ×] | Hot: [● Globex] │
├────────────────────────────────────────────────┬────────────────────────┤
│                                                │ Right Rail (collapsible)│
│  Active Tab Canvas                             │  • Mode A: Actions     │
│  (Full width for Calendar, Email, Slack,       │    (default; check off,│
│   Research, Summary)                           │     send to Things)    │
│                                                │                        │
│                                                │  • Mode B: Inspector   │
│                                                │    (opens on item /    │
│                                                │     event selection;   │
│                                                │     1-click back to    │
│                                                │     Actions)           │
└────────────────────────────────────────────────┴────────────────────────┘
```
- **Meeting Preps** live directly on their Calendar events (with an unlinked-preps fallback only if a prep has no matching event).
- **Fun card** moves to a compact, low-noise block on the **Summary** tab.
- **Date picker** in the header unlocks multi-day browsing while keeping a one-click **Today** jump.
- **Display Timezone Control (Local ↔ Pinned):**
  - **Settings (`DashboardSettings.svelte`):** Configure `timezone_mode` (`local` vs `pinned`) and `pinned_timezone` (any IANA zone, e.g. `Europe/Berlin`, `America/New_York`, `UTC`).
  - **Header quick-switch:** Displays the active timezone label/offset (e.g. `CET` or `EST · pinned`) and lets you flip instantly between **Local** (OS timezone) and your **Pinned** timezone without opening Settings.
  - All UI clocks — Calendar event times, live `"now"` marker, focus gaps, run timestamps, and `event_updates` — convert cleanly from stored UTC instants into the active display timezone.

### 5.3 High-Scale Tag Selection Bar
Replaces `DealLensBar` + `TopicLensBar` with a single compact row that stays clean at 50–100+ tags:
- **`[+ Filter]` trigger (shortcut `F`)** opens a **searchable, namespace-grouped popover** (`Deals`, `Topics`, `People`, `Categories`, `Custom`) with per-day item counts and full keyboard navigation.
- **Active filter chips** render inline with namespace color dot and `×` remove + `Clear all`.
- **Hot Today / Pinned strip** (optional, capped at ~4–5 highest-signal tags for the active day) preserves one-click filtering without vertical sprawl.
- **Filter semantics:** **OR** within a namespace, **AND** across namespaces — e.g. `(deal:Acme OR deal:Globex) AND topic:Security` — evaluated consistently across all 5 tabs and the Actions rail via SQL.

### 5.4 Calendar / Schedule View + Right-Hand Detail Inspector
- **Agenda Canvas:**
  - Chronological list with a live **"Now" indicator line** and **free-time gap markers** (`— 45m focus block —`).
  - **Inline conflict indicators** directly on overlapping events (plus a concise unresolved-conflict bar at the top when needed — never hidden collapsed).
  - Scannable row metadata: time range, title, tag dots, compact attendee summary (`5 · 2 ext · 1?`), **Prep** badge, **Deep Brief** badge, **Update** dot (when a midday Slack summary arrived), and direct **Join** button.
- **Right-Hand Detail Inspector (clicking any event):**
  1. **Header & Quick Actions:** Title, formatted time + timezone, Join meeting, Calendar link, Doc link, conflict callout/resolve toggle.
  2. **Meeting Prep & Objectives:** Structured objective + talking points + one-click preview of linked managed/external prep `.md` in `MarkdownViewer` (or open externally / reveal in Finder).
  3. **Deep Briefs (`deep_briefs`):** For any linked company or candidate — renders the concise brief summary inline with a button to open the full deep brief `.md` or URL.
  4. **Incremental Updates (`event_updates`):** Chronological cards appended by update runs (e.g. midday **Slack message summaries** relevant to the meeting) with source icon, timestamp, and deep link.
  5. **Rich Attendees:** Full list with RSVP status icon (`accepted` / `tentative` / `declined` / `needs_action`), external vs internal pill, organizer indicator, and role/company.
  6. **Cross-Linked Context:** Open action items tied to the event or shared tags (checkable inline), recent related Email/Slack mentions, and prior meeting recap.

### 5.5 Tracked Topics — Display UI & Setup Page (Scoped in Planning Sprint)
Adds a user-managed watchlist of ongoing topics where scheduled LLM runs continuously publish both **short-structured summaries** (headline, delta since last update, key bullets, links, UTC timestamp) and **long-form Markdown briefs** (`managed` or `external` `.md`):
- **Display UI:** Surfaces tracked topic cards with latest structured summary, "what changed" delta badge, update history, and one-click preview of the long-form `.md` brief in the Detail Inspector / `MarkdownViewer`.
- **Setup / Configuration Page:** Dedicated UI (persisted in SQLite so `yarvis mcp` reads the live list automatically) to add, edit, reorder, pause/archive topics, configure each topic’s tracking prompt, watched sources, schedule cadence, tag linkage, and `.md` document storage mode.
- **Pre-implementation Planning Sprint:** Before continuing past Slice 0, run a focused design grill to lock down display placement (dedicated tab vs inside Research), setup page location, long-form `.md` evolution mode (rolling doc vs dated snapshots), and exact structured summary fields.

---

## 6. Vertical-Slice Prototype Roadmap

Each slice produces a **compile-clean, runnable, testable vertical prototype** verified against static mock data before moving to the next slice.

### Slice 0 — Walking Skeleton, Schema v1 & Fixture Seeder *(Completed)*
- **Build:**
  - Initialize Cargo workspace (`crates/yarvis-core`, `crates/yarvis-cli`, `crates/yarvis-mcp`) and link `src-tauri` to `yarvis-core`.
  - Implement SQLite WAL setup, initial migrations covering the full v2 schema (with strict UTC timestamp normalization), and `yarvis db init|migrate|status`.
  - Build the v2-native **fixture generator** (`yarvis db seed --preset demo --days 5 --tags 40 --write-sample-docs` and `--scenario midday-update`) emitting canonical UTC (`Z`) timestamps.
  - Wire a minimal v2 Dashboard route shell (`lucide-svelte`, new header with date picker + Local/Pinned timezone switcher, 5 tab stubs, collapsible right rail, `notify` WAL file watcher pushing `dashboard:updated`), plus `mise.toml` dev/seeding tasks.
- **Testable checkpoint:** Seed 5 days of rich mock data (`mise run db:seed`) → launch Yarvis (`mise run dev`) → switch dates & Local/Pinned TZ → run `mise run db:update` in another terminal → watch the open dashboard update automatically without reloading.

### Planning Sprint — Tracked Topics Detailed Spec *(Next, before Slice 1)*
- Conduct a focused design grill to finalize the **Tracked Topics** contract before further implementation:
  - Display placement & card/inspector ergonomics (dedicated view vs Research sub-view, delta/history presentation).
  - Setup page location & fields (topic list, tracking prompt, watched sources, cadence, managed vs external `.md` path).
  - Long-form `.md` lifecycle across scheduled runs (rolling evolving brief vs dated snapshots).
  - Exact SQLite migration (`0002_tracked_topics.sql`) and `yarvis mcp` tool/resource schema.

### Slice 1 — Unified Tag Engine + High-Scale Compact Filter Bar
- **Build:**
  - Implement namespaced M:N tag queries (`OR` within namespace, `AND` across namespaces) and per-day tag counts in `yarvis-core`.
  - Build the compact Tag Filter Bar (`+ Filter` shortcut `F`, searchable namespace-grouped popover, active chips, capped pinned/hot-today strip).
  - Wire `yarvis tags` CLI commands, `upsert_tag` / `list_tags` in `yarvis mcp`, and publish the first embedded MCP doc resource (`yarvis://docs/tagging-conventions`).
- **Testable checkpoint:** Run `yarvis db seed --scenario tag-stress --tags 80` → filter across multiple namespaces with keyboard only (`F`) → verify zero multi-row chip sprawl and consistent counts across all tabs.

### Slice 2 — Calendar / Schedule View + Detail Inspector (Flagship Vertical)
- **Build:**
  - Implement Calendar queries & mutations in `yarvis-core` (events, attendees, conflicts, `deep_briefs`, `event_updates`, `documents`, cross-linked actions/context).
  - Build the modernized Calendar Agenda list (live `"now"` line, focus gaps, inline conflicts, quick row badges & Join).
  - Build the Right-Hand **Detail Inspector** (Prep & Objectives + `MarkdownViewer` for managed/external docs, `deep_briefs` summary + open, `event_updates` Slack summary cards, rich RSVP attendees, inline checkable related actions).
  - Implement Calendar MCP tools (`upsert_calendar_event`, `upsert_conflict`, `upsert_deep_brief`, `add_event_update`, `register_document`) and publish the Calendar + Update-Run sections of `yarvis://docs/data-model` and `yarvis://docs/workflows/update-run`.
- **Testable checkpoint:** Open a seeded customer/candidate meeting in the Inspector → inspect attendees, prep, and deep brief → toggle the header timezone switch between **Local** and **Pinned** and verify event times, `"now"` line, and update timestamps convert cleanly from UTC → invoke `add_event_update` via CLI or a live Claude test session against `yarvis mcp` to attach a midday Slack summary → watch it appear live in the open Inspector.

### Slice 3 — Right-Hand Actions Rail, Summary Tab & Questions Loop
- **Build:**
  - Implement durable cross-day `action_items` (done/dismiss/Things dedup) and `questions` (`pending`/`answered`/`processed`) with user-state protection invariants.
  - Build the modernized **Actions Rail** (default right-rail mode, toggles cleanly with Inspector) and **Summary Tab** (Today’s focus, Questions + `QuestionEditor`, compact Fun card).
  - Implement MCP tools (`upsert_action_item`, `upsert_question`, `mark_question_processed`, `list_open_actions`, `list_answered_questions`) and update `yarvis://docs/data-model` + user-state protection docs.
- **Testable checkpoint:** Check off an action and answer a question in the UI → switch dates to confirm open actions carry forward → run a simulated morning/update MCP rerun and verify user answers & done states are preserved and readable by MCP.

### Slice 4 — Email, Slack & Research Tabs + FTS5 Command Palette (`⌘K`)
- **Build:**
  - Implement Email, Slack (with message-level tags & active-only toggle), and Research queries + MCP upsert tools (`upsert_email_item`, `upsert_slack_channel`, `upsert_slack_dm`, `upsert_intel_item`), completing `yarvis://docs/data-model` and `yarvis://docs/workflows/morning-run`.
  - Modernize `EmailTab`, `SlackTab`, and `ResearchTab` under the new visual system and tag filter bar.
  - Wire SQLite `search_fts` into `CommandPalette` (`⌘K`) supporting instant jump to tabs, opening the Event Inspector, opening managed/external docs, and searching across history.
- **Testable checkpoint:** Multi-tag filter across Email/Slack/Research; search an attendee, deep brief, or Slack snippet via `⌘K` and jump directly to its Inspector or doc. At the end of Slice 4, `yarvis mcp` has full 5-tab coverage + embedded docs ready for live LLM trials on a scratch DB.

### Slice 5 — Tracked Topics (Watchlist, Setup UI, Short/Long Summaries & MCP)
- **Why here:** Reuses the completed Tag Engine (Slice 1), Detail Inspector & `MarkdownViewer` (Slice 2), Research tab & FTS5 search (Slice 4), and lands *before* packaging and the Live LLM Harness Cutover so the live Claude harness supports Tracked Topics from day one.
- **Build:**
  - Add migration `0002_tracked_topics.sql` (`tracked_topics`, `topic_updates`, FTS5 indexing) and typed queries/mutations in `yarvis-core` + fixture seeding in `yarvis db seed`.
  - Build the **Topics Setup / Configuration UI** in Yarvis (create/edit/pause/reorder topics, tracking prompts, watched sources, cadence, managed vs external `.md` path — written straight to SQLite).
  - Build the **Tracked Topics Display UI** showing each topic’s short-structured summary (headline, delta, bullets, links, UTC→display-TZ timestamp), update history, and one-click long-form `.md` brief viewer.
  - Implement `yarvis topics` CLI commands + `yarvis mcp` tools (`list_tracked_topics`, `upsert_topic_update`) and embedded `yarvis://docs/workflows/topic-updates` documentation.
- **Testable checkpoint:** Add a new tracked topic in the Yarvis Setup page → confirm `list_tracked_topics` via `yarvis mcp` returns it immediately → publish a short-structured summary + long-form `.md` update via CLI/MCP → verify the live WAL push renders both the structured card and full Markdown brief in Yarvis.

### Slice 6 — CLI Maintenance (`purge`/`clean`), Home Page, Settings & Packaging
- **Build:**
  - Add automated end-to-end MCP tests simulating a full morning run + midday update run (including tracked topic updates) purely through `yarvis mcp`.
  - Implement `yarvis db purge` / `vacuum` / `docs prune-broken`.
  - Migrate Home page (`src/routes/+page.svelte`) and Settings (`DashboardSettings.svelte`: `db_path`, `managed_docs_dir`, `timezone_mode`, `pinned_timezone`, `action_done_grace_seconds`) to `yarvis-core`, removing legacy JSON dashboard readers.
  - Wire single `yarvis` binary packaging with `Yarvis.app` (and Homebrew cask `binary` stanza) and update `CLAUDE.md` conventions.
- **Testable checkpoint:** Full clean-room run: `yarvis db init` → populate via `yarvis mcp` test driver → browse Dashboard + Home page → run `yarvis db purge --older-than 14d --dry-run` → `bun run check` + `cargo test` green.

### Slice 7 — Live LLM Harness Cutover (Exit Mockup Data)
- **Build:**
  - Rewrite the external briefing skill/harness (`ai/daily-dashboard-SKILL.md` / Claude runner) to stop emitting `daily.json` and `question.md` and instead read `yarvis://docs/*` (including `list_tracked_topics`) and write directly via `yarvis mcp`.
  - Configure Claude / your agent harness to connect to `yarvis mcp` pointing at the real `~/.yarvis/yarvis.db` (referencing existing external briefing `.md` paths where appropriate, and storing dashboard-only docs in `~/.yarvis/docs/`).
  - Keep `yarvis db seed` strictly as a developer/CI fixture tool for future UI & regression testing.
- **Testable checkpoint:** Run a real **morning briefing** with Claude into `~/.yarvis/yarvis.db` → inspect real meetings, deep briefs, tracked topic briefs, actions, questions, email, Slack, and research in Yarvis → check off an action and answer a question → run a real **midday update** attaching a live Slack summary to an upcoming meeting and updating a tracked topic → confirm live push updates in the open window and verify user answers/completions are preserved and read back cleanly.

---

## 7. Resolved Decisions (Status: Slice 0 Complete)

1. **Binary layout:** Single headless `yarvis` binary (`yarvis db|query|tags|topics|docs` + `yarvis mcp`) packaged alongside `Yarvis.app` and exposed on `PATH` via Homebrew Cask `binary` stanza.
2. **Default paths:** `~/.yarvis/yarvis.db` and `~/.yarvis/docs/` (both configurable in Settings; external briefings/notes stay where they live and are referenced by full path).
3. **Timestamps & timezones:** Strict UTC (RFC 3339 `Z`) in SQLite; display toggles between OS Local timezone and a Settings-pinned IANA timezone from the Dashboard header.
4. **Mockup → Live LLM transition:** Static v2-native mock fixtures drive early vertical prototypes (Slices 0–6), embedded MCP docs ship incrementally (Slices 1–5) enabling early live Claude trials as soon as Slice 2/4, and **Slice 7** performs the full live LLM harness cutover.
5. **Tracked Topics:** Scheduled LLM updates produce both short-structured SQLite summaries and long-form Markdown briefs driven by a Yarvis Setup page; scoped in a Planning Sprint right after Slice 0 and built as **Slice 5** before packaging and live LLM cutover.
