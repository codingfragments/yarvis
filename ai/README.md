# `ai/` — daily-dashboard Skill (v2 — `yarvis mcp`)

Source directory for the **daily-dashboard** Claude Skill that populates Yarvis Dashboard v2 directly in SQLite WAL via `yarvis mcp`.

Because schema validation, UTC normalization, user-state protection, and workflow documentation (`yarvis://docs/*`) now live inside the compiled `yarvis` binary, the skill bundle is a single clean `SKILL.md` with zero JSON schemas or Python validators to keep in sync.

## 1. Install the `yarvis` CLI + MCP Binary

From the Yarvis repo root:

```fish
mise run cli:install
```

This builds the release headless binary and installs it to `~/.local/bin/yarvis`. Verify:

```fish
~/.local/bin/yarvis --version
~/.local/bin/yarvis db status
```

## 2. Connect `yarvis mcp` to Claude

### Claude Code (`~/.claude.json` or project `.mcp.json`)

```json
{
  "mcpServers": {
    "yarvis": {
      "command": "/Users/stefan.marx/.local/bin/yarvis",
      "args": ["mcp"]
    }
  }
}
```

### Claude Desktop (`~/Library/Application Support/Claude/claude_desktop_config.json`)

```json
{
  "mcpServers": {
    "yarvis": {
      "command": "/Users/stefan.marx/.local/bin/yarvis",
      "args": ["mcp"]
    }
  }
}
```

Optional overrides:
- `--db <path>` (default `~/.yarvis/yarvis.db`)
- `--docs-dir <path>` (default `~/.yarvis/docs`)

## 3. Build & Install the Skill Bundles

```fish
mise run skill:build
# → ai/dist/daily-dashboard.skill  & .zip
# → ai/dist/ask-tracker.skill      & .zip  (Multi-Principal Executive Ask Trackers: Oli, Bharat, Alexis, Sesh, ...)
# → ai/dist/oli-tracker.skill      & .zip  (backwards-compatible Oli alias)
```

- **Claude Desktop:** Open **Customize → Skills → `+`** and import `ai/dist/daily-dashboard.skill` and `ai/dist/ask-tracker.skill` directly.
- **Claude Code / Cowork:**
  ```fish
  unzip -o ai/dist/daily-dashboard.zip -d ~/.claude/skills/
  unzip -o ai/dist/ask-tracker.zip -d ~/.claude/skills/
  ```

## 4. Cutover Checklist (Exiting Mockup Data)

1. Reset `~/.yarvis/yarvis.db` to a clean empty database (or keep demo data while testing on a scratch `--db`):
   ```fish
   rm -f ~/.yarvis/yarvis.db ~/.yarvis/yarvis.db-wal ~/.yarvis/yarvis.db-shm
   ~/.local/bin/yarvis db init
   ```
2. Configure your real **Tracked Topics** in Yarvis (`/dashboard/topics`) — they persist in SQLite and are read immediately by `list_tracked_topics`.
3. Run `/daily-dashboard force=morning` in Claude and watch Yarvis populate live via SQLite WAL.
4. Check off an action or answer a question in Yarvis, then run `/daily-dashboard force=update` — confirm live Slack `event_updates` land in the Calendar Inspector and your user state survives intact.
5. `mise run db:seed` remains available strictly as a developer/CI fixture tool for testing UI changes.
