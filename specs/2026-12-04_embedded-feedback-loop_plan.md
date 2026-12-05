# Embedded Contextual Feedback Loop — Implementation Plan

> **Status:** Active implementation (`feat/embedded-feedback-loop`)

## 1. SQLite Schema & Core (`crates/yarvis-core`)
- Migration `0008_feedback.sql` adding `feedback_items(id, kind, status, priority, title, notes, route, context_json, screenshot_path, app_version, resolution_note, created_at, updated_at)`.
- Core module `crates/yarvis-core/src/feedback.rs` with CRUD, status/kind filtering, summary counts, and agent-ready Markdown export.

## 2. CLI & MCP (`yarvis-cli`, `yarvis-mcp`)
- CLI: `yarvis feedback list|show|set-status|export`
- MCP: `list_feedback`, `update_feedback_status`

## 3. Desktop Commands & Tray (`src-tauri`)
- `src-tauri/src/commands/feedback.rs`: Tauri invoke wrappers + on-demand macOS window screenshot (`screencapture -x -R` into `~/.yarvis/feedback/shot-*.png`) + base64 data-URL reader for thumbnails/lightbox.
- `src-tauri/src/tray.rs`: `.autosave_name("com.yarvis.app.tray")`, `.icon_templated(icon)`, `tray_open_feedback` command + right-click menu shortcut.

## 4. In-App Capture & Backlog Triage (`src/`)
- Header Feedback icon button + `⌘⇧F` global shortcut + Tray Popover shortcut.
- Automatic structured screen context snapshot (`route`, active tab, selected date, tag filters, inspected event/topic, display TZ, theme, viewport size, app version).
- `FeedbackCaptureModal.svelte` with optional 1-click Window Screenshot preview + `⌘Enter` save.
- `/feedback` Backlog & Triage view with 1-click Approve / Dismiss / Shipped actions, screenshot lightbox, and Copy Approved Markdown for coding agents.
