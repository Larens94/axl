// Login and payment against services that lie, fail and hang. No Docker.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [binary, program] = process.argv.slice(2);
let payment = "unpaid";
let verified = true;
const seen = [];

const service = createServer(async (request, response) => {
  let body = "";
  for await (const chunk of request) body += chunk;
  const url = new URL(request.url, "http://service");
  const send = (status, value) => {
    response.writeHead(status, { "content-type": "application/json" });
    response.end(JSON.stringify(value));
  };
  seen.push({ path: url.pathname, headers: request.headers, body });
  if (url.pathname === "/token") return send(200, { access_token: `t-${new URLSearchParams(body).get("code")}` });
  if (url.pathname === "/userinfo") {
    const name = request.headers.authorization.replace("Bearer t-", "");
    return send(200, { sub: name, email: `${name}@example.com`, email_verified: verified });
  }
  if (payment === "down") return send(503, {});
  send(200, { id: "cs_1", url: "https://checkout.stripe.com/c/cs_1", payment_status: payment, customer: "hidden" });
});
await new Promise((ready) => service.listen(0, "127.0.0.1", ready));
const remote = `http://127.0.0.1:${service.address().port}`;
const port = service.address().port === 18097 ? 18098 : 18097;
const app = `http://127.0.0.1:${port}`;

// The database path in the program is relative: run in an empty directory.
const directory = mkdtempSync(join(tmpdir(), "axl-connectors-"));
const server = spawn(binary, ["serve", program, `127.0.0.1:${port}`], {
  cwd: directory,
  stdio: ["ignore", "ignore", "inherit"],
  env: {
    ...process.env,
    APP_URL: app,
    AXL_CONNECT_StripePagamenti: remote,
    STRIPE_SECRET_KEY: "sk_test_local",
    OIDC_ISSUER: remote,
    OIDC_CLIENT_ID: "app",
    OIDC_CLIENT_SECRET: "secret",
    OIDC_AUTHORIZE_PATH: "/auth",
    OIDC_TOKEN_PATH: "/token",
    OIDC_USERINFO_PATH: "/userinfo",
  },
});

const call = async (path, { cookie = "", body, method = body ? "POST" : "GET", headers = {} } = {}) => {
  const response = await fetch(app + path, {
    method,
    redirect: "manual",
    headers: { cookie, accept: "application/axl-ui+json", "content-type": "application/json", ...headers },
    body: body && JSON.stringify(body),
  });
  const text = await response.text();
  let value = text;
  try {
    value = JSON.parse(text);
  } catch {}
  return { status: response.status, headers: response.headers, body: value, text };
};

async function login(name, headers) {
  const start = await fetch(`${app}/login`, { redirect: "manual" });
  const state = new URL(start.headers.get("location")).searchParams.get("state");
  const path = `/login/ritorno?code=${name}&state=${state}`;
  const done = await call(path, { headers });
  const again = await call(path);
  assert.equal(again.body.error, "login_non_valido", "a login state works once");
  return done;
}

try {
  for (let attempt = 0; ; attempt++) {
    try {
      await fetch(`${app}/salute`);
      break;
    } catch (error) {
      if (attempt > 100) throw error;
      await new Promise((next) => setTimeout(next, 100));
    }
  }

  verified = false;
  const refused = await login("eva");
  assert.equal(refused.body.error, "email_non_verificata");
  assert.equal(refused.headers.get("set-cookie"), null);
  verified = true;

  const cookieOf = (done) => {
    const cookie = done.headers.get("set-cookie");
    assert.match(cookie, /HttpOnly/i);
    return cookie.split(";")[0];
  };
  const ada = cookieOf(await login("ada"));
  const https = await login("bob", { "x-forwarded-proto": "https" });
  assert.match(https.headers.get("set-cookie"), /; Secure/);
  const bob = cookieOf(https);

  const order = {
    descrizione: "Sedia",
    centesimi: 4990,
    email_cliente: "c@example.com",
    telefono: "+390000000",
  };
  const created = await call("/ordini", { cookie: ada, body: order });
  assert.match(created.body.redirect ?? "", /^\/ordini\/[0-9a-f-]{36}$/, created.text);
  const path = created.body.redirect;
  const id = path.split("/").pop();
  const status = async () => (await call(path, { cookie: ada })).body.data.ok.stato;
  const back = `/pagamenti/ritorno/${id}`;

  assert.equal(await status(), "da_pagare");
  await call(back, { cookie: ada });
  assert.equal(await status(), "da_pagare", "opening the return page is not a payment");
  payment = "down";
  const down = await call(back, { cookie: ada });
  assert.equal(down.body.data.error, "connector_http_503");
  assert.equal(await status(), "da_pagare", "a service failure is not a payment");
  payment = "paid";
  assert.equal((await call(back, { cookie: bob })).body.data.error, "record_not_found");
  assert.equal(await status(), "da_pagare");
  await call(back, { cookie: ada });
  assert.equal(await status(), "pagato");
  const twice = await call(`${path}/paga`, { cookie: ada, method: "POST" });
  assert.equal(twice.body.error, "ordine_gia_pagato");

  const charge = seen.find((request) => request.path === "/v1/checkout/sessions");
  assert.equal(charge.headers["idempotency-key"], id);
  assert.equal(charge.headers.authorization, "Bearer sk_test_local");
  assert.equal(new URLSearchParams(charge.body).get("line_items[0][price_data][unit_amount]"), "4990");
  for (const page of [path, "/ordini"]) {
    const { text } = await call(page, { cookie: ada });
    assert.ok(!/sk_test_local|hidden/.test(text), "secrets and undeclared data stay out");
  }
  console.log("connectors verified: login, ownership, idempotency, paid only when Stripe says so");
} finally {
  server.kill();
  service.close();
  service.closeAllConnections();
}
