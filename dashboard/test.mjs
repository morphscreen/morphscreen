// The dashboard's pages and states in a browser (roadmap Z3), against a
// stand-in for the API with made-up numbers: sign-in, the overview (near the
// daily limit), keys, calls (some failed, then none at all), billing, the
// account, offline, and a key revoked then taken back with Undo. Each at 390
// and 1280 px must have nothing wider than the screen, axe 0, and every word
// white or grey. Screenshots land in dashboard/out/.
//   node ui/build.mjs && node dashboard/build.mjs && node dashboard/test.mjs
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

// ---- the stand-in API ---------------------------------------------------------

const day = (ago) => new Date(Date.now() - ago * 86400_000);
const iso = (d) => d.toISOString();
const days = Array.from({ length: 26 }, (_, i) => {
  const d = day(25 - i).toISOString().slice(0, 10);
  const calls = [22, 15, 0, 0, 39, 22, 15, 44, 90, 0, 86, 85, 34, 68, 42, 31, 26, 39, 124, 116, 117, 118, 41, 58, 103, 84][i];
  return { day: d, calls, renders: calls * 3, included: Math.min(calls, i % 3 === 0 ? calls : 4) };
});
// sub: no subscription, or "ending" (Build cancelled to end with its period), "monthly" or "yearly" (Build paid that way).
// mail: "open", or "paused" when the day's mail is used (sign-in by mail comes back at midnight UTC).
// hang: the account check never answers (the curtain's 12 s limit).
const state = { calls: true, revoked: new Set(), restored: [], confirmed: null, changed: null, sub: null, mail: "open", hang: false };
const midnight = () => new Date(new Date().setUTCHours(24, 0, 0, 0)).toISOString().replace(".000", "");
const account = () => ({
  email: "you@example.com",
  plan: "free",
  yearly: false,
  created_at: "2026-10-01 09:00:00+00",
  github: true,
  limits: { monthly: 3000, daily: 100, renders: 30000, included: 100, extra: false, per_minute: 60, streams: 5 },
  usage: { month_calls: 1847, plan_calls: 1847, plan_since: null, today_calls: 84, month_renders: 5541, month_included: 64 },
  days,
  projects: [
    {
      name: "checkout-assistant",
      debug_logs: true,
      keys: [
        { prefix: "ms_live_3f9a", created_at: iso(day(20)), last_used: iso(new Date(Date.now() - 120_000)) },
        { prefix: "ms_live_b210", created_at: iso(day(2)), last_used: null },
      ].filter((k) => !state.revoked.has(k.prefix)),
    },
  ],
});
const call = (id, ago, outcome, extra = {}) => ({ id, at: iso(new Date(Date.now() - ago * 3600_000)), project: "checkout-assistant", endpoint: "chat", model: "deepseek/deepseek-v4.1-flash", answered_by: null, outcome, counted: true, ms: 1840, first_ms: 310, valid: true, repaired: false, model_valid: true, model_errors: [], repair_rounds: null, ours: true, ...extra });
const calls = [
  call(1, 1, "done"),
  call(2, 2, "done", { repaired: true, model_valid: false, model_errors: [{ component: "Table", class: "unknown-prop" }, { component: "Table", class: "unknown-prop" }], repair_rounds: 1 }),
  call(3, 5, "failed", { counted: false, model: "anthropic/claude-sonnet-5.5", ms: 3100, first_ms: null, valid: null, ours: false }),
  call(4, 30, "cut", { ms: 9200 }),
  call(5, 50, "no_credit", { counted: false, valid: null, ms: 120, first_ms: null, ours: false }),
];
const billing = () => ({
  plan: state.sub ? "build" : "free",
  yearly: state.sub === "yearly",
  given: false,
  subscription: state.sub
    ? { id: "sub_test", plan: "build", yearly: state.sub === "yearly", currency: "USD", status: "active", current_end: "2026-11-27T00:00:00Z", ends_at: state.sub === "ending" ? "2026-11-27T00:00:00Z" : null, next: null }
    : null,
  prices: [
    { plan: "build", calls: 25000, USD: { month: 4900, year: 47000, extra: 0.002 }, INR: { month: 499900, year: 4799000, extra: 0.2 } },
    { plan: "scale", calls: 500000, USD: { month: 49900, year: 479000, extra: 0.001 }, INR: { month: 4999900, year: 47999000, extra: 0.1 } },
  ],
  tax_included: true,
  portal: !!state.sub,
  test_mode: true,
});
function answer(method, path, body) {
  const p = path.replace(/^\/v1\//, "");
  if (p === "account") return [200, account()];
  if (p.startsWith("account/calls")) return [200, { calls: !state.calls ? [] : p.includes("failed=true") ? calls.filter((c) => !["done", "cut"].includes(c.outcome) || c.valid === false) : calls }];
  if (p === "billing") return [200, billing()];
  if (p === "account/keys/revoke") return state.revoked.add(body.prefix), [200, { revoked: 1, stops_at: iso(new Date(Date.now() + 8000)) }];
  if (p === "account/keys/restore") return state.revoked.delete(body.prefix), state.restored.push(body.prefix), [200, { restored: 1 }];
  if (p === "account/debug") return [200, { project: body.project, debug_logs: body.on }];
  if (p === "billing/subscribe") return (state.subscribed = body), [200, { url: "https://test.checkout.dodopayments.com/session/cks_teststandin0123456789" }];
  if (p === "billing/confirm") return (state.confirmed = body), [200, { status: "active", plan: "build" }];
  if (p === "billing/change") return (state.changed = body), [200, { at: "now", plan: body.plan, yearly: body.yearly, starts_at: null }];
  if (p === "signout") return [200, { signed_out: true }];
  if (p === "signup/status") return [200, state.mail === "open" ? { email: "open" } : { email: "paused", until: midnight() }];
  return [404, { error: { type: "not_found", message: "no such route in the stand-in" } }];
}

const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2" };
const server = createServer(async (req, res) => {
  const url = new URL(req.url, "http://x");
  if (url.pathname.startsWith("/v1/")) {
    let raw = "";
    for await (const chunk of req) raw += chunk;
    if (state.hang && url.pathname === "/v1/account") return;
    const [status, body] = answer(req.method, url.pathname + url.search, raw ? JSON.parse(raw) : {});
    return res.writeHead(status, { "content-type": "application/json" }).end(JSON.stringify(body));
  }
  const file = join(dist, url.pathname);
  const path = existsSync(file) && extname(file) ? file : join(dist, "index.html");
  res.writeHead(200, { "content-type": types[extname(path)] ?? "application/octet-stream" }).end(readFileSync(path));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}`;

// Dodo's overlay frame, as far as the page sees it: the messages its SDK listens for.
const dodoFrame = `<!doctype html><title>Checkout</title><script>
const send = (event_type, data) => parent.postMessage({ event_type, data }, "*");
send("checkout.opened", {});
setTimeout(() => {
  send("checkout.status", { message: { status: "succeeded" } });
  send("checkout.redirect_requested", { message: { redirect_to: "${'${base}'}/billing?subscription_id=sub_test&status=active" } });
}, 150);
</script>`;
// ---- the checks ---------------------------------------------------------------

const browser = await launch(puppeteer);
const problems = [];
const allowed = ["rgb(244, 244, 246)", "rgb(185, 185, 193)", "rgb(134, 134, 143)", "rgb(5, 5, 6)"];
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

async function look(page, name, width) {
  await page.evaluate(() => document.fonts.ready.then(() => true));
  await wait(500);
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
  // Anything a card or row holds stays inside it.
  const spill = await page.evaluate(() => {
    const bad = [];
    for (const box of document.querySelectorAll(".msui-panel, .ms-row, .hos-toast, .ms-nav")) {
      const b = box.getBoundingClientRect();
      for (const el of box.querySelectorAll("*")) {
        const r = el.getBoundingClientRect();
        if (!r.width || !el.checkVisibility() || getComputedStyle(el).position === "fixed") continue;
        if (el.closest(".ms-table-panel, .ms-code, .ms-chart")) continue;
        if (r.right > b.right + 1 || r.left < b.left - 1) bad.push(`${el.tagName.toLowerCase()}.${[...el.classList].join(".")} sticks out of ${box.className.split(" ")[0]}`);
      }
    }
    return [...new Set(bad)].slice(0, 5);
  });
  for (const s of spill) problems.push(`${where}: ${s}`);
  await page.addScriptTag({ content: axeSource });
  const axe = await page.evaluate(async () => (await window.axe.run(document)).violations.map((v) => `${v.id} (${v.nodes.length}): ${v.nodes[0].target}`));
  for (const v of axe) problems.push(`${where}: axe ${v}`);
  await page.screenshot({ path: join(out, `${name}-${width}.png`), fullPage: true });
}

// The curtain (src/curtain.ts) stands over a page for its intro: every visit
// here waits for it to go before touching anything, as a person would.
function afterCurtain(page) {
  const goto = page.goto.bind(page);
  page.goto = async (url, opts) => {
    const res = await goto(url, opts);
    if (url !== "about:blank") await page.waitForFunction(() => !document.getElementById("ms-curtain"), { timeout: 15000 });
    return res;
  };
  return page;
}

// The curtain itself: there on the first frame with its label, never lifted
// part way through its intro, gone soon after the first screen is drawn, at
// once with reduced motion, and by 12 s whatever the app does.
{
  const page = await browser.newPage();
  await page.setViewport({ width: 1280, height: 900 });
  await page.setRequestInterception(true);
  page.on("request", (r) => (r.url().startsWith(base) ? r.continue() : r.abort()));
  await page.goto(`${base}/signin`, { waitUntil: "domcontentloaded" });
  const first = await page.evaluate(() => ({ there: !!document.getElementById("ms-curtain"), label: document.querySelector("#ms-curtain[role=status]")?.textContent.includes("Loading MorphScreen") }));
  if (!first.there || !first.label) problems.push(`curtain: not on the first frame with its label (${JSON.stringify(first)})`);
  await page.waitForFunction(() => performance.now() > 800);
  if (!(await page.evaluate(() => !!document.getElementById("ms-curtain")))) problems.push("curtain: lifted before its intro played (800 ms)");
  const gone = await page.waitForFunction(() => !document.getElementById("ms-curtain") && performance.now(), { timeout: 5000 }).then((h) => h.jsonValue()).catch(() => null);
  if (gone === null || gone > 3000) problems.push(`curtain: not gone after the sign-in page drew (${gone} ms)`);
  // (Firefox's driver can't switch reduced motion: Chrome checks it.)
  if (browserName === "chrome") {
    await page.emulateMediaFeatures([{ name: "prefers-reduced-motion", value: "reduce" }]);
    await page.goto(`${base}/signin`, { waitUntil: "domcontentloaded" });
    const still = await page.waitForFunction(() => !document.getElementById("ms-curtain") && performance.now(), { timeout: 5000 }).then((h) => h.jsonValue()).catch(() => null);
    if (still === null || still > 1200) problems.push(`curtain: kept its intro's time with reduced motion (${still} ms)`);
    await page.emulateMediaFeatures([{ name: "prefers-reduced-motion", value: "no-preference" }]);
  }
  state.hang = true;
  await page.goto(`${base}/`, { waitUntil: "domcontentloaded" });
  const capped = await page.waitForFunction(() => !document.getElementById("ms-curtain") && performance.now(), { timeout: 16000 }).then((h) => h.jsonValue()).catch(() => null);
  if (capped === null || capped < 11500 || capped > 13500) problems.push(`curtain: not lifted at 12 s while the account never answered (${capped} ms)`);
  state.hang = false;
  await page.close();
}

for (const width of [390, 1280]) {
  const page = afterCurtain(await browser.newPage());
  await page.setViewport({ width, height: 900 });
  await page.setRequestInterception(true);
  // Nothing leaves this machine: Turnstile and FingerprintJS's script are turned away, and
  // Dodo's checkout frame is a stand-in on Dodo's own host that pays at once and
  // tells the page as Dodo's does, by message, asking to go to our return URL.
  if (process.env.DEBUG) page.on("console", (m) => console.log("console:", m.text())), page.on("pageerror", (e) => console.log("pageerror:", e.message));
  page.on("request", (r) => {
    if (process.env.DEBUG && !r.url().startsWith(base)) console.log("request:", r.url());
    if (r.url().startsWith(base)) return r.continue();
    if (r.url().startsWith("https://test.checkout.dodopayments.com/overlay/session/cks_teststandin0123456789"))
      return r.respond({ contentType: "text/html", body: dodoFrame });
    r.abort();
  });
  state.calls = true;

  await page.goto(`${base}/signin`, { waitUntil: "networkidle0" });
  await look(page, "signin", width);
  if (!(await page.$("input[type=email]"))) problems.push(`signin at ${width} px: no email field while mail is open`);
  // A press before the box is ticked says so, rather than a greyed-out button saying nothing.
  if (await page.$eval("::-p-text(Continue with GitHub)", (b) => b.closest("button").disabled)) problems.push(`signin at ${width} px: GitHub's button is greyed out before the box is ticked`);
  await page.click("::-p-text(Continue with GitHub)");
  const hint = await page.evaluate(() => ({ invalid: !!document.querySelector(".hos-checkbox[data-invalid]"), text: document.querySelector(".hos-checkbox__description")?.textContent ?? "" }));
  if (!hint.invalid || !/^Tick this to go on/.test(hint.text)) problems.push(`signin at ${width} px: pressing GitHub before the box is ticked doesn't point at the box (${hint.text})`);

  // The day's mail used: the address form gives way to when it's back, and GitHub stays.
  state.mail = "paused";
  await page.goto(`${base}/signin`, { waitUntil: "networkidle0" });
  await look(page, "signin-paused", width);
  const notice = await page.$eval("main", (m) => m.innerText);
  if (await page.$("input[type=email]")) problems.push(`signin paused at ${width} px: the email field is still there`);
  if (!/Email sign-in is currently unavailable/.test(notice) || !/It will be back (today|tomorrow) at /.test(notice)) problems.push(`signin paused at ${width} px: no notice of when it's back (${notice.replace(/\s+/g, " ").slice(0, 200)})`);
  if (!(await page.$("::-p-text(Continue with GitHub)"))) problems.push(`signin paused at ${width} px: GitHub went too`);
  state.mail = "open";

  await page.goto(`${base}/`, { waitUntil: "networkidle0" });
  await look(page, "overview", width);
  for (const tab of ["keys", "calls", "billing", "account"]) {
    await page.goto(`${base}/#${tab}`, { waitUntil: "networkidle0" });
    await look(page, tab, width);
  }

  // A revoke, then Undo: the stand-in sees the restore, and the key is back.
  await page.goto(`${base}/#keys`, { waitUntil: "networkidle0" });
  state.restored = [];
  const [revoke] = await page.$$("::-p-text(Revoke)");
  await revoke.click();
  await wait(600);
  await look(page, "revoke-undo", width);
  const undo = await page.$("::-p-text(Undo)");
  if (!undo) problems.push(`revoke at ${width} px: no Undo in the toast`);
  else {
    await undo.click();
    await wait(600);
    if (state.restored[0] !== "ms_live_3f9a") problems.push(`revoke at ${width} px: Undo didn't restore the key (${state.restored})`);
    const back = await page.evaluate(() => document.body.innerText.includes("ms_live_3f9a..."));
    if (!back) problems.push(`revoke at ${width} px: the key isn't listed again after Undo`);
  }

  // Prices in dollars by default, rupees a click away, and back.
  const text = () => page.evaluate(() => document.body.innerText);
  await page.goto(`${base}/#billing`, { waitUntil: "networkidle0" });
  await page.waitForFunction(() => document.body.innerText.includes("Choose Build"), { timeout: 5000 });
  if (!(await text()).includes("$49")) problems.push(`billing at ${width} px: not in dollars by default`);
  await (await page.waitForSelector("::-p-text(Indian rupees)")).click();
  await wait(200);
  if (!(await text()).includes("₹4,999")) problems.push(`billing at ${width} px: rupees don't show ₹4,999`);
  await look(page, "billing-rupees", width);
  await (await page.waitForSelector("::-p-text(US dollars)")).click();
  await (await page.waitForSelector("::-p-text(Yearly, 20% off)")).click();
  await wait(200);
  if (!(await text()).includes("$470")) problems.push(`billing at ${width} px: yearly doesn't show $470`);
  await look(page, "billing-yearly", width);
  await (await page.waitForSelector("::-p-text(Monthly)")).click();

  // Paying for Build: Dodo's checkout over the page, then the server asked where the plan stands.
  state.confirmed = null;
  const build = await page.waitForSelector("::-p-text(Choose Build)", { timeout: 5000 });
  await build.click();
  await page.waitForFunction(() => document.body.innerText.includes("You're on Build"), { timeout: 5000 }).catch(() => problems.push(`checkout at ${width} px: no word that the plan started`));
  if (JSON.stringify(state.subscribed) !== JSON.stringify({ plan: "build", yearly: false, currency: "USD" })) problems.push(`checkout at ${width} px: subscribed with ${JSON.stringify(state.subscribed)}`);
  if (JSON.stringify(state.confirmed) !== "{}") problems.push(`checkout at ${width} px: confirm got ${JSON.stringify(state.confirmed)}`);
  if (await page.$("iframe")) problems.push(`checkout at ${width} px: Dodo's frame is still on the page`);
  if (!page.url().startsWith(base)) problems.push(`checkout at ${width} px: left the dashboard for ${page.url()}`);
  await page.screenshot({ path: join(out, `checkout-${width}.png`) });

  // Paying monthly: invoices, an upgrade asked about first, then made.
  state.sub = "monthly";
  state.changed = null;
  await page.goto("about:blank");
  await page.goto(`${base}/#billing`, { waitUntil: "networkidle0" });
  if (!(await text()).includes("Invoices and card")) problems.push(`paying at ${width} px: no way to the invoices`);
  await (await page.waitForSelector("::-p-text(Upgrade to Scale)")).click();
  await wait(700);
  await look(page, "billing-upgrade", width);
  const sure = await page.$$("::-p-text(Upgrade to Scale)");
  await sure[sure.length - 1].click();
  await wait(500);
  if (JSON.stringify(state.changed) !== JSON.stringify({ plan: "scale", yearly: false })) problems.push(`upgrade at ${width} px: changed with ${JSON.stringify(state.changed)}`);

  // Paying yearly: monthly isn't offered.
  state.sub = "yearly";
  await page.goto("about:blank");
  await page.goto(`${base}/#billing`, { waitUntil: "networkidle0" });
  if (!(await page.evaluate(() => [...document.querySelectorAll('[role="radio"]')].some((t) => t.textContent === "Monthly" && t.hasAttribute("disabled"))))) problems.push(`yearly at ${width} px: monthly is still offered`);
  await look(page, "billing-yearly-plan", width);

  // A plan cancelled to end with its period: when it ends, and a way to keep it.
  state.sub = "ending";
  await page.goto("about:blank");
  await page.goto(`${base}/#billing`, { waitUntil: "networkidle0" });
  await page.waitForSelector("::-p-text(Keep Build)", { timeout: 5000 }).catch(() => problems.push(`ending at ${width} px: no way to keep the plan`));
  if (!(await text()).includes("ends on 27 November 2026")) problems.push(`ending at ${width} px: doesn't say when the plan ends`);
  if ((await text()).includes("Cancel plan")) problems.push(`ending at ${width} px: still offers to cancel`);
  await look(page, "billing-ending", width);
  state.sub = null;

  // No calls yet: the first call to copy.
  state.calls = false;
  await page.goto(`${base}/#calls`, { waitUntil: "networkidle0" });
  await look(page, "calls-empty", width);
  if (!(await page.evaluate(() => document.body.innerText.includes("No calls yet")))) problems.push(`calls-empty at ${width} px: no empty state`);

  // Offline.
  await page.goto(`${base}/`, { waitUntil: "networkidle0" });
  await page.setOfflineMode(true);
  await page.evaluate(() => dispatchEvent(new Event("offline")));
  await wait(300);
  if (!(await page.evaluate(() => document.body.innerText.includes("You're offline")))) problems.push(`offline at ${width} px: no notice`);
  await page.screenshot({ path: join(out, `offline-${width}.png`) });
  await page.setOfflineMode(false);

  await page.close();
}

// Clarity on the sign-in page only, after a yes, and never in the dashboard (V5).
{
  const context = await browser.createBrowserContext();
  const page = afterCurtain(await context.newPage());
  const outside = [];
  await page.setRequestInterception(true);
  page.on("request", (r) => (r.url().startsWith(base) ? r.continue() : (outside.push(r.url()), r.abort())));
  const shown = () => page.evaluate(() => !!document.querySelector(".ms-consent"));
  await page.goto(`${base}/signin`, { waitUntil: "networkidle0" });
  if (!(await shown())) problems.push("signin: the recording question isn't asked on a first visit");
  await wait(2500);
  if (outside.some((u) => u.includes("clarity"))) problems.push("signin: Clarity was asked for before a yes");
  if (!(await page.$eval("form", (f) => f.dataset.clarityMask === "true"))) problems.push("signin: the email form isn't masked");
  await (await page.waitForSelector("::-p-text(Yes, record)")).click();
  await wait(4500);
  if (!outside.includes("https://www.clarity.ms/tag/z48i0099gs")) problems.push(`signin: Clarity didn't load after a yes (${outside.join(", ")})`);
  if (await shown()) problems.push("signin: the question stays after it's answered");
  // Into the dashboard: the page starts again, without Clarity.
  // (history's change is a navigation to Puppeteer too, so wait for the reload itself)
  await page.evaluate(() => (history.replaceState(null, "", "/"), dispatchEvent(new PopStateEvent("popstate")))).catch(() => {});
  await wait(2500);
  if (await page.evaluate(() => "clarity" in window)) problems.push("the dashboard kept Clarity after leaving the sign-in page");
  await context.close();
  // An answer given on morphscreen.com comes with its link and isn't asked again.
  const c2 = await browser.createBrowserContext();
  const p2 = afterCurtain(await c2.newPage());
  const out2 = [];
  await p2.setRequestInterception(true);
  p2.on("request", (r) => (r.url().startsWith(base) ? r.continue() : (out2.push(r.url()), r.abort())));
  await p2.goto(`${base}/signin?rec=no`, { waitUntil: "networkidle0" });
  await wait(2500);
  if (await p2.evaluate(() => !!document.querySelector(".ms-consent"))) problems.push("signin: asked again after a no on morphscreen.com");
  if (out2.some((u) => u.includes("clarity"))) problems.push("signin: Clarity loaded after a no on morphscreen.com");
  await c2.close();
}

await browser.close();
server.close();
if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`the dashboard passes in ${browserName} at 390 and 1280 px: 10 pages and states and the curtain, axe 0, nothing sticking out, every word white or grey, a revoke undone, a plan paid without leaving the page, Clarity on the sign-in page only after a yes`);
