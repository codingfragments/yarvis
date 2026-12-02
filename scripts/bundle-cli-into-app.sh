#!/usr/bin/env bash
set -euo pipefail

# Build release `yarvis` CLI/MCP binary and bundle it inside Yarvis.app/Contents/MacOS/yarvis
# so Homebrew Cask can expose it on PATH via:
#   binary "#{appdir}/Yarvis.app/Contents/MacOS/yarvis"
cargo build --release -p yarvis-cli

APP_BUNDLE="${1:-target/release/bundle/macos/Yarvis.app}"
if [ ! -d "$APP_BUNDLE/Contents/MacOS" ]; then
  echo "error: Yarvis.app bundle not found at $APP_BUNDLE (run 'bun run tauri:build' first)" >&2
  exit 1
fi

cp target/release/yarvis "$APP_BUNDLE/Contents/MacOS/yarvis"
chmod +x "$APP_BUNDLE/Contents/MacOS/yarvis"
echo "Bundled headless yarvis CLI/MCP binary into $APP_BUNDLE/Contents/MacOS/yarvis"
