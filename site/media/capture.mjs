// Recording the real web SDK for the site's videos (the docs' intro, the
// home page's hero): a saved answer streams into a page in Chrome at the pace
// the model wrote it, filmed with the screencast at 60 fps. The page follows
// the answer down with one eased scroll, moved every frame (a smooth scroll
// started again for every piece of text stutters), and a drawn cursor can
// tap things (headless Chrome has none). Every photo is decoded before the
// stream starts, so none arrives late.

import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { extname, join } from "node:path";

export const repo = join(import.meta.dirname, "../..");
const require = createRequire(join(process.env.WEB_TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web"), "package.json"));
const puppeteer = require("puppeteer-core");
export const wait = (ms) => new Promise((r) => setTimeout(r, ms));

/** The model's recorded time for an answer, from its run's meta.jsonl. */
export function recorded(run, id) {
  return readFileSync(join(repo, run, "meta.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l)).find((m) => m.id === id);
}

/**
 * Opens the page: `css` lays out `.wrap` (the asked question and the answer)
 * in a viewport of `width` x `height`. Returns the tab and a close().
 */
export async function open({ ask, css, width, height, hosts = [] }) {
  const page = `<!doctype html><html lang="en" data-theme="dark"><head><meta charset="utf-8">
<link rel="stylesheet" href="/ui/morphscreenui.css"><link rel="stylesheet" href="/sdk/morphscreen.css">
<style>
html, body { margin: 0; background: #050506; overflow: hidden; }
body { font-family: var(--msui-font-sans); }
.wrap { display: flex; flex-direction: column; gap: 20px; padding: 32px 24px 120px; }
.ask { align-self: flex-end; margin: 0; padding: 12px 18px; border-radius: 18px 18px 6px 18px; background: #161619; color: #f4f4f6; font-size: 16px; }
.cursor { position: fixed; left: 0; top: 0; width: 22px; height: 22px; margin: -11px 0 0 -11px; border-radius: 50%; background: rgba(244, 244, 246, 0.9); box-shadow: 0 0 0 2px rgba(5, 5, 6, 0.6); pointer-events: none; opacity: 0; z-index: 10; }
${css}
</style></head><body><div class="wrap"><p class="ask">${ask}</p><div id="answer"></div></div><div class="cursor"></div>
<script type="module">
import { createAnswer, loadCore } from "/sdk/index.js";
const core = await loadCore("/sdk/morphscreen.wasm");
const answer = createAnswer(document.getElementById("answer"), { core, imageHosts: ${JSON.stringify(hosts)} });
window.decodePhotos = (urls) => Promise.all(urls.map((u) => { const i = new Image(); i.src = u; return i.decode(); }));
// One eased follow, moved every frame: the page's bottom drifts toward the answer's end.
let following = false, y = 0;
const follow = () => {
  if (following) {
    const target = Math.max(0, document.documentElement.scrollHeight - innerHeight);
    y += (target - y) * 0.09;
    if (Math.abs(target - y) < 0.5) y = target;
    scrollTo(0, y);
  }
  requestAnimationFrame(follow);
};
requestAnimationFrame(follow);
window.go = async (text, size, every) => {
  following = true;
  y = scrollY;
  for (let i = 0; i < text.length; i += size) {
    answer.push(text.slice(i, i + size));
    await new Promise((r) => setTimeout(r, every));
  }
  answer.end();
};
window.settle = () => new Promise((r) => { const check = () => { const t = Math.max(0, document.documentElement.scrollHeight - innerHeight); if (Math.abs(t - y) < 1) { following = false; r(); } else setTimeout(check, 50); }; check(); });
// The page's own scroll, eased a frame at a time, to bring an element to the middle.
window.bring = (el, ms = 800) => new Promise((resolve) => {
  following = false;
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
const cursor = document.querySelector(".cursor");
let at = [innerWidth * 0.7, innerHeight * 0.75];
window.glide = (x, y, ms = 450) => {
  cursor.style.opacity = "1";
  const a = cursor.animate([{ transform: \`translate(\${at[0]}px, \${at[1]}px)\` }, { transform: \`translate(\${x}px, \${y}px)\` }], { duration: ms, easing: "cubic-bezier(.45, 0, .2, 1)", fill: "forwards" });
  at = [x, y];
  return a.finished;
};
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
  const browser = await puppeteer.launch({ executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", headless: true });
  const tab = await browser.newPage();
  await tab.setViewport({ width, height, deviceScaleFactor: 1 });
  await tab.goto(`http://127.0.0.1:${server.address().port}/`, { waitUntil: "networkidle0" });
  await tab.waitForFunction(() => window.ready);
  await tab.evaluate(() => document.fonts.ready);
  return { tab, close: async () => (await browser.close(), server.close()) };
}

/** Moves the cursor to `handle`, bringing it into view first if it's near an edge, and taps it; marks each step. */
export async function tap(tab, handle, settle = 900, mark = () => {}, name = "tap") {
  const box0 = await handle.boundingBox();
  const vh = tab.viewport().height;
  if (box0.y < 60 || box0.y + box0.height > vh - 60) {
    mark(`${name}:scroll`);
    await handle.evaluate((el) => window.bring(el));
    mark(`${name}:scrolled`);
  }
  const box = await handle.boundingBox();
  await tab.evaluate((x, y) => window.glide(x, y), box.x + box.width / 2, box.y + box.height / 2);
  mark(name, { x: Math.round(box.x + box.width / 2), y: Math.round(box.y + box.height / 2) });
  await Promise.all([tab.evaluate(() => window.press()), handle.click()]);
  await wait(settle);
  mark(`${name}:settled`);
}

/**
 * Films `act` at 60 fps and writes `out` (H.264, no sound), with optional
 * fades in and out (seconds). `act` gets mark(name, data), which notes when
 * something happened in the take, for the edit; film returns the take's
 * length and those marks.
 */
export async function film(tab, out, act, { crf = 26, fadeIn = 0, fadeOut = 0, width } = {}) {
  const webm = out.replace(/\.mp4$/, ".webm");
  const recorder = await tab.screencast({ path: webm, fps: 60, quality: 8 });
  const t0 = Date.now();
  const marks = [];
  await act((name, data = {}) => marks.push({ name, t: +((Date.now() - t0) / 1000).toFixed(3), ...data }));
  // The screencast's WebM carries no duration of its own: the take's length is the time it ran.
  const length = (Date.now() - t0) / 1000;
  await recorder.stop();
  const filters = [];
  if (width) filters.push(`scale=${width}:-2:flags=lanczos`);
  if (fadeIn) filters.push(`fade=t=in:st=0:d=${fadeIn}`);
  if (fadeOut) filters.push(`fade=t=out:st=${(length - fadeOut).toFixed(2)}:d=${fadeOut}`);
  execFileSync("ffmpeg", ["-y", "-loglevel", "error", "-i", webm, ...(filters.length ? ["-vf", filters.join(",")] : []), "-c:v", "libx264", "-pix_fmt", "yuv420p", "-crf", String(crf), "-preset", "slow", "-r", "60", "-movflags", "+faststart", "-an", out]);
  rmSync(webm);
  return { length, marks };
}
