# @morphscreen/web

The web SDK: MorphScreen's core as WebAssembly and a renderer that draws an
answer on the page as the model streams it, with plain DOM or React 18+.
The core checks every line as it arrives, so what reaches the page is
already validated. The format is in spec/format.md.

## Install

```sh
npm install @morphscreen/web
```

It goes to npm with the launch (roadmap H4); until then, build it here
(below). The package is ESM, with `morphscreen.wasm` (the core),
`morphscreen-agent.wasm` (the core with the AG-UI client) and
`morphscreen.css` in it. Serve the WASM file you use with your app: with
Vite or SvelteKit, `import wasm from "@morphscreen/web/morphscreen.wasm?url"`;
with webpack, import it as an `asset/resource`; elsewhere copy it into
the folder your app serves (Next.js and Nuxt `public/`, Angular's
`assets`). install/templates/ has a working app for each, and
`node sdk/web/install/run.mjs` installs the packed package into a fresh copy
of every one (npm, pnpm, Yarn with PnP and node_modules, bun; Vite, React,
webpack, Next.js App Router, Angular, Nuxt, SvelteKit), builds it and checks
in Chrome that an answer draws.

## Draw an answer

```js
import { createAnswer, loadCore } from "@morphscreen/web";
import "@morphscreen/web/morphscreen.css";

const core = await loadCore("/assets/morphscreen.wasm");
const answer = createAnswer(document.querySelector("#answer"), {
  core,
  maps: { provider: "stadia", key: "..." }, // a map's tiles, on your own key
  imageHosts: ["cdn.example.com", "images.pexels.com"], // pictures load from these hosts, nothing else
  onAction: (action) => {
    // { type: "ask" | "submit" | "quiz" | "vote" | "state", ... }
  },
});
for await (const text of stream) answer.push(text);
answer.end();
```

`stream` is the answer's text as it arrives: from the MorphScreen API
through your server (docs/api.md), or from your own model with the system
prompt the core builds.

## React

```jsx
import { Answer } from "@morphscreen/web/react";

<Answer core={core} text={text} done={done} imageHosts={["cdn.example.com"]} onAction={send} />
```

`text` can grow on every render; only the new part is read. Your own
components go in as `components={{ ProductCard: MyCard }}` with their
packs as `custom` (docs/custom-components.md).

## A conversation with an agent

`connectAgent` holds a whole conversation with an agent that speaks AG-UI
1.0 (LangGraph, Mastra, CrewAI, Pydantic AI and the rest), with the
`morphscreen-agent.wasm` build. docs/agui.md has it.

## In your page

An answer keeps its own look inside a page built with Tailwind (and
shadcn/ui), Bootstrap or MUI: their resets stop at its edge, and nothing in
`morphscreen.css` reaches the rest of your page, its light or dark
included. Your own components inside an answer (`custom`) keep your
styles. `test-embed.mjs` checks both, element by element.

## Your look

`@morphscreen/web/theme` applies a W3C Design Tokens file to every
component. docs/theme.md has the tokens.

## What it loads and sends

Nothing an app didn't choose. Pictures come only from `imageHosts`
(anything else shows its description; an app that gives the API a photo
key lists its provider's image host), map tiles only from the
provider in `maps` (the live map also needs MapLibre, `maplibre`), embeds and video only when the
reader taps them, and the SDK sends nothing of its own anywhere. No model
text is ever run. docs/security.md has the detail.

## Browsers

Any browser with WebAssembly. Tested on every push in Chrome and Firefox;
Safari is next (roadmap C3).

## Building it

```sh
node sdk/web/build.mjs      # dist/: the WASM cores, the JS, the CSS
node sdk/web/test-stream.mjs   # the browser tests need Chrome (CHROME=path)
node sdk/web/size.mjs          # each file within its brotli budget
node tools/sbom.mjs            # dist/sbom.cdx.json, and every bundled piece's licence checked
```

Releases are `.github/workflows/release-web.yml`, by hand, with a version
from CHANGELOG.md; `release-check.mjs` stops one until the package is ready.
