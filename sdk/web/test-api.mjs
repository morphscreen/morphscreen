// The API end to end (roadmap G2 and G1): recorded answers served by msapi,
// sent on by a backend the way an app's own server would (it adds the model
// and the packs to the run), and drawn by the web SDK's AG-UI conversation in
// Chrome. Each answer must arrive as it was written, end on the page as the
// core's HTML, and bring the core's verdict with it.
//   cargo build --release -p morphscreen-api && node sdk/web/build.mjs && node sdk/web/test-api.mjs
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { existsSync, readFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, extname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { samePage } from "./same-page.mjs";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
const tools = process.env.TOOLS ?? join(process.env.HOME, ".cache/morphscreen-web");
const require = createRequire(join(tools, "package.json"));
const puppeteer = require("puppeteer-core");
const msapi = process.env.MSAPI ?? join(repo, "rust/target.nosync/release/msapi");
if (!existsSync(msapi)) throw new Error(`no ${msapi}: cargo build --release -p morphscreen-api`);

// The answers the web bench draws (bench/web): a core run and a device run.
const folders = ["nemotron-v03", "nemotron-device"];
const answers = folders.flatMap((f) => {
  const meta = Object.fromEntries(readFileSync(join(repo, "bench/raw", f, "meta.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l)).map((m) => [m.id, m]));
  return Object.keys(meta)
    .filter((id) => id.startsWith("ours__"))
    .sort()
    .map((id) => ({ name: `${f}/${id.slice("ours__".length)}`, packs: meta[id].packs ?? [], text: readFileSync(join(repo, "bench/raw", f, `${id}.txt`), "utf8") }));
});

// msapi on a free port, replaying as fast as it can.
const free = await new Promise((r) => {
  const s = createServer().listen(0, "127.0.0.1", () => {
    const { port } = s.address();
    s.close(() => r(port));
  });
});
const api = `http://127.0.0.1:${free}`;
const child = spawn(msapi, ["serve", "--addr", `127.0.0.1:${free}`, "--no-media", "--replay-pace", "none", ...folders.flatMap((f) => ["--replay", join(repo, "bench/raw", f)])], { stdio: ["ignore", "ignore", "pipe"] });
// A failed check mustn't leave the server running.
process.on("exit", () => child.kill("SIGKILL"));
let log = "";
child.stderr.on("data", (d) => (log += d));
for (let k = 0; ; k++) {
  if ((await fetch(`${api}/v1/health`).then((r) => r.text()).catch(() => "")) === "ok") break;
  if (k > 100) throw new Error(`msapi didn't start:\n${log}`);
  await new Promise((r) => setTimeout(r, 50));
}

// The app's backend: the page's files, and /agent, which picks the model and
// passes the run on to the API, streaming its events back.
let current;
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".wasm": "application/wasm", ".json": "application/json" };
const server = createServer(async (req, res) => {
  if (req.method === "POST" && req.url === "/agent") {
    let body = "";
    for await (const c of req) body += c;
    const run = JSON.parse(body);
    run.forwardedProps = { model: `replay/${current.name}`, packs: current.packs };
    const up = await fetch(`${api}/v1/ui`, { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(run) });
    res.writeHead(up.status, { "content-type": up.headers.get("content-type") ?? "text/plain" });
    for await (const c of up.body) res.write(c);
    return res.end();
  }
  const p = join(repo, decodeURIComponent(new URL(req.url, "http://x").pathname));
  if (!p.startsWith(repo) || !existsSync(p)) return res.writeHead(404).end();
  res.writeHead(200, { "content-type": types[extname(p)] ?? "application/octet-stream" }).end(readFileSync(p));
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const browser = await puppeteer.launch({ executablePath: process.env.CHROME ?? "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome", headless: true });
const failures = [];

for (const a of answers) {
  current = a;
  const page = await browser.newPage();
  page.on("pageerror", (e) => failures.push(`${a.name}: ${e.message}`));
  await page.setViewport({ width: 760, height: 900 });
  await page.goto(`http://127.0.0.1:${server.address().port}/bench/web/ours.html`);
  await page.waitForFunction("window.ready === true");
  const r = await page.evaluate(async (packs) => {
    const { loadCore, connectAgent, createAnswer } = await import("/sdk/web/dist/index.js");
    const core = await loadCore("/sdk/web/dist/morphscreen-agent.wasm");
    const chat = document.getElementById("answer");
    const updates = [];
    const conversation = connectAgent(chat, { core, url: "/agent", packs, sendActions: false, onUpdate: (u) => updates.push(u) });
    const result = await conversation.send("Show it");
    // Let the motion finish: until the page stops changing (at most 3 s).
    await Promise.all(document.getAnimations().map((x) => x.finished.catch(() => {})));
    for (let k = 0, before = ""; k < 30; k++) {
      if (chat.innerHTML === before) break;
      before = chat.innerHTML;
      await new Promise((r) => setTimeout(r, 100));
    }
    const text = conversation.messages().find((m) => m.role === "assistant")?.content ?? "";
    // The same text drawn whole, off the page: what the turn should look like.
    const whole = createAnswer(document.createElement("div"), { core: await loadCore("/sdk/web/dist/morphscreen.wasm"), packs, onAction: () => {} });
    whole.push(text);
    whole.end();
    const verdict = updates.find((u) => u.t === "custom" && u.name === "morphscreen.verdict")?.value;
    return { result, text, verdict, drawn: chat.querySelector(".ms-turn.ms-assistant")?.innerHTML ?? "", html: whole.html() };
  }, a.packs);
  const same = r.drawn && (await page.evaluate(`(${samePage})(${JSON.stringify(r.drawn)}, ${JSON.stringify(r.html)})`));
  if (r.result.error || r.result.rejected || r.result.truncated || r.result.outcome !== "success") failures.push(`${a.name}: the run ended ${JSON.stringify(r.result)}`);
  if (r.text !== a.text) failures.push(`${a.name}: the answer arrived different (${r.text.length} of ${a.text.length} characters)`);
  if (!same) failures.push(`${a.name}: the page doesn't end as the core's HTML`);
  if (typeof r.verdict?.valid !== "boolean") failures.push(`${a.name}: no morphscreen.verdict event reached the page`);
  console.log(`${a.name.padEnd(36)} ${r.result.outcome ?? "failed"}  ${r.text === a.text ? "as written" : "DIFFERENT TEXT"}  ${same ? "same page" : "DIFFERENT PAGE"}`);
  await page.close();
}

await browser.close();
server.close();
// msapi logs a run after its last event, so read its output to the end first.
const exited = new Promise((r) => child.on("close", r));
child.kill("SIGTERM");
const late = setTimeout(() => child.kill("SIGKILL"), 5000);
await exited;
clearTimeout(late);
const runs = log.split("\n").filter((l) => / ui replay /.test(l));
if (runs.length !== answers.length) failures.push(`msapi logged ${runs.length} runs for ${answers.length} answers`);
if (failures.length) {
  console.error(`\n${failures.length} failures:\n${failures.join("\n")}`);
  process.exit(1);
}
console.log(`\n${answers.length} recorded answers served by msapi and drawn by the web SDK: each arrived as written, ended as the core's HTML and brought its verdict.`);
