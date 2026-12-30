import { expect, type Page, test } from "@playwright/test";
import { pages } from "../src/routes";

// The same journey runs on the HTML served by AXL and on the component host.
const kit = (process.env.APP_URL ?? "").endsWith(":5173");
const api = kit ? "/_axl" : "";

async function login(page: Page, name: string) {
  await page.goto("/login");
  await page.fill('input[name="login"]', `${name}@example.com`);
  await page.fill('input[name="password"]', "password");
  await page.click('button[type="submit"]');
  await page.waitForURL("**/home");
}

test("ogni pagina privata porta al login", async ({ page }) => {
  expect(pages.length).toBeGreaterThan(1);
  for (const path of pages) {
    await page.goto(path);
    await expect(page.locator('input[name="login"]'), path).toBeVisible();
  }
});

test("login, ordine, pagamento, email, SMS, allegato", async ({ page, browser }) => {
  const problems: string[] = [];
  page.on("pageerror", (error) => problems.push(error.message));
  await login(page, "demo");
  await expect(page.getByText("demo@example.com").first()).toBeVisible();

  // Input sbagliato: messaggio chiaro, nessun ordine creato.
  const description = `Sedia ${Date.now()}`;
  await page.goto("/ordini/new");
  const fill = async (cents: string) => {
    await page.fill('[name="descrizione"]', description);
    await page.fill('[name="centesimi"]', cents);
    await page.fill('[name="email_cliente"]', "cliente@example.com");
    await page.fill('[name="telefono"]', "+15005550001");
    await page.getByRole("button", { name: "Crea ordine" }).click();
  };
  await fill("1");
  await expect(page.getByRole("alert").first()).toContainText(/importo.minimo/);
  await fill("4990");
  await page.waitForURL(/\/ordini\/[0-9a-f-]{36}$/);
  const order = new URL(page.url()).pathname;
  await expect(page.getByText("da_pagare").first()).toBeVisible();
  await expect(page.locator('input[name="sessione"]')).toHaveCount(0);

  await page.getByRole("button", { name: "email" }).click();
  await expect
    .poll(async () => {
      const inbox = await page.request.get("http://127.0.0.1:8025/api/v1/messages");
      return JSON.stringify(await inbox.json());
    })
    .toContain(description);
  const sms = await page.request.post(`${api}${order}/sms`);
  expect((await sms.json()).ok.stato).toBeTruthy();

  // Il file passa solo se tipo e dimensione sono quelli autorizzati.
  const file = "finto pdf";
  const signed = await page.request.post(`${api}${order}/allegato`, {
    data: { tipo: "application/pdf", dimensione: file.length },
  });
  const { url } = (await signed.json()).ok;
  const put = (type: string, data: string) =>
    page.request.put(url, { headers: { "content-type": type }, data });
  expect((await put("text/html", file)).status()).toBe(403);
  expect((await put("application/pdf", `${file}!`)).status()).toBe(403);
  expect((await put("application/pdf", file)).status()).toBe(200);
  expect(await (await page.request.get(`${api}${order}/allegato`)).text()).toBe(file);

  // Un altro utente autenticato non vede ne' usa l'ordine.
  const stranger = await browser.newContext();
  const other = await stranger.newPage();
  await login(other, "altro");
  await other.goto(order);
  await expect(other.getByText(/record.not.found/).first()).toBeVisible();
  await expect(other.getByText(description)).toHaveCount(0);
  for (const action of ["paga", "email", "sms"]) {
    const denied = await other.request.post(`${api}${order}/${action}`);
    expect(await denied.json(), action).toEqual({ error: "record_not_found" });
  }
  await stranger.close();

  // Il pagamento apre la pagina di Stripe, mai una nostra.
  await page.goto(order);
  await page.route("https://checkout.stripe.com/**", (route) =>
    route.fulfill({ body: "pagina Stripe" }),
  );
  await page.getByRole("button", { name: "paga" }).click();
  await page.waitForURL("https://checkout.stripe.com/**");
  expect(problems).toEqual([]);
});

test("un ritorno di login inventato non apre una sessione", async ({ page }) => {
  const forged = await page.request.get(
    "/login/ritorno?code=x&state=11111111-1111-4111-8111-111111111111",
    { maxRedirects: 0 },
  );
  expect(await forged.json()).toEqual({ error: "login_non_valido" });
  expect(forged.headers()["set-cookie"]).toBeUndefined();
});
