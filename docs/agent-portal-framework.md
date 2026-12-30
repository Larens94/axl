# Portal framework (AXL app shell)

Modular portal aligned with the **ledger.axl** pattern: domain modules + thin shell + session middleware.

## Layers

| Layer | Path | Responsibility |
|---|---|---|
| **Shell** | `examples/apps/portal.axl` | `import`, cross-domain API glue, `api`/`ui` wiring only |
| **Portal core** | `examples/apps/domains/portal/core.axl` | Session/RBAC guards (`RequireSession`, `RequireSessionPermesso`) |
| **Portal handlers** | `examples/apps/domains/portal/vendite-pages.axl` | Session-gated UI page flows |
| **Auth domain** | `examples/apps/auth-domain.axl` | IAM entities, stores, flows |
| **Sales shell** | `examples/apps/sales-domain.axl` | Aggregate imports only |
| **Sales aggregates** | `examples/apps/domains/sales/{cliente,prodotto,listino,preventivo,ordine,shared}.axl` | Vendite domain modules |

Domain files must **not** declare `api` or `ui` (except isolated eval stubs).

## Rule: AXL only for product logic

Portal IAM, vendite, admin and UI behavior are expressed **only in `.axl`**
(`auth-domain.axl`, `domains/sales/*`, `domains/portal/*`, `portal.axl`).
Rust (`ui.rs`, `http.rs`, `targets.rs`) and React are **targets**: bindings, middleware slots,
HTML shell primitives, manifest → codegen (`axl_routes.tsx`, layouts, registry).
Never implement login, RBAC, CRUD or page rules directly in Rust or React — add an
AXL primitive and bind it from flows.

## Targets: backend (Rust) and frontend (React host)

| Target | Path | Role |
|---|---|---|
| **HTTP + HTML** | `runtime/axl-compiler` (`serve`, `ui.rs`, `http.rs`) | Generic Axum dispatch, flow execution, HTML rendering from `axl-ui/1` IR |
| **React host** | `hosts/portal-web` | Vite shell: generated routes/layouts, proxy to `serve`, same-origin `sid` cookies |

```text
portal.axl  →  Graph IR  →  serve (:8080)     HTML + JSON API
                 └────────→  experiment        axl_routes.tsx, layouts
                                    └────────→  portal-web (:5173)  fetch HTML from AXL
```

### `hosts/` and `hosts/portal-web`

- **`hosts/`** — folder for **runtime hosts** (apps that run generated output, not product source).
- **`portal-web`** — optional React host for the portal:
  - `npm run sync` runs `axl-compiler experiment` on `portal.axl` and copies `targets/react/*` into `src/generated/`.
  - `AxlSurface` loads **AXL-rendered HTML** through the Vite proxy (no vendite logic in TS).
  - `LayoutShell` binds layout slots from codegen; navigation lists routes from `axl-ui/1`.

For day-to-day dev, **`:8080` alone is enough** (pure AXL HTML). Use `portal-web` when you need the React router shell or same-origin cookies on `:5173`.

See [hosts/portal-web/README.md](../hosts/portal-web/README.md).

## API surfaces (portal.axl)

| Block | Prefix | Purpose |
|---|---|---|
| `AuthApi` | `/auth/*` | Register, login, reset, admin IAM |
| `VenditeApi` | `/clienti`, `/preventivi`, … | In-memory CRUD + workflow |
| `VenditeDurableApi` | `/*/durable/*` | SQLite persistence |
| `PortalDemoApi` | `/secure/*` | Bearer auth demo |
| `PortalJwtDemoApi` | `/jwt/*` | JWT auth demo |
| `PortalRbacDemoApi` | `/rbac/*` | Header RBAC demo |

## UI surfaces

| Block | Routes | Auth |
|---|---|---|
| `AuthUi` | `/`, `/home`, `/login`, `/admin/*` | Public + cookie session on protected pages |
| `VenditeUi` | `/clienti`, `/prodotti`, … | **Session + permission** via `*Sessione` flows |
| `VenditeDemoUi` | `/*/demo` | Seeded eval/demo pages (no session, for gates) |

## Middleware pattern (Rust-style guards)

Session UI pages still use AXL flows:

```axl
flow PaginaClientiSessione uuid -> Result<ClientePage>
  make gate: SessionePermessoInput
    session_id = input
    permesso = "vendite.clienti.read"
  run _ = RequireSessionPermesso(gate)?
  // delegate to domain store query ...
  return pagina
```

UI binding: `page /clienti uuid -> ... = PaginaClientiSessione from cookie.sid`

**HTTP per-route guards** (open primitive) protect Form/JSON POST without
duplicating rules in Rust:

```axl
post /clienti Cliente -> Result<Cliente> = CreaCliente
  guard session RequireSession from cookie.sid
  guard can RequireSessionPermesso "vendite.clienti.read" from cookie.sid
```

Kinds: `session` (401), `can` (403 + permesso), `guest` (reject if already authenticated).
Guard flows are declared in AXL (`RequireSession`, `RequireSessionPermesso`).

## Permissions (seed)

- `admin.*` — IAM admin
- `vendite.clienti.read`, `vendite.prodotti.read`, `vendite.listini.read`
- `vendite.preventivi.read`, `vendite.preventivi.write`, `vendite.ordini.read`

## Known boundaries (steward queue)

- UI **composite page binding** (`cookie.sid` + `path.id`) is available for session-gated detail routes.
- **Every route and UI surface declares access.** All data routes, including reads and `/durable`, require a session; sales routes also require a permission. Only login, registration, password reset, OAuth, `/`, `/auth/home` and `/*/demo` are `public`.
- Database setup runs from `bootstrap` on `serve`; there is no HTTP route for it, and a restart never overwrites an existing account.
- Passwords use salted Argon2id keyed with `AXL_AUTH_PEPPER` (now required). Older unsalted hashes still verify.
- **React codegen** emits routes/layouts/registry from `axl-ui/1` (`experiment` → `targets/react/`).
- **Vite host** `hosts/portal-web` consumes codegen and proxies to `axl-compiler serve` (same-origin `sid` cookies).
- **Production persistence**: `VenditeApi` + auth/session use SQLite (`./build/portal-auth.db`, `./build/vendite.db`); demo `*DemoUnit` flows keep memory bindings.
- **Gate 8 secret refs** (`secret("ENV")`) used by portal auth/vendite demo skills.
- **Password reset** sends token via `EmailSender` (`MemoriaEmail`); API returns only `messaggio`.
- Nested `List<>` form rows still use flat workaround forms.
- OAuth demo provider: `examples/apps/oauth-boundary.axl` exercises `rust::axl::auth::oauth` (`authorize_url` / `exchange`). Portal `/auth/oauth/start` and `/auth/oauth/callback` use `redirect` API routes.
- Gate 4 UI **filter** primitive: `filter field = query.name` on list pages renders a GET filter bar (see `/clienti?stato=attivo`).
- Gate 4 UI **pagination** primitive: `pagination limit|offset = query.name default N` on list pages; renderer emits prev/next when `*Page.total > limit`.
- Gate 4 UI **drawer** primitive: `drawer /path/{id} In -> Out = Flow from path.id on /list` renders a side-panel overlay (`drawer-boundary.axl`).
- Gate 4 UI **modal** primitive: `modal /path/{id}/confirm In -> Out = Flow from path.id on /list` renders a centered dialog overlay (`modal-boundary.axl`).
- Gate 4 responsive shell: desktop sidebar + mobile `bottom-nav` from declared page routes (`bottom-nav-boundary.axl`; `shell.mobile` in `axl-ui/1`).
- Gate 4 **KPI** + **kit slots**: `kpi field "Label" ["Hint"]` and `slot kpi.card = DefaultKpiCard` (`kpi-registry-boundary.axl`).
- Gate 4 **chart**: `chart field "Title"` over `List<label,value>` points (`chart-boundary.axl`).
- Gate 4 **form validation UX**: failed `require` on form POST returns HTML 422 with alert + field errors and repopulated values (`form-validation-boundary.axl`).
- Gate 4 **portal usability**: `bootstrap Flow` on serve; form `title` / `submit_label` / `nav hidden` / `omit field`; session pages redirect to `/login`; nested `List<>` columns render as tables; portal auto-seeds via `bootstrap BootstrapPortalProd`.
- Portal CRM: `drawer /clienti/{id}` on list `/clienti` for gestionale detail overlay.
- Package registry/lockfile remain open Gate 8 items.

## Local run

```sh
git checkout main && git pull origin main
cargo build -p axl-compiler
./scripts/demo-portal.sh          # http://127.0.0.1:8080
```

Windows (PowerShell):

```powershell
cargo run -p axl-compiler -- serve examples/apps/portal.axl 127.0.0.1:8080
```

Optional React host (terminal 2):

```sh
cd hosts/portal-web && npm install
AXL_PROXY_TARGET=http://127.0.0.1:8080 npm run dev   # http://127.0.0.1:5173
```

## Verify

```sh
./scripts/verify-portal.sh
./scripts/demo-portal.sh
```

Demo login: `admin@example.com` / `admin123` → `/home` → `/clienti` (requires session).

Demo without login: `/clienti/demo` (seeded data for automated gates).
