// The docs' intro video (roadmap H1): a saved answer from DeepSeek V4 Flash
// streaming into a page through the real web SDK in Chrome, at the pace the
// model wrote it (its run's meta.jsonl), recorded as it happens. Nothing is
// edited; the page scrolls with the answer as a chat would.
//
//   node sdk/web/build.mjs && node site/media/record-intro.mjs
//   writes site/static/docs/media/intro.mp4 and intro.jpg

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { extname, join } from "node:path";

const repo = join(import.meta.dirname, "../..");
const require = createRequire(join(process.env.WEB_TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web"), "package.json"));
const puppeteer = require("puppeteer-core");
const out = join(repo, "site/static/docs/media");
const RUN = "bench/raw/deepseek-everyday-final";
const ID = "ours__ev10-sales__r2";
const text = readFileSync(join(repo, RUN, `${ID}.txt`), "utf8");
const meta = readFileSync(join(repo, RUN, "meta.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l)).find((m) => m.id === ID);
const CHUNK = 24;
const every = Math.round(meta.ms / Math.ceil(text.length / CHUNK));

const page = `<!doctype html><html lang="en" data-theme="dark"><head><meta charset="utf-8">
<link rel="stylesheet" href="/ui/morphscreenui.css"><link rel="stylesheet" href="/sdk/morphscreen.css">
<style>
html { zoom: 1.5; }
html, body { margin: 0; background: #050506; }
body { font-family: var(--msui-font-sans); }
.wrap { max-width: 760px; margin: 0 auto; padding: 32px 24px 80px; display: flex; flex-direction: column; gap: 20px; }
.ask { align-self: flex-end; padding: 12px 18px; border-radius: 18px 18px 6px 18px; background: #161619; color: #f4f4f6; font-size: 16px; }
</style></head><body><div class="wrap"><p class="ask">Make me a sales dashboard for my shop for this year.</p><div id="answer"></div></div>
<script type="module">
import { createAnswer, loadCore } from "/sdk/index.js";
const core = await loadCore("/sdk/morphscreen.wasm");
const answer = createAnswer(document.getElementById("answer"), { core });
window.go = async (text, size, every) => {
  for (let i = 0; i < text.length; i += size) {
    answer.push(text.slice(i, i + size));
    window.scrollTo({ top: document.body.scrollHeight - innerHeight + 40, behavior: "smooth" });
    await new Promise((r) => setTimeout(r, every));
  }
  answer.end();
};
window.ready = true;
</script></body></html>`;
const TYPES = { ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".woff2": "font/woff2" };
const server = createServer((req, res) => {
  const p = new URL(req.url, "http://x").pathname;
  if (p === "/") return res.writeHead(200, { "content-type": "text/html" }).end(page);
  const f = p.startsWith("/ui/") ? join(repo, "ui/dist", p.slice(4)) : join(repo, "sdk/web/dist", p.slice(5));
  if (!existsSync(f)) return res.writeHead(404).end();
  res.writeHead(200, { "content-type": TYPES[extname(f)] ?? "application/octet-stream" }).end(readFileSync(f));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));

const browser = await puppeteer.launch({ executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", headless: true });
const tab = await browser.newPage();
// Screencast frames come at CSS pixels, so the page is zoomed: 760 px of layout fill a 1140 px video.
await tab.setViewport({ width: 1140, height: 780, deviceScaleFactor: 1 });
await tab.goto(`http://127.0.0.1:${server.address().port}/`, { waitUntil: "networkidle0" });
await tab.waitForFunction(() => window.ready);
await tab.evaluate(() => document.fonts.ready);
const webm = join(out, "intro.webm");
const recorder = await tab.screencast({ path: webm });
await new Promise((r) => setTimeout(r, 700));
await tab.evaluate((t, s, e) => window.go(t, s, e), text, CHUNK, every);
await new Promise((r) => setTimeout(r, 2000));
await recorder.stop();
await browser.close();
server.close();

execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-i", webm, "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "27", "-preset", "slow", "-r", "30", "-movflags", "+faststart", "-an", join(out, "intro.mp4")]);
execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-sseof", "-1", "-i", join(out, "intro.mp4"), "-frames:v", "1", "-q:v", "4", join(out, "intro.jpg")]);
rmSync(webm);
console.log(`site/static/docs/media/intro.mp4: ${(meta.ms / 1000).toFixed(1)} s of streaming at ${CHUNK} characters every ${every} ms, as ${meta.model} wrote it`);
