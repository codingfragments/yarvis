#!/usr/bin/env bash
set -euo pipefail

# Build the release headless `yarvis` CLI + MCP binary and install it to ~/.local/bin/yarvis
cargo build --release -p yarvis-cli

INSTALL_DIR="${YARVIS_BIN_DIR:-$HOME/.local/bin}"
mkdir -p "$INSTALL_DIR"
cp target/release/yarvis "$INSTALL_DIR/yarvis"
chmod +x "$INSTALL_DIR/yarvis"

echo "Installed yarvis CLI + MCP binary to $INSTALL_DIR/yarvis"
"$INSTALL_DIR/yarvis" --version
