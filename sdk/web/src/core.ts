// The core in the browser: the same Rust parser, validator and HTML renderer,
// compiled to WASM. A Session reads one answer; push() returns the ops.

export type Attrs = Record<string, string | true>;

export type Span =
  | { t: "text"; v: string }
  | { t: "code"; v: string }
  | { t: "strong" | "em" | "s" | "u" | "small" | "sub" | "sup" | "mark" | "kbd"; c: Span[] }
  | { t: "link"; href: string; c: Span[] }
  | { t: "img"; src: string; alt: string; credit?: Span[] }
  | { t: "br" }
  | { t: "el"; type: string; attrs: Attrs; c: Span[] };

export type Op =
  /** The parent is the id up to its last dot ("" for the root). */
  | { op: "open"; id: string; type: string; attrs?: Attrs; icon?: string }
  | { op: "spans"; id: string; spans: Span[] | string }
  | { op: "close"; id: string; data?: any }
  /** A leaf that opened and finished within one chunk: open, spans and close in one. */
  | { op: "node"; id: string; type: string; attrs?: Attrs; spans?: Span[] | string; data?: any; icon?: string }
  | { op: "diag"; line: number; cls: string; detail: string; severity: "error" | "note" }
  | { op: "end"; complete: boolean; truncated: boolean };

/** A pack of the app's own components (the same JSON as spec/packs). */
export type Pack = { name: string; version: string; components: Record<string, unknown>; aliases?: Record<string, unknown> };

interface Exports {
  memory: WebAssembly.Memory;
  hui_alloc(len: number): number;
  hui_dealloc(ptr: number, len: number): void;
  hui_out_len(): number;
  hui_new(pp: number, pl: number, cp: number, cl: number): number;
  hui_push(s: number, p: number, l: number): void;
  hui_finish(s: number, truncated: number): void;
  hui_take_ops(s: number): number;
  hui_allow_images(s: number, op: number, ol: number, hp: number, hl: number): void;
  hui_html(s: number): number;
  hui_node_html(s: number, p: number, l: number): number;
  hui_tree(s: number): number;
  hui_verdict(s: number, truncated: number, reqs: number, strict: number): number;
  hui_free(s: number): void;
  hui_prompt(pp: number, pl: number, cp: number, cl: number): number;
  hui_error(): number;
}

const enc = new TextEncoder();
const dec = new TextDecoder();

export class Core {
  private x: Exports;
  constructor(x: Exports) {
    this.x = x;
  }

  /** Writes a string into WASM memory; the caller frees it. */
  private put(s: string): [number, number] {
    if (!s) return [0, 0];
    const b = enc.encode(s);
    const p = this.x.hui_alloc(b.length);
    new Uint8Array(this.x.memory.buffer, p, b.length).set(b);
    return [p, b.length];
  }

  private get(p: number): string {
    return p ? dec.decode(new Uint8Array(this.x.memory.buffer, p, this.x.hui_out_len())) : "";
  }

  /** Runs `f` with strings in WASM memory, freeing them afterwards. */
  call<T>(args: string[], f: (...ptrs: number[]) => T): T {
    const parts = args.map((a) => this.put(a));
    try {
      return f(...parts.flat());
    } finally {
      for (const [p, l] of parts) if (p) this.x.hui_dealloc(p, l);
    }
  }

  result(p: number): string {
    return this.get(p);
  }

  error(): string {
    return this.get(this.x.hui_error());
  }

  get exports(): Exports {
    return this.x;
  }

  /** A parser for one answer. Core is always in; `packs` adds others. */
  session(packs: string[] = [], custom: Pack[] = []): Session {
    const h = this.call([packs.join(","), custom.length ? JSON.stringify(custom) : ""], (pp, pl, cp, cl) => this.x.hui_new(pp, pl, cp, cl));
    if (!h) throw new Error(this.error());
    return new Session(this, h);
  }

  /** The system prompt for this catalog (servers usually build it, but it's here too). */
  prompt(packs: string[] = [], custom: Pack[] = []): string {
    const p = this.call([packs.join(","), custom.length ? JSON.stringify(custom) : ""], (pp, pl, cp, cl) => this.x.hui_prompt(pp, pl, cp, cl));
    if (!p) throw new Error(this.error());
    return this.get(p);
  }
}

export class Session {
  private h: number;
  private core: Core;
  constructor(core: Core, handle: number) {
    this.core = core;
    this.h = handle;
  }

  private ops(): Op[] {
    const text = this.core.result(this.core.exports.hui_take_ops(this.h));
    if (!text) return [];
    return text.split("\n").filter(Boolean).map((l) => JSON.parse(l) as Op);
  }

  /** Feeds the next chunk of the model's text; returns the ops it produced. */
  push(text: string): Op[] {
    this.core.call([text], (p, l) => this.core.exports.hui_push(this.h, p, l));
    return this.ops();
  }

  /** The answer is over; returns the last ops (ending with `end`). */
  finish(truncated = false): Op[] {
    this.core.exports.hui_finish(this.h, truncated ? 1 : 0);
    return this.ops();
  }

  /** Pictures in the HTML load only from the media origin and these hosts, as on the page. */
  allowImages(media = "", hosts: string[] = []) {
    this.core.call([media, hosts.join(",")], (op, ol, hp, hl) => this.core.exports.hui_allow_images(this.h, op, ol, hp, hl));
  }

  /** A finished node's HTML, exactly as it appears in the whole page. */
  nodeHtml(id: string): string {
    return this.core.call([id], (p, l) => this.core.result(this.core.exports.hui_node_html(this.h, p, l)));
  }

  html(): string {
    return this.core.result(this.core.exports.hui_html(this.h));
  }

  tree(): unknown {
    return JSON.parse(this.core.result(this.core.exports.hui_tree(this.h)));
  }

  verdict(opts: { truncated?: boolean; reqs?: number; strict?: boolean } = {}): { complete: boolean; n: number; errs: { cls: string; detail: string }[]; notes: string[] } {
    return JSON.parse(this.core.result(this.core.exports.hui_verdict(this.h, opts.truncated ? 1 : 0, opts.reqs ?? 0, opts.strict ? 1 : 0)));
  }

  free(): void {
    if (this.h) this.core.exports.hui_free(this.h);
    this.h = 0;
  }
}

/** Loads the WASM core: a URL, the bytes, or a fetch Response. */
export async function loadCore(src: string | URL | ArrayBuffer | Uint8Array | Response): Promise<Core> {
  let instance: WebAssembly.Instance;
  if (src instanceof ArrayBuffer || src instanceof Uint8Array) {
    instance = (await WebAssembly.instantiate(src as BufferSource, {})).instance;
  } else {
    const res = src instanceof Response ? src : await fetch(src);
    instance =
      typeof WebAssembly.instantiateStreaming === "function" && res.headers.get("content-type")?.includes("wasm")
        ? (await WebAssembly.instantiateStreaming(res, {})).instance
        : (await WebAssembly.instantiate(await res.arrayBuffer(), {})).instance;
  }
  return new Core(instance.exports as unknown as Exports);
}
