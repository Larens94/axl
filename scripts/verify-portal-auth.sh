#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
# shellcheck source=env.sh
source "$(dirname "$0")/env.sh"
BIN=(cargo run -p axl-compiler --quiet --)
PORTAL="${PORTAL:-examples/apps/portal.axl}"

echo "== check auth domain =="
"${BIN[@]}" check examples/apps/auth.axl --json | jq -e '.protocol == "axl-check/1" and .ok == true'

echo "== check portal (auth + vendite) =="
"${BIN[@]}" check "$PORTAL" --json | jq -e '.protocol == "axl-check/1" and .ok == true and .app == "Portal"'

echo "== ui manifest modular portal (Auth + Vendite + Crm + Base + moduli) =="
"${BIN[@]}" ui "$PORTAL" | jq -e '.app == "Portal" and (.uis | length) == 10'
"${BIN[@]}" ui "$PORTAL" | jq -e '[.uis[].name] | index("AuthUi") != null and index("VenditeUi") != null and index("VenditeDemoUi") != null'
"${BIN[@]}" ui "$PORTAL" | jq -e '[.uis[].name] | index("CrmUi") != null and index("CrmDemoUi") != null and index("BaseUi") != null'
"${BIN[@]}" ui "$PORTAL" | jq -e '[.uis[].name] | index("ContattiUi") != null and index("InventarioUi") != null and index("ProgettiUi") != null and index("ContabilitaUi") != null'
"${BIN[@]}" ui "$PORTAL" | jq -e '[.uis[] | select(.name=="CrmUi") | .pages[] | select(.path=="/crm/pipeline") | .kanbans[0].field] | index("stadio") != null'
"${BIN[@]}" ui "$PORTAL" | jq -e '[.uis[] | select(.name=="ProgettiUi") | .pages[] | select(.path=="/progetti") | .kanbans[0].field] | index("stato") != null'
"${BIN[@]}" ui "$PORTAL" | jq -e '[.uis[] | select(.name=="BaseUi") | .pages[] | select(.path=="/apps") | .galleries[0].link] | index("rotta") != null'

echo "== eval RegistraUtente =="
"${BIN[@]}" eval "$PORTAL" RegistraUtente examples/apps/inputs/auth-register.json | jq -e '.ok.email == "nuovo@example.com"'

echo "== eval InizializzaAuthDemo =="
"${BIN[@]}" eval "$PORTAL" InizializzaAuthDemo examples/apps/inputs/unit.json | jq -e '.ok.total >= 2'

echo "== eval LoginAdminDemoUnit =="
"${BIN[@]}" eval "$PORTAL" LoginAdminDemoUnit examples/apps/inputs/unit.json | jq -e '.ok.utente_id == "utente-admin" and (.ok.token | type == "string")'

echo "== eval UtenteHaPermessoDemoUnit (RBAC seed) =="
"${BIN[@]}" eval "$PORTAL" UtenteHaPermessoDemoUnit examples/apps/inputs/unit.json | jq -e '.ok == true'

echo "== eval CreaRuoloDinamicoDemoUnit (dynamic role + permission) =="
"${BIN[@]}" eval "$PORTAL" CreaRuoloDinamicoDemoUnit examples/apps/inputs/unit.json | jq -e '.ok.nome == "supporto" and .ok.permessi[0] == "vendite.clienti.read"'

echo "== eval PaginaHome =="
"${BIN[@]}" eval "$PORTAL" PaginaHome examples/apps/inputs/unit.json | jq -e '.ok.titolo == "AXL Portal"'

echo "== eval ResetPasswordDemoUnit (email outbox, no token in API result) =="
"${BIN[@]}" eval "$PORTAL" ResetPasswordDemoUnit examples/apps/inputs/unit.json | jq -e '.ok.email == "admin@example.com"'
"${BIN[@]}" eval "$PORTAL" RichiediResetPasswordMessaggioDemoUnit examples/apps/inputs/unit.json \
  | jq -e '.ok.messaggio != null and (.ok | has("token") | not)'

echo "== eval PaginaClientiRbacDemoUnit (RBAC + vendite list) =="
"${BIN[@]}" eval "$PORTAL" PaginaClientiRbacDemoUnit examples/apps/inputs/unit.json | jq -e '.ok.total >= 0'

echo "== eval PortalPersistenzaDemoUnit (sqlite auth + vendite seed) =="
mkdir -p ./build
rm -f ./build/portal-auth.db ./build/vendite.db
"${BIN[@]}" eval "$PORTAL" PortalPersistenzaDemoUnit examples/apps/inputs/unit.json | jq -e '.ok.total >= 2'

echo "== diamond imports (shared email merged once) =="
"${BIN[@]}" check examples/apps/import-diamond-demo.axl --json | jq -e '.ok == true'

echo "== OAuth provider (authorize_url + exchange) =="
"${BIN[@]}" check examples/apps/oauth-boundary.axl --json | jq -e '.ok == true'
AXL_OAUTH_CLIENT_ID=demo AXL_OAUTH_CLIENT_SECRET=demo \
  "${BIN[@]}" eval examples/apps/oauth-boundary.axl OAuthAuthorizeUrlDemo examples/apps/inputs/oauth-start.json \
  | jq -e '.ok | contains("client_id=demo") and contains("state=demo-state")'
AXL_OAUTH_CLIENT_ID=demo AXL_OAUTH_CLIENT_SECRET=demo \
  "${BIN[@]}" eval examples/apps/oauth-boundary.axl OAuthExchangeDemo examples/apps/inputs/oauth-code.json \
  | jq -e '.ok.token_type == "Bearer" and (.ok.access_token | length) > 0'

echo "== OAuth HTTP redirect routes =="
OAUTH_PORT=18089
pkill -f 'axl-compiler.*serve' 2>/dev/null || true
if command -v fuser >/dev/null 2>&1; then
  fuser -k "${OAUTH_PORT}/tcp" 2>/dev/null || true
fi
sleep 0.5
mkdir -p ./build
rm -f ./build/portal-auth.db ./build/vendite.db
(
  AXL_OAUTH_CLIENT_ID=demo AXL_OAUTH_CLIENT_SECRET=demo \
    "${BIN[@]}" serve "$PORTAL" "127.0.0.1:${OAUTH_PORT}" &
  OPID=$!
  cleanup() { kill "$OPID" 2>/dev/null; wait "$OPID" 2>/dev/null || true; }
  trap cleanup EXIT
  ready=0
  for _ in $(seq 1 50); do
    if curl -sf --max-time 1 "http://127.0.0.1:${OAUTH_PORT}/" >/dev/null 2>&1; then
      ready=1
      break
    fi
    sleep 0.2
  done
  test "$ready" -eq 1
  curl -s -D - -o /dev/null --max-time 2 "http://127.0.0.1:${OAUTH_PORT}/auth/oauth/start" \
    | grep -qi '^location:.*client_id=demo'
  LOGIN_COOKIE='^set-cookie: sid='
  callback() {
    curl -s -D - -o /dev/null --max-time 2 \
      "http://127.0.0.1:${OAUTH_PORT}/auth/oauth/callback?code=$1&state=$2"
  }
  STATE=$(curl -s -D - -o /dev/null --max-time 2 "http://127.0.0.1:${OAUTH_PORT}/auth/oauth/start" \
    | sed -nE 's/^location:.*[?&]state=([^&[:space:]]+).*/\1/Ip')
  test -n "$STATE"
  demo_code() {
    python3 -c "import hashlib,sys; print('axl-demo-'+hashlib.sha256(('demo:'+sys.argv[1]).encode()).hexdigest()[:16])" "$1"
  }
  # Unknown state, even with a matching code, and forged code never log in.
  FORGED=$(callback "$(demo_code demo-state)" demo-state)
  if grep -qi "$LOGIN_COOKIE" <<<"$FORGED"; then echo 'forged OAuth login accepted' >&2; exit 1; fi
  FORGED=$(callback axl-demo-0000000000000000 "$STATE")
  if grep -qi "$LOGIN_COOKIE" <<<"$FORGED"; then echo 'forged OAuth login accepted' >&2; exit 1; fi
  STATE=$(curl -s -D - -o /dev/null --max-time 2 "http://127.0.0.1:${OAUTH_PORT}/auth/oauth/start" \
    | sed -nE 's/^location:.*[?&]state=([^&[:space:]]+).*/\1/Ip')
  LOGIN=$(callback "$(demo_code "$STATE")" "$STATE")
  grep -qi '^location:.*/home' <<<"$LOGIN"
  grep -qi "$LOGIN_COOKIE" <<<"$LOGIN"
  # The state is single use.
  REPLAY=$(callback "$(demo_code "$STATE")" "$STATE")
  if grep -qi "$LOGIN_COOKIE" <<<"$REPLAY"; then echo 'replayed OAuth state accepted' >&2; exit 1; fi
)

echo "== route guards in HTTP manifest (session + can on VenditeApi POST /clienti) =="
"${BIN[@]}" blocks "$PORTAL" >/dev/null
"${BIN[@]}" ir "$PORTAL" | jq -e '[.nodes[] | select(.kind=="route_guard")] | length > 0'
"${BIN[@]}" ir "$PORTAL" | jq -e '[.nodes[] | select(.kind=="route_guard" and .metadata.kind=="session")] | length > 0'
"${BIN[@]}" ir "$PORTAL" | jq -e '[.nodes[] | select(.kind=="route_guard" and .metadata.kind=="can")] | length > 0'

echo "== Gate 8 secret refs (no plaintext pepper/jwt in IR) =="
"${BIN[@]}" ir "$PORTAL" | jq -e '[.nodes[] | select(.kind=="config" and .metadata.secret_ref != null)] | length >= 3'
"${BIN[@]}" ir "$PORTAL" | jq -e '
  [.nodes[]
    | select(.kind=="config")
    | select(.metadata.secret_ref == null)
    | .metadata.value
    | tostring
    | select(test("axl-auth-demo-pepper|axl-auth-demo-jwt|axl-vendite-demo"))]
  | length == 0
'

echo "== React codegen from axl-ui/1 (experiment targets) =="
TMP_REACT=$(mktemp -d)
"${BIN[@]}" experiment "$PORTAL" "$TMP_REACT" >/dev/null
test -f "$TMP_REACT/targets/react/axl_routes.tsx"
test -f "$TMP_REACT/targets/react/axl_layouts.tsx"
test -f "$TMP_REACT/targets/react/axl_registry.ts"
grep -q 'axl-ui/1' "$TMP_REACT/targets/react/axl_routes.tsx"
grep -q 'GuestLayout' "$TMP_REACT/targets/react/axl_layouts.tsx"
grep -q 'axlProductionRoutes' "$TMP_REACT/targets/react/axl_routes.tsx"
rm -rf "$TMP_REACT"

echo "== React host sync (hosts/portal-web consumes codegen) =="
bash hosts/portal-web/scripts/sync-codegen.sh
test -f hosts/portal-web/src/generated/axl_routes.tsx
grep -q 'axlProductionRoutes' hosts/portal-web/src/generated/axl_routes.tsx
grep -q 'GuestLayout' hosts/portal-web/src/generated/axl_layouts.tsx

echo "== HTTP route guard smoke (401 without session, 200 with session) =="
GPORT=18088
pkill -f 'axl-compiler.*serve' 2>/dev/null || true
if command -v fuser >/dev/null 2>&1; then
  fuser -k "${GPORT}/tcp" 2>/dev/null || true
fi
sleep 0.5
mkdir -p ./build
rm -f ./build/portal-auth.db ./build/vendite.db
(
  "${BIN[@]}" serve "$PORTAL" "127.0.0.1:${GPORT}" &
  GPID=$!
  cleanup() { kill "$GPID" 2>/dev/null; wait "$GPID" 2>/dev/null || true; }
  trap cleanup EXIT
  ready=0
  for _ in $(seq 1 50); do
    if curl -sf --max-time 1 "http://127.0.0.1:${GPORT}/" >/dev/null 2>&1; then
      ready=1
      break
    fi
    sleep 0.2
  done
  test "$ready" -eq 1
  curl -s --max-time 2 -X POST "http://127.0.0.1:${GPORT}/clienti" \
    -H 'content-type: application/json' \
    -d '{"id":"cliente-guard","nome":"Guard","email":"g@example.com","budget":1,"stato":"attivo"}' \
    | jq -e '.error == "session_required"'
  SID=$(curl -sf --max-time 2 -X POST "http://127.0.0.1:${GPORT}/auth/login" \
    -H 'content-type: application/json' \
    -d '{"email":"admin@example.com","password":"admin123"}' | jq -r '.ok.session_id')
  test -n "$SID"
  curl -sf --max-time 2 -H "Cookie: sid=${SID}" -X POST "http://127.0.0.1:${GPORT}/clienti" \
    -H 'content-type: application/json' \
    -d '{"id":"cliente-guard","nome":"Guard","email":"g@example.com","budget":1,"stato":"attivo"}' \
    | jq -e '.ok.id == "cliente-guard"'
  curl -s --max-time 2 -H "Cookie: sid=${SID}" "http://127.0.0.1:${GPORT}/auth/admin/utenti" \
    | jq -e '.ok.total >= 2 and ([.ok.items[] | has("password_hash")] | any | not)'
  # Every data route refuses anonymous callers.
  for path in clienti clienti/cliente-001 preventivi ordini prodotti listini opportunita \
    contatti/contatto-001 inventario/articolo-001 progetti/task-001 contabilita/fattura-001 \
    apps/mod-crm clienti/durable/cliente-001 preventivi/durable/preventivo-001; do
    test "$(curl -s -o /dev/null -w '%{http_code}' --max-time 2 "http://127.0.0.1:${GPORT}/${path}")" = 401 \
      || { echo "anonymous read allowed on /${path}" >&2; exit 1; }
  done
  # Their HTML drawers send browsers to the login page.
  for path in clienti/cliente-001 contatti/contatto-001 opportunita/new; do
    curl -s -D - -o /dev/null -H 'accept: text/html' --max-time 2 "http://127.0.0.1:${GPORT}/${path}" \
      | grep -qi '^location: /login' || { echo "anonymous HTML allowed on /${path}" >&2; exit 1; }
  done
  # Emails are unique.
  register() {
    curl -s --max-time 2 -X POST "http://127.0.0.1:${GPORT}/auth/register" \
      -H 'content-type: application/json' -d @examples/apps/inputs/auth-register.json
  }
  register | jq -e '.ok.email == "nuovo@example.com" and (.ok | has("password_hash") | not)'
  register | jq -e '.error == "unique_violation:email"'
  curl -sf --max-time 2 -H "Cookie: sid=${SID}" "http://127.0.0.1:${GPORT}/clienti/query" \
    -H 'content-type: application/json' \
    -d '{"order_by":"nome","direction":"asc","limit":10,"offset":0}' \
    | jq -e '.ok.total >= 1'
)

echo "OK auth gates"
