// Prototype HTML renderer: a finished answer in, HTML out. No JavaScript, no
// inline styles (so it passes a strict CSP), charts as SVG drawn with
// attributes. The real one will live in the core and stream; this one exists
// to look at what models actually write.
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
type Component = { attrs: Record<string, unknown>; content: string; parent?: string };
const catalog: { components: Record<string, Component> } = JSON.parse(
  readFileSync(join(here, "../spec/catalog.json"), "utf8"),
);

type Node = { name: string; attrs: Record<string, string | true>; children: Child[] };
type Child = Node | string;

const INLINE = new Set(["Badge", "Button"]);
const SENTINEL = "\u0001";

// ---------- parsing (same rules as validator/validate.ts) ----------

function unwrap(src: string): string {
  const s = src.includes("</think>") ? src.replace(/^[\s\S]*?<\/think>\s*/, "") : src;
  const m = s.trim().match(/^```[\w-]*\n([\s\S]*?)\n```$/);
  return m ? m[1] : s;
}

/** Components inside a table row, and Badge or Button inside a sentence,
 * stay in the text, so the Markdown around them survives; inline() renders them. */
function protectInline(src: string): string {
  return src
    .split("\n")
    .map((line) => {
      const t = line.trim();
      if (t.startsWith("|")) return line.replace(/<(\/?)([A-Z][A-Za-z0-9]*)\b/g, `${SENTINEL}$1$2`);
      const inlineOnly = /^<(Badge|Button)\b/.test(t);
      if (inlineOnly && !/[^>]\s*<(Badge|Button)\b/.test(t.slice(1))) return line;
      return line.replace(/<(\/?)(Badge|Button)\b/g, `${SENTINEL}$1$2`);
    })
    .join("\n");
}

function readOpenTag(src: string, start: number) {
  let i = start + 1;
  const nm = src.slice(i).match(/^[A-Z][A-Za-z0-9]*/);
  if (!nm) return null;
  const name = nm[0];
  i += name.length;
  const attrs: Record<string, string | true> = {};
  for (;;) {
    while (i < src.length && /\s/.test(src[i])) i++;
    if (i >= src.length) return null;
    if (src.startsWith("/>", i)) return { name, attrs, selfClosing: true, end: i + 2 };
    if (src[i] === ">") return { name, attrs, selfClosing: false, end: i + 1 };
    const key = src.slice(i).match(/^[A-Za-z_][\w-]*/);
    if (!key) return null;
    i += key[0].length;
    while (src[i] === " ") i++;
    if (src[i] !== "=") {
      attrs[key[0]] = true;
      continue;
    }
    i++;
    while (src[i] === " ") i++;
    const q = src[i];
    if (q === '"' || q === "'") {
      const end = src.indexOf(q, i + 1);
      if (end < 0) return null;
      attrs[key[0]] = src.slice(i + 1, end);
      i = end + 1;
    } else if (q === "{") {
      const end = src.indexOf("}", i + 1);
      if (end < 0) return null;
      attrs[key[0]] = src.slice(i + 1, end).trim().replace(/^["']|["']$/g, "");
      i = end + 1;
    } else {
      const bare = src.slice(i).match(/^[^\s/>]+/);
      if (!bare) return null;
      attrs[key[0]] = bare[0];
      i += bare[0].length;
    }
  }
}

function parse(src: string): Node {
  const root: Node = { name: "#root", attrs: {}, children: [] };
  const stack: Node[] = [root];
  let text = "";
  const flush = () => {
    if (text) stack[stack.length - 1].children.push(text);
    text = "";
  };
  let i = 0;
  let lineStart = true;
  while (i < src.length) {
    if (lineStart && src.startsWith("```", i)) {
      const end = src.indexOf("\n```", i + 3);
      const stop = end < 0 ? src.length : (src.indexOf("\n", end + 4) + 1 || src.length);
      text += src.slice(i, stop);
      i = stop;
      lineStart = true;
      continue;
    }
    const c = src[i];
    if (c === "<" && src[i + 1] === "/" && /[A-Z]/.test(src[i + 2] ?? "")) {
      const end = src.indexOf(">", i);
      if (end > 0) {
        flush();
        const name = src.slice(i + 2, end).trim();
        const d = stack.map((n) => n.name).lastIndexOf(name);
        if (d > 0) stack.length = d;
        i = end + 1;
        lineStart = false;
        continue;
      }
    }
    if (c === "<" && /[A-Z]/.test(src[i + 1] ?? "")) {
      const tag = readOpenTag(src, i);
      if (tag) {
        flush();
        const node: Node = { name: tag.name, attrs: tag.attrs, children: [] };
        stack[stack.length - 1].children.push(node);
        const isVoid = tag.selfClosing || catalog.components[tag.name]?.content === "none";
        if (!isVoid) stack.push(node);
        i = tag.end;
        lineStart = false;
        continue;
      }
    }
    text += c;
    lineStart = c === "\n";
    i++;
  }
  flush();
  return root;
}

// ---------- Markdown (the format's subset) ----------

const esc = (s: string) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function inline(s: string): string {
  // Inline components first, protected from escaping.
  const parts: string[] = [];
  const keep = (html: string) => {
    parts.push(html);
    return `\u0002${parts.length - 1}\u0002`;
  };
  const marked = s
    // <Name ...>body</Name>
    .replace(new RegExp(`${SENTINEL}([A-Z][A-Za-z0-9]*)\\b([^>]*?)(?<!/)>([\\s\\S]*?)${SENTINEL}\\/\\1>`, "g"), (_m, name, attrText, body) => {
      const tag = readOpenTag(`<${name}${attrText}>`, 0);
      return keep(renderNode({ name, attrs: tag?.attrs ?? {}, children: [body] }, 0));
    })
    // <Name ... /> and void components written without the slash
    .replace(new RegExp(`${SENTINEL}([A-Z][A-Za-z0-9]*)\\b([^>]*?)/?>`, "g"), (_m, name, attrText) => {
      const tag = readOpenTag(`<${name}${attrText}/>`, 0);
      return keep(renderNode({ name, attrs: tag?.attrs ?? {}, children: [] }, 0));
    })
    // A stray closing tag left over
    .replace(new RegExp(`${SENTINEL}\\/[A-Z][A-Za-z0-9]*>`, "g"), "");
  let out = esc(marked.replace(new RegExp(SENTINEL, "g"), "<"));
  out = out
    .replace(/!\[([^\]]*)\]\(([^)\s]+)[^)]*\)/g, (_m, alt, src) => `<img src="${src}" alt="${alt}" loading="lazy">`)
    .replace(/\[([^\]]+)\]\(([^)\s]+)[^)]*\)/g, (_m, t, href) => `<a href="${href}">${t}</a>`)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/(^|[^*\w])\*([^*\n]+)\*/g, "$1<em>$2</em>")
    .replace(/(^|\W)_([^_\n]+)_(?=\W|$)/g, "$1<em>$2</em>");
  return out.replace(/\u0002(\d+)\u0002/g, (_m, k) => parts[Number(k)]);
}

function cells(line: string): string[] {
  return line.trim().replace(/^\||\|$/g, "").split("|").map((c) => c.trim());
}

function markdown(text: string, depth: number): string {
  const lines = text.split("\n");
  const out: string[] = [];
  let para: string[] = [];
  const endPara = () => {
    if (para.length) out.push(`<p>${inline(para.join(" "))}</p>`);
    para = [];
  };
  for (let i = 0; i < lines.length; i++) {
    const raw = lines[i];
    const l = raw.trim();
    if (!l) {
      endPara();
      continue;
    }
    if (l.startsWith("```")) {
      endPara();
      const body: string[] = [];
      i++;
      while (i < lines.length && !lines[i].trim().startsWith("```")) body.push(lines[i++]);
      out.push(`<pre><code>${esc(body.join("\n"))}</code></pre>`);
      continue;
    }
    const h = l.match(/^(#{1,6})\s+(.*)$/);
    if (h) {
      endPara();
      const level = Math.min(6, h[1].length + Math.min(depth, 2));
      out.push(`<h${level}>${inline(h[2])}</h${level}>`);
      continue;
    }
    if (/^(---|\*\*\*|___)$/.test(l)) {
      endPara();
      out.push("<hr>");
      continue;
    }
    if (l.startsWith("|")) {
      endPara();
      const rows: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith("|")) rows.push(lines[i++].trim());
      i--;
      const hasSep = rows.length > 1 && /^\|?\s*:?-{2,}/.test(rows[1]);
      const head = cells(rows[0]);
      const body = rows.slice(hasSep ? 2 : 1).map(cells);
      // A column whose cells are all numbers aligns right, header included.
      const numeric = head.map((_, k) => body.length > 0 && body.every((r) => /^[-+]?[$€£₹¥]?\s?[-+]?\d[\d,.]*\s?(%|[kKmMbB]|ms|s|h|x)?$/.test((r[k] ?? "").trim())));
      const c = (k: number) => (numeric[k] ? ' class="num"' : "");
      out.push(
        `<div class="table"><table><thead><tr>${head.map((h, k) => `<th${c(k)}>${inline(h)}</th>`).join("")}</tr></thead><tbody>${body
          .map((r) => `<tr>${r.map((v, k) => `<td${c(k)}>${inline(v)}</td>`).join("")}</tr>`)
          .join("")}</tbody></table></div>`,
      );
      continue;
    }
    const li = l.match(/^([-*+]|\d+[.)])\s+(.*)$/);
    if (li) {
      endPara();
      const ordered = /\d/.test(li[1]);
      const items: string[] = [];
      while (i < lines.length) {
        const m = lines[i].trim().match(/^([-*+]|\d+[.)])\s+(.*)$/);
        if (!m) break;
        const task = m[2].match(/^\[( |x|X)\]\s+(.*)$/);
        items.push(task ? `<li class="task${task[1] === " " ? "" : " done"}">${inline(task[2])}</li>` : `<li>${inline(m[2])}</li>`);
        i++;
      }
      i--;
      out.push(`<${ordered ? "ol" : "ul"}>${items.join("")}</${ordered ? "ol" : "ul"}>`);
      continue;
    }
    if (l.startsWith(">")) {
      endPara();
      const q: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith(">")) q.push(lines[i++].trim().replace(/^>\s?/, ""));
      i--;
      out.push(`<blockquote>${inline(q.join(" "))}</blockquote>`);
      continue;
    }
    para.push(l);
  }
  endPara();
  return out.join("\n");
}

// ---------- charts (SVG; colors come from the theme through classes) ----------

const num = (v: string) => {
  const t = v.replace(/[$€£₹¥,%\s]/g, "");
  const m = t.match(/^([-+]?\d*\.?\d+)([kKmMbB])?/);
  if (!m) return NaN;
  const mult = { k: 1e3, m: 1e6, b: 1e9 }[(m[2] ?? "").toLowerCase() as "k" | "m" | "b"] ?? 1;
  return Number(m[1]) * mult;
};
const fmt = (n: number) =>
  Math.abs(n) >= 1e6 ? `${+(n / 1e6).toFixed(1)}M` : Math.abs(n) >= 1e3 ? `${+(n / 1e3).toFixed(1)}k` : `${+n.toFixed(2)}`;
const cls = (k: number) => `s${(k % 6) + 1}`;
const f1 = (n: number) => n.toFixed(1);

/** Round axis ticks: 0 and 4 nice steps up to at least the max. */
function niceTicks(min: number, max: number): number[] {
  const span = max - min || 1;
  const raw = span / 4;
  const mag = 10 ** Math.floor(Math.log10(raw));
  const step = [1, 2, 2.5, 5, 10].map((m) => m * mag).find((s) => s >= raw) ?? raw;
  const lo = Math.floor(min / step) * step;
  const ticks: number[] = [];
  for (let t = lo; t < max + step * 0.999; t += step) ticks.push(+t.toFixed(10));
  return ticks;
}

function chart(attrs: Record<string, string | true>, text: string): string {
  const rows = text.split("\n").map((l) => l.trim()).filter((l) => l.startsWith("|"));
  if (!rows.length) return "";
  const hasSep = rows.length > 1 && /^\|?\s*:?-{2,}/.test(rows[1]);
  const head = cells(rows[0]);
  const data = rows.slice(hasSep ? 2 : 1).map(cells);
  const labels = data.map((r) => r[0]);
  const series = head.slice(1).map((name, k) => ({ name, values: data.map((r) => num(r[k + 1] ?? "")) }));
  const type = String(attrs.type ?? "bar").toLowerCase();
  const round = type === "pie" || type === "donut";
  const caption =
    attrs.title || attrs.y
      ? `<figcaption><span>${esc(String(attrs.title ?? ""))}</span>${attrs.y ? `<span class="axis">${esc(String(attrs.y))}</span>` : ""}</figcaption>`
      : "";
  const legendNames = round ? labels : series.length > 1 ? series.map((s) => s.name) : [];
  const legend = legendNames.length
    ? `<ul class="legend">${legendNames.map((n, k) => `<li><i class="${cls(k)}"></i>${esc(n)}</li>`).join("")}</ul>`
    : "";
  // Drawn at about the width it will be shown at, so labels stay legible.
  const W = chartWidth;
  const H = round || type === "radar" ? Math.round(W * 0.45) + 40 : Math.round(W * 0.36) + 24;
  let svg = "";
  if (round) {
    const vals = series[0]?.values.map((v) => (Number.isFinite(v) && v > 0 ? v : 0)) ?? [];
    const total = vals.reduce((a, b) => a + b, 0) || 1;
    const r = Math.min(W, H) / 2 - 8;
    const cx = W / 2, cy = H / 2, ri = type === "donut" ? r * 0.6 : 0;
    let a0 = -Math.PI / 2;
    const p = (rad: number, ang: number) => `${f1(cx + rad * Math.cos(ang))},${f1(cy + rad * Math.sin(ang))}`;
    svg = vals
      .map((v, k) => {
        const a1 = a0 + (2 * Math.PI * v) / total;
        const large = a1 - a0 > Math.PI ? 1 : 0;
        const d = ri
          ? `M${p(r, a0)}A${r},${r} 0 ${large} 1 ${p(r, a1)}L${p(ri, a1)}A${ri},${ri} 0 ${large} 0 ${p(ri, a0)}Z`
          : `M${cx},${cy}L${p(r, a0)}A${r},${r} 0 ${large} 1 ${p(r, a1)}Z`;
        a0 = a1;
        return `<path class="slice ${cls(k)}" d="${d}"/>`;
      })
      .join("");
  } else if (type === "radar") {
    const cx = W / 2, cy = H / 2, r = Math.min(W, H) / 2 - 28, n = labels.length || 1;
    const max = Math.max(...series.flatMap((s) => s.values).filter(Number.isFinite), 1);
    const pt = (k: number, v: number) => {
      const ang = -Math.PI / 2 + (2 * Math.PI * k) / n;
      return `${f1(cx + (r * v * Math.cos(ang)) / max)},${f1(cy + (r * v * Math.sin(ang)) / max)}`;
    };
    svg =
      [1 / 3, 2 / 3, 1].map((f) => `<polygon class="ring" points="${labels.map((_, k) => pt(k, max * f)).join(" ")}"/>`).join("") +
      labels.map((lab, k) => {
        const [x, y] = pt(k, max * 1.18).split(",");
        return `<text x="${x}" y="${(+y + 4).toFixed(1)}" text-anchor="middle">${esc(lab)}</text>`;
      }).join("") +
      series.map((s, j) => `<polygon class="radar ${cls(j)}" points="${s.values.map((v, k) => pt(k, Number.isFinite(v) ? v : 0)).join(" ")}"/>`).join("");
  } else {
    const horizontal = type === "horizontal";
    const stacked = type === "stacked";
    const finite = series.flatMap((s) => s.values).filter(Number.isFinite);
    const sums = labels.map((_, i) => series.reduce((a, s) => a + (Number.isFinite(s.values[i]) ? Math.max(0, s.values[i]) : 0), 0));
    const lineLike = type === "line" || type === "area" || type === "scatter";
    let lo = Math.min(...finite, 0);
    let hi = Math.max(...(stacked ? sums : finite), 0);
    // Lines that never come near zero get an axis fitted to their range.
    if (lineLike && finite.length && Math.min(...finite) > 0 && Math.min(...finite) > (hi - Math.min(...finite)) * 1.5) lo = Math.min(...finite);
    const ticks = niceTicks(lo, hi || 1);
    lo = ticks[0];
    hi = ticks[ticks.length - 1];
    const L = horizontal ? Math.min(120, W * 0.3) : 40, R = 8, T = 8, B = horizontal ? 24 : 28;
    const pw = W - L - R, ph = H - T - B;
    if (horizontal) {
      const x = (v: number) => L + ((v - lo) / (hi - lo || 1)) * pw;
      const bh = ph / Math.max(labels.length, 1);
      svg =
        ticks.map((t) => `<line class="grid" x1="${f1(x(t))}" x2="${f1(x(t))}" y1="${T}" y2="${T + ph}"/><text x="${f1(x(t))}" y="${H - 6}" text-anchor="middle">${fmt(t)}</text>`).join("") +
        labels.map((lab, i) => {
          const h = Math.min(22, (bh * 0.66) / series.length);
          const top = T + i * bh + (bh - h * series.length) / 2;
          return (
            series.map((s, j) => {
              const v = Number.isFinite(s.values[i]) ? s.values[i] : 0;
              return `<rect class="${cls(j)}" x="${f1(x(Math.min(0, v)))}" y="${f1(top + j * h)}" width="${f1(Math.abs(x(v) - x(0)))}" height="${f1(h - 2)}" rx="2"/>`;
            }).join("") + `<text x="${L - 8}" y="${f1(T + i * bh + bh / 2 + 4)}" text-anchor="end">${esc(lab.length > 16 ? lab.slice(0, 15) + "…" : lab)}</text>`
          );
        }).join("");
    } else {
      const y = (v: number) => T + ph - ((v - lo) / (hi - lo || 1)) * ph;
      const bw = pw / Math.max(labels.length, 1);
      const every = Math.ceil(labels.length / Math.max(3, Math.floor(W / 75)));
      svg =
        ticks.map((t) => `<line class="${t === 0 ? "base" : "grid"}" x1="${L}" x2="${W - R}" y1="${f1(y(t))}" y2="${f1(y(t))}"/><text x="${L - 8}" y="${f1(y(t) + 4)}" text-anchor="end">${fmt(t)}</text>`).join("") +
        labels.map((lab, i) => (i % every ? "" : `<text x="${f1(L + bw * i + bw / 2)}" y="${H - 8}" text-anchor="middle">${esc(lab.length > 10 ? lab.slice(0, 9) + "…" : lab)}</text>`)).join("");
      if (lineLike) {
        svg += series.map((s, j) => {
          const pts = s.values.map((v, i) => (Number.isFinite(v) ? [L + bw * i + bw / 2, y(v)] : null)).filter((p): p is number[] => p !== null);
          if (type === "scatter") return pts.map(([px, py]) => `<circle class="${cls(j)}" cx="${f1(px)}" cy="${f1(py)}" r="4"/>`).join("");
          const line = pts.map(([px, py]) => `${f1(px)},${f1(py)}`).join(" ");
          const area = type === "area" && pts.length
            ? `<polygon class="fill ${cls(j)}" points="${f1(pts[0][0])},${f1(y(lo))} ${line} ${f1(pts[pts.length - 1][0])},${f1(y(lo))}"/>`
            : "";
          return `${area}<polyline class="${cls(j)}" points="${line}"/>`;
        }).join("");
      } else {
        svg += labels.map((_, i) => {
          let acc = 0;
          const group = stacked ? 1 : series.length;
          const w = Math.min(36, (bw * 0.64) / group);
          const start = L + bw * i + (bw - w * group) / 2;
          return series.map((s, j) => {
            const v = Number.isFinite(s.values[i]) ? s.values[i] : 0;
            const from = stacked ? acc : 0;
            const to = stacked ? acc + Math.max(0, v) : v;
            if (stacked) acc += Math.max(0, v);
            const xx = stacked ? start : start + j * w;
            return `<rect class="${cls(j)}" x="${f1(xx)}" y="${f1(y(Math.max(from, to)))}" width="${f1(Math.max(w - 2, 1))}" height="${f1(Math.abs(y(from) - y(to)))}" rx="2"/>`;
          }).join("");
        }).join("");
      }
    }
  }
  const label = esc(String(attrs.title ?? `${type} chart`));
  return `<figure class="chart">${caption}<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${label}">${svg}</svg>${legend}</figure>`;
}

// ---------- components ----------

const tone = (v: unknown, allowed: string[], fallback: string) => {
  const s = String(v ?? "").toLowerCase();
  const syn: Record<string, string> = { error: "danger", critical: "danger", warn: "warning", default: "neutral" };
  const t = syn[s] ?? s;
  return allowed.includes(t) ? t : fallback;
};
const list = (v: unknown) => String(v ?? "").split(/\s*\|\s*/).filter(Boolean);
const slug = (s: string) => s.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
let tabsCounter = 0;
let chartWidth = 600;

/** Whether any stat label would wrap at this column count (about 7px a character at label size). */
function labelsWrap(items: Child[], cols: number): boolean {
  const tile = (720 - (cols - 1) * 12) / cols - 32;
  return items.some((c) => typeof c !== "string" && String(c.attrs.label ?? "").length * 6.6 > tile);
}

/** Widest Markdown table inside a node, in columns. */
function maxTableCols(c: Child): number {
  if (typeof c === "string") {
    let max = 0;
    for (const l of c.split("\n")) if (l.trim().startsWith("|")) max = Math.max(max, cells(l).length);
    return max;
  }
  return Math.max(0, ...c.children.map(maxTableCols));
}

function textOf(n: Node): string {
  return n.children.map((c) => (typeof c === "string" ? c : "")).join("");
}

function children(n: Node, depth: number): string {
  const out: string[] = [];
  let buttons: string[] = [];
  const flush = () => {
    if (buttons.length) out.push(`<div class="actions">${buttons.join("")}</div>`);
    buttons = [];
  };
  for (const c of n.children) {
    if (typeof c === "string") {
      if (!c.trim()) continue;
      flush();
      out.push(markdown(c, depth));
    } else if (c.name === "Button") {
      buttons.push(renderNode(c, depth));
    } else {
      flush();
      out.push(renderNode(c, depth));
    }
  }
  flush();
  return out.join("\n");
}

function field(label: string, control: string, hint: unknown) {
  return `<label class="field"><span>${esc(label)}</span>${control}${hint ? `<small>${esc(String(hint))}</small>` : ""}</label>`;
}

function renderNode(n: Node, depth: number): string {
  const a = n.attrs;
  const s = (k: string) => (a[k] === undefined || a[k] === true ? "" : esc(String(a[k])));
  const name = String(a.name ?? slug(String(a.label ?? "field")));
  switch (n.name) {
    case "Card": {
      const h = depth ? 3 : 2;
      const header = a.title || a.subtitle ? `<header>${a.title ? `<h${h}>${s("title")}</h${h}>` : ""}${a.subtitle ? `<p>${s("subtitle")}</p>` : ""}</header>` : "";
      return `<section class="${depth ? "group" : "card"}">${header}${children(n, depth + 1)}</section>`;
    }
    case "Columns": {
      const items = n.children.filter((c) => typeof c !== "string" || c.trim());
      // Symmetric grids: 5 stats sit in one row, 6 items as 3x2, 7-8 as 4x2.
      const k = items.length;
      const allStats = items.every((c) => typeof c !== "string" && c.name === "Stat");
      const cols = k <= 4 ? k : k === 5 && allStats ? 5 : k === 6 || k === 9 ? 3 : 4;
      const rich = items.some((c) => typeof c === "string" || !["Stat", "Badge", "Progress", "Avatar", "Button"].includes(c.name));
      // A table with four or more columns doesn't fit half a page: stack instead.
      const wide = items.some((c) => maxTableCols(c) >= 4);
      const ncols = wide && cols > 1 ? 1 : cols;
      const saved = chartWidth;
      chartWidth = ncols >= 3 ? 280 : ncols === 2 ? 360 : saved;
      // A button next to a form field lines up with the field's control, not its hint.
      const field = items.some((c) => typeof c !== "string" && ["Input", "Select", "Date", "TextArea"].includes(c.name));
      const html = `<div class="cols n${ncols}${rich ? " rich" : ""}${field ? " with-field" : ""}${allStats && labelsWrap(items, ncols) ? " label2" : ""}">${items
        .map((c) => `<div class="cell">${typeof c === "string" ? markdown(c, depth) : renderNode(c, depth)}</div>`)
        .join("")}</div>`;
      chartWidth = saved;
      return html;
    }
    case "Column":
      return children(n, depth);
    case "Tabs": {
      const id = `t${++tabsCounter}`;
      const tabs = n.children.filter((c): c is Node => typeof c !== "string" && c.name === "Tab");
      const radios = tabs.map((t, k) => `<input type="radio" name="${id}" id="${id}-${k}"${k ? "" : " checked"}><label for="${id}-${k}">${esc(String(t.attrs.title ?? `Tab ${k + 1}`))}</label>`).join("");
      return `<div class="tabs">${radios}<div class="panels">${tabs.map((t) => `<div>${children(t, depth)}</div>`).join("")}</div></div>`;
    }
    case "Tab":
      return children(n, depth);
    case "Details":
      return `<details><summary>${s("title")}</summary>${children(n, depth)}</details>`;
    case "Steps":
      return `<ol class="steps">${n.children.filter((c): c is Node => typeof c !== "string").map((c) => renderNode(c, depth)).join("")}</ol>`;
    case "Step":
      return `<li class="${tone(a.status, ["done", "current", "todo"], "todo")}"><strong>${s("title")}</strong>${children(n, depth)}</li>`;
    case "Callout":
      return `<aside class="callout ${tone(a.tone, ["info", "success", "warning", "danger"], "info")}">${a.title ? `<strong>${s("title")}</strong>` : ""}${children(n, depth)}</aside>`;
    case "Stat": {
      const ch = String(a.change ?? "");
      const dir = /^[-−–]/.test(ch) ? "down" : ch ? "up" : "";
      // Always four parts, so a row of stats can align them on a shared grid.
      return `<div class="stat"><span class="label">${s("label")}</span><span class="value">${s("value")}</span><span class="change ${dir}">${esc(ch)}</span><span class="note">${s("note")}</span></div>`;
    }
    case "Badge":
      return `<span class="badge ${tone(a.tone, ["neutral", "info", "success", "warning", "danger"], "neutral")}">${inline(textOf(n).trim())}</span>`;
    case "Progress": {
      const max = Number(a.max ?? 100) || 100;
      return `<div class="progress">${a.label ? `<span>${s("label")}</span>` : ""}<progress value="${Number(a.value) || 0}" max="${max}"></progress><small>${s("value")}${max === 100 ? "%" : ` / ${max}`}</small></div>`;
    }
    case "Avatar": {
      const nm = String(a.name ?? "");
      const initials = nm.split(/\s+/).map((w) => w[0]).join("").slice(0, 2).toUpperCase();
      return `<div class="avatar">${a.src ? `<img src="${s("src")}" alt="">` : `<span>${esc(initials)}</span>`}<div><strong>${esc(nm)}</strong>${a.subtitle ? `<small>${s("subtitle")}</small>` : ""}</div></div>`;
    }
    case "Gallery":
      return `<div class="gallery">${markdown(textOf(n), depth)}</div>`;
    case "Chart":
      return chart(a, textOf(n));
    case "FollowUps":
      return `<nav class="followups">${textOf(n).split("\n").map((l) => l.trim().match(/^([-*+]|\d+[.)])\s+(.*)$/)?.[2]).filter(Boolean).map((q) => `<a href="?ask=${encodeURIComponent(q!)}">${inline(q!)}</a>`).join("")}</nav>`;
    case "Form":
      return `<form method="post" class="form">${children(n, depth)}</form>`;
    case "Input":
      return field(String(a.label ?? ""), `<input name="${esc(name)}" type="${tone(a.type, ["text", "email", "number", "password", "url", "tel", "search"], "text")}"${a.placeholder ? ` placeholder="${s("placeholder")}"` : ""}${a.value ? ` value="${s("value")}"` : ""}${a.required ? " required" : ""}>`, a.hint);
    case "TextArea":
      return field(String(a.label ?? ""), `<textarea name="${esc(name)}" rows="${Number(a.rows) || 3}"${a.placeholder ? ` placeholder="${s("placeholder")}"` : ""}${a.required ? " required" : ""}>${s("value")}</textarea>`, a.hint);
    case "Select":
      return field(String(a.label ?? ""), `<select name="${esc(name)}"${a.required ? " required" : ""}>${a.placeholder ? `<option value="">${s("placeholder")}</option>` : ""}${list(a.options).map((o) => `<option${String(a.value) === o ? " selected" : ""}>${esc(o)}</option>`).join("")}</select>`, a.hint);
    case "Date":
      return field(String(a.label ?? ""), `<input type="date" name="${esc(name)}"${a.value ? ` value="${s("value")}"` : ""}${a.required ? " required" : ""}>`, a.hint);
    case "Slider":
      return field(`${a.label ?? ""}`, `<input type="range" name="${esc(name)}" min="${s("min")}" max="${s("max")}"${a.step ? ` step="${s("step")}"` : ""}${a.value !== undefined ? ` value="${s("value")}"` : ""}><span class="range"><small>${s("min")}</small><small>${s("max")}</small></span>`, undefined);
    case "Checkboxes":
    case "Radio":
      return `<fieldset class="field"><legend>${s("label")}</legend>${list(a.options).map((o) => `<label class="choice"><input type="${n.name === "Radio" ? "radio" : "checkbox"}" name="${esc(name)}" value="${esc(o)}"${String(a.value) === o ? " checked" : ""}>${esc(o)}</label>`).join("")}${a.hint ? `<small>${s("hint")}</small>` : ""}</fieldset>`;
    case "Switch":
      return `<label class="switch"><input type="checkbox" role="switch" name="${esc(name)}"${a.value === true || String(a.value) === "true" ? " checked" : ""}><span>${s("label")}</span></label>`;
    case "Button": {
      const variant = tone(a.variant, ["primary", "secondary", "tertiary", "danger"], "primary");
      const label = inline(textOf(n).trim());
      if (a.href) return `<a class="btn ${variant}" href="${s("href")}">${label}</a>`;
      if (a.ask) return `<a class="btn ${variant}" href="?ask=${encodeURIComponent(String(a.ask))}">${label}</a>`;
      return `<button class="btn ${variant}">${label}</button>`;
    }
    default:
      // Unknown component: its content still shows.
      return children(n, depth);
  }
}

/** Emojis never reach the screen, whatever the model wrote. ©, ® and ™ stay. */
export function stripEmoji(s: string): string {
  return s
    .replace(/(?![\u00A9\u00AE\u2122])\p{Extended_Pictographic}(\uFE0F|\u20E3|[\u{1F3FB}-\u{1F3FF}]|\u200D\p{Extended_Pictographic}\uFE0F?)* ?/gu, "")
    .replace(/[\uFE0F\u20E3]/g, "");
}

export function render(answer: string): string {
  tabsCounter = 0;
  chartWidth = 600;
  return children(parse(protectInline(stripEmoji(unwrap(answer)))), 0);
}

export const css = readFileSync(join(here, "theme.css"), "utf8");
