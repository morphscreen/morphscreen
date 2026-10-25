// Answers through msapi itself, so the model sees the prompt the API builds
// for the options it's given (the photo line with a photo key, the app's own
// pictures by id, today's date), where bench/run.ts sends the core's prompt
// alone. msapi runs here on this machine without a database, on the caller's
// OpenRouter key, as an app with its own key would call it.
//
//   cargo build --release -p morphscreen-api
//   OPENROUTER_API_KEY=... BENCH_LABEL=v010-nokey node bench/api-run.ts
//   BENCH_OPTIONS='{"photos":{"pexels":"..."}}' ...    a photo key
//   BENCH_BRIEFS=images ...                            questions with the app's own pictures
//
// BENCH_MODEL (deepseek/deepseek-v4-flash), BENCH_REPEATS (1), BENCH_BUDGET
// (dollars; no new calls past it), BENCH_PROVIDER and BENCH_REASONING as in
// bench/run.ts. With no BENCH_PROVIDER a DeepSeek V4 Flash call is routed as
// the included model is (rust/api/src/included.rs). Raws land in
// bench/raw/<label>/ as bench/run.ts writes them; bench/media-use.ts scores
// the everyday ones, and the images ones are scored here.
import { spawn } from "node:child_process";
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { EVERYDAY_BRIEFS } from "./briefs/everyday.ts";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "..");
const KEY = process.env.OPENROUTER_API_KEY;
const LABEL = process.env.BENCH_LABEL;
if (!KEY || !LABEL) {
  console.error("OPENROUTER_API_KEY and BENCH_LABEL are required");
  process.exit(1);
}
const MODEL = process.env.BENCH_MODEL ?? "deepseek/deepseek-v4-flash";
const REPEATS = Number(process.env.BENCH_REPEATS) || 1;
const BUDGET = process.env.BENCH_BUDGET ? Number(process.env.BENCH_BUDGET) : Infinity;
const CONCURRENCY = Number(process.env.BENCH_CONCURRENCY) || 4;
const OPTIONS = process.env.BENCH_OPTIONS ? JSON.parse(process.env.BENCH_OPTIONS) : {};
const INCLUDED = { order: ["gmicloud", "relace", "baidu"], ignore: ["streamlake"], data_collection: "deny" };
const PROVIDER = process.env.BENCH_PROVIDER ? JSON.parse(process.env.BENCH_PROVIDER) : MODEL === "deepseek/deepseek-v4-flash" ? INCLUDED : undefined;
const REASONING = process.env.BENCH_REASONING ? JSON.parse(process.env.BENCH_REASONING) : undefined;

// Questions an app with pictures of its own would send them with.
const CDN = "https://cdn.shop.example";
const shoes = [
  ["1", "Pegasus 41, blue, road running shoe"],
  ["2", "Ghost 16, grey, cushioned road shoe"],
  ["3", "Novablast 5, white and orange"],
  ["4", "Trail runner with lugged sole, green"],
  ["5", "Leather office shoe, brown"],
];
const rooms = [
  ["r1", "Standard double room, garden view"],
  ["r2", "Deluxe king room with balcony and sea view"],
  ["r3", "Family suite, two bedrooms"],
  ["r4", "Hotel pool at sunset"],
];
const pictures = (list: string[][], dir: string) => list.map(([id, alt]) => ({ id, url: `${CDN}/${dir}/${id}.jpg`, alt, credit: "Photo: [Shop](https://shop.example)" }));
const IMAGE_BRIEFS = [
  { name: "im1-shoes", prompt: "I need running shoes for road running, under $120. What should I get?", images: pictures(shoes, "shoes"), wants: ["1", "2", "3"] },
  { name: "im2-rooms", prompt: "Which room should we book for a couple's anniversary weekend?", images: pictures(rooms, "rooms"), wants: ["r2"] },
  { name: "im3-hotel", prompt: "Show me what the hotel has.", images: pictures(rooms, "rooms"), wants: ["r1", "r2", "r3", "r4"] },
];
type Brief = { name: string; prompt: string; images?: { id: string; url: string; alt: string; credit: string }[]; wants?: string[] };
const BRIEFS: Brief[] = process.env.BENCH_BRIEFS === "images" ? IMAGE_BRIEFS : EVERYDAY_BRIEFS;

const msapi = process.env.MSAPI ?? join(repo, "rust/target.nosync/release/msapi");
const port: number = await new Promise((r) => {
  const s = createServer().listen(0, "127.0.0.1", () => {
    const p = (s.address() as { port: number }).port;
    s.close(() => r(p));
  });
});
const env = { ...process.env, MORPHSCREEN_MEDIA_CACHE: mkdtempSync(join(tmpdir(), "ms-api-run-")) };
delete env.MORPHSCREEN_DATABASE_URL;
delete env.MORPHSCREEN_OPENROUTER_KEY;
const child = spawn(msapi, ["serve", "--addr", `127.0.0.1:${port}`], { env, stdio: ["ignore", "ignore", "inherit"] });
process.on("exit", () => child.kill());
const at = `http://127.0.0.1:${port}`;
for (let i = 0; i < 100; i++) {
  if (await fetch(`${at}/v1/health`).then((r) => r.ok, () => false)) break;
  await new Promise((r) => setTimeout(r, 50));
}

const dir = join(here, "raw", LABEL);
mkdirSync(dir, { recursive: true });
let spent = existsSync(join(dir, "meta.jsonl"))
  ? readFileSync(join(dir, "meta.jsonl"), "utf8").split("\n").filter(Boolean).reduce((s, l) => s + (JSON.parse(l).cost ?? 0), 0)
  : 0;
const jobs = BRIEFS.flatMap((b) => Array.from({ length: REPEATS }, (_, i) => ({ b, id: `ours__${b.name}__r${i + 1}` }))).filter((j) => !existsSync(join(dir, `${j.id}.txt`)));

async function one({ b, id }: { b: Brief; id: string }) {
  const started = Date.now();
  const body = {
    model: MODEL,
    stream: false,
    temperature: 0.7,
    max_tokens: 4000,
    messages: [{ role: "user", content: b.prompt }],
    ...(PROVIDER ? { provider: PROVIDER } : {}),
    ...(REASONING ? { reasoning: REASONING } : {}),
    morphscreen: { ...OPTIONS, ...(b.images ? { images: b.images } : {}) },
  };
  const r = await fetch(`${at}/v1/chat/completions`, { method: "POST", headers: { authorization: `Bearer ${KEY}`, "content-type": "application/json" }, body: JSON.stringify(body) });
  const json: any = await r.json();
  if (!r.ok) throw new Error(`${id}: ${r.status} ${JSON.stringify(json).slice(0, 300)}`);
  const choice = json.choices?.[0] ?? {};
  const text: string = choice.message?.content ?? "";
  const usage = json.usage ?? {};
  spent += usage.cost ?? 0;
  writeFileSync(join(dir, `${id}.txt`), text);
  const meta = { id, model: json.model, provider: json.provider, finish: choice.finish_reason, truncated: choice.finish_reason === "length", promptTokens: usage.prompt_tokens, outputTokens: usage.completion_tokens, reasoningTokens: usage.completion_tokens_details?.reasoning_tokens ?? 0, cost: usage.cost, ms: Date.now() - started, packs: ["all"], options: Object.keys(body.morphscreen) };
  appendFileSync(join(dir, "meta.jsonl"), JSON.stringify(meta) + "\n");
  console.log(`${id.padEnd(34)} ${String(meta.outputTokens).padStart(5)} out  $${(meta.cost ?? 0).toFixed(5)}  ${(meta.ms / 1000).toFixed(1)}s  ${meta.provider ?? ""}`);
}

const queue = [...jobs];
await Promise.all(
  Array.from({ length: CONCURRENCY }, async () => {
    while (queue.length && spent < BUDGET) {
      const job = queue.shift()!;
      await one(job).catch((e) => console.error(String(e)));
    }
  }),
);
console.log(`${LABEL}: $${spent.toFixed(4)} in all${queue.length ? `, ${queue.length} not run (budget)` : ""}`);

// The app's own pictures: shown by id (the API put in their address), none
// made up, none asked for with find when there's no photo key.
if (process.env.BENCH_BRIEFS === "images") {
  for (const b of IMAGE_BRIEFS) {
    for (let i = 1; i <= REPEATS; i++) {
      const p = join(dir, `ours__${b.name}__r${i}.txt`);
      if (!existsSync(p)) continue;
      const text = readFileSync(p, "utf8");
      const srcs = [...text.matchAll(/!\[[^\]]*\]\(\s*([^\s)]+)|\b(?:image|src|poster)="([^"]+)"/g)].map((x) => x[1] ?? x[2]);
      const ours = new Map(b.images.map((im) => [im.url, im.id]));
      const shown = srcs.filter((s) => ours.has(s)).map((s) => ours.get(s));
      const other = srcs.filter((s) => !ours.has(s));
      console.log(`${b.name} r${i}: shown ${shown.join(",") || "none"} (wanted ${b.wants.join(",")}); other images: ${other.join(", ") || "none"}`);
    }
  }
}
child.kill();
