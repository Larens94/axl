#!/usr/bin/env bash
# Generate the UI manifest of an AXL app and hand it, with the shared client,
# to a host. Usage: sync.sh <host-generated-dir>   (APP selects the program)
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
TARGET="$(mkdir -p "$1" && cd "$1" && pwd)"
APP="${APP:-examples/apps/negozio.axl}"
cd "$ROOT"
source "$ROOT/scripts/env.sh"
cargo run -p axl-compiler --quiet -- ui "$APP" > "$TARGET/ui.json"
cp "$ROOT/hosts/shared/axl-client.ts" "$TARGET/axl-client.ts"
echo "synced $APP -> $TARGET"
