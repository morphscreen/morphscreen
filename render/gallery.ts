// Renders every answer in bench/raw/<label> written in our format into
// bench/gallery/<label>: one page per run plus an index, to look at what the
// model actually built. node render/gallery.ts deepseekflash
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { render } from "./html.ts";
import { evaluate } from "../validator/validate.ts";

const here = dirname(fileURLToPath(import.meta.url));
const label = process.argv[2] ?? "deepseekflash";
const raw = join(here, "../bench/raw", label);
const out = join(here, "../bench/gallery", label);
mkdirSync(out, { recursive: true });
copyFileSync(join(here, "theme.css"), join(out, "theme.css"));

const { SCENARIOS } = await import(join(here, "../bench/.vendor/briefs/briefs.ts"));
type Brief = { name: string; band: string; reqs: number; prompt: string };
const briefs = new Map<string, Brief>(SCENARIOS.map((b: Brief) => [b.name, b]));
const meta = new Map<string, { truncated: boolean }>();
if (existsSync(join(raw, "meta.jsonl")))
  for (const l of readFileSync(join(raw, "meta.jsonl"), "utf8").split("\n").filter(Boolean)) {
    const m = JSON.parse(l);
    meta.set(m.id, m);
  }
const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

const PAGE_CSS = `.top{max-width:760px;margin:0 auto;padding:16px 16px 0;color:var(--muted);font-size:.88em}
.top a{color:inherit}.brief{white-space:pre-wrap;border:1px solid var(--line);border-radius:var(--r);padding:8px 12px;margin:8px 0}
.verdict{font-weight:600;color:var(--ink)}.raw{max-width:760px;margin:0 auto 40px;padding:0 16px}.raw pre{font-size:12px;white-space:pre-wrap}`;

const rows: string[] = [];
const files = readdirSync(raw).filter((f) => /^ours__.+__r\d+\.txt$/.test(f)).sort();
for (const f of files) {
  const [, scenario, r] = f.match(/^ours__(.+)__r(\d+)\.txt$/)!;
  const brief = briefs.get(scenario);
  const text = readFileSync(join(raw, f), "utf8");
  const id = f.replace(/\.txt$/, "");
  const v = evaluate(text, { truncated: meta.get(id)?.truncated, reqs: brief?.reqs ?? 0 });
  const body = text.trim() ? render(text) : `<p><em>The model returned nothing (it used its whole budget reasoning).</em></p>`;
  const bytes = Buffer.byteLength(body);
  const verdict = v.complete
    ? `complete, ${v.n} elements`
    : `not complete: ${[...new Set(v.errs.map((e) => `${e.cls} (${e.detail})`))].slice(0, 4).join("; ")}`;
  writeFileSync(
    join(out, `${id}.html`),
    `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>${esc(scenario)} run ${r}</title><link rel="stylesheet" href="theme.css"><style>${PAGE_CSS}</style></head><body>
<div class="top"><a href="index.html">All runs</a> · ${esc(scenario)} · run ${r} · rendered answer ${bytes.toLocaleString()} bytes, no JavaScript
<div class="brief">${esc(brief?.prompt ?? "")}</div><div class="verdict">${esc(verdict)}</div></div>
<main class="answer">${body}</main>
<div class="raw"><details><summary>What the model wrote</summary><pre>${esc(text)}</pre></details></div>
</body></html>`,
  );
  rows.push(
    `<tr><td>${esc(scenario)}</td><td>${brief?.reqs ?? ""}</td><td><a href="${id}.html">run ${r}</a></td><td>${v.complete ? "complete" : esc(v.errs[0]?.cls ?? "")}</td><td>${bytes.toLocaleString()}</td></tr>`,
  );
}
writeFileSync(
  join(out, "index.html"),
  `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>houndUI: ${esc(label)} runs</title><link rel="stylesheet" href="theme.css"></head><body><main class="answer">
<h1>${esc(label)}: ${files.length} answers in the houndUI format</h1>
<p>Each run is the model's real output for one of generative-ui-bench's briefs, rendered by the prototype HTML renderer. Plain HTML and CSS, no JavaScript. Sizes are the rendered answer without the shared stylesheet.</p>
<div class="table"><table><thead><tr><th>Brief</th><th>Requirements</th><th>Run</th><th>Validator</th><th>Bytes</th></tr></thead><tbody>${rows.join("")}</tbody></table></div>
</main></body></html>`,
);
console.log(`wrote ${files.length} pages to ${out}`);
