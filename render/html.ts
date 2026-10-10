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

/** Inline components inside a table row or a sentence stay in the text, so the Markdown around them survives. */
function protectInline(src: string): string {
  return src
    .split("\n")
    .map((line) => {
      const t = line.trim();
      const inlineOnly = /^<(Badge|Button)\b/.test(t) && !t.startsWith("|");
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
  const marked = s.replace(new RegExp(`${SENTINEL}(Badge|Button)\\b([^>]*)>([\\s\\S]*?)${SENTINEL}\\/\\1>`, "g"), (_m, name, attrText, body) => {
    const tag = readOpenTag(`<${name}${attrText}>`, 0);
    parts.push(renderNode({ name, attrs: tag?.attrs ?? {}, children: [body] }, 0));
    return `\u0002${parts.length - 1}\u0002`;
  });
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
      out.push(
        `<div class="table"><table><thead><tr>${head.map((c) => `<th>${inline(c)}</th>`).join("")}</tr></thead><tbody>${body
          .map((r) => `<tr>${r.map((c) => `<td>${inline(c)}</td>`).join("")}</tr>`)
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

// ---------- charts (SVG, grayscale) ----------

const SHADES = ["#1f1f1f", "#6b6b6b", "#a3a3a3", "#c9c9c9", "#4a4a4a", "#8a8a8a"];
const num = (v: string) => {
  const t = v.replace(/[$€£₹¥,%\s]/g, "");
  const m = t.match(/^([-+]?\d*\.?\d+)([kKmMbB])?/);
  if (!m) return NaN;
  const mult = { k: 1e3, m: 1e6, b: 1e9 }[(m[2] ?? "").toLowerCase() as "k" | "m" | "b"] ?? 1;
  return Number(m[1]) * mult;
};
const fmt = (n: number) =>
  Math.abs(n) >= 1e6 ? `${+(n / 1e6).toFixed(1)}M` : Math.abs(n) >= 1e3 ? `${+(n / 1e3).toFixed(1)}k` : `${+n.toFixed(2)}`;

function chart(attrs: Record<string, string | true>, text: string): string {
  const rows = text.split("\n").map((l) => l.trim()).filter((l) => l.startsWith("|"));
  const hasSep = rows.length > 1 && /^\|?\s*:?-{2,}/.test(rows[1]);
  if (!rows.length) return "";
  const head = cells(rows[0]);
  const data = rows.slice(hasSep ? 2 : 1).map(cells);
  const labels = data.map((r) => r[0]);
  const series = head.slice(1).map((name, k) => ({ name, values: data.map((r) => num(r[k + 1] ?? "")) }));
  const type = String(attrs.type ?? "bar").toLowerCase();
  const title = attrs.title ? `<figcaption>${esc(String(attrs.title))}</figcaption>` : "";
  const legend =
    series.length > 1 || ["pie", "donut"].includes(type)
      ? `<ul class="legend">${(["pie", "donut"].includes(type) ? labels : series.map((s) => s.name))
          .map((n, k) => `<li><svg width="10" height="10"><rect width="10" height="10" fill="${SHADES[k % SHADES.length]}"/></svg>${esc(n)}</li>`)
          .join("")}</ul>`
      : "";
  const W = 640, H = 260, L = 48, R = 12, T = 12, B = 34;
  const all = series.flatMap((s) => s.values).filter(Number.isFinite);
  let svg = "";
  if (type === "pie" || type === "donut") {
    const vals = series[0]?.values.map((v) => (Number.isFinite(v) && v > 0 ? v : 0)) ?? [];
    const total = vals.reduce((a, b) => a + b, 0) || 1;
    let a0 = -Math.PI / 2;
    const cx = W / 2, cy = H / 2, r = 110, ri = type === "donut" ? 62 : 0;
    const paths = vals.map((v, k) => {
      const a1 = a0 + (2 * Math.PI * v) / total;
      const large = a1 - a0 > Math.PI ? 1 : 0;
      const p = (rad: number, ang: number) => `${(cx + rad * Math.cos(ang)).toFixed(1)},${(cy + rad * Math.sin(ang)).toFixed(1)}`;
      const d = ri
        ? `M${p(r, a0)}A${r},${r} 0 ${large} 1 ${p(r, a1)}L${p(ri, a1)}A${ri},${ri} 0 ${large} 0 ${p(ri, a0)}Z`
        : `M${cx},${cy}L${p(r, a0)}A${r},${r} 0 ${large} 1 ${p(r, a1)}Z`;
      a0 = a1;
      return `<path d="${d}" fill="${SHADES[k % SHADES.length]}" stroke="#fff" stroke-width="1.5"/>`;
    });
    svg = paths.join("");
  } else if (type === "radar") {
    const cx = W / 2, cy = H / 2, r = 105, n = labels.length || 1, max = Math.max(...all, 1);
    const pt = (k: number, v: number) => {
      const ang = -Math.PI / 2 + (2 * Math.PI * k) / n;
      return `${(cx + (r * v * Math.cos(ang)) / max).toFixed(1)},${(cy + (r * v * Math.sin(ang)) / max).toFixed(1)}`;
    };
    const grid = [0.33, 0.66, 1].map((f) => `<polygon points="${labels.map((_, k) => pt(k, max * f)).join(" ")}" fill="none" stroke="#e2e2e2"/>`).join("");
    const axes = labels.map((lab, k) => {
      const [x, y] = pt(k, max * 1.16).split(",");
      return `<text x="${x}" y="${y}" text-anchor="middle">${esc(lab)}</text>`;
    }).join("");
    svg = grid + axes + series.map((s, j) => `<polygon points="${s.values.map((v, k) => pt(k, Number.isFinite(v) ? v : 0)).join(" ")}" fill="${SHADES[j % SHADES.length]}" fill-opacity="0.25" stroke="${SHADES[j % SHADES.length]}" stroke-width="1.5"/>`).join("");
  } else {
    const horizontal = type === "horizontal";
    const stacked = type === "stacked";
    const sums = labels.map((_, i) => series.reduce((a, s) => a + (Number.isFinite(s.values[i]) ? Math.max(0, s.values[i]) : 0), 0));
    const max = Math.max(...(stacked ? sums : all), 0) || 1;
    const min = Math.min(0, ...all.filter(Number.isFinite));
    const span = max - min || 1;
    const pw = W - L - R, ph = H - T - B;
    const y = (v: number) => T + ph - ((v - min) / span) * ph;
    const ticks = [0, 0.25, 0.5, 0.75, 1].map((f) => min + f * span);
    let body = "";
    if (horizontal) {
      const bh = ph / Math.max(labels.length, 1);
      body += labels.map((lab, i) => {
        let x0 = 0;
        return series.map((s, j) => {
          const v = Number.isFinite(s.values[i]) ? Math.max(0, s.values[i]) : 0;
          const w = (v / max) * (pw - 60);
          const h = (bh * 0.7) / series.length;
          const yy = T + i * bh + bh * 0.15 + j * h;
          const rect = `<rect x="${L + 60 + x0}" y="${yy.toFixed(1)}" width="${w.toFixed(1)}" height="${h.toFixed(1)}" fill="${SHADES[j % SHADES.length]}"/>`;
          return rect;
        }).join("") + `<text x="${L + 54}" y="${(T + i * bh + bh / 2 + 4).toFixed(1)}" text-anchor="end">${esc(lab)}</text>`;
      }).join("");
    } else {
      body += ticks.map((t) => `<line x1="${L}" x2="${W - R}" y1="${y(t).toFixed(1)}" y2="${y(t).toFixed(1)}" stroke="#ececec"/><text x="${L - 6}" y="${(y(t) + 4).toFixed(1)}" text-anchor="end">${fmt(t)}</text>`).join("");
      const bw = pw / Math.max(labels.length, 1);
      const every = Math.ceil(labels.length / 12);
      body += labels.map((lab, i) => (i % every ? "" : `<text x="${(L + bw * i + bw / 2).toFixed(1)}" y="${H - B + 16}" text-anchor="middle">${esc(lab.length > 10 ? lab.slice(0, 9) + "…" : lab)}</text>`)).join("");
      if (type === "line" || type === "area" || type === "scatter") {
        body += series.map((s, j) => {
          const pts = s.values.map((v, i) => (Number.isFinite(v) ? `${(L + bw * i + bw / 2).toFixed(1)},${y(v).toFixed(1)}` : "")).filter(Boolean);
          const color = SHADES[j % SHADES.length];
          if (type === "scatter") return pts.map((p) => `<circle cx="${p.split(",")[0]}" cy="${p.split(",")[1]}" r="3.5" fill="${color}"/>`).join("");
          const area = type === "area" && pts.length ? `<polygon points="${pts[0].split(",")[0]},${y(Math.max(min, 0))} ${pts.join(" ")} ${pts[pts.length - 1].split(",")[0]},${y(Math.max(min, 0))}" fill="${color}" fill-opacity="0.18"/>` : "";
          return `${area}<polyline points="${pts.join(" ")}" fill="none" stroke="${color}" stroke-width="2"/>`;
        }).join("");
      } else {
        body += labels.map((_, i) => {
          let acc = 0;
          return series.map((s, j) => {
            const v = Number.isFinite(s.values[i]) ? s.values[i] : 0;
            const w = stacked ? bw * 0.62 : (bw * 0.7) / series.length;
            const x = stacked ? L + bw * i + bw * 0.19 : L + bw * i + bw * 0.15 + j * w;
            // Stacked bars sit on the previous segment; plain bars span 0 to v.
            const from = stacked ? acc : 0;
            const to = stacked ? acc + Math.max(0, v) : v;
            if (stacked) acc += Math.max(0, v);
            const top = y(Math.max(from, to));
            const height = Math.abs(y(from) - y(to));
            return `<rect x="${x.toFixed(1)}" y="${top.toFixed(1)}" width="${Math.max(w - 2, 1).toFixed(1)}" height="${height.toFixed(1)}" fill="${SHADES[j % SHADES.length]}"/>`;
          }).join("");
        }).join("");
      }
    }
    svg = body;
  }
  const axisX = attrs.x ? `<span class="axis">${esc(String(attrs.x))}</span>` : "";
  return `<figure class="chart">${title}<svg viewBox="0 0 ${W} ${H}" role="img" aria-label="${esc(String(attrs.title ?? type + " chart"))}">${svg}</svg>${legend}${axisX}</figure>`;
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

function textOf(n: Node): string {
  return n.children.map((c) => (typeof c === "string" ? c : "")).join("");
}

function children(n: Node, depth: number): string {
  return n.children.map((c) => (typeof c === "string" ? markdown(c, depth) : renderNode(c, depth))).join("\n");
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
      const h = Math.min(2 + depth, 4);
      const header = a.title || a.subtitle ? `<header>${a.title ? `<h${h}>${s("title")}</h${h}>` : ""}${a.subtitle ? `<p>${s("subtitle")}</p>` : ""}</header>` : "";
      return `<section class="card${depth ? " nested" : ""}">${header}${children(n, depth + 1)}</section>`;
    }
    case "Columns":
      return `<div class="cols">${n.children
        .map((c) => (typeof c === "string" ? (c.trim() ? `<div>${markdown(c, depth)}</div>` : "") : `<div>${renderNode(c, depth)}</div>`))
        .join("")}</div>`;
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
      return `<div class="stat"><span class="label">${s("label")}</span><span class="value">${s("value")}</span>${ch ? `<span class="change ${dir}">${esc(ch)}</span>` : ""}${a.note ? `<span class="note">${s("note")}</span>` : ""}</div>`;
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

export function render(answer: string): string {
  tabsCounter = 0;
  return children(parse(protectInline(unwrap(answer))), 0);
}

export const css = readFileSync(join(here, "theme.css"), "utf8");
