#!/usr/bin/env bash
set -euo pipefail

# Build production macOS Yarvis.app, embed the headless `yarvis-cli` (CLI + MCP)
# binary inside Yarvis.app/Contents/MacOS/yarvis-cli, package the arm64 .dmg,
# and print the exact SHA-256 for ../homebrew-tap/Casks/yarvis.rb.

VERSION="$(bun -e "console.log(require('./package.json').version)")"
APP_BUNDLE="target/release/bundle/macos/Yarvis.app"
DMG_DIR="target/release/bundle/dmg"
DMG_PATH="$DMG_DIR/Yarvis_${VERSION}_aarch64.dmg"

echo "==> Building Yarvis.app v${VERSION}..."
bun run tauri:build -- --bundles app

echo "==> Embedding headless yarvis-cli into Yarvis.app..."
bash scripts/bundle-cli-into-app.sh "$APP_BUNDLE"

echo "==> Verifying bundled CLI binary..."
"$APP_BUNDLE/Contents/MacOS/yarvis-cli" --version

echo "==> Packaging ${DMG_PATH}..."
mkdir -p "$DMG_DIR"
STAGE_DIR="$(mktemp -d)"
trap 'rm -rf "$STAGE_DIR"' EXIT

cp -R "$APP_BUNDLE" "$STAGE_DIR/Yarvis.app"
ln -s /Applications "$STAGE_DIR/Applications"

rm -f "$DMG_PATH"
hdiutil create \
  -volname "Yarvis" \
  -srcfolder "$STAGE_DIR" \
  -ov \
  -format UDZO \
  "$DMG_PATH"

SHA256="$(shasum -a 256 "$DMG_PATH" | awk '{print $1}')"
echo ""
echo "Built:  $DMG_PATH"
echo "SHA256: $SHA256"
