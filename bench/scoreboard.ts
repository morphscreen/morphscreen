// The scoreboard: every axis we compete with OpenUI on, measured from what's in
// the repo, with the winner per row. Axes we can't measure yet are listed as
// such, never guessed. Run it after every step: it rewrites bench/SCOREBOARD.md
// and appends one line to bench/scoreboard.jsonl, so the history shows whether
// each step moved anything.
//
//   node bench/scoreboard.ts
import { execFileSync } from "node:child_process";
import { appendFileSync, existsSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliCompressSync, constants } from "node:zlib";
import { buildCatalog, defaultCatalog } from "../spec/catalog.ts";
import { DEVICE_BRIEFS } from "./briefs/device.ts";
import { promptHash, systemPrompt } from "../prompt/prompt.ts";
import { evaluate } from "../validator/validate.ts";
import { render } from "../render/html.ts";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");
const vendor = join(here, ".vendor");
const openuiRepo = process.env.OPENUI_REPO ?? join(process.env.HOME ?? "", "openui");
const { get_encoding } = createRequire(join(vendor, "package.json"))("tiktoken");
const enc = get_encoding("o200k_base");
const tokens = (s: string) => enc.encode(s).length;
const { systemPrompt: openuiBenchPrompt } = await import(join(vendor, "protocols/openui/prompt.ts"));
const ui = await import(join(openuiRepo, "packages/react-ui/dist/genui-lib/index.mjs"));
const lang = await import(join(openuiRepo, "packages/lang-core/dist/index.mjs"));
const schema = ui.openuiChatLibrary.toJSONSchema();
const theirParser = lang.createParser(schema, ui.openuiChatLibrary.root);

type Row = { axis: string; ours: string; openui: string; winner: "ours" | "OpenUI" | "tie" | "not measured"; how: string };
const rows: Row[] = [];
const n = (x: number) => x.toLocaleString("en-US");
const pct = (a: number, b: number) => `${((100 * a) / b).toFixed(1)}% (${a}/${b})`;
const lower = (a: number, b: number): Row["winner"] => (a < b ? "ours" : a > b ? "OpenUI" : "tie");
const higher = (a: number, b: number): Row["winner"] => lower(b, a);
const brotli = (b: Buffer) => brotliCompressSync(b, { params: { [constants.BROTLI_PARAM_QUALITY]: 11 } }).length;
const median = (xs: number[]) => [...xs].sort((a, b) => a - b)[Math.floor(xs.length / 2)];

// ---- Prompt ----
const ourPrompt = tokens(systemPrompt());
const theirChat = tokens(ui.openuiChatLibrary.prompt(ui.openuiChatPromptOptions));
const theirBench = tokens(openuiBenchPrompt());
rows.push({ axis: "System prompt, tokens", ours: n(ourPrompt), openui: `${n(theirChat)} (chat library), ${n(theirBench)} (benchmark's)`, winner: lower(ourPrompt, Math.min(theirChat, theirBench)), how: "o200k on the prompt each format's model sees" });

// ---- Correctness and answer size: the DeepSeek pilot (46 briefs x 4) ----
type Result = { fmt: string; scenario: string; repeat: number; complete: boolean; strict?: boolean; blank: boolean; textTokens: number };
const pilot: Result[] = JSON.parse(readFileSync(join(here, "results/deepseekflash.json"), "utf8"));
const key = (r: Result) => `${r.scenario}#${r.repeat}`;
const both = new Set(pilot.filter((r) => r.fmt === "openui").map(key));
const matched = (fmt: string) => pilot.filter((r) => r.fmt === fmt && both.has(key(r)));
const [po, pt] = [matched("ours"), matched("openui")];
rows.push({
  axis: "Valid answers, DeepSeek V4 Flash pilot",
  ours: pct(po.filter((r) => r.complete).length, po.length),
  openui: pct(pt.filter((r) => r.complete).length, pt.length),
  winner: higher(po.filter((r) => r.complete).length / po.length, pt.filter((r) => r.complete).length / pt.length),
  how: "generative-ui-bench rules, the runs both formats have; our v0.1 prompt, scored when run",
});
rows.push({
  axis: "Blank answers, same pilot",
  ours: n(po.filter((r) => r.blank).length),
  openui: n(pt.filter((r) => r.blank).length),
  winner: lower(po.filter((r) => r.blank).length, pt.filter((r) => r.blank).length),
  how: "the model spent its whole budget reasoning and wrote nothing",
});
const meanTok = (rs: Result[]) => Math.round(rs.reduce((a, r) => a + r.textTokens, 0) / rs.length);
rows.push({ axis: "Answer tokens, pilot mean", ours: n(meanTok(po)), openui: n(meanTok(pt)), winner: lower(meanTok(po), meanTok(pt)), how: "o200k on the answer text, same matched runs" });

// ---- The current format against OpenUI's chat library (latest comparison run) ----
// The latest run of the current prompt; every answer either format has.
const label = "nemotron-v03";
const raw = join(here, "raw", label);
const runs = readdirSync(raw).map((f) => f.match(/^ours__(.+__r\d+)\.txt$/)?.[1]).filter((b): b is string => !!b && existsSync(join(raw, `openuichat__${b}.txt`))).sort();
const ours = runs.map((b) => readFileSync(join(raw, `ours__${b}.txt`), "utf8"));
const theirs = runs.map((b) => readFileSync(join(raw, `openuichat__${b}.txt`), "utf8"));
const theirErrors = (t: string) => {
  const p = theirParser.parse(t);
  return p.meta.errors.length + p.meta.unresolved.length + p.meta.orphaned.length + (p.root ? 0 : 1);
};
const oursBad = ours.filter((t) => evaluate(t).errs.length).length;
const theirBad = theirs.filter((t) => theirErrors(t) > 0).length;
const briefCount = new Set(runs.map((r) => r.split("__")[0])).size;
rows.push({ axis: `Answers with errors, ${briefCount} briefs x ${runs.length / briefCount} (Nemotron 3 Ultra)`, ours: `${oursBad} of ${runs.length}`, openui: `${theirBad} of ${runs.length}`, winner: lower(oursBad, theirBad), how: "current catalog vs OpenUI's chat library; lang-core's parser, counting what the benchmark counts" });
const tOurs = ours.reduce((a, t) => a + tokens(t), 0);
const tTheirs = theirs.reduce((a, t) => a + tokens(t), 0);
rows.push({ axis: "Answer tokens, same briefs, total", ours: n(tOurs), openui: n(tTheirs), winner: lower(tOurs, tTheirs), how: "fewer tokens is less cost and less waiting: generation time follows output length" });

// ---- What a browser downloads ----
const ourCss = brotli(readFileSync(join(root, "render/theme.css")));
const bundle = join(root, "compare/build/openui.js");
if (existsSync(bundle)) {
  const theirs = brotli(readFileSync(bundle)) + brotli(readFileSync(join(openuiRepo, "packages/react-ui/dist/styles/index.css")));
  rows.push({ axis: "Download to show an answer (brotli)", ours: `${(ourCss / 1000).toFixed(1)} KB, no JavaScript`, openui: `${(theirs / 1000).toFixed(0)} KB`, winner: lower(ourCss, theirs), how: "our stylesheet vs OpenUI's renderer bundle and stylesheet" });
}

// ---- CPU: turning a finished answer into a tree, and streaming it ----
function time(f: () => void, runs = 50): number {
  for (let i = 0; i < 5; i++) f();
  const xs: number[] = [];
  for (let i = 0; i < runs; i++) {
    const t0 = performance.now();
    f();
    xs.push(performance.now() - t0);
  }
  return median(xs);
}
const parseOurs = time(() => ours.forEach((t) => evaluate(t)));
const parseTheirs = time(() => theirs.forEach((t) => theirParser.parse(t)));
rows.push({ axis: "Parse and validate a finished answer, all briefs", ours: `${parseOurs.toFixed(2)} ms`, openui: `${parseTheirs.toFixed(2)} ms`, winner: lower(parseOurs, parseTheirs), how: "median of 50, Node on this machine; ours is the TypeScript prototype" });
// Streaming: the answer arrives 32 characters at a time. OpenUI's streaming
// parser; ours has no streaming core yet, so the prototype re-parses the
// whole prefix each time, which is the cost the Rust core has to remove.
const chunks = (t: string) => Array.from({ length: Math.ceil(t.length / 32) }, (_, i) => t.slice(0, (i + 1) * 32));
const streamOurs = time(() => ours.forEach((t) => chunks(t).forEach((p) => evaluate(p))), 5);
// One parser per answer, built outside the timing (building one compiles the
// schema); set("") resets it before each run.
const streamers = theirs.map(() => lang.createStreamingParser(schema, ui.openuiChatLibrary.root));
const streamTheirs = time(() => theirs.forEach((t, k) => {
  streamers[k].set("");
  for (let i = 0; i < t.length; i += 32) streamers[k].push(t.slice(i, i + 32));
}), 5);
rows.push({ axis: "Stream all briefs, 32-char chunks", ours: `${streamOurs.toFixed(1)} ms (prototype re-parses)`, openui: `${streamTheirs.toFixed(1)} ms`, winner: lower(streamOurs, streamTheirs), how: "median of 5; the Rust core's job is to make ours proportional to the new text only" });
const renderOurs = time(() => ours.forEach((t) => render(t)));
rows.push({ axis: "Render to HTML, all briefs", ours: `${renderOurs.toFixed(2)} ms`, openui: "renders in the browser with React", winner: "not measured", how: "ours on the server; a fair browser-side comparison needs the DOM renderer" });

// ---- Device features: our device briefs, with the device pack on ----
const devRaw = join(here, "raw", "nemotron-device");
if (existsSync(devRaw)) {
  const devCat = buildCatalog({ packs: ["device"] });
  const devRuns = readdirSync(devRaw).map((f) => f.match(/^ours__(.+__r\d+)\.txt$/)?.[1]).filter((b): b is string => !!b && existsSync(join(devRaw, `openuichat__${b}.txt`))).sort();
  const devOurs = devRuns.map((b) => readFileSync(join(devRaw, `ours__${b}.txt`), "utf8"));
  const devTheirs = devRuns.map((b) => readFileSync(join(devRaw, `openuichat__${b}.txt`), "utf8"));
  const needs = new Map(DEVICE_BRIEFS.map((b) => [b.name, b.needs]));
  let asked = 0, delivered = 0;
  devRuns.forEach((r, k) => {
    for (const c of needs.get(r.split("__")[0]) ?? []) {
      asked++;
      if (new RegExp(`<${c}\\b`).test(devOurs[k])) delivered++;
    }
  });
  rows.push({ axis: "Device features asked for that work (camera, scan, map, location, files)", ours: `${delivered} of ${asked}`, openui: `0 of ${asked}`, winner: lower(asked - delivered, asked), how: `${new Set(devRuns.map((r) => r.split("__")[0])).size} device briefs, ${devRuns.length} answers per format; OpenUI has no such components and asks for typed text instead ("Paste image URLs or describe photos taken")` });
  const dOurs = devOurs.filter((t) => evaluate(t, { catalog: devCat }).errs.length).length;
  const dTheirs = devTheirs.filter((t) => theirErrors(t) > 0).length;
  rows.push({ axis: "Answers with errors, device briefs", ours: `${dOurs} of ${devRuns.length}`, openui: `${dTheirs} of ${devRuns.length}`, winner: lower(dOurs, dTheirs), how: "ours with the device pack (prompt +171 tokens), same rules as above" });
}

// ---- Platforms (facts, not measurements) ----
rows.push({ axis: "Platforms", ours: "HTML without JavaScript", openui: "React (Swift port in review: #1295)", winner: "tie", how: "what ships today; ours adds DOM, SwiftUI and Compose on the Rust core" });

// ---- Not measured yet ----
for (const axis of ["Valid answers on a small open model (Gemma 4 26B)", "Time to first component on screen", "Memory while streaming", "Layout shifts while streaming", "Accessibility audit", "Blind preference between screenshots", "Components available"])
  rows.push({ axis, ours: "", openui: "", winner: "not measured", how: "" });
const ourCount = Object.keys(defaultCatalog.components).length;
const theirCount = Object.keys(ui.openuiChatLibrary.components).length;
const packCount = Object.keys(buildCatalog({ packs: ["device"] }).components).length;
rows[rows.length - 1] = { axis: "Components available", ours: `${packCount} (core ${ourCount}, device ${packCount - ourCount})`, openui: `${theirCount} (chat library, counting item parts)`, winner: lower(theirCount, packCount), how: "packs will add more without adding prompt to apps that don't use them" };

// ---- Write ----
const commit = execFileSync("git", ["rev-parse", "--short", "HEAD"], { cwd: root, encoding: "utf8" }).trim();
const dirty = execFileSync("git", ["status", "--porcelain"], { cwd: root, encoding: "utf8" }).trim() ? "+changes" : "";
const date = new Date().toISOString().slice(0, 10);
const tally = (w: string) => rows.filter((r) => r.winner === w).length;
const cell = (s: string) => s.replace(/\|/g, "/");
const md = `# Scoreboard

${date}, commit ${commit}${dirty}, prompt ${promptHash()}, catalog ${defaultCatalog.hash}. Generated by \`node bench/scoreboard.ts\`; don't edit by hand.

Ours ahead on ${tally("ours")}, OpenUI ahead on ${tally("OpenUI")}, even on ${tally("tie")}, not measured yet: ${tally("not measured")}.

| Axis | houndUI | OpenUI | Ahead | How |
|---|---|---|---|---|
${rows.map((r) => `| ${cell(r.axis)} | ${cell(r.ours)} | ${cell(r.openui)} | ${r.winner} | ${cell(r.how)} |`).join("\n")}
`;
writeFileSync(join(here, "SCOREBOARD.md"), md);
appendFileSync(join(here, "scoreboard.jsonl"), JSON.stringify({ date, commit: commit + dirty, prompt: promptHash(), catalog: defaultCatalog.hash, rows: rows.map(({ axis, ours, openui, winner }) => ({ axis, ours, openui, winner })) }) + "\n");
console.log(md);
