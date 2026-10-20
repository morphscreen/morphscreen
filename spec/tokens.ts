// The design tokens (spec/tokens.json) as each platform's code. Run it after
// changing the tokens; test/tokens.test.ts fails while the files are stale.
//   node spec/tokens.ts
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = join(here, "..");

type TypeStep = { size: number; line: number; weight?: number; apple: string };
export type Tokens = {
  font: { web: { sans: string; mono: string }; apple: { sans: string; mono: string }; android: { sans: string; mono: string } };
  type: Record<string, TypeStep | string>;
  space: Record<string, number | string>;
  radius: Record<string, number | string>;
  motion: { fast: number; base: number; slow: number; ease: number[] };
  heat: Record<"light" | "dark" | "mono", number>;
  color: Record<"light" | "dark" | "mono", Record<string, string | string[]>>;
  /** The web's own look (roadmap Q11), over the shared tokens for render/tokens.css only, until phase M. */
  web: {
    font: { sans: string; mono: string };
    type: Record<string, { size: number; line: number } | string>;
    radius: Record<string, number | string>;
    spring: { ease: number[] };
    shadow: Record<"light" | "dark" | "mono", string[]>;
    heat: Record<"light" | "dark" | "mono", number>;
    color: Record<"light" | "dark" | "mono", Record<string, string | string[]>>;
  };
};

export const tokens: Tokens = JSON.parse(readFileSync(join(here, "tokens.json"), "utf8"));

/** The color keys, in the order the platforms list them. */
export const colorKeys = Object.keys(tokens.color.light).filter((k) => k !== "series");
const steps = () => Object.entries(tokens.type).filter((e): e is [string, TypeStep] => typeof e[1] === "object");
const scale = (o: Record<string, number | string>) => Object.entries(o).filter((e): e is [string, number] => typeof e[1] === "number");
const kebab = (k: string) => k.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`).replace(/([a-z])(\d)/g, "$1-$2");
const hex = (s: string) => s.replace("#", "").toUpperCase();
const header = (c: string) => `${c} Generated from spec/tokens.json by \`node spec/tokens.ts\`: edit that file, not this one.\n`;

function css(): string {
  const t = tokens, w = t.web;
  // The web palette has the shared keys and its own (the accent).
  const vars = (p: Record<string, string | string[]>, name: "light" | "dark" | "mono") => [
    ...Object.keys(p).filter((k) => k !== "series").map((k) => `--${kebab(k)}: ${p[k]};`),
    ...(p.series as string[]).map((c, i) => `--c${i + 1}: ${c};`),
    `--heat-max: ${Math.round(w.heat[name] * 100)}%;`,
    `--shadow-1: ${w.shadow[name][0]};`,
    `--shadow-2: ${w.shadow[name][1]};`,
  ];
  const webSteps = Object.entries(w.type).filter((e): e is [string, { size: number; line: number }] => typeof e[1] === "object");
  const block = (sel: string, lines: string[], indent = "") => `${indent}${sel} {\n${lines.map((l) => `${indent}  ${l}`).join("\n")}\n${indent}}\n`;
  const base = [
    `--font: ${w.font.sans};`,
    `--mono: ${w.font.mono};`,
    ...scale(t.space).map(([k, v]) => `--${k}: ${v}px;`),
    `--r: ${w.radius.r}px; --r-ctl: ${w.radius.ctl}px; --r-sm: ${w.radius.sm}px;`,
    ...webSteps.map(([k, s]) => `--t-${k}: ${s.size}px; --lh-${k}: ${s.line}px;`),
    `--dur-fast: ${t.motion.fast}ms; --dur: ${t.motion.base}ms; --dur-slow: ${t.motion.slow}ms;`,
    `--ease: cubic-bezier(${t.motion.ease.join(", ")});`,
    `--spring: cubic-bezier(${w.spring.ease.join(", ")});`,
    ...vars(w.color.light, "light"),
  ];
  return (
    header("/*").replace("\n", " */\n") +
    block(":root", base) +
    `@media (prefers-color-scheme: dark) {\n${block(':root:not([data-theme="light"]):not([data-theme="mono"])', [...vars(w.color.dark, "dark"), "color-scheme: dark;"], "  ")}}\n` +
    block(':root[data-theme="dark"]', [...vars(w.color.dark, "dark"), "color-scheme: dark;"]) +
    block(':root[data-theme="mono"]', [...vars(w.color.mono, "mono"), "color-scheme: light;"])
  );
}

function swift(): string {
  const t = tokens;
  const palette = (name: "light" | "dark" | "mono", p: Record<string, string | string[]>) =>
    `    static let ${name} = Palette(\n${colorKeys.map((k) => `        ${k}: 0x${hex(p[k] as string)},`).join("\n")}\n        series: [${(p.series as string[]).map((c) => `0x${hex(c)}`).join(", ")}],\n        heatMax: ${t.heat[name]}\n    )`;
  return `${header("//")}
import SwiftUI

enum Tokens {
    struct Palette {
${colorKeys.map((k) => `        let ${k}: UInt32`).join("\n")}
        let series: [UInt32]
        /// The strongest tint a heatmap cell gets, so its text stays readable.
        let heatMax: Double
    }

${palette("light", t.color.light)}
${palette("dark", t.color.dark)}
${palette("mono", t.color.mono)}

    // Spacing scale and corners, in points.
${scale(t.space).map(([k, v]) => `    static let ${k}: CGFloat = ${v}`).join("\n")}
    static let radius: CGFloat = ${t.radius.r}
    static let radiusSmall: CGFloat = ${t.radius.sm}

    /// Type: Dynamic Type styles, so text follows the reader's size setting.
    enum Fonts {
${steps().map(([k, s]) => `        static let ${k}: Font = ${s.apple === "footnote" && k === "mono" ? ".system(.footnote, design: .monospaced)" : `.${s.apple}`}${s.weight && !["headline"].includes(s.apple) ? ".weight(.semibold)" : ""}`).join("\n")}
    }

    // Motion, in seconds, and the easing curve's control points.
    static let fast = ${t.motion.fast / 1000}
    static let base = ${t.motion.base / 1000}
    static let slow = ${t.motion.slow / 1000}
    static let ease = (${t.motion.ease.map((n) => n.toFixed(1)).join(", ")})
}
`;
}

function kotlin(): string {
  const t = tokens;
  const palette = (name: "light" | "dark" | "mono", p: Record<string, string | string[]>) =>
    `    val ${name} = Palette(\n${colorKeys.map((k) => `        ${k} = 0xFF${hex(p[k] as string)},`).join("\n")}\n        series = listOf(${(p.series as string[]).map((c) => `0xFF${hex(c)}`).join(", ")}),\n        heatMax = ${t.heat[name]}f,\n    )`;
  return `${header("//")}
package com.morphscreen.ui

import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

internal object Tokens {
    class Palette(
${colorKeys.map((k) => `        val ${k}: Long,`).join("\n")}
        val series: List<Long>,
        /** The strongest tint a heatmap cell gets, so its text stays readable. */
        val heatMax: Float,
    )

${palette("light", t.color.light)}
${palette("dark", t.color.dark)}
${palette("mono", t.color.mono)}

    // Spacing scale and corners.
${scale(t.space).map(([k, v]) => `    val ${k} = ${v}.dp`).join("\n")}
    val radius = ${t.radius.r}.dp
    val radiusSmall = ${t.radius.sm}.dp

    /** Type: size and line height in sp. */
    object Styles {
${steps().map(([k, s]) => `        val ${k} = TextStyle(fontSize = ${s.size}.sp, lineHeight = ${s.line}.sp${s.weight ? ", fontWeight = FontWeight.SemiBold" : ""}${k === "mono" ? `, fontFamily = FontFamily.${t.font.android.mono}` : ""})`).join("\n")}
    }

    // Motion: durations in ms and the easing curve's control points.
    const val FAST = ${t.motion.fast}
    const val BASE = ${t.motion.base}
    const val SLOW = ${t.motion.slow}
    val ease = floatArrayOf(${t.motion.ease.map((n) => `${n}f`).join(", ")})
}
`;
}

export const outputs = () => ({
  [join(root, "render/tokens.css")]: css(),
  [join(root, "sdk/swift/Sources/MorphScreen/Tokens.swift")]: swift(),
  [join(root, "sdk/android/ui/src/commonMain/kotlin/com/morphscreen/ui/Tokens.kt")]: kotlin(),
});

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  for (const [path, text] of Object.entries(outputs())) {
    writeFileSync(path, text);
    console.log(`wrote ${path.slice(root.length + 1)}`);
  }
}
