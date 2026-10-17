// The web SDK: the core (WASM) and a renderer that applies its ops to the
// page as the model streams.
//
//   const core = await loadCore(new URL("./morphscreen.wasm", import.meta.url));
//   const answer = createAnswer(document.querySelector("#answer"), { core, onAction });
//   for await (const chunk of stream) answer.push(chunk);
//   answer.end();

import { Core, type Op, type Pack } from "./core";
import { Renderer, type RenderOptions } from "./dom";

export { loadCore, Core, Session } from "./core";
export { enhanceCharts } from "./charts";
export { allowedImage } from "./media";
export type { Attrs, Op, Pack, Span } from "./core";
export type { Action, FieldValue } from "./actions";
export type { Mount, RenderOptions } from "./dom";
export type { MediaOptions } from "./media";

export interface AnswerOptions extends RenderOptions {
  core: Core;
  /** Packs beyond core, like ["device"]. */
  packs?: string[];
  /** The app's own components, as packs. */
  custom?: Pack[];
  /** Every op, for logging or a custom renderer. */
  onOps?: (ops: Op[]) => void;
}

export interface Answer {
  /** The next chunk of the model's text. */
  push(text: string): void;
  /** The answer is over (truncated: it hit the token limit). */
  end(truncated?: boolean): void;
  /** The finished answer as HTML (what a server would send). */
  html(): string;
  destroy(): void;
}

export function createAnswer(el: HTMLElement, opts: AnswerOptions): Answer {
  const session = opts.core.session(opts.packs ?? [], opts.custom ?? []);
  // The core's HTML follows the page's rule for pictures, so the two match.
  session.allowImages(opts.media, opts.imageHosts);
  const renderer = new Renderer(el, session, opts);
  const apply = (ops: Op[]) => {
    renderer.apply(ops);
    opts.onOps?.(ops);
  };
  let done = false;
  return {
    push(text) {
      if (!done && text) apply(session.push(text));
    },
    end(truncated = false) {
      if (done) return;
      done = true;
      apply(session.finish(truncated));
    },
    html() {
      return session.html();
    },
    destroy() {
      renderer.destroy();
      session.free();
    },
  };
}
