// The status page (roadmap Z4) as ms-status.py writes it, with made-up checks
// and numbers, checked in a browser at 390 and 1280 px, up and down: nothing
// wider than the screen, axe 0, every word white or grey. Pages and
// screenshots land in ops/status/out/.
//   node ui/build.mjs && node ops/status/test.mjs
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { dirname, extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { browserName, launch } from "../../sdk/web/browser.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const out = join(here, "out");
const require = createRequire(join(process.env.WEB_TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web"), "package.json"));
const puppeteer = require("puppeteer-core");
const axeSource = readFileSync(require.resolve("axe-core/axe.min.js"), "utf8");

// ms-status.py's own page, from 40 days of checks (one failing hour 3 days ago) and two windows of numbers.
const render = (up, dir) =>
  execFileSync("python3", ["-I", "-c", `
import importlib.util, os, sys, time, json
spec = importlib.util.spec_from_file_location("s", ${JSON.stringify(join(here, "ms-status.py"))})
s = importlib.util.module_from_spec(spec); spec.loader.exec_module(s)
s.STATE = ${JSON.stringify(join(dir, "state"))}; s.WEB = ${JSON.stringify(dir)}
os.makedirs(s.STATE, exist_ok=True)
now = int(time.time())
with open(os.path.join(s.STATE, "checks.log"), "w") as f:
    for t in range(now - 40 * 86400, now - 60, 600):
        f.write(f"{t} {0 if now - 3 * 86400 < t < now - 3 * 86400 + 3600 else 1} 120\\n")
s.check = lambda: (${up ? "True" : "False"}, 118)
s.numbers = lambda a, b: {"answers": 1840, "failed": 3, "first_p50": 310, "first_p95": 890, "whole_p50": 1840, "whole_p95": 5200}
s.main()
`]);

mkdirSync(join(out, "fonts"), { recursive: true });
copyFileSync(join(here, "../../ui/dist/morphscreenui.css"), join(out, "morphscreenui.css"));
for (const f of readdirSync(join(here, "../../ui/dist/fonts"))) copyFileSync(join(here, "../../ui/dist/fonts", f), join(out, "fonts", f));

const types = { ".html": "text/html", ".css": "text/css", ".woff2": "font/woff2" };
let page = "up";
const server = createServer((req, res) => {
  const p = new URL(req.url, "http://x").pathname;
  const file = p === "/" ? join(out, page, "index.html") : join(out, p);
  if (!existsSync(file)) return res.writeHead(404).end();
  res.writeHead(200, { "content-type": types[extname(file)] ?? "application/octet-stream" }).end(readFileSync(file));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}/`;

const browser = await launch(puppeteer);
const problems = [];
const allowed = ["rgb(244, 244, 246)", "rgb(185, 185, 193)", "rgb(134, 134, 143)", "rgb(5, 5, 6)"];
for (const up of [true, false]) {
  page = up ? "up" : "down";
  mkdirSync(join(out, page), { recursive: true });
  render(up, join(out, page));
  for (const width of [390, 1280]) {
    const p = await browser.newPage();
    await p.setViewport({ width, height: 900 });
    await p.goto(base, { waitUntil: "networkidle0" });
    await p.evaluate(() => document.fonts.ready.then(() => true));
    const where = `${page} at ${width} px`;
    const wide = await p.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    if (wide > 0) problems.push(`${where}: scrolls sideways by ${wide} px`);
    if (!(await p.evaluate(() => document.fonts.check('16px "Archivo"')))) problems.push(`${where}: Archivo didn't load`);
    const coloured = await p.evaluate((allowed) => {
      const bad = [];
      const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
      for (let n = walk.nextNode(); n; n = walk.nextNode()) {
        if (!n.textContent.trim()) continue;
        const c = getComputedStyle(n.parentElement).color;
        if (!allowed.includes(c)) bad.push(`"${n.textContent.trim().slice(0, 30)}" in ${c}`);
      }
      return bad;
    }, allowed);
    for (const c of coloured) problems.push(`${where}: coloured text ${c}`);
    await p.addScriptTag({ content: axeSource });
    const axe = await p.evaluate(async () => (await window.axe.run(document)).violations.map((v) => `${v.id} (${v.nodes.length}): ${v.nodes[0].target}`));
    for (const v of axe) problems.push(`${where}: axe ${v}`);
    await p.screenshot({ path: join(out, `${page}-${width}.png`), fullPage: true });
    await p.close();
  }
}
await browser.close();
server.close();
if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log(`the status page passes in ${browserName}, up and down, at 390 and 1280 px: axe 0, every word white or grey`);
