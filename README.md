# MorphScreen

Generative UI in one format. A model writes its answer as Markdown with a
few tags (`<Card>`, `<Chart>`, `<Quiz>`, `<Product>`), the core reads it as
it streams and checks every line against the components the app allows,
and the SDKs draw it as real UI on the web, in SwiftUI and in Compose. When
an answer breaks a rule, the API asks the same model to fix only those
lines.

```markdown
## Weekend in Lisbon

<Columns>
<Stat label="Budget" value="$330" />
<Stat label="Per day" value="$165" />
</Columns>

<Map title="Where to go">
| Place | Lat | Lng |
|---|---|---|
| Belém Tower | 38.6916 | -9.2160 |
| Alfama | 38.7114 | -9.1300 |
</Map>
```

## Try it

The API speaks OpenAI's chat completions, so an app already on OpenAI or
OpenRouter changes its base URL and adds one header. Keep the key on your
server.

```sh
curl https://api.morphscreen.com/v1/chat/completions \
  -H "X-MorphScreen-Key: $MORPHSCREEN_KEY" \
  -H "Content-Type: application/json" \
  -d '{"model": "deepseek/deepseek-v4.1-flash", "stream": true,
       "messages": [{"role": "user", "content": "Plan a weekend in Lisbon"}]}'
```

The model is included on every plan (100 calls a month on the free one):
DeepSeek V4.1 Flash, or V4 Flash when V4.1 can't serve the call.
To run any other model, send your own OpenRouter key as `Authorization:
Bearer sk-or-...`; it goes to OpenRouter and is never kept.

Then draw the stream in the browser:

```js
import { createAnswer, loadCore } from "@morphscreen/web";
import "@morphscreen/web/morphscreen.css";

// dist/morphscreen.wasm from the package, served with the app
const core = await loadCore("/assets/morphscreen.wasm");
const answer = createAnswer(document.querySelector("#answer"), {
  core,
  imageHosts: ["cdn.example.com"], // where pictures may load from
  onAction: (a) => console.log(a), // a button, a form, a quiz: the app decides
});
for await (const text of chunksFromYourServer()) answer.push(text);
answer.end();
```

Each SDK's README has its own start: [web](sdk/web/README.md),
[SwiftUI](sdk/swift/README.md), [Compose](sdk/android/README.md).

## What's where

| Folder | What it holds |
|---|---|
| `spec/` | The format (spec/format.md) and the component packs (spec/packs/*.json) |
| `prompt/` | The system prompt, built from the catalog, and its rules |
| `rust/core` | The core: the streaming parser, the validator and the HTML renderer, built as WASM for the web and a C library for Swift and Kotlin ([README](rust/core/README.md)) |
| `rust/api` | `msapi`, the hosted API ([README](rust/api/README.md)) |
| `rust/media` | Photos found on the app's own Pexels, Unsplash or Openverse key ([README](rust/media/README.md)) |
| `rust/ffi`, `rust/cli` | The C ABI and JNI bindings; `mscore`, the core on the command line |
| `sdk/` | The web, SwiftUI and Compose SDKs |
| `validator/`, `render/` | The TypeScript reference validator and renderer, held to the core by the parity test |
| `bench/` | The benchmark against OpenUI; bench/SCOREBOARD.md has every row and how it was measured |
| `docs/` | The API reference, AG-UI, media, theming, custom components, security, tracking and the decision log |

## Docs

- [API reference](docs/api.md), written from the API's OpenAPI description
- [Talking to an agent over AG-UI](docs/agui.md)
- [Your own components](docs/custom-components.md) and [your own look](docs/theme.md)
- [Photos, icons and maps](docs/media.md)
- [Security: what runs, what loads, what's kept](docs/security.md), and [our own review](docs/security-review.md)
- [What we track](docs/tracking.md) and [the decision log](docs/decisions.md)
- [Getting help](SUPPORT.md) and [reporting a security problem](SECURITY.md)
- [Running it](docs/operations.md): the API on our VPS, backups, health and load

## Where it runs

| SDK | Runs on | Tested in CI on every push |
|---|---|---|
| Web (`@morphscreen/web`: plain DOM, or React 18+) | Browsers with WebAssembly | Chrome and Firefox; Safari on a Mac (`BROWSER=safari`, sdk/web/safari.mjs) |
| SwiftUI (the `MorphScreen` Swift package) | iOS 17+, macOS 14+ | macOS |
| Compose (`sdk/android`, its `core` and `ui` modules) | Android 7.0+ (API 24), desktop JVM | Desktop JVM; the Android build needs the Android SDK |

The web SDK is on npm as `@morphscreen/web`; the SwiftUI and Compose
packages are published after it, iOS and Android coming second.

## Privacy

The SDKs send nothing of their own: no analytics, no telemetry, no calls
home. They load pictures only from the hosts the app lists, and never run
anything a model wrote. (On iOS and Android a
place given only by its address is found with the phone's geocoder, and
SwiftUI's maps are Apple's.) The API keeps no prompt, no
answer, no IP address and no API key. docs/security.md has the detail and
the exceptions.

## Working on it

```sh
cd rust && cargo test --release --workspace         # the core, the API, media
cargo run --release -p morphscreen-cli -- conformance ../bench/raw/*   # every split, the same tree
cd .. && node sdk/web/build.mjs && node --test test/*.test.ts   # TS checks, parity with the core
node sdk/web/test-stream.mjs                          # one of the web SDK's browser tests
node sdk/web/size.mjs                                 # each web SDK file within its brotli budget
node tools/sbom.mjs                                   # dist/sbom.cdx.json, every bundled piece's licence checked
node sdk/web/install/run.mjs                          # the packed SDK in a fresh app per bundler and package manager
```

The web SDK is released by hand with `.github/workflows/release-web.yml`
(or `npm publish` in sdk/web), with a version from sdk/web/CHANGELOG.md;
`node sdk/web/release-check.mjs VERSION` stops a release until the
package is ready.

The API's database tests run with `MORPHSCREEN_DATABASE_URL` set
(postgres://...) and skip without it. .github/workflows has the full list
CI runs. ROADMAP.md is the plan and what's done.

## Public and private

This repository (github.com/morphscreen/plans, private) is where MorphScreen
is built, planned and run from. Its open core goes out to the public one,
github.com/morphscreen/morphscreen, as an export: the format, the core, the
SDKs, the benchmark, the website and the public docs, with oss/ laid over
them (the public README, LICENSE, NOTICE, CONTRIBUTING, issue forms, a CI
and a Rust workspace without the server).

```sh
node tools/export-oss.mjs ../morphscreen-public   # refuses if anything private shows up
cd ../morphscreen-public && git add -A && git commit -m "..." && git push
```

Commit here first: the export takes HEAD, never a work in progress. A pull
request merged on the public repository comes back here as a commit, then
goes out with the next export. Public issues are bugs and ideas from
anyone; the plan stays in this repository's issues and ROADMAP.md, and the
"MorphScreen" project board on the org shows both.

## License

The open core is under the Apache License 2.0 (sdk/web/LICENSE, oss/LICENSE),
public at github.com/morphscreen/morphscreen. The rest of this repository
(the API server, photos, billing, the dashboard and admin, ops, the plan)
is private, all rights reserved. Third-party parts are credited in
THIRD_PARTY_NOTICES.md.
