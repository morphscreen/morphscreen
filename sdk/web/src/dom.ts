// The DOM renderer: applies ops to the page as they stream. Containers (Card,
// Columns, Tabs, Form...) are built as they open, so their content appears
// in place; every leaf is swapped for the core's own HTML when it closes, so
// the page ends up identical to the server-rendered HTML. Finished nodes are
// never touched again.

import { enhanceCharts } from "./charts";
import { chartOutline, growChart } from "./chartmorph";
import { arrive, details, enhanceControls, stepDone, tabs } from "./controls";
import { keepIds, withPair } from "./text";
import { fadeIn, rise } from "./motion";
import type { Attrs, Op, Session, Span } from "./core";
import { enhance } from "./device";
import { enhanceInteractive } from "./interactive";
import { fieldState, fill, serialize, type Action } from "./actions";
import { allowedImage, guardImages, imageTile, type MediaOptions } from "./media";

/** Mounts an app's own component into `el`; may return a cleanup. */
export type Mount = (el: HTMLElement, props: { attrs: Attrs; html: string; text: string }) => void | (() => void);

export interface RenderOptions extends MediaOptions {
  /** Called when the user asks (a Button, a follow-up) or submits a form. */
  onAction?: (a: Action) => void;
  /** The app's own components, by name. */
  components?: Record<string, Mount>;
  /** MapLibre GL (the module, or a function that loads it) for live maps. */
  maplibre?: unknown;
  /**
   * An interactive component's state changed because the reader acted
   * (interactive.ts and fill() list the shapes), keyed by its node id.
   */
  onComponentState?: (node: string, state: unknown) => void;
}

interface Entry {
  id: string;
  type: string;
  attrs: Attrs;
  parent: Entry | null;
  /** Where this node's children go. */
  el: HTMLElement;
  /** The node's own element (null for a group: its children sit in its parent's). */
  own: HTMLElement | null;
  cards: number;
  leaf: boolean;
  closed?: boolean;
  /** Columns: charts and maps waiting for the final cell width. */
  waiting?: { e: Entry; data: any }[];
  /** Columns: what holds its place on the page until it's finished. */
  placeholder?: HTMLElement;
  /** A chart while it streams: how many rows its drawing has. */
  rows?: number;
}

const CONTAINERS = new Set(["root", "Card", "Columns", "Tabs", "Tab", "Details", "Steps", "Step", "Callout", "Form", "group"]);
const BLOCK_LEAVES = new Set(["p", "h", "quote", "code", "li", "cell"]);

function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

/**
 * A picture that doesn't load (blocked, gone, offline) shows what it stood
 * for: a person's initials in an avatar, a tile with the description
 * elsewhere, never the browser's broken-image icon.
 */
function fallbackImages(root: HTMLElement) {
  for (const img of Array.from(root.querySelectorAll("img"))) {
    const fail = () => {
      const avatar = img.parentElement?.classList.contains("avatar") ? img.parentElement : null;
      if (avatar) {
        const name = avatar.querySelector("strong")?.textContent ?? "";
        const s = document.createElement("span");
        s.textContent = name.split(/\s+/).filter(Boolean).map((w) => w[0]).join("").slice(0, 2).toUpperCase();
        img.replaceWith(s);
      } else (img.closest(".pic") ?? img).replaceWith(imageTile(img.alt, !!img.closest(".product")));
    };
    if (img.complete && img.naturalWidth === 0 && img.getAttribute("src")) fail();
    else img.addEventListener("error", fail, { once: true });
  }
}

function fromHtml(html: string): HTMLElement | null {
  const t = document.createElement("template");
  t.innerHTML = html;
  return t.content.firstElementChild as HTMLElement | null;
}

const str = (v: string | true | undefined) => (typeof v === "string" ? v : "");

/** An icon (its path on Phosphor's 256-unit grid, from the core), as the core's HTML draws it. */
function iconSvg(path: string): SVGSVGElement {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", "icon");
  svg.setAttribute("viewBox", "0 0 256 256");
  svg.setAttribute("aria-hidden", "true");
  const p = svg.appendChild(document.createElementNS("http://www.w3.org/2000/svg", "path"));
  p.setAttribute("d", path);
  return svg;
}

const parentOf = (id: string) => (id.includes(".") ? id.slice(0, id.lastIndexOf(".")) : "");

/** Spans while a block is still streaming (the core's HTML replaces them when it closes). */
function spans(target: HTMLElement, raw: Span[] | string, media: MediaOptions) {
  const list: Span[] = typeof raw === "string" ? [{ t: "text", v: raw }] : raw;
  target.textContent = "";
  const add = (parent: Node, s: Span) => {
    switch (s.t) {
      case "text":
        parent.appendChild(document.createTextNode(s.v));
        break;
      case "code":
        parent.appendChild(h("code", undefined, s.v));
        break;
      case "br":
        parent.appendChild(h("br"));
        break;
      case "img": {
        if (!allowedImage(s.src, media)) {
          parent.appendChild(imageTile(s.alt));
          break;
        }
        const i = h("img");
        i.referrerPolicy = "no-referrer";
        i.src = s.src;
        i.alt = s.alt;
        parent.appendChild(i);
        break;
      }
      case "link": {
        const a = h("a");
        a.href = s.href;
        s.c.forEach((c) => add(a, c));
        parent.appendChild(a);
        break;
      }
      case "el": {
        const e = s.type === "Badge" ? h("span", `badge ${str(s.attrs.tone) || "neutral"}`) : h("span");
        s.c.forEach((c) => add(e, c));
        parent.appendChild(e);
        break;
      }
      default: {
        const e = document.createElement(s.t);
        s.c.forEach((c) => add(e, c));
        parent.appendChild(e);
      }
    }
  };
  list.forEach((s) => add(target, s));
}

export class Renderer {
  private entries = new Map<string, Entry>();
  private tabs = 0;
  private cleanups: (() => void)[] = [];
  /** Components whose state can be set, by node id. */
  private live = new Map<string, (v: any) => void>();
  /** The state each component last showed, as JSON, so setting it again is a no-op. */
  private shown = new Map<string, string>();
  /** State that came before its component finished streaming. */
  private early = new Map<string, unknown>();

  constructor(
    private root: HTMLElement,
    private session: Session,
    private opts: RenderOptions = {},
  ) {
    this.entries.set("", { id: "", type: "root", attrs: {}, parent: null, el: root, own: root, cards: 0, leaf: false });
    root.addEventListener("click", this.onClick);
    root.addEventListener("submit", this.onSubmit, true);
  }

  apply(ops: Op[]) {
    this.applyOps(ops);
    // Charts still streaming grow by the rows that have come in, at most once a frame.
    if (this.streaming.size && !this.growSoon) {
      this.growSoon = true;
      const go = () => {
        this.growSoon = false;
        for (const e of this.streaming) this.growing(e);
      };
      if (typeof requestAnimationFrame === "function") requestAnimationFrame(go);
      else setTimeout(go, 16);
    }
  }
  private growSoon = false;

  /** Charts open on the page, drawn again as their rows arrive. */
  private streaming = new Set<Entry>();

  private applyOps(ops: Op[]) {
    for (const op of ops) {
      if (op.op === "open") this.open(op.id, parentOf(op.id), op.type, op.attrs ?? {}, op.icon);
      else if (op.op === "spans") this.spans(op.id, op.spans);
      else if (op.op === "close") this.close(op.id, op.data);
      else if (op.op === "node") {
        this.open(op.id, parentOf(op.id), op.type, op.attrs ?? {}, op.icon);
        if (op.spans !== undefined) this.spans(op.id, op.spans);
        this.close(op.id, op.data);
      }
    }
  }

  /** Sets components' state from outside (an agent's shared state), by node id. */
  applyState(states: Record<string, unknown>) {
    for (const [id, v] of Object.entries(states ?? {})) {
      const json = JSON.stringify(v);
      if (this.shown.get(id) === json) continue;
      const set = this.live.get(id);
      if (!set) {
        this.early.set(id, v);
        continue;
      }
      this.shown.set(id, json);
      set(v);
    }
  }

  private stateOut(id: string, v: unknown) {
    this.shown.set(id, JSON.stringify(v));
    this.opts.onComponentState?.(id, v);
  }

  private settable(id: string, set: (v: any) => void) {
    this.live.set(id, set);
    if (this.early.has(id)) {
      const v = this.early.get(id);
      this.early.delete(id);
      this.shown.set(id, JSON.stringify(v));
      set(v);
    }
  }

  destroy() {
    this.root.removeEventListener("click", this.onClick);
    this.root.removeEventListener("submit", this.onSubmit, true);
    this.cleanups.forEach((c) => c());
    this.cleanups = [];
  }

  private open(id: string, parentId: string, type: string, attrs: Attrs, icon?: string) {
    const parent = this.entries.get(parentId)!;
    const cards = parent.cards + (parent.type === "Card" ? 1 : 0);
    const e: Entry = { id, type, attrs, parent, el: null!, own: null, cards, leaf: false };
    // Where this node goes in its parent.
    let slot = parent.el;
    if (parent.type === "Columns") {
      slot = h("div", "cell");
      parent.el.appendChild(slot);
    }
    const place = (el: HTMLElement) => {
      if (parent.leaf) {
        slot.appendChild(el);
        return;
      }
      if (type === "Button" && parent.type !== "Columns" && parent.type !== "Tabs") {
        const last = slot.lastElementChild as HTMLElement | null;
        let actions = last && last.dataset.actions ? last : null;
        if (!actions) {
          actions = h("div", "actions");
          actions.dataset.actions = "1";
          slot.appendChild(actions);
        }
        actions.appendChild(el);
        return;
      }
      slot.appendChild(el);
    };
    if (parent.leaf) {
      // Inside a component drawn as a whole when it closes: build off-page.
      e.leaf = true;
    }
    switch (type) {
      case "Card": {
        const s = h("section", cards > 0 ? "group" : "card");
        const t = str(attrs.title), sub = str(attrs.subtitle);
        if (t || sub) {
          const head = h("header");
          if (t) {
            const ht = head.appendChild(h(cards > 0 ? "h3" : "h2"));
            ht.innerHTML = withPair(t);
            if (icon) ht.prepend(iconSvg(icon));
          }
          if (sub) head.appendChild(h("p")).innerHTML = keepIds(sub);
          s.appendChild(head);
        }
        e.el = e.own = s;
        // A top-level section rises into place as it opens.
        if (cards === 0) queueMicrotask(() => rise(s));
        break;
      }
      case "Columns": {
        // Built off-page and shown whole when it closes: its layout depends on
        // how many cells it ends up with, and cells sliding around while they
        // arrive is worse than waiting for the row.
        const cols = h("div", "cols streaming");
        const ph = h("div", "pending cols-pending");
        e.el = e.own = cols;
        e.placeholder = ph;
        place(ph);
        this.entries.set(id, e);
        return;
      }
      case "Tabs": {
        const d = h("div", "tabs");
        d.dataset.tabs = `h${++this.tabs}`;
        d.appendChild(h("div", "tablist"));
        d.appendChild(h("div", "panels"));
        e.el = e.own = d;
        break;
      }
      case "Tab": {
        const tabs = parent.own!;
        const name = tabs.dataset.tabs!;
        const k = tabs.querySelectorAll(":scope > input").length;
        const input = h("input");
        input.type = "radio";
        input.name = name;
        input.id = `${name}-${k}`;
        if (k === 0) input.setAttribute("checked", "");
        const label = h("label");
        label.innerHTML = str(attrs.title) ? withPair(str(attrs.title)) : `Tab ${k + 1}`;
        label.htmlFor = input.id;
        const list = tabs.querySelector(":scope > .tablist")!;
        const panels = tabs.querySelector(":scope > .panels")!;
        tabs.insertBefore(input, list);
        list.appendChild(label);
        const panel = h("div");
        panels.appendChild(panel);
        e.el = e.own = panel;
        this.entries.set(id, e);
        return;
      }
      case "Details": {
        const d = h("details");
        if (attrs.open === true || attrs.open === "true") d.setAttribute("open", "");
        d.appendChild(h("summary")).innerHTML = withPair(str(attrs.title));
        e.el = e.own = d;
        break;
      }
      case "Steps":
        e.el = e.own = h("ol", "steps");
        break;
      case "Step": {
        const li = h("li", str(attrs.status) || "todo");
        li.appendChild(h("strong")).innerHTML = withPair(str(attrs.title));
        if (str(attrs.subtitle).trim()) li.appendChild(h("small")).innerHTML = keepIds(str(attrs.subtitle));
        e.el = e.own = li;
        break;
      }
      case "Callout": {
        const a = h("aside", `callout ${str(attrs.tone) || "info"}`);
        if (str(attrs.title)) a.appendChild(h("strong")).innerHTML = withPair(str(attrs.title));
        e.el = e.own = a;
        break;
      }
      case "Form": {
        const f = h("form", "form");
        f.method = "post";
        f.enctype = "multipart/form-data";
        e.el = e.own = f;
        // What the reader has typed so far is the form's state.
        const typed = (ev: Event) => {
          if ((ev.target as HTMLInputElement).type !== "file") this.stateOut(id, { fields: fieldState(f) });
        };
        f.addEventListener("input", typed);
        f.addEventListener("change", typed);
        this.cleanups.push(() => {
          f.removeEventListener("input", typed);
          f.removeEventListener("change", typed);
        });
        break;
      }
      case "group":
        // Its children sit where it is (a cell, inside Columns).
        e.el = slot;
        e.own = null;
        break;
      // ---- Markdown blocks ----
      case "p":
        e.el = e.own = h("p");
        break;
      case "h": {
        const level = Math.min(6, Math.max(1, Number(attrs.level || 1)));
        e.el = e.own = h(`h${level}` as "h1");
        break;
      }
      case "quote":
        e.el = e.own = h("blockquote");
        break;
      case "code": {
        const pre = h("pre");
        pre.appendChild(h("code"));
        e.el = e.own = pre;
        break;
      }
      case "hr":
        e.el = e.own = h("hr");
        break;
      case "ul":
      case "ol":
        e.el = e.own = h(type);
        break;
      case "li":
        e.el = e.own = h("li", attrs.task === "done" ? "task done" : attrs.task === "open" ? "task" : undefined);
        break;
      case "table": {
        const wrap = h("div", "table");
        wrap.tabIndex = 0;
        // Shown with its first body row: a header alone takes column widths
        // the rows then change.
        wrap.hidden = true;
        const t = h("table");
        t.appendChild(h("thead"));
        t.appendChild(h("tbody"));
        wrap.appendChild(t);
        e.el = wrap;
        e.own = wrap;
        break;
      }
      case "row": {
        const table = parent.own!.querySelector("table")!;
        const tr = h("tr");
        (attrs.head ? table.tHead! : table.tBodies[0]).appendChild(tr);
        if (!attrs.head) parent.own!.hidden = false;
        e.el = e.own = tr;
        this.entries.set(id, e);
        return;
      }
      case "cell": {
        const head = !!parent.attrs.head;
        e.el = e.own = h(head ? "th" : "td");
        parent.el.appendChild(e.own);
        this.entries.set(id, e);
        return;
      }
      default: {
        // A component drawn whole when it closes: a placeholder until then;
        // its children (if any) are built off-page.
        const ph = h(type === "Chart" || type === "Map" ? "figure" : "div", "pending");
        ph.dataset.type = type;
        // A chart's placeholder outlines its kind until its first rows arrive.
        if (type === "Chart") chartOutline(ph, str(attrs.type).toLowerCase() || "bar");
        if (type === "Chart" && !parent.leaf) this.streaming.add(e);
        e.own = ph;
        e.el = h("div");
        e.leaf = true;
        place(ph);
        this.entries.set(id, e);
        return;
      }
    }
    if (e.own) place(e.own);
    this.entries.set(id, e);
  }

  private spans(id: string, list: Span[] | string) {
    const e = this.entries.get(id);
    if (!e) return;
    const target = e.type === "code" ? (e.own!.firstElementChild as HTMLElement) : e.own!;
    if (target) spans(target, list, this.opts);
    // A body cell takes its size classes as its text arrives (the core's cell_class),
    // so nothing re-flows when the cell or its table closes.
    if (e.type === "cell" && target?.tagName === "TD") {
      const n = [...(target.textContent ?? "")].length;
      target.classList.toggle("wide", n > 12);
      target.classList.toggle("long", n > 32);
    }
  }

  private close(id: string, data: any) {
    const e = this.entries.get(id);
    if (!e) return;
    e.closed = true;
    this.streaming.delete(e);
    if (e.type === "Columns") return this.closeColumns(e);
    // A chart or map is drawn at its cell's width, known when its Columns close.
    if ((e.type === "Chart" || e.type === "Map") && !e.parent?.leaf) {
      for (let a = e.parent; a; a = a.parent)
        if (a.type === "Columns" && !a.closed) {
          (a.waiting ??= []).push({ e, data });
          return;
        }
    }
    if (e.type === "table") {
      e.own!.hidden = false;
      // Body cells came with their column's alignment so far; the final one
      // also covers the header and any column a later row changed.
      const align = (data?.align as string[] | undefined) ?? [];
      e.own!.querySelectorAll("tr").forEach((tr) =>
        [...tr.children].forEach((c, k) => {
          c.classList.toggle("num", align[k] === "right");
          if (!c.classList.length) c.removeAttribute("class");
        }),
      );
      return;
    }
    // A form can be filled in once all its fields are there.
    if (e.type === "Form" && e.own instanceof HTMLFormElement) {
      const f = e.own;
      this.settable(id, (v: { fields?: Record<string, unknown> }) => fill(f, v?.fields ?? {}));
    }
    // Containers get their motion when complete: details open with a morph, tabs slide, a done step draws its check.
    if (e.own && !e.parent?.leaf) {
      const off = e.type === "Details" ? details(e.own as HTMLDetailsElement) : e.type === "Tabs" ? tabs(e.own) : undefined;
      if (off) this.cleanups.push(off);
      if (e.type === "Step") stepDone(e.own);
    }
    if (CONTAINERS.has(e.type) || e.type === "ul" || e.type === "ol" || e.type === "row" || e.type === "hr") return;
    if (e.parent?.leaf) return;
    if (BLOCK_LEAVES.has(e.type) || !CONTAINERS.has(e.type)) this.swap(e, data);
  }

  /** A chart still streaming, drawn again when it has more complete rows, its shapes morphing on. */
  private growing(chart: Entry) {
    if (chart.closed || !chart.own) return;
    // A chart in Columns is drawn at its cell's width, known when they close.
    for (let a = chart.parent; a; a = a.parent) if (a.type === "Columns" && !a.closed) return;
    const html = this.session.nodeHtml(chart.id);
    const rows = Number(html.match(/data-n="(\d+)"/)?.[1] ?? 0);
    if (!html || rows <= (chart.rows ?? 0)) return;
    chart.rows = rows;
    const el = growChart(chart.own, html);
    if (el) chart.own = el;
  }

  /** Replaces a finished leaf with the core's HTML for it. */
  private swap(e: Entry, data: any) {
    const custom = this.opts.components?.[e.type];
    if (custom && !BLOCK_LEAVES.has(e.type)) {
      const el = h("div", "custom");
      el.dataset.type = e.type;
      e.own!.replaceWith(el);
      e.own = el;
      const off = custom(el, { attrs: e.attrs, html: e.el.innerHTML, text: e.el.textContent ?? "" });
      if (typeof off === "function") this.cleanups.push(off);
      return;
    }
    const html = this.session.nodeHtml(e.id);
    // A chart morphs from what it showed while streaming (or rises from its baseline).
    const el = e.type === "Chart" && e.own ? growChart(e.own, html) : fromHtml(html);
    if (!el || !e.own) return;
    if (e.type === "cell" && e.own.classList.contains("num")) el.classList.add("num");
    guardImages(el, this.opts);
    el.dataset.msType = e.type;
    el.dataset.msId = e.id;
    const wasPending = e.own.classList.contains("pending");
    if (el !== e.own && !el.isConnected) e.own.replaceWith(el);
    e.own = el;
    // A component that waited behind a placeholder fades in where it stood.
    if (wasPending && e.type !== "Chart") fadeIn(el);
    fallbackImages(el);
    if (el.matches("figure.chart, .chart-fit") || el.querySelector("figure.chart")) this.chartLive(e, el, []);
    // Our controls over the native ones; numbers, bars and arcs arrive moving.
    const controls = enhanceControls(el, e.type);
    if (controls) this.cleanups.push(controls);
    if (wasPending) arrive(el, e.type);
    const live = enhanceInteractive(el, e.type, (a) => this.opts.onAction?.(a), (v) => this.stateOut(e.id, v));
    if (live) {
      this.cleanups.push(live.off);
      if (live.set) this.settable(e.id, live.set);
      return;
    }
    const off = enhance(el, e.type, e.attrs, data, this.opts);
    if (off) this.cleanups.push(off);
  }

  /** A chart answers the pointer; its legend switches series off, the core drawing it again without them. */
  private chartLive(e: Entry, el: HTMLElement, off: number[]) {
    let undo = enhanceCharts(el, {
      off,
      redraw: (hidden) => {
        const html = this.session.nodeHtmlWithout(e.id, hidden);
        if (!html || !e.own) return;
        undo();
        const next = growChart(e.own, html);
        if (!next) return;
        next.dataset.msType = e.type;
        next.dataset.msId = e.id;
        e.own = next;
        this.chartLive(e, next, hidden);
      },
    });
    this.cleanups.push(() => undo());
  }

  /** Columns get their final layout (or become a row of buttons) when they close. */
  private closeColumns(e: Entry) {
    const el = fromHtml(this.session.nodeHtml(e.id));
    if (!el || !e.own) return;
    if (!el.classList.contains("cols")) {
      guardImages(el, this.opts);
      // Buttons side by side: a row of actions, swapped whole.
      (e.placeholder ?? e.own).replaceWith(el);
      e.own = el;
      return;
    }
    e.own.className = el.className;
    const cells = Array.from(el.children);
    Array.from(e.own.children).forEach((c, k) => {
      if (cells[k]) c.className = cells[k].className;
    });
    e.placeholder?.replaceWith(e.own);
    e.placeholder = undefined;
    // Charts and maps that waited for their width, unless an outer Columns
    // is still open (then they wait for that one).
    const waiting = e.waiting ?? [];
    e.waiting = [];
    let outer: Entry | null = null;
    for (let a = e.parent; a; a = a.parent)
      if (a.type === "Columns" && !a.closed) {
        outer = a;
        break;
      }
    if (outer) (outer.waiting ??= []).push(...waiting);
    else for (const w of waiting) this.swap(w.e, w.data);
  }

  private onClick = (ev: MouseEvent) => {
    const a = (ev.target as HTMLElement).closest?.("a[href^='?ask=']") as HTMLAnchorElement | null;
    if (!a || !this.root.contains(a)) return;
    ev.preventDefault();
    const node = (a.closest("[data-ms-id]") as HTMLElement | null)?.dataset.msId ?? "";
    this.opts.onAction?.({ type: "ask", text: decodeURIComponent(a.getAttribute("href")!.slice(5)), node });
  };

  private onSubmit = (ev: Event) => {
    const form = ev.target as HTMLFormElement;
    if (!this.root.contains(form)) return;
    ev.preventDefault();
    const submitter = (ev as SubmitEvent).submitter as HTMLElement | null;
    const entry = [...this.entries.values()].find((x) => x.own === form);
    this.opts.onAction?.(serialize(form, { node: entry?.id ?? "", form: str(entry?.attrs.name), button: submitter?.textContent?.trim() ?? "" }));
  };
}
