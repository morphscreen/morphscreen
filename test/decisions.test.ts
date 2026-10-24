// Every entry in the decision log (docs/decisions.md, roadmap V6) has its
// lines in order, each filled in but the result until it's read.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

const log = readFileSync(join(import.meta.dirname, "../docs/decisions.md"), "utf8");
const FIELDS = ["Change", "Moves", "Before", "Counts at", "Read on", "Result"];

test("every decision names the number it moves, before and after", () => {
  // The entries: each ### after "## An entry"'s own section.
  const entries = log.slice(log.indexOf("\n## The launch")).split("\n### ").slice(1);
  assert.ok(entries.length >= 6, `${entries.length} entries`);
  for (const e of entries) {
    const title = e.split("\n")[0];
    const fields = [...e.matchAll(/^- \*\*([^*]+)\*\*:/gm)].map((m) => m[1]);
    assert.deepEqual(fields, FIELDS, `"${title}"`);
    const value = (f: string) => e.split(`**${f}**:`)[1].split(/\n- \*\*|\n\n/)[0].trim();
    for (const f of FIELDS.slice(0, -1)) assert.ok(value(f), `"${title}" has no ${f}`);
  }
});
