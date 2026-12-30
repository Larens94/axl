#!/usr/bin/env bash
# App di prova con login, pagamenti, email, SMS e file. Servono Docker e Node.
#   ./scripts/demo-negozio.sh        pagine HTML di AXL  http://127.0.0.1:8080
#   ./scripts/demo-negozio.sh web    React + Mantine     http://127.0.0.1:5173
#   ./scripts/demo-negozio.sh test   prova tutto nel browser, poi si ferma
# Con deploy/.env (copia di deploy/locale.env) usa i tuoi servizi veri.
set -euo pipefail
cd "$(dirname "$0")/.."
source scripts/env.sh
MODE="${1:-html}"
ENV_FILE=deploy/locale.env
if [ -f deploy/.env ] && [ "$MODE" != test ]; then ENV_FILE=deploy/.env; fi
set -a
source "$ENV_FILE"
set +a
mkdir -p build
npm install --prefix examples/connectors --no-audit --no-fund --silent
cargo build -p axl-compiler --quiet
BIN="${CARGO_TARGET_DIR:-target}/debug/axl-compiler"

SERVER=""
WEB=""
stop() {
  [ -z "$WEB" ] || kill "$WEB" 2>/dev/null || true
  [ -z "$SERVER" ] || kill "$SERVER" 2>/dev/null || true
}
trap stop EXIT

wait_for() {
  for _ in $(seq 60); do
    curl -s -o /dev/null --max-time 2 "$1" && return 0
    sleep 1
  done
  echo "non risponde: $1" >&2
  return 1
}

serve() {
  export APP_URL="$1"
  "$BIN" serve examples/apps/negozio.axl 127.0.0.1:8080 &
  SERVER=$!
  wait_for http://127.0.0.1:8080/salute
}

web() {
  npm install --prefix hosts/web-kit --no-audit --no-fund --silent
  APP=examples/apps/negozio.axl npm run sync --prefix hosts/web-kit --silent
  (cd hosts/web-kit && exec node_modules/.bin/vite) &
  WEB=$!
  wait_for http://127.0.0.1:5173/
}

if [ "$ENV_FILE" = deploy/locale.env ]; then
  docker compose -f deploy/servizi-locali.yaml up -d --quiet-pull
  for url in 127.0.0.1:12111 127.0.0.1:8025 127.0.0.1:5556/dex/healthz 127.0.0.1:8333 127.0.0.1:4010; do
    wait_for "http://$url"
  done
  node examples/connectors/prepara-bucket.mjs
  echo "Utente: demo@example.com / password — email ricevute: http://127.0.0.1:8025"
fi

case "$MODE" in
  html)
    serve "$APP_URL"
    echo "Apri $APP_URL/home"
    wait "$SERVER"
    ;;
  web)
    serve http://127.0.0.1:5173
    web
    echo "Apri http://127.0.0.1:5173/home"
    wait "$SERVER"
    ;;
  test)
    serve http://127.0.0.1:8080
    web
    (cd hosts/web-kit && npx playwright test)
    kill "$SERVER" && wait "$SERVER" 2>/dev/null || true
    serve http://127.0.0.1:5173
    (cd hosts/web-kit && npx playwright test)
    ;;
  *)
    sed -n '2,7p' "$0"
    exit 2
    ;;
esac
