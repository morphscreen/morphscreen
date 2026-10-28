// The admin's pages in a browser (roadmap Z3), against a stand-in for its API
// with made-up accounts: sign-in, the accounts list, one account, analytics
// and the audit log, each at 390 and 1280 px with nothing wider than the
// screen, axe 0 and every word white or grey. Screenshots land in admin/out/.
//   node ui/build.mjs && node admin/build.mjs && node admin/test.mjs
import { existsSync, mkdirSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { dirname, extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { browserName, launch } from "../sdk/web/browser.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const dist = join(here, "dist");
const out = join(here, "out");
mkdirSync(out, { recursive: true });
const require = createRequire(join(process.env.WEB_TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web"), "package.json"));
const puppeteer = require("puppeteer-core");
const axeSource = readFileSync(require.resolve("axe-core/axe.min.js"), "utf8");

const iso = (ago) => new Date(Date.now() - ago * 3600_000).toISOString();
const row = (id, email, plan, extra = {}) => ({ id, email, created_at: iso(id * 20), plan, yearly: false, suspended: false, verified: true, consent: "2026-10-26", shared_device: false, admin: false, bonus_calls: 0, country: "IN", source: { utm_source: "x.com" }, first_key: iso(id * 20 - 1), first_call: iso(id * 20 - 2), month_calls: 1847 - id * 100, ...extra });
const accounts = [row(1, "first@example.com", "build"), row(2, "second@example.org", "free", { shared_device: true }), row(3, "third@example.net", "free", { verified: false, first_key: null, first_call: null, month_calls: 0 }), row(4, "fourth@example.com", "free", { suspended: true, country: null })];
const holdings = {
  account: { plan_by: "billing", id: 1, email: "first@example.com", created_at: iso(20), plan: "build", yearly: false, suspended: false, verified_at: iso(19), consent: "2026-10-26", consented_at: iso(20), shared_device: false, admin: false, bonus_calls: 0, device_known: true, same_device_accounts: 1 },
  this_month: { calls: 1747, today: 84, renders: 5541, on_our_key: 1200 },
  subscription: { id: "sub_test", plan: "build", yearly: false, status: "active", current_end: iso(-24 * 30), currency: "USD", ends_at: null, next_plan: null },
  payments: [{ id: "pay_test1", amount: 4900, currency: "USD", refunded: 0, at: iso(48), subscription: "sub_test" }, { id: "pay_test0", amount: 4900, currency: "USD", refunded: 1000, at: iso(24 * 31), subscription: "sub_test" }],
  projects: [{ id: 1, name: "checkout-assistant", debug_logs: false, created_at: iso(20), keys: [{ prefix: "ms_live_3f9a", created_at: iso(19), last_used: iso(1), revoked_at: null }, { prefix: "ms_live_77c1", created_at: iso(18), last_used: null, revoked_at: iso(2) }] }],
  usage: Array.from({ length: 12 }, (_, i) => ({ day: new Date(Date.now() - (11 - i) * 86400_000).toISOString().slice(0, 10), calls: 40 + i * 9, renders: 100, included: 30 })),
  calls: [
    { at: iso(1), endpoint: "chat", model: "deepseek/deepseek-v4.1-flash", outcome: "done", counted: true, ms: 1840, first_ms: 310, valid: true, repaired: false, answered_by: null, ours: true, cost: 0.0004 },
    { at: iso(3), endpoint: "chat", model: "anthropic/claude-sonnet-5.5", outcome: "failed", counted: false, ms: 3100, first_ms: null, valid: null, repaired: null, answered_by: null, ours: false, cost: null },
  ],
  events: [{ at: iso(20), name: "signed_up", country: "IN", props: { with: "github" } }, { at: iso(19), name: "plan_started", country: "IN", props: { plan: "build" } }],
  notes: [{ at: iso(5), by: "admin@example.com", text: "Asked about yearly billing." }],
};
const analytics = {
  at: Date.now(),
  numbers: [
    { section: "Acquisition", title: "The funnel", definition: "Each week's sign-ups and how far they got.", columns: ["week", "source", "signed_up", "verified", "made_a_key", "called_in_week_1", "called_in_week_2", "paid"], rows: [["2026-10-19", "x.com", 40, 31, 22, 15, 9, 2], ["2026-10-26", "direct", 25, 20, 14, 8, 0, 1]] },
    { section: "Usage", title: "Calls a day", definition: "Calls that brought an answer back, by day (UTC).", columns: ["day", "calls"], rows: Array.from({ length: 20 }, (_, i) => [new Date(Date.now() - (19 - i) * 86400_000).toISOString().slice(0, 10), 100 + ((i * 37) % 90)]) },
    { section: "Revenue", title: "Monthly recurring revenue", definition: "What live plans bring in a month, in each currency.", columns: ["currency", "plans", "mrr"], rows: [["USD", 3, 147]] },
  ],
};
const audit = { audit: [{ at: iso(2), admin: "admin@example.com", action: "view_account", account: 1, detail: {} }, { at: iso(4), admin: "admin@example.com", action: "set_plan", account: 2, detail: { plan: "build" } }], total: 2, page: 1, per_page: 50 };
let signedIn = false;
function answer(method, path) {
  const p = path.replace(/^\/admin\/api\//, "");
  if (p === "me") return signedIn ? [200, { email: "admin@example.com" }] : [401, { error: { type: "unauthorized", message: "sign in first" } }];
  if (p.startsWith("accounts?")) return [200, { accounts, total: accounts.length, page: 1, per_page: 50 }];
  if (/^accounts\/\d+$/.test(p)) return [200, holdings];
  if (p === "analytics") return [200, analytics];
  if (p.startsWith("audit")) return [200, audit];
  return [404, { error: { type: "not_found", message: "no such route in the stand-in" } }];
}

const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2" };
const server = createServer((req, res) => {
  const url = new URL(req.url, "http://x");
  if (url.pathname.startsWith("/admin/api/")) {
    const [status, body] = answer(req.method, url.pathname + url.search);
    return res.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify(body));
  }
  const file = join(dist, url.pathname);
  const path = existsSync(file) && extname(file) ? file : join(dist, "index.html");
  res.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}`;

const browser = await launch(puppeteer);
const problems = [];
const allowed = ["rgb(244, 244, 246)", "rgb(185, 185, 193)", "rgb(134, 134, 143)", "rgb(5, 5, 6)"];
async function look(page, name, width) {
  await page.evaluate(() => document.fonts.ready.then(() => true));
  await new Promise((r) => setTimeout(r, 500));
  const where = `${name} at ${width} px`;
  const wide = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  if (wide > 0) {
    const what = await page.evaluate(() => [...document.querySelectorAll("body *")].filter((e) => e.getBoundingClientRect().right > innerWidth + 1 && e.checkVisibility()).slice(0, 3).map((e) => `${e.tagName.toLowerCase()}.${[...e.classList].join(".")}`));
    problems.push(`${where}: scrolls sideways by ${wide} px (${what.join(", ")})`);
  }
  const coloured = await page.evaluate((allowed) => {
    const bad = [];
    const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    for (let n = walk.nextNode(); n; n = walk.nextNode()) {
      if (!n.textContent.trim() || !n.parentElement.checkVisibility()) continue;
      const c = getComputedStyle(n.parentElement).color.replace(/rgba\((\d+), (\d+), (\d+), 1\)/, "rgb($1, $2, $3)");
      if (!allowed.includes(c)) bad.push(`"${n.textContent.trim().slice(0, 30)}" in ${c}`);
    }
    return bad;
  }, allowed);
  for (const c of coloured) problems.push(`${where}: coloured text ${c}`);
  await page.addScriptTag({ content: axeSource });
  const axe = await page.evaluate(async () => (await window.axe.run(document)).violations.map((v) => `${v.id} (${v.nodes.length}): ${v.nodes[0].target}`));
  for (const v of axe) problems.push(`${where}: axe ${v}`);
  await page.screenshot({ path: join(out, `${name}-${width}.png`), fullPage: true });
}

for (const width of [390, 1280]) {
  const page = await browser.newPage();
  await page.setViewport({ width, height: 900 });
  signedIn = false;
  await page.goto(`${base}/`, { waitUntil: "networkidle0" });
  await look(page, "signin", width);
  signedIn = true;
  for (const [name, hash] of [["accounts", "#/accounts"], ["account", "#/accounts/1"], ["analytics", "#/analytics"], ["audit", "#/audit"]]) {
    // (The account's Payments tab is checked below, after its page.)
    await page.goto("about:blank");
    await page.goto(`${base}/${hash}`, { waitUntil: "networkidle0" });
    await look(page, name, width);
    if (name === "account") {
      const tab = await page.waitForSelector("::-p-text(Payments)");
      await tab.click();
      await new Promise((r) => setTimeout(r, 300));
      if (!(await page.evaluate(() => document.body.innerText.includes("pay_test1") && document.body.innerText.includes("$49")))) problems.push(`payments at ${width} px: not listed`);
      await look(page, "account-payments", width);
      const refund = (await page.evaluateHandle(() => [...document.querySelectorAll("button")].find((b) => b.textContent.trim() === "Refund"))).asElement();
      if (!refund) problems.push(`payments at ${width} px: no Refund`);
      else {
        await refund.click();
        await new Promise((r) => setTimeout(r, 400));
        if (!(await page.evaluate(() => document.body.innerText.includes("End the plan too")))) problems.push(`refund at ${width} px: no choice to end the plan`);
        await look(page, "account-refund", width);
      }
    }
  }
  await page.close();
}
await browser.close();
server.close();
if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`the admin passes in ${browserName} at 390 and 1280 px: 5 pages, axe 0, every word white or grey`);
