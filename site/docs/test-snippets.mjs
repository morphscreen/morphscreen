// The docs' server snippets, run (roadmap H1): msapi plays a recorded answer
// as the model at the pace it was written (nothing is spent), and each snippet must do what its page
// says. The Node and Python proxies carry a page's AG-UI run, which draws the
// answer through connectAgent in Chrome; the Node and Python helpers stream
// the answer's text and render it as HTML.
//
//   cargo build --release -p morphscreen-api && node sdk/web/build.mjs && node site/docs/test-snippets.mjs

import { execFileSync, spawn } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { extname, join } from "node:path";
import { launch } from "../../sdk/web/browser.mjs";

const here = import.meta.dirname;
const repo = join(here, "../..");
const tools = process.env.WEB_TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web");
const require = createRequire(join(tools, "package.json"));
const puppeteer = require("puppeteer-core");
const esbuild = require("esbuild");
const dist = join(repo, "sdk/web/dist");
const msapi = join(repo, "rust/target.nosync/release/msapi");
if (!existsSync(msapi)) execFileSync("cargo", ["build", "--release", "-p", "morphscreen-api"], { cwd: join(repo, "rust"), stdio: "inherit" });

const RUN = "deepseek-everyday-final";
const ANSWER = "ev10-sales__r2";
const MODEL = `replay/${RUN}/${ANSWER}`;
const recorded = readFileSync(join(repo, "bench/raw", RUN, `ours__${ANSWER}.txt`), "utf8");

const port = () => new Promise((r) => { const s = createServer().listen(0, "127.0.0.1", () => { const p = s.address().port; s.close(() => r(p)); }); });
const children = [];
process.on("exit", () => children.forEach((c) => c.kill("SIGKILL")));
async function start(cmd, args, env, url) {
  const child = spawn(cmd, args, { env: { ...process.env, ...env }, stdio: ["ignore", "ignore", "pipe"] });
  children.push(child);
  let log = "";
  child.stderr.on("data", (d) => (log += d));
  for (let k = 0; ; k++) {
    if (await fetch(url, { method: url.endsWith("/health") ? "GET" : "POST", body: url.endsWith("/health") ? undefined : "{}" }).then(() => true, () => false)) return child;
    if (k > 200) throw new Error(`${cmd} didn't start:\n${log}`);
    await new Promise((r) => setTimeout(r, 50));
  }
}

const apiPort = await port();
const API = `http://127.0.0.1:${apiPort}/v1`;
await start(msapi, ["serve", "--addr", `127.0.0.1:${apiPort}`, "--replay-pace", "recorded", "--replay", join(repo, "bench/raw", RUN)], {}, `${API}/health`);
const env = { MORPHSCREEN_API: API, MORPHSCREEN_KEY: "ms_live_docs_test", MODEL };
const problems = [];

// The helpers, in Node and in Python.
{
  process.env.MORPHSCREEN_API = API;
  process.env.MORPHSCREEN_KEY = env.MORPHSCREEN_KEY;
  const { streamAnswer, renderHtml } = await import(join(here, "snippets/stream-answer.mjs"));
  let text = "";
  let pieces = 0;
  for await (const t of streamAnswer([{ role: "user", content: "Make me a sales dashboard for my shop for this year." }], MODEL)) (text += t), pieces++;
  if (text.trim() !== recorded.trim()) problems.push(`stream-answer.mjs: the text differs from the recorded answer (${text.length} against ${recorded.length} characters)`);
  if (pieces < 5) problems.push(`stream-answer.mjs: ${pieces} pieces, not a stream`);
  const { html, verdict } = await renderHtml(text);
  if (!html.includes("Sales Dashboard") || verdict.valid !== true) problems.push(`stream-answer.mjs renderHtml: ${verdict?.valid} ${html.slice(0, 80)}`);
  const py = execFileSync("python3", ["-I", "-c", `import sys, json; sys.path.insert(0, ${JSON.stringify(join(here, "snippets"))}); from stream_answer import stream_answer, render_html
pieces = list(stream_answer([{"role": "user", "content": "Make me a sales dashboard"}], model=${JSON.stringify(MODEL)}))
html, verdict = render_html("".join(pieces))
print(json.dumps({"text": "".join(pieces), "pieces": len(pieces), "valid": verdict["valid"], "html": "Sales Dashboard" in html}))`], { env: { ...process.env, ...env }, encoding: "utf8" });
  const r = JSON.parse(py);
  if (r.text.trim() !== recorded.trim() || r.pieces < 5) problems.push(`stream_answer.py: ${r.pieces} pieces, ${r.text.length} characters`);
  if (!r.valid || !r.html) problems.push(`stream_answer.py render_html: valid ${r.valid}, heading ${r.html}`);
}

// A page with connectAgent, through each proxy.
const page = (() => {
  const js = esbuild.transformSync(readFileSync(join(here, "snippets/agent-page.ts"), "utf8").replace('import "@morphscreen/web/morphscreen.css";\n', ""), { loader: "ts", format: "esm" }).code.replace('"@morphscreen/web"', '"/sdk/index.js"');
  const html = `<!doctype html><html lang="en" data-theme="dark"><head><meta charset="utf-8"><title>Docs snippet</title><link rel="stylesheet" href="/sdk/morphscreen.css"></head><body>${readFileSync(join(here, "snippets/agent-page.html"), "utf8")}<script type="module" src="/page.js"></script></body></html>`;
  return { js, html };
})();
const TYPES = { ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".woff2": "font/woff2" };
const browser = await launch(puppeteer);
for (const [name, cmd, args] of [["agent-proxy.mjs", "node", [join(here, "snippets/agent-proxy.mjs")]], ["agent_proxy.py", "python3", ["-I", join(here, "snippets/agent_proxy.py")]]]) {
  const proxyPort = await port();
  await start(cmd, args, { ...env, PORT: String(proxyPort) }, `http://127.0.0.1:${proxyPort}/nothing`);
  const site = createServer(async (req, res) => {
    const url = new URL(req.url, "http://x");
    if (url.pathname === "/api/agent") {
      let body = "";
      for await (const c of req) body += c;
      const up = await fetch(`http://127.0.0.1:${proxyPort}/api/agent`, { method: "POST", body, headers: { "content-type": "application/json" } });
      res.writeHead(up.status, { "content-type": up.headers.get("content-type") });
      for await (const c of up.body) res.write(c);
      return res.end();
    }
    if (url.pathname === "/") return res.writeHead(200, { "content-type": "text/html" }).end(page.html);
    if (url.pathname === "/page.js") return res.writeHead(200, { "content-type": "text/javascript" }).end(page.js);
    const f = url.pathname === "/morphscreen-agent.wasm" ? join(dist, "morphscreen-agent.wasm") : join(dist, url.pathname.replace(/^\/sdk\//, ""));
    if (!existsSync(f)) return res.writeHead(404).end();
    res.writeHead(200, { "content-type": TYPES[extname(f)] ?? "application/octet-stream" }).end(readFileSync(f));
  });
  await new Promise((r) => site.listen(0, "127.0.0.1", r));
  const tab = await browser.newPage();
  const errors = [];
  tab.on("pageerror", (e) => errors.push(e.message));
  try {
    await tab.goto(`http://127.0.0.1:${site.address().port}/`, { waitUntil: "networkidle0" });
    await tab.type("input", "Make me a sales dashboard for my shop for this year.");
    await tab.click("button");
    await tab.waitForFunction(() => [...document.querySelectorAll("#chat .ms-answer h1")].some((h) => h.textContent.includes("Sales Dashboard")), { timeout: 40000 });
    if (errors.length) problems.push(`${name}: ${errors.join(" | ")}`);
  } catch (e) {
    problems.push(`${name}: the answer didn't draw through it (${e.message.split("\n")[0]})`);
  }
  await tab.close();
  site.close();
}
await browser.close();

if (problems.length) {
  console.error(problems.join("\n"));
  process.exit(1);
}
console.log("the docs' server snippets work: the Node and Python proxies carry a connectAgent page's run to a drawn answer, and the Node and Python helpers stream it and render it");
process.exit(0);
