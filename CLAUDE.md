# YARVIS — Your Autonomous Resource Vault & Intelligence Suite

Local-first desktop app built with Tauri v2 (Rust workspace) + SvelteKit (Svelte 5) + SQLite WAL + Bun.

## Build & Run

Prefer `mise` tasks (`mise tasks` lists all commands):

```fish
bun install                # Install JS dependencies
mise run dev               # Full native app (Tauri window + dev server)
mise run dev:web           # SvelteKit dev server only (browser, port 1420)
mise run check             # svelte-check + cargo test --workspace
mise run db:seed           # Seed 5 days + 40 tags + 3 tracked topics + sample .md docs
mise run db:update         # Simulate midday Slack update (tests live WAL push)
mise run db:status         # Inspect SQLite WAL health & row counts
mise run cli:install       # Build & install headless `yarvis` CLI/MCP binary to ~/.local/bin/yarvis
mise run mcp               # Start `yarvis mcp` stdio server
bun run build              # Build frontend to build/
bun run tauri:build        # Production macOS .app/.dmg bundle
```

## Project Structure (Rust Workspace + SvelteKit)

- `Cargo.toml` — Cargo workspace root
- `crates/`
  - `yarvis-core/` — Shared SQLite WAL database, versioned SQL migrations (`0001_initial`, `0002_tracked_topics`), strict UTC RFC 3339 timestamp normalization, multi-namespace tag filter engine, Calendar/Deep Briefs/Event Updates, Actions/Questions, Streams, Tracked Topics, FTS5 search, maintenance (`purge`/`vacuum`/`prune-broken`), and v2-native fixture seeder
  - `yarvis-mcp/` — MCP JSON-RPC 2.0 server library exposing typed domain tools + embedded `yarvis://docs/*` resources
  - `yarvis-cli/` — Single headless `yarvis` binary (`yarvis db|tags|calendar|actions|questions|topics|docs|search` + `yarvis mcp`)
- `src-tauri/` — Tauri v2 GUI app (`Yarvis.app`)
  - `src/commands/` — `#[tauri::command]` handlers (`dashboard_v2`, `settings`, `system`, `briefings`, `learning`, `external`)
  - `src/watcher.rs` — Debounced `notify` watcher on SQLite DB + WAL/SHM emitting `dashboard:updated`
  - `src/lib.rs` — Command registration & watcher state
- `src/` — SvelteKit frontend (Svelte 5 runes, TypeScript)
  - `routes/` — Home (`+page.svelte`), Dashboard (`dashboard/+page.svelte`), Tracked Topics Setup (`dashboard/topics/+page.svelte`), Briefings, Learning, Settings, About
  - `lib/services/` — Typed API wrappers over Tauri `invoke()` (`dashboardV2.ts`, `settings.ts`, `things.ts`, etc.)
  - `lib/stores/` — Svelte 5 rune stores (`.svelte.ts`)
  - `lib/components/dashboard/v2/` — Modernized Dashboard v2 UI (`V2Header`, `V2TabStrip`, `V2TagFilterBar`, `V2TagPills`, `V2SummaryTab`, `V2CalendarTab`, `V2EventInspector`, `V2ActionsRail`, `V2EmailTab`, `V2SlackTab`, `V2ResearchTab`, `V2TopicInspector`, `V2QuestionEditor`, `V2CommandPalette`, `V2RightRail`)
  - `lib/dashboard/` — `timezone.ts` (UTC → Local / Pinned IANA conversion), `format.ts`

## Core Data Invariants (Dashboard v2)

1. **SQLite WAL concurrency:** `~/.yarvis/yarvis.db` (configurable in Settings) runs with `journal_mode=WAL`, `foreign_keys=ON`, `busy_timeout=5000`. `Yarvis.app`, `yarvis` CLI, and `yarvis mcp` share the DB concurrently without lock contention.
2. **UTC everywhere in DB:** Every instant column is canonical RFC 3339 UTC ending in `Z`. Offset-bearing inputs are normalized to UTC; naive datetimes are rejected. Display switches cleanly between OS Local and a Settings-pinned IANA timezone from the Dashboard header.
3. **Hybrid Markdown documents:** Structured data lives in SQLite; long-form `.md` files live on disk as either `managed` (`~/.yarvis/docs/`, atomically written by `yarvis mcp`) or `external` (referenced in place by full path and never overwritten by routine MCP updates).
4. **User-state protection:** Routine MCP upserts never overwrite `action_items.status/completed_at/things_dedup_key`, `questions.answer/status`, `tags.pinned/color`, or `event_conflicts.resolved`.

## Styling & Dashboard v2 UI Conventions

- TailwindCSS v4 (`@plugin` syntax) + DaisyUI v5 + Catppuccin (`macchiato` dark / `latte` light)
- **Icons:** Dashboard v2 & Home use **`lucide-svelte`** vector icons for UI chrome; reserve the pixel font strictly for the `YARVIS` brand logo.
- **Typography:** `text-sm font-medium` for primary item titles, `text-xs` for body & metadata, `font-mono` for timestamps/counts/slugs.
- **Surfaces:** Calm elevation (`bg-base-200/45`–`/60`), soft hairline borders (`border-base-content/10`), selective semantic tones (`warning` for conflicts/act-today, `info` for live updates, `secondary` for deep briefs/research, `primary` for focus/selection).
- **Layout:** `/dashboard` locks to `h-[calc(100vh-6rem)]` so Header, Tabs, and the single-row Tag Filter Bar (`F`) stay pinned while the Main Tab Canvas and drag-resizable Right Rail (`Actions` ↔ `Event Inspector` ↔ `Topic Brief`) scroll independently (`overscroll-contain`).

## Git Workflow

- **main** — stable, working state only
- **feature/*** — all new features and bugfixes
- Never commit feature work or fixes directly to `main`
- Never merge locally — always push the branch and create a GitHub PR via `gh pr create`
- Conventional commit messages
- Active plans live in `specs/plan.md` (gitignored); archived specs live in `specs/YYYY-MM-DD_<feature>_plan.md`

## Key Config

- SvelteKit uses `adapter-static` with `fallback: 'index.html'` (SPA mode for Tauri)
- `+layout.ts` sets `ssr = false` and `prerender = false`
- Vite dev server on port 1420 (matches `tauri.conf.json` devUrl)
- Data stored in `~/.yarvis/` (`settings.json`, `yarvis.db`, `docs/`, `learning-progress.json`)

## Distribution

- **Homebrew tap:** `codingfragments/homebrew-tap` repo at `../homebrew-tap`
  - Cask file: `Casks/yarvis.rb`
  - Install: `brew tap codingfragments/tap && brew install --cask yarvis`
  - Cask strips macOS quarantine (`xattr -cr`) and exposes the bundled headless CLI/MCP binary on `PATH` as `yarvis` via `binary "#{appdir}/Yarvis.app/Contents/MacOS/yarvis-cli", target: "yarvis"`
- **Release checklist:** bump version in `package.json`, root `Cargo.toml`, and `src-tauri/tauri.conf.json` → `bun run tauri:build` → `bash scripts/bundle-cli-into-app.sh` → rebuild/attach `.dmg` to GitHub release `vX.Y.Z` → update `../homebrew-tap/Casks/yarvis.rb` version & sha256.
- Currently arm64 (Apple Silicon) only.
