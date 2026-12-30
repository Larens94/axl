# AXL 4 implementation status

This table is the short source of truth for the current experiment.

| Area | Implemented now | Not implemented yet |
|---|---|---|
| Source | multiline AXL, typed list literals, transforms, flows, enum match, `parallel`, idempotent `attempt` and `race` | mutable statement blocks intentionally deferred |
| Types | built-ins, entities, enums, capacities, recursive generics | tuples and record operation parameters |
| Blocks | open protocol, typed instances/overrides, foundation contracts (incl. transactions and migrations), relative file imports | cross-package overlays, package registry and lockfile |
| Contracts | `requires`, `ensures`, `invariant` stored in IR | expression type checking and execution |
| Safety | diagnostics (`axl-check/1` JSON envelope, file paths, repair candidates, safety levels) | automatic application of risky repairs |
| Access | every route, page, drawer, modal and data-backed form declares `guard`, `public` or API `auth` (`AXL-H930`/`H931`), enforced over HTTP and HTML | proof that a cookie-bound page flow really checks its session |
| Field rules | `unique` in all store families, `private` removed from HTTP and HTML output, `email` format | `readonly`, `index`; atomic `unique` across processes |
| Policies | effects and capabilities validated and stored; native store effects must match operations (`AXL-E003`), unknown `axl::*` symbols rejected (`AXL-I302`) | runtime budgets, capability enforcement, effects of non-store natives |
| Connectors | `native http` and `native process` skills with checked requests (`AXL-C901`–`C908`); Stripe, OIDC, SMTP/Resend, Twilio and S3 modules; `negozio.axl` runs end to end on local services | real accounts not tried; webhooks; browser-bound login state; session expiry; connectors as `auth`/middleware; non-blocking calls |
| Hosts | `axl-ui-data/1`; React + Mantine (`hosts/web-kit`), Expo (`hosts/mobile`), Docker image | device-tested mobile builds; charts, kanban and file upload in the hosts |
| Agents | belief/goal/plan graph model | planning and execution runtime |
| Runtime | records, transforms, `parallel`, `race`, retry/timeout, flow/capacity calls, typed `emit`/subscriptions, jobs (`enqueue`/`tick`), `Result` propagation, forkable configured provider ABI and HTTP | state; Gate 4 timeline polish |
| Storage | generic memory, SQLite, PostgreSQL and MySQL (store + tx + migrate + **SQL pushdown query**) and document/JSON-file providers (store + tx + migrate); typed durable paths; capacity-backed transactions; capacity-backed migrations; typed store `query` | document pooling; health/timeout |
| Backend | scalar and composite body/path/query/header/cookie binding, Axum, typed bearer auth (static + HS256 JWT skills), **OAuth demo provider** (`rust::axl::auth::oauth` — `authorize_url`/`exchange`; see `oauth-boundary.axl`), **HTTP redirect routes** (`redirect text` / `redirect LoginResult`), ordered request and response middleware, **per-route guards** (`session`/`can`/`guest` → AXL flows), capacity-backed rate-limit (`allow` → 429), capacity-backed CORS (`Access-Control-*` + OPTIONS preflight), typed events/subscriptions, capacity-backed jobs, Cache get/put/invalidate (memory + durable SQLite), Logger/Metrics/Tracer observability (memory) and durable SQLite; memory `EmailSender` send/list/**latest** and `PdfRenderer` render/get stubs; password reset via `EmailSender` (token only in mailbox); **portal production SQLite** (auth + vendite APIs); SQLite **`find_by`** on store capacities; **Gate 8 secret refs** (`secret("ENV")` → runtime env, redacted in IR/manifest) | OAuth HTTP redirect/callback routes; typed `OAuthStart`/`OAuthToken` records |
| Targets | Rust/React/SQL contracts plus agent, block, flow, HTTP, UI and provider manifests; **React routes/layouts/registry** from `axl-ui/1`; **Vite host** `hosts/portal-web` (same-origin cookie proxy) | executable full-stack application generation |
| IR | canonical JSON graph, packed opcode round-trip | stable compatibility guarantee |

## Evidence

- The compiler unit and integration tests validate parsing, semantics,
  diagnostics (`axl-check/1` envelope with stable codes and spans), IR
  determinism, packing and target adapters.
- Every sample in `examples/blocks`, the CRM graph, the executable cashflow
  core and `examples/apps/import-demo.axl` (multi-file import) is compiled by
  `documented_examples.rs`.
- `cargo clippy --workspace --all-targets -- -D warnings` is the lint gate.

- `.github/workflows/ci.yml` runs format, Clippy, all tests (PostgreSQL included)
  and the end-to-end scripts on every push and pull request.
- `examples/apps/enforced-boundary.axl` with `examples/invalid/access-undeclared.axl`
  and `examples/invalid/native-effects.axl` prove the enforced rules.

- `scripts/verify-connectors.sh` (no Docker) and `scripts/demo-negozio.sh test`
  (browser, local services) prove the connectors; see [connettori](connettori.md).

The project remains an experiment. AXL flows call replaceable capacities; the
same cashflow graph executes against memory and SQLite. A runtime test saves to
a configured SQLite file, destroys the runtime and reads through a new runtime.
Typed events reach multiple subscribers. Capacity-backed jobs enqueue, claim and
retry through memory or durable SQLite stores (`axl-compiler tick`). Header and
cookie request bindings share the same open bind model as path/query/body.
Cache put/get/invalidate works through memory and durable SQLite skills; a
configured cache path survives runtime recreate. Logger write/list, Metrics
increment/get and Tracer start/finish/list work through memory skills; cashflow
proves two structured lines and counters via eval and HTTP. Capacity-backed
rate-limit middleware proves N allowed requests then HTTP 429 on the cashflow
demo route. Capacity-backed CORS middleware proves `Access-Control-Allow-Origin`
on `/cors/balance` and OPTIONS preflight 204. Capacity-backed HS256 JWT auth
(`axl::auth::jwt`) proves 401/403/200 on `/jwt/balance` with demo `secret`/
`issuer` config. True secret references (no plaintext in IR) remain Gate 8;
OAuth demo provider `rust::axl::auth::oauth` is executable (`authorize_url` /
`exchange` on `oauth-boundary.axl`); **HTTP redirect routes** (`redirect text`,
`redirect LoginResult` + session cookie) and portal `/auth/oauth/*` are proven.
Gate 2 auth-adapter slice is otherwise complete. Gate 3
transactions are executable: `TransactionManager` begin/commit/rollback with
memory and SQLite skills; SQLite commit survives runtime recreate and rollback
hides both writes. Gate 3 migrations are executable: `MigrationRunner`
up/down/status with memory and SQLite skills; SQLite history and version marker
tables survive runtime recreate; `down` rolls back one head version. Gate 3 typed
queries are executable: store `query` with filter/order/page over memory and
SQLite; durable SQLite pages survive runtime recreate. Gate 3 document/JSON-file
store is executable: the same `MovementStore` save/find/query contract runs
through `rust::axl::store::document` with durable `config path`; cashflow and
conformance tests switch Memory, Sqlite and Document by skill binding only.
Next Gate 3 target: MySQL and document tx/migrate behind the same
capacities. Gate 3 PostgreSQL and MySQL store/tx/migrate are executable with
`config url` (`AXL_POSTGRES_URL` / `AXL_MYSQL_URL`); document tx/migrate are
executable via `axl::tx::document` and `axl::migrate::document` with durable
`config path` sidecars; see `postgres-boundary.axl`, `mysql-boundary.axl`,
`document-tx-boundary.axl` and `sql-pushdown-boundary.axl`. Store `query` on
SQLite/PostgreSQL/MySQL uses SQL pushdown for equality `filter`, `order_by` and
`limit`/`offset` over JSON payload fields.
Gate 4 foundation is executable: `ui` / `page` / `form` / **`drawer`** / **`modal`** /
**`kpi`** / **`chart`** / **`kanban`** / **`slot`** lower to Graph IR, emit `axl-ui/1` (with `kit.slots` + shell), and
`render` / `serve` produce HTML with sidebar + mobile bottom nav, KPI dashboards,
bar charts, kanban boards, overlays and error/empty states (`balance-ui.axl`, `form-demo.axl`,
`drawer-boundary.axl`, `modal-boundary.axl`, `bottom-nav-boundary.axl`,
`kpi-registry-boundary.axl`, `chart-boundary.axl`, `portal-usable-boundary.axl`). Form POST failures re-render HTML with
field errors (`form-validation-boundary.axl`); portal clienti use a detail **drawer**.
`bootstrap` runs once on `serve`; session-gated pages redirect to `/login`; forms support `title`, `submit_label`, `nav hidden`, `omit field`.
The **`kanban`** page primitive (`kanban <enum-field> "Title"`) groups an `items`
list into columns by enum stage; see the CRM pipeline module
(`examples/apps/domains/crm/opportunita.axl`, `CrmUi` in `examples/apps/portal.axl`).
The **`gallery`** page primitive (`gallery "Title" [link <field>]`) renders items
as a card grid (app launcher). It backs the **modular platform base**
(`examples/apps/domains/base/modulo.axl`): an installable module registry with an
app launcher (`/apps`), app catalog (`/apps/store`) and install/uninstall actions.
The portal ships an installable **module suite** authored in AXL — CRM
(`/crm/pipeline` kanban), Vendite, Contatti (`/contatti`), Inventario
(`/inventario` + `/inventario/bacheca` kanban), Progetti (`/progetti` task-board
kanban with an `avanza` stage action) and Contabilita (`/contabilita` +
`/contabilita/bacheca` kanban) — each list/kanban/form/drawer registered in
`examples/apps/portal.axl` and seeded by `BootstrapPortalProd`.
The **`view`** page primitive (`view "Label" /path`) renders a control-panel
view switcher (segmented tabs), and list/kanban pages get a primary "Nuovo"
create button when a matching create form exists — used by Inventario, Progetti
and Contabilita (Lista/Bacheca toggles).
The **`select`** form primitive (`select <field> from <Flow> [value f] [label f]`)
renders a relation dropdown (Many2one-style picker) populated at render time by
running an options flow — e.g. the Opportunita form picks its `cliente` from the
Contatti records instead of free text.
Record detail views (drawer / modal / detail page) render an ERP-style
**status bar** (stage pipeline) for the record's first enum field — prior stages
"done", current highlighted — and create forms render a **two-column sheet**.
Remaining Gate 4 polish: notebook tabs, chatter/activity, search + group-by. The
target ERP layout anatomy and the gap list/roadmap are captured in
`docs/erp-layout-reference.md`.
