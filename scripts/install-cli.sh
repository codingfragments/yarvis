#!/usr/bin/env bash
set -euo pipefail

# Build the release headless `yarvis` CLI + MCP binary and install it to ~/.local/bin/yarvis
cargo build --release -p yarvis-cli

INSTALL_DIR="${YARVIS_BIN_DIR:-$HOME/.local/bin}"
mkdir -p "$INSTALL_DIR"

# Write to a temp file and atomically rename so macOS arm64 gets a fresh inode
# (in-place `cp` over an existing Mach-O binary invalidates the cached code signature).
TMP_BIN="$INSTALL_DIR/.yarvis.tmp.$$"
cp target/release/yarvis "$TMP_BIN"
chmod +x "$TMP_BIN"
mv -f "$TMP_BIN" "$INSTALL_DIR/yarvis"

echo "Installed yarvis CLI + MCP binary to $INSTALL_DIR/yarvis"
"$INSTALL_DIR/yarvis" --version
