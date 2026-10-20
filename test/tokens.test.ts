// The design tokens: the generated platform files match spec/tokens.json,
// and every text color is readable on every background it's drawn on, in all
// three palettes (WCAG AA, 4.5:1).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { outputs, tokens } from "../spec/tokens.ts";

test("generated token files are up to date (run node spec/tokens.ts)", () => {
  for (const [path, text] of Object.entries(outputs())) assert.equal(readFileSync(path, "utf8"), text, path);
});

const lum = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const contrast = (a: string, b: string) => {
  const [x, y] = [lum(a), lum(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
};

for (const name of ["light", "dark", "mono"] as const) {
  test(`${name}: text is readable everywhere it's drawn`, () => {
    const p = tokens.color[name] as Record<string, string>;
    const grounds = ["page", "surface", "tile"];
    const tones = ["good", "warn", "bad", "info"];
    const fails: string[] = [];
    const check = (fg: string, bg: string) => {
      const c = contrast(p[fg], p[bg]);
      if (c < 4.5) fails.push(`${fg} on ${bg}: ${c.toFixed(2)}`);
    };
    // Body text on every surface, including a tone's tint (a callout's text).
    for (const fg of ["ink", "ink2", "ink3"]) for (const bg of [...grounds, ...tones.map((t) => `${t}Bg`)]) check(fg, bg);
    // A tone's color as text: on its own tint (badges) and on plain surfaces (a stat's change).
    for (const t of tones) for (const bg of [`${t}Bg`, ...grounds]) check(t, bg);
    // The strongest heatmap cell: the first series color mixed into the surface.
    const mix = (a: string, b: string, t: number) => "#" + [1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * t + parseInt(b.slice(i, i + 2), 16) * (1 - t)).toString(16).padStart(2, "0")).join("");
    const heat = mix((tokens.color[name].series as string[])[0], p.surface, tokens.heat[name]);
    if (contrast(p.ink, heat) < 4.5) fails.push(`ink on the strongest heatmap cell: ${contrast(p.ink, heat).toFixed(2)}`);
    assert.deepEqual(fails, []);
  });
}

// The web's own palettes (roadmap Q11): the same rules, plus the accent as text
// on every ground and its tint, and its ink on a filled accent (a primary button).
for (const name of ["light", "dark", "mono"] as const) {
  test(`web ${name}: text is readable everywhere it's drawn, the accent included`, () => {
    const p = tokens.web.color[name] as Record<string, string>;
    const grounds = ["page", "surface", "tile"];
    const tones = ["good", "warn", "bad", "info", "accent"];
    const fails: string[] = [];
    const check = (fg: string, bg: string) => {
      const c = contrast(p[fg], p[bg]);
      if (c < 4.5) fails.push(`${fg} on ${bg}: ${c.toFixed(2)}`);
    };
    for (const fg of ["ink", "ink2", "ink3"]) for (const bg of [...grounds, ...tones.map((t) => `${t}Bg`)]) check(fg, bg);
    for (const t of tones) for (const bg of [`${t}Bg`, ...grounds]) check(t, bg);
    check("accentInk", "accent");
    const mix = (a: string, b: string, t: number) => "#" + [1, 3, 5].map((i) => Math.round(parseInt(a.slice(i, i + 2), 16) * t + parseInt(b.slice(i, i + 2), 16) * (1 - t)).toString(16).padStart(2, "0")).join("");
    const heat = mix((tokens.web.color[name].series as string[])[0], p.surface, tokens.web.heat[name]);
    if (contrast(p.ink, heat) < 4.5) fails.push(`ink on the strongest heatmap cell: ${contrast(p.ink, heat).toFixed(2)}`);
    assert.deepEqual(fails, []);
  });
}
