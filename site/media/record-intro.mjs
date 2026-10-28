// The docs' intro video (roadmap H1): a saved answer from DeepSeek V4 Flash
// to "Tell me about the planets in our solar system." streaming into a page
// through the real web SDK in Chrome, at the pace the model wrote it (its
// run's meta.jsonl), then a reader answering the quiz, flipping a flashcard
// and using the form, with real clicks and a drawn cursor (headless Chrome
// has none). The photos the answer asked for are NASA's, public domain, from
// Wikimedia Commons, put in by hand and credited under each
// (site/media/intro-answer.md; site/media/SOURCES.md says which and why);
// every photo is decoded before the stream starts, so none arrives late.
// Nothing else is edited.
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
const RUN = "bench/raw/v010-everyday-photokey";
const ID = "ours__ev3-planets__r2";
const ASK = "Tell me about the planets in our solar system.";
const text = readFileSync(join(import.meta.dirname, "intro-answer.md"), "utf8");
const meta = readFileSync(join(repo, RUN, "meta.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l)).find((m) => m.id === ID);
// The whole answer arrives in the time the model took: the API sends each photo's line once it's filled, so
// the addresses and credits don't add time.
const CHUNK = 24;
const every = Math.round(meta.ms / Math.ceil(text.length / CHUNK));
const photos = [...text.matchAll(/!\[[^\]]*\]\((https:\/\/[^\s)]+)/g)].map((m) => m[1]);
const hosts = [...new Set(photos.map((u) => new URL(u).host))];

const page = `<!doctype html><html lang="en" data-theme="dark"><head><meta charset="utf-8">
<link rel="stylesheet" href="/ui/morphscreenui.css"><link rel="stylesheet" href="/sdk/morphscreen.css">
<style>
html, body { margin: 0; background: #050506; }
body { font-family: var(--msui-font-sans); }
.wrap { zoom: 1.5; max-width: 760px; margin: 0 auto; padding: 32px 24px 120px; display: flex; flex-direction: column; gap: 20px; }
.ask { align-self: flex-end; margin: 0; padding: 12px 18px; border-radius: 18px 18px 6px 18px; background: #161619; color: #f4f4f6; font-size: 16px; }
.cursor { position: fixed; left: 0; top: 0; width: 22px; height: 22px; margin: -11px 0 0 -11px; border-radius: 50%; background: rgba(244, 244, 246, 0.9); box-shadow: 0 0 0 2px rgba(5, 5, 6, 0.6); pointer-events: none; opacity: 0; z-index: 10; }
</style></head><body><div class="wrap"><p class="ask">${ASK}</p><div id="answer"></div></div><div class="cursor"></div>
<script type="module">
import { createAnswer, loadCore } from "/sdk/index.js";
const core = await loadCore("/sdk/morphscreen.wasm");
const answer = createAnswer(document.getElementById("answer"), { core, imageHosts: ${JSON.stringify(hosts)} });
window.decodePhotos = (urls) => Promise.all(urls.map((u) => { const i = new Image(); i.src = u; return i.decode(); }));
window.go = async (text, size, every) => {
  for (let i = 0; i < text.length; i += size) {
    answer.push(text.slice(i, i + size));
    window.scrollTo({ top: document.body.scrollHeight - innerHeight + 60, behavior: "smooth" });
    await new Promise((r) => setTimeout(r, every));
  }
  answer.end();
};
const cursor = document.querySelector(".cursor");
let at = [innerWidth * 0.7, innerHeight * 0.75];
window.glide = (x, y, ms = 450) => {
  cursor.style.opacity = "1";
  const a = cursor.animate([{ transform: \`translate(\${at[0]}px, \${at[1]}px)\` }, { transform: \`translate(\${x}px, \${y}px)\` }], { duration: ms, easing: "cubic-bezier(.45, 0, .2, 1)", fill: "forwards" });
  at = [x, y];
  return a.finished;
};
// The page's own scroll, a frame at a time: a long smooth scroll left to the browser can show a frame with
// some layers at the new position and some at the old.
window.bring = (el, ms = 800) => new Promise((resolve) => {
  const r = el.getBoundingClientRect();
  const from = scrollY;
  const to = Math.max(0, Math.min(from + r.top + r.height / 2 - innerHeight / 2, document.documentElement.scrollHeight - innerHeight));
  const t0 = performance.now();
  const step = (t) => {
    const k = Math.min(1, (t - t0) / ms);
    scrollTo(0, from + (to - from) * (k < 0.5 ? 4 * k * k * k : 1 - Math.pow(-2 * k + 2, 3) / 2));
    if (k < 1) requestAnimationFrame(step);
    else requestAnimationFrame(() => requestAnimationFrame(resolve));
  };
  requestAnimationFrame(step);
});
window.press = () => cursor.animate([{ scale: 1 }, { scale: 0.8 }, { scale: 1 }], { duration: 220, easing: "ease-out" }).finished;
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

const wait = (ms) => new Promise((r) => setTimeout(r, ms));
const browser = await puppeteer.launch({ executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", headless: true });
const tab = await browser.newPage();
// Screencast frames come at CSS pixels, so the answer is zoomed: 760 px of layout fill a 1140 px video.
await tab.setViewport({ width: 1140, height: 780, deviceScaleFactor: 1 });
await tab.goto(`http://127.0.0.1:${server.address().port}/`, { waitUntil: "networkidle0" });
await tab.waitForFunction(() => window.ready);
await tab.evaluate(() => document.fonts.ready);
await tab.evaluate((urls) => window.decodePhotos(urls), photos);

// The reader's part: scroll the next thing into view, move to it, tap it.
async function tap(handle, settle = 900) {
  const box0 = await handle.boundingBox();
  if (box0.y < 60 || box0.y + box0.height > 720) await handle.evaluate((el) => window.bring(el));
  const box = await handle.boundingBox();
  await tab.evaluate((x, y) => window.glide(x, y), box.x + box.width / 2, box.y + box.height / 2);
  await Promise.all([tab.evaluate(() => window.press()), handle.click()]);
  await wait(settle);
}

const webm = join(out, "intro.webm");
const recorder = await tab.screencast({ path: webm });
await wait(600);
await tab.evaluate((t, s, e) => window.go(t, s, e), text, CHUNK, every);
await wait(900);
const questions = await tab.$$(".ms-quiz li.ms-question");
// The first question answered right, the second wrong: both states, each with its explanation.
for (const [k, q] of questions.slice(0, 2).entries()) {
  const value = await q.evaluate((el, right) => (right ? el.dataset.answer : [...el.querySelectorAll("input")].find((i) => i.value !== el.dataset.answer)?.value), k === 0);
  await tap(await q.$(`input[value="${value}"]`).then((i) => i.evaluateHandle((x) => x.closest("label"))), 1300);
}
const card = await tab.$(".ms-flashcards details.ms-card summary");
if (card) {
  await tap(card, 1100);
  const known = await tab.evaluateHandle(() => [...document.querySelectorAll(".ms-flashcards button")].find((b) => b.textContent.trim() === "Got it" && b.checkVisibility()));
  if (known.asElement()) await tap(known.asElement(), 700);
}
const more = await tab.$(".ms-stepper button[aria-label='More']");
if (more) {
  await tap(more, 250);
  await tap(more, 700);
}
await tab.evaluate(() => (document.querySelector(".cursor").style.opacity = "0"));
await wait(400);
await recorder.stop();

// The poster: the inner planets' photos, with the numbers above them.
await tab.evaluate(() => {
  const g = document.querySelector(".ms-gallery").getBoundingClientRect();
  window.scrollTo({ top: scrollY + g.bottom - innerHeight + 40 });
});
await wait(300);
await tab.screenshot({ path: join(out, "intro.jpg"), type: "jpeg", quality: 82 });
await browser.close();
server.close();

execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-i", webm, "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", "28", "-preset", "slow", "-r", "30", "-movflags", "+faststart", "-an", join(out, "intro.mp4")]);
rmSync(webm);
console.log(`site/static/docs/media/intro.mp4: ${(meta.ms / 1000).toFixed(1)} s of streaming at ${CHUNK} characters every ${every} ms, as ${meta.model} wrote it, ${photos.length} photos, then the quiz, a flashcard and the form`);
