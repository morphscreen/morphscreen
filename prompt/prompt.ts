// Builds the system prompt from spec/catalog.json and the worked examples.
// Changing anything here changes what models see, so benchmark raws record the
// prompt's hash.
import { readFileSync } from "node:fs";
import { createHash } from "node:crypto";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

type Attr = string | string[] | { type: string | string[]; required?: boolean; default?: unknown };
type Component = { about: string; attrs: Record<string, Attr>; content: string; parent?: string };
export type Catalog = { version: string; components: Record<string, Component> };

export const catalog: Catalog = JSON.parse(readFileSync(join(here, "../spec/catalog.json"), "utf8"));

/** `<Slider label! min=number! max=number! step=number />`: one line per component. */
export function signature(name: string, c: Component): string {
  const parts = Object.entries(c.attrs).map(([attr, spec]) => {
    const s = typeof spec === "object" && !Array.isArray(spec) ? spec : { type: spec };
    const req = s.required ? "!" : "";
    if (Array.isArray(s.type)) {
      // The default goes first so "first is the default" holds.
      const values = s.default ? [String(s.default), ...s.type.filter((v) => v !== s.default)] : s.type;
      return `${attr}=${values.join("|")}${req}`;
    }
    if (s.type === "number") return `${attr}=number${req}`;
    if (s.type === "boolean") return `${attr}=true|false${req}`;
    if (s.type === "list") return `${attr}="A | B"${req}`;
    return `${attr}${req}`;
  });
  const open = `<${[name, ...parts].join(" ")}`;
  const content =
    c.content === "none"
      ? " />"
      : c.content === "text"
        ? `>label</${name}>`
        : c.content === "table"
          ? `>Markdown table</${name}>`
          : c.content === "images"
            ? `>Markdown images</${name}>`
            : c.content === "list"
              ? `>Markdown list</${name}>`
              : c.content.startsWith("only:")
                ? `><${c.content.slice(5)}>…</${name}>`
                : `>…</${name}>`;
  return `${open}${content}: ${c.about}${c.parent ? ` (only inside ${c.parent})` : ""}`;
}

const RULES = `Answer with Markdown plus the components below. Use plain Markdown for text, headings, lists, tables, images, links and code, and a component only for what Markdown can't show.
Write components like JSX: <Card title="Plan">…</Card>, or <Stat label="Users" value="1,204" /> when they take no content.
- Use only the components and attributes listed. ! marks a required attribute; a|b|c lists every allowed value, the first being the default.
- Quote attribute values. Separate list values with " | ", like options="Small | Medium | Large".
- Close every component you open, and start each one on its own line.
- Don't wrap the answer in a code fence.`;

export function systemPrompt(): string {
  const components = Object.entries(catalog.components)
    .map(([name, c]) => signature(name, c))
    .join("\n");
  const examples = ["example-1.md", "example-2.md"]
    .map((f, i) => `Example ${i + 1}:\n${readFileSync(join(here, "examples", f), "utf8").trim()}`)
    .join("\n\n");
  return `${RULES}\n\nComponents:\n${components}\n\n${examples}\n`;
}

export function promptHash(): string {
  return createHash("sha256").update(systemPrompt()).digest("hex").slice(0, 12);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  process.stdout.write(systemPrompt());
}
