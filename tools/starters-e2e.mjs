// The starter repos (github.com/morphscreen/starter-react, starter-nextjs),
// run end to end against msapi replaying a recorded answer: the starter's own
// server and page, Chrome typing a question, the answer drawn, no page error.
// Build msapi first (cargo build --release -p morphscreen-api), and npm
// install and build the starter.
//
//   node tools/starters-e2e.mjs ~/work/starters/starter-react vite [shot.png] [light|dark]
//   node tools/starters-e2e.mjs ~/work/starters/starter-nextjs next [shot.png] [light|dark]
import { spawn } from "node:child_process";
import { createServer } from "node:net";
import { createRequire } from "node:module";
import { join } from "node:path";
const require = createRequire(join(process.env.HOME, ".cache/morphscreen-web/package.json"));
const puppeteer = require("puppeteer-core");
const { launch } = await import(join(import.meta.dirname, "../sdk/web/browser.mjs"));
const repo = join(import.meta.dirname, "..");
const [dir, kind, shot, scheme = "light"] = process.argv.slice(2);
const port = () => new Promise((r) => { const s = createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const kids = [];
process.on("exit", () => kids.forEach((k) => k.kill("SIGKILL")));
const run = (cmd, args, env, cwd = dir) => { const k = spawn(cmd, args, { cwd, env: { ...process.env, ...env }, stdio: ["ignore", "pipe", "pipe"] }); let log = ""; k.stdout.on("data", (d) => (log += d)); k.stderr.on("data", (d) => (log += d)); k.log = () => log; kids.push(k); return k; };
const up = async (url, k) => { for (let i = 0; i < 300; i++) { if (await fetch(url).then(() => true, () => false)) return; await new Promise((r) => setTimeout(r, 100)); } throw new Error(`${url} never came up:\n${k.log()}`); };
const apiPort = await port();
const api = run(join(repo, "rust/target.nosync/release/msapi"), ["serve", "--addr", `127.0.0.1:${apiPort}`, "--replay-pace", "recorded", "--replay", join(repo, "bench/raw/deepseek-everyday-final")], {}, repo);
await up(`http://127.0.0.1:${apiPort}/v1/health`, api);
// MODEL for the starters, MORPHSCREEN_MODEL for an app npx morphscreen init set up (tools/init-e2e.mjs), whose page is PAGE_PATH.
const replay = "replay/deepseek-everyday-final/ev10-sales__r2";
const env = { MORPHSCREEN_API: `http://127.0.0.1:${apiPort}/v1`, MORPHSCREEN_KEY: "ms_live_starter_test", MODEL: replay, MORPHSCREEN_MODEL: replay };
const path = process.env.PAGE_PATH ?? "/";
let pageUrl;
if (kind === "vite") {
  const server = run("node", ["server.mjs"], { ...env, PORT: "3000" });
  await up("http://127.0.0.1:3000/", server);
  const pp = await port();
  const preview = run("npx", ["vite", "preview", "--port", String(pp), "--strictPort"], {});
  pageUrl = `http://localhost:${pp}/`;
  await up(pageUrl, preview);
} else if (kind === "next") {
  const pp = await port();
  const next = run("npx", ["next", "start", "-p", String(pp)], env);
  pageUrl = `http://localhost:${pp}${path}`;
  await up(pageUrl, next);
}
const browser = await launch(puppeteer);
const tab = await browser.newPage();
await tab.setViewport({ width: 1000, height: 820, deviceScaleFactor: 2 });
await tab.emulateMediaFeatures([{ name: "prefers-color-scheme", value: scheme }]);
const errors = [];
tab.on("pageerror", (e) => errors.push(e.message));
// A fresh app has no favicon of its own; nothing else may fail.
tab.on("response", (r) => r.status() >= 400 && !r.url().endsWith("/favicon.ico") && errors.push(`${r.status()} ${r.url()}`));
await tab.goto(pageUrl, { waitUntil: "networkidle0" });
await tab.waitForFunction(() => !document.querySelector("form button")?.disabled, { timeout: 15000 });
await tab.type("input", "Make me a sales dashboard for my shop for this year.");
await tab.click("form button");
try {
  await tab.waitForFunction(() => [...document.querySelectorAll(".ms-answer h1")].some((h) => h.textContent.includes("Sales Dashboard")), { timeout: 40000 });
  await tab.waitForFunction(() => !document.querySelector("form button")?.disabled, { timeout: 90000 });
  await new Promise((r) => setTimeout(r, 800));
  if (shot) await tab.screenshot({ path: shot });
  console.log(errors.length ? `drawn, with errors: ${errors.join(" | ")}` : "drawn, no errors");
} catch (e) {
  console.log(`not drawn: ${e.message.split("\n")[0]} ${errors.join(" | ")}`);
}
await browser.close();
process.exit(0);
