#!/usr/bin/env bash
# Builds the muorg-server binary and copies it into client/src-tauri/binaries/
# with the Tauri-required target-triple suffix.
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SERVER_DIR="$REPO_ROOT/server"
BINARIES_DIR="$REPO_ROOT/client/src-tauri/binaries"

TRIPLE=$(rustc -vV | grep '^host:' | cut -d' ' -f2)
SRC="$SERVER_DIR/target/release/muorg-server"
DST="$BINARIES_DIR/muorg-server-${TRIPLE}"

echo "Building muorg-server (release)…"
cd "$SERVER_DIR"
cargo build --release

echo "Copying $SRC → $DST"
mkdir -p "$BINARIES_DIR"
cp "$SRC" "$DST"
chmod +x "$DST"

# Guard against bundling a stale server: the desktop app and the server are
# versioned independently, so a mismatch is legal but means the app ships a
# server older/newer than the release line expects — warn loudly.
SERVER_VERSION=$("$DST" --version | awk '{print $NF}')
APP_VERSION=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$REPO_ROOT/client/src-tauri/Cargo.toml")
if [[ "$SERVER_VERSION" != "$APP_VERSION" ]]; then
  echo "WARNING: bundled sidecar is muorg-server $SERVER_VERSION but the app is $APP_VERSION." >&2
  echo "         If the server release line moved on, cut a v* server release and re-run this script." >&2
fi

echo "Done. Sidecar ready at $DST (muorg-server $SERVER_VERSION, app $APP_VERSION)"
