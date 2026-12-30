#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/env.sh
cargo build -p axl-compiler --quiet
BIN="$(cd "${CARGO_TARGET_DIR:-target}" && pwd)/debug/axl-compiler"
node scripts/verify-connectors.mjs "$BIN" "$PWD/examples/apps/negozio.axl"
