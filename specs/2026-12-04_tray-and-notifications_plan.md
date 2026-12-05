# System Notifications & macOS Menu-Bar Tray Popover — Implementation Plan

> **Status:** Active implementation (`feat/tray-popover-and-notifications`)

## 1. System Notifications (`crates/yarvis-core/src/notifications.rs` + `0007_notifications.sql`)
- Deduplication table `notified_events(kind, entity_id, notified_at)` prevents duplicate alerts across WAL bursts, reruns, and restarts.
- Startup baseline marks pre-existing items seen so launching Yarvis never replays old alerts.
- Three triggers evaluated inside Rust's background SQLite WAL watcher (fires even when the main window is hidden in the tray):
  1. New open `action_items` with `urgency = 'critical'`
  2. New `act_today` `email_items` or `slack_dms`/`slack_messages` with `urgency = 'critical'` (or inside a `critical` VIP Slack channel)
  3. New unresolved `event_conflicts` for today/tomorrow
- Delivered via `tauri-plugin-notification` (grouped summary if > 4 new alerts arrive in a single burst), with Settings toggles and a **Send Test Notification** button.

## 2. macOS Menu-Bar Tray Icon & Live Search Popover (`src-tauri/src/tray.rs` + `src/routes/tray/`)
- Native monochrome template icon in the macOS menu bar (`TrayIconBuilder`, `icon_as_template(true)`):
  - **Left-click:** Toggles a compact borderless popover (`380 × 470`) anchored beneath the tray icon (auto-hides on blur or `Esc`).
  - **Right-click:** Native context menu (`Open Yarvis`, section shortcuts, `Quit Yarvis`).
- **Tray Popover UI (`/tray`):**
  - Auto-focused live SQLite FTS5 Search box (`↑`/`↓`/`Enter`/`Esc`) jumping directly into the main Yarvis window (Event Inspector, Document viewer, Question editor, or Tab + highlight).
  - Live Next Meeting countdown (Local/Pinned Display TZ) + open actions/conflict strip.
  - 1-click section shortcuts (`Dashboard`, `Calendar`, `Review`, `Briefings`, `Learning`, `Setup`, `Settings`, `Open Yarvis`).
- **Hide-to-Tray Lifecycle:** Red close button hides main window to tray when enabled (`hide_to_tray_on_close`), Dock click (`RunEvent::Reopen`) restores it, and `⌘Q` / Tray → Quit exits cleanly.
