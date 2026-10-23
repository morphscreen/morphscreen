// Repair (roadmap G4) measured: every recorded answer with errors in these
// runs, repaired the way the API repairs a live one, by the model that wrote
// it through OpenRouter (the free Nemotron models), or by the one --model
// names (with MORPHSCREEN_OPENROUTER_URL and MORPHSCREEN_MODEL_API=openai for
// another OpenAI-compatible server). Writes bench/results/repair.json, or
// repair-LABEL.json with --label, for the scoreboard.
//   cargo build --release -p morphscreen-api && OPENROUTER_API_KEY=... node bench/repair.mjs [--model M --label L]
import { execFileSync, spawnSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const repo = join(dirname(fileURLToPath(import.meta.url)), "..");
const bin = (name) => join(repo, "rust/target.nosync/release", name);
const arg = (name) => (process.argv.includes(name) ? process.argv[process.argv.indexOf(name) + 1] : undefined);
const only = arg("--model"), label = arg("--label"), provider = arg("--provider");
const runs = arg("--runs")?.split(",") ?? ["nemotron-full-v09", "gate-allpacks", "gate-interactive", "nemotron-v03", "nemotron-device", "packs-media-v09", "nano30-v05"];
if (!process.env.OPENROUTER_API_KEY) throw new Error("OPENROUTER_API_KEY");

const answers = [];
for (const run of runs) {
  const dir = join(repo, "bench/raw", run);
  const meta = readFileSync(join(dir, "meta.jsonl"), "utf8").trim().split("\n").map((l) => JSON.parse(l)).filter((m) => m.id.startsWith("ours__"));
  // By model and packs: one msapi per group, its answers one after another.
  const groups = new Map();
  for (const m of meta) {
    const file = join(dir, `${m.id}.txt`);
    const packs = (m.packs ?? []).join(",");
    const verdict = execFileSync(bin("mscore"), ["verdict", file, ...(packs ? ["--packs", packs] : [])], { encoding: "utf8" });
    if (verdict.startsWith("complete=true") || m.truncated) continue;
    const k = `${only ?? m.model} ${packs}`;
    groups.set(k, [...(groups.get(k) ?? []), file]);
  }
  for (const [k, files] of groups) {
    const [model, packs] = k.split(" ");
    const out = spawnSync(bin("msapi"), ["repair", "--model", model, ...(packs ? ["--packs", packs] : []), ...(provider ? ["--provider", provider] : []), ...files], { encoding: "utf8", env: process.env, maxBuffer: 1 << 26 });
    for (const line of out.stdout.trim().split("\n").filter(Boolean)) {
      const r = JSON.parse(line);
      r.file = r.file.replace(`${repo}/`, "");
      r.run = run;
      r.model = model;
      answers.push(r);
      console.log(`${r.file.padEnd(60)} ${r.repaired ? (r.errors_after === 0 ? "valid" : `improved, ${r.errors_after} left`) : `not: ${r.why}`} (${r.errors_before} errors, ${r.rounds ?? 1} rounds, ${r.ms} ms${r.provider ? `, ${r.provider}` : ""})`);
    }
  }
}

const tried = answers.filter((a) => a.errors_before > 0);
const repaired = tried.filter((a) => a.repaired);
// Valid: no errors left. Repaired alone may still leave some.
const valid = tried.filter((a) => a.repaired && a.errors_after === 0);
const ms = tried.map((a) => a.ms).sort((a, b) => a - b);
const q = (p) => ms[Math.min(ms.length - 1, Math.floor(ms.length * p))];
const byModel = {};
for (const a of tried) {
  const m = (byModel[a.model] ??= { tried: 0, repaired: 0 });
  m.tried++;
  if (a.repaired) m.repaired++;
}
const cost = tried.reduce((s, a) => s + (a.usage?.cost ?? 0), 0);
const commit = execFileSync("git", ["-C", repo, "rev-parse", "--short", "HEAD"], { encoding: "utf8" }).trim();
const result = { date: new Date().toISOString().slice(0, 10), commit, label: label ?? null, model: only ?? "the model that wrote each answer", server: new URL(process.env.MORPHSCREEN_OPENROUTER_URL ?? "https://openrouter.ai/api/v1").host, provider: provider ? JSON.parse(provider) : null, limit_s: Number(process.env.MORPHSCREEN_REPAIR_LIMIT ?? 30), runs, tried: tried.length, valid: valid.length, repaired: repaired.length, p50_ms: q(0.5), p95_ms: q(0.95), cost, byModel, answers };
writeFileSync(join(repo, `bench/results/repair${label ? `-${label}` : ""}.json`), JSON.stringify(result, null, 1) + "\n");
console.log(`\n${valid.length} of ${tried.length} answers with errors made valid (${repaired.length} improved); a repair took ${q(0.5)} ms at the median, ${q(0.95)} ms at p95; $${cost.toFixed(4)} spent.`);
for (const [m, v] of Object.entries(byModel)) console.log(`  ${m}: ${v.repaired} of ${v.tried}`);
