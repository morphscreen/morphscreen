# Roadmap to the first commercial release

The product is MorphScreen (morphscreen.com, named 2026-10-17; houndUI was
the working name). Written 2026-10-11, restructured 2026-10-14; update the
Status column as steps finish and keep the dates honest. A step is done
only when its "done when" holds as written; where it holds on some
platforms only, the status says which.

Every step of the phases is also an issue in the GitHub repository,
labelled by phase, status and area (and "needs: owner" where it waits on
you). This file stays the source of truth: after changing a step, run
`node tools/roadmap-issues.mjs --apply` and the issues follow, closed when
a status starts with "done:".

## What we're releasing

A paid API that turns a model's answer into native UI on every platform from
one format: web, server-rendered HTML, iOS and Android, with the device's own
camera, maps, scanning, location and files. Customers send messages, we
return a validated, streaming UI. We supply the model tokens. The SDKs are
open source (decided 2026-10-20) and the business is the API; the
repository stays private until we choose to open it (J6). Which license, and
whether the Rust core ships as source or only compiled, is settled in H6
before the first publish.

## Decisions already made

| Decision | Choice |
|---|---|
| Format | Markdown plus JSX-style tags (spec/format.md) |
| Core | Rust first: no_std + alloc, C ABI and WASM |
| Source | SDKs open source, the API closed; the repository private until J6 (decided 2026-10-20) |
| Model tokens | Bundled in our price (needs a provider agreement, K4) |
| Name | MorphScreen (K1, 2026-10-17) |
| Quality bar | Benchmark every step; ahead of OpenUI on every axis at release |
| Demos and calls | Calendly to book demos; Fathom records and transcribes the calls, and its notes and analysis feed back into the product (decided 2026-10-21) |

## Done before Phase A

| Step | What | Status |
|---|---|---|
| 0.1 | Format v0.3: 25 core components, 1,048-token prompt, lenient validation with notes, aliases, one tone vocabulary | done |
| 0.2 | Catalog from packs plus customer components (spec/catalog.ts), JSON Schema / Zod import, renderer hook for customer components | done |
| 0.3 | Device pack: Map, Camera, Scan, Location, File, with no-JavaScript web fallbacks | done |
| 0.4 | Prototype HTML renderer (TypeScript) and side-by-side pages against OpenUI's chat library | done |
| 0.5 | Scoreboard (bench/SCOREBOARD.md): ahead on 9 axes, behind on 3, even on 1, 7 not measured | done |

## How every step is judged

A step is done when its "Done when" holds and `node bench/scoreboard.ts`
shows no axis got worse. A prompt or catalog change needs a fresh model run
before its numbers count. Release is gated on the scoreboard (J1).

Estimates are focused working weeks: about 37 in all with phase Q (added on
2026-10-15 before the API, 7 weeks with the redesign added on 2026-10-18) and
phase M (the native redesign, 3 weeks), so roughly 8 months at full time
(release around June 2027) or 10 at 30 hours a week (around August 2027).

## Phases at a glance

| Phase | Name | Weeks | Starts after | Exit gate |
|---|---|---|---|---|
| A | Format freeze | 1.5 | now | Validity at or above OpenUI on the full benchmark; spec v1.0-rc |
| B | Rust core | 3 | A | Streaming 5x faster than OpenUI; conformance and fuzzing clean |
| C | Web renderer and React SDK | 2.5 | B | Ahead of OpenUI's React renderer on every browser metric |
| D | iOS (SwiftUI) | 3 | B | All core and device components native; ahead in the in-app bench |
| E | Android (Compose) | 3 | B | All core and device components native; frame and memory bench |
| F | Component packs and custom components | 4, alongside C to E | A | More components than OpenUI; every pack gated |
| Q | Quality and interaction | 7 | A to F | Preferred over OpenUI in blind tests; layout defects at or below OpenUI's; interactive charts, quizzes and real images on every platform; AG-UI streams render; a designed look with SVG morphs on the web (Q11) |
| G | The API | 4 | B, Q, K4 signed before charging | 99.5% for 2 weeks; under 50 ms p95 overhead |
| H | Developer experience | 4.5 | C, G | New developer has UI on screen in under 15 minutes |
| I | Private beta | 4 | D, G, H, M | 5 partners weekly; no P0 open for 2 weeks |
| J | Release gates and launch | 2 | I | Every scoreboard axis ahead or tied |
| K | Business and legal | runs alongside from week 1 | now | Provider deal signed, company, billing and legal ready |
| N | Website and waitlist | 2 | your go (agreed 2026-10-20, start held); before I | morphscreen.com live with the landing page, a live demo and a working waitlist; every number from the scoreboard |
| O | Agent-first onboarding | 2.5 | C; ships with H4 and H6 | From a clean Next.js app, Claude Code and Codex each integrate MorphScreen with a working streamed answer, unaided, in at least 18 of 20 runs |
| P | Ways to try and pay | 2.5 | G1 to G5; before I | An agent tries MorphScreen without an account inside a hard spend cap; a customer brings their own model key, OpenRouter's included, and an app already on OpenRouter switches by changing its base URL; a repair is billed only when it succeeds |
| R | Evidence and AI visibility | 2, then monthly | O | A public, rerunnable comparison with OpenUI, CopilotKit and the Vercel AI SDK on the same tasks and models; a monthly report of how often assistants recommend and correctly describe MorphScreen |
| S | Search, content and press | 2.5, then ongoing | N; S5 aimed at J | morphscreen.com ranks for the searches developers make about generative UI and assistants cite it (R3); links from relevant sites, posts in your voice and mentions in articles and newsletters, each tracked monthly against targets set in S1 |
| T | Design token picker | 3.5 | Q11 for the web; M for SwiftUI and Compose | Point it at a website or a project and answers take that site's look: on 20 real sites, 0 layout defects and 0 contrast failures, and judges place an answer on its own site at least 80% of the time |
| M | Native redesign (SwiftUI and Compose) | 3 | Q11, D, E | The iOS and Android SDKs look and move like the web after Q11: the same tokens and the same SVG morphs, shaped once by the core; 0 layout defects in light, dark and mono |
| L | Every agent protocol and every surface | 10.5 | J | Answers render in MCP Apps hosts, A2UI renderers, Slack and Teams, voice agents and the OS assistants; a grammar keeps small models valid |
| U | Living answers | 18.5 | J; U1 first, beside L | Answers are edited in place without losing what the reader did, repair themselves from how they are used, take shape from readers' choices and stay within a brand's rules: each measured against regenerating and against OpenUI |

Where it stands on 2026-10-21, checked against each step's "done when"
rather than the work put in. "Native" so far means SwiftUI on macOS and
Compose on the desktop JVM: nothing has run on an iPhone or an Android
phone, and Android has never been compiled for a device.

| Phase | State |
|---|---|
| A | Done except A2 (DeepSeek, needs paid credit); A3 and A4 ran on stand-in models (Nemotron 3 Ultra and Nano), not DeepSeek V4 and Gemma |
| B | Done except B7: each 24-hour fuzz so far found a bug (a chart's negative width, then a code block cut inside a character; both fixed with tests); a third run on the current core died with its session after 2.5 hours (0 failures); a fourth was stopped clean (0 failures) when the core changed; a fifth started 2026-10-21 at 13:26 IST and ends 24 waking hours later |
| C | Done in Chrome; Safari untested (C3); the size target is missed (C4) |
| D | SwiftUI on macOS done; never built with Xcode for iOS (D1), device features never run on an iPhone (D3), benchmark macOS only (D4) |
| E | Partial: Compose on the desktop JVM; no Android build (E1 needs the Android SDK set up), device features not compiled (E3), no phone benchmark (E4) |
| F | Packs done on web, macOS and the desktop JVM; Android waits on E1; the all-packs gate's "none unasked" rule fails (F1) |
| Q | Q2 to Q5, Q7 to Q9 done on web, macOS and the desktop JVM; Q11 done on the web (2026-10-20: the IBM Plex and petrol look on all 75 components with SVG morphs; 0 layout defects in three palettes, layout shift 0.004, axe 0, parity 20 of 20); Q1 lacks the ChatGPT screenshots; Q6 lacks an Openverse client and a tile provider; Q10 todo, next, and now judges the new look |
| G to J, L | Not started |
| U | Not started; added 2026-10-22 at your request for after the first release: edit in place, runtime feedback (the TeleGen idea), elicitive UI and designer-taught rules (GUIDE) |
| K | K1 done (name, domain, npm and GitHub orgs); trademark (K8) and the rest todo |
| M | Not started. Q11 is done (2026-10-20), so M1 to M4 can start on macOS and the desktop JVM, where all native work has run so far; M5 (phones) waits on D1 and E1 |
| N | Not started; agreed 2026-10-20 and held until you say go. A first landing page built 2026-10-16 to 18 in a separate worktree, never committed or deployed, was deleted on 2026-10-20 at your request |
| O, P, R | Not started; added 2026-10-21 from research on how coding agents find and choose SDKs and on the pressure open-source SDKs put on a paid gateway |
| S | Not started; added 2026-10-21 at your request: search, AI answers, links, content and press |
| T | T1 done 2026-10-21 (one theme format, W3C Design Tokens, read by all three SDKs); T2 to T7 not started |

CI (GitHub Actions) runs the Rust tests and conformance, the web SDK in
Chrome, the Compose SDK on the JVM and the Swift SDK on a macOS runner on
every push; before 2026-10-17 tests ran only on one Mac.

The critical path is A, B, C, G, I, J, plus K4: without a signed provider
agreement there is nothing to sell, so K4 starts in week 1.

---

## Phase A: format freeze (1.5 weeks)

Close the correctness gap before the format is frozen into Rust.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| A1 | Stop the stray `</Card>` (our most common error): find the pattern in the raws, try a prompt rule and an example change | The winner cuts stray closes on a fresh run with no other axis worse | 2 days | done: V2 prompt, no wrapper Card; stray closes gone on a fresh run (core v0.4) |
| A2 | Rerun the DeepSeek pilot's blank answers with reasoning off | Blanks at or below OpenUI's; if so, reasoning off becomes the API default for that model | 1 day | blocked: needs paid OpenRouter credit (the $40 is spent) |
| A3 | Full generative-ui-bench run: 46 briefs x 4, both formats, DeepSeek V4 Flash and Nemotron (needs model credit; the first pilot cost about $40) | Raws committed, scored, on the scoreboard | 1 day | done with a stand-in model: Nemotron 3 Ultra (46 x 4, core v0.6), 89.7% vs 81.0%, 32 vs 26 briefs valid every time; the DeepSeek V4 run needs credit (A2) |
| A4 | Small-model baseline: Gemma 4 26B or the closest available, both formats (published numbers put OpenUI Lang between 30% and 50% valid there) | Measured and on the scoreboard | 1 day | done with a stand-in model: Nemotron 3 Nano 30B-A3B (Gemma's free endpoint was rate-limited), 70.7% vs 31.5%, 0 vs 4 blank |
| A5 | Action protocol v1: what a client sends back on form submit or button press (values, files as uploads, location as coordinates) and how that becomes the next model turn | Spec section written, with example exchanges | 1 day | done: spec/format.md, "Actions" |
| A6 | Streaming op protocol v1: open, text, close, diag as JSON lines over SSE; finished nodes never change; ids by position | Spec section written; the TypeScript reference emits it | 1 day | done: spec/format.md, "Op stream" (the Rust core emits it; TypeScript reference for verdicts) |
| A7 | Spec v1.0-rc: freeze names and semantics of everything in core and device | Tagged; catalog test pins the hash | 0.5 day | done: spec-v1.0-rc1 tag; catalog test pins the core hash |

Exit: validity at or above OpenUI on the full benchmark with both models;
blank answers no more than OpenUI's; spec v1.0-rc tagged.

## Phase B: Rust core (3 weeks)

One implementation of the format that every platform runs.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| B1 | Streaming tokenizer and parser: text chunks in, ops out, proportional to the new text only | Never re-reads processed text (checked by a counting test) | 4 days | done: proportional scan (1.00 bytes read per byte) |
| B2 | Catalog loading from the same pack JSON; customer packs at runtime | Same catalog hash as the TypeScript loader for every pack set | 1 day | done: same catalog and prompt hash as TypeScript for every pack |
| B3 | Validator with the prototype's rules; diagnostics per line for repair | Same verdict as the TypeScript validator on every raw in bench/raw | 3 days | done: same verdict as TypeScript on all 939 recorded answers (test/parity.test.ts) |
| B4 | HTML renderer in Rust: theme, SVG charts, device fallbacks (port of render/html.ts) | Byte-identical or reviewed-equal to the prototype on every raw | 3 days | done: Rust renderer is the one the web and server use; 38 pack components added |
| B5 | Bindings: C ABI (Swift, Kotlin), WASM (web, server) | A smoke test calls each binding | 2 days | done: C ABI, WASM, and JNI (feature "jni") |
| B6 | Conformance suite: every recorded answer split at every point gives the same tree as parsing it whole | Green on all raws | 1 day | done: 939 answers, 1.15M splits, 0 different trees |
| B7 | Fuzzing with cargo-fuzz | 24 hours with no crash, hang or panic | 1 day | partial: hour-long runs with every pack on; the first found a date panic (fixed, with a test), the next ran 14.06M mutated answers with 0 failures. The first 24-hour run (2026-10-18 to 19, every pack, with and without the image rule) did 187.3M mutated answers and found 3 panics, all one bug: Columns nested deeper than an answer should go left a chart a negative width and the horizontal chart's label room panicked (fixed: cells hand charts and maps at least 160 px; regression test in core/tests/layout.rs; the HTML of all 1,730 recorded answers unchanged). The second 24-hour run (2026-10-19 to 20) found one more panic at 131.2M answers (a Code block whose first line began with a narrow no-break space, cut through the middle when shared indentation was stripped; fixed in 9b70e9e with a test) and was stopped at 154.3M answers, 70,800 s in, since it tested a core from before Q11. Checking the core in a debug build then found two formula bugs the fuzz could not reach: commands nested without braces recursed without a limit (3,000 levels overflowed a 1 MB stack, a browser's WASM stack) and nested accents doubled the text each time (2^n characters). Both fixed with tests; the HTML of all 1,730 recorded answers unchanged. The fuzzer now also draws nodes as they close, open charts after each chunk and charts with a series off, as the web SDK does (one mutant in four; about 960 answers a second). The third 24-hour run, on e0aafd7, started 2026-10-20 at 23:02 IST and stopped after 9,000 s (9.1M answers, 0 failures) when the Claude Code session that had started it ended, so it does not count. The fourth, on the same build, ran in a session of its own and reached 7.0M answers with 0 failures before it was stopped at 6,600 s, because the core changed (c67bb15, links and photos held back while they stream; 856359d, scatter margins). The fifth, on 4805f67, started 2026-10-21 at 13:26 IST and ends after 24 hours of the machine awake |

Exit, on the scoreboard: streaming all briefs at least 5x faster than
OpenUI's streaming parser (today our naive prototype 141 ms, OpenUI 1,023 ms);
the 42 recordings from the #1295 work in under 30 ms (lang-core in V8: 74);
memory while streaming under 2x the answer's size; WASM under 100 KB brotli.

## Phase C: web renderer and React SDK (2.5 weeks)

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| C1 | DOM renderer applying ops from the WASM core or the API stream | Renders every raw; matches the HTML renderer's output | 4 days | done: 20 of 20 pages equal the server HTML |
| C2 | React SDK: `<Answer>` with streaming, custom component registry, theming through CSS tokens | Example app streams a recording and a custom component | 3 days | done: React <Answer>, custom components, CSS tokens |
| C3 | Device on the web: MapLibre with OpenStreetMap tiles (loaded only when a Map appears), camera capture, `BarcodeDetector`, Geolocation | Each device brief works in Chrome and Safari, with fallbacks elsewhere | 3 days | partial: Chrome (MapLibre, BarcodeDetector, Geolocation); Safari not tested |
| C4 | Browser benchmarks against OpenUI's React renderer: time to first component, layout shifts while streaming, memory, accessibility (axe), bundle size | On the scoreboard; zero axe violations; under 40 KB brotli without MapLibre | 2 days | partial: on the scoreboard (2026-10-20, after Q11: CPU 472 vs 3,988 ms, layout shift 0.004 vs 0.914, axe 0 vs 608); size target missed and further off after Q11: 29.3 KB JS, 21.2 KB CSS and a 211.1 KB WASM core (brotli), plus about 60 KB of IBM Plex for a typical English answer, against 40 KB JS and 100 KB WASM (on 2026-10-17 it was 14 KB JS and 202 KB WASM; Q11 added the controls, the morph engine and chart growth to the JS, MathML to the WASM). Splitting the pickers and players into a chunk loaded on first use would take about 9 KB off the script. It was 145 KB on 15 October; of the 57 KB since, about 26.5 KB is the Phosphor icon table (Q6: 90 KB of paths, 22.7 KB brotli, and the name aliases) and about 31 KB new code (Q3 layout rules, Q6 photos and the image rule, Q7 formulas and the interactive pack, Q8 tables). LTO and one codegen unit were already on, and wasm-opt -Oz or --converge change it by under 0.3 KB, so the way down is structural: icons out of the WASM (fetched when an answer uses one, or sent by the API), and packs as separate builds. The AG-UI client (Q9, 36 KB) ships as a second build, morphscreen-agent.wasm (238 KB), so pages without an agent don't carry it |

Exit: ahead of OpenUI's React renderer on every browser metric.

## Phase D: iOS, SwiftUI (3 weeks)

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| D1 | Swift package with the core as an XCFramework | Builds for device and simulator | 2 days | partial: builds for macOS and links for iOS with swiftc; never built with Xcode for iOS (the iOS 26.5 platform isn't installed here, checked 2026-10-17) |
| D2 | All core components in SwiftUI | Every raw renders; screenshots reviewed | 6 days | done on macOS: every raw renders, screenshots reviewed, 20 XCTests; not run on iOS |
| D3 | Device pack: MapKit, VisionKit `DataScannerViewController`, camera and PhotosPicker, `LocationButton`, `fileImporter` | Each device brief works on a real iPhone | 4 days | written (MapKit, DataScanner, PhotosPicker and camera, LocationButton, fileImporter, contacts, EventKit, voice notes); not run on a real iPhone (none here) |
| D4 | In-app benchmark (the CFRunLoop method from the #1295 work): main-thread time and memory per streamed answer | On the scoreboard, against OpenUI's Swift port numbers | 2 days | partial: on macOS, 1.7 s vs 23.5 s main-thread time, 25.5 vs 26.7 MB, 0 vs 1 crash (OpenUI traps in Swift Charts); not measured on an iPhone |

Exit: every core and device component native; ahead of OpenUI's Swift port.

## Phase E: Android, Compose (3 weeks)

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| E1 | Kotlin library with the core over JNI (UniFFI) | Builds for arm64 and x86_64 | 2 days | partial: core over JNI (no UniFFI, no new dependency); static libraries for arm64 and x86_64; the .so and AAR need the Android SDK and NDK (license not accepted here) |
| E2 | All core components in Compose | Every raw renders; screenshots reviewed | 6 days | done in common Compose code, tested on the desktop JVM (17 tests, every raw at 360 and 760 dp); Android build pending E1 |
| E3 | Device pack: CameraX, ML Kit barcode scanning, a map without per-request fees (osmdroid or MapLibre), fused location, `OpenDocument` | Each device brief works on a real phone | 4 days | written (CameraX, ML Kit code scanner, fused location, MapLibre, OpenDocument, contacts, calendar, MediaRecorder); not compiled or run on a phone yet |
| E4 | Frame timing and memory benchmark per streamed answer | On the scoreboard | 2 days | partial: desktop Compose bench (20 answers streamed in 6.4 s with drawing); no phone frame timing |

Exit: every core and device component native; no dropped frames while
streaming the recordings.

## Phase F: component packs and custom components (4 weeks, alongside C to E)

More components without making every app's prompt longer. Each pack goes
through the same steps: definition following the one-meaning-per-attribute
rule; a gate run on the regular briefs (no worse validity, no pack component
where none was asked for); eight pack briefs for both formats; renderers on
all four platforms with screenshots reviewed.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| F1 | data pack: KeyValue, Timeline, Gauge, Heatmap, Funnel, Sparkline, Tree | Gated and on all platforms | 3 days | done: 7 components; HTML, SwiftUI, Compose (Android build waits on E1). Gate with all 7 packs: validity holds (88.0% vs 87.0% without packs, same repeats) but 60 of 92 regular answers used a pack component unasked, so "none unasked" fails as written; packs are opt-in per app, so the rule may be too strict (your call) |
| F2 | commerce pack: Product, Plan, Cart, Rating, Compare, Price | Gated and on all platforms | 3 days | done: 6 components; HTML, SwiftUI, Compose (Android build waits on E1) |
| F3 | scheduling pack: Calendar, Event, TimeSlots, Agenda, Countdown | Gated and on all platforms | 3 days | done: 5 components; HTML, SwiftUI, Compose (Android build waits on E1) |
| F4 | media pack: Video, Audio, Embed (allow-listed hosts only), Carousel | Gated and on all platforms | 2 days | done: 4 components; embeds load only on request |
| F5 | docs pack: Code, Diff, Math, FileTree, Citation | Gated and on all platforms | 2 days | done: 5 components; Math as Unicode and QR built in the core |
| F6 | inputs pack: RatingInput, Combobox, Time, ToggleGroup, Stepper, Signature | Gated and on all platforms | 3 days | done: 6 components; HTML, SwiftUI, Compose (Android build waits on E1) |
| F7 | device v2 pack: Contacts pick, AddToCalendar, Share, VoiceNote, QR (show a code) | Gated and on all platforms | 2 days | done: device 0.2 with 5 components; HTML, SwiftUI, Compose (Android build waits on E1) |
| F8 | Custom components from TypeScript, Swift and Kotlin; Zod / JSON Schema import; versioned in the dashboard | A new custom component on screen in under 10 minutes from the docs | 2 days | done: docs/custom-components.md, tested on web, Swift and Compose; dashboard versioning waits for H3 |

Exit: more distinct components than OpenUI's chat library (counted the same
way for both) and every pack gated.

## Phase Q: quality and interaction (7 weeks, before G)

Phases A to F made the format correct, fast and native. They didn't make
the answers look as good as OpenUI's or as ChatGPT's newer interactive
responses: rich cards squeezed four to a row, IDs breaking mid-token, dense
cards, static charts with no tooltips, almost no images, and no quiz or
flashcard style components. The scoreboard never measured how an answer
looks, so this phase starts by measuring it and ends when we win on it.
What we take from ChatGPT comes only from using it as a normal user and
looking at what it shows.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| Q1 | Quality audit: the 46 benchmark briefs rendered by us and by OpenUI on web, SwiftUI and Compose, plus ChatGPT screenshots of the same briefs captured by using it normally; every visible defect logged by kind (layout, spacing, symmetry, line breaks, density, typography, charts, visuals, interaction) | A ranked defect list with counts per kind and per platform, and a baseline for Q2 and Q10 | 3 days | partial: our side and OpenUI's on web, SwiftUI (macOS) and Compose (desktop JVM), 177 answer pairs, before and after (bench/quality/AUDIT.md); the ChatGPT screenshots are still to take (they need a person using ChatGPT) |
| Q2 | Layout checker run on every rendered answer: overflow, clipped text, words or IDs broken mid-token, cramped cards (inner padding, line length), a lone card on the last row, uneven heights in a row, contrast | "Layout defects per answer" on the scoreboard for all three platforms, ours against OpenUI's | 3 days | done: web (check.js), Compose (Check.kt) and SwiftUI (Vision OCR on screenshots, nativecheck) on the scoreboard, ours against OpenUI's on web and SwiftUI |
| Q3 | Layout rules in the core, so every platform gets them: Columns picks columns by content width (rich cards reflow to two or one before they get narrow), balanced last rows, a spacing and density scale, no breaks inside IDs, numbers and short tokens, hyphenation for long words, balanced headings, a readable line length inside cards | No mid-token breaks, clipped text or cramped cards on any brief on any platform; layout defects at or below OpenUI's | 5 days | done: no layout defect left on any platform, in light, dark or mono, at 390 or 760 (177 answer pairs; web re-measured 17 October), against OpenUI's 0.69 and 0.31 per answer on the web and its Swift port's 0.06 and 0.13 (bench/quality/AUDIT.md). Measured on web, SwiftUI on macOS and Compose on the desktop JVM, not yet on an iPhone or Android phone. |
| Q4 | One design token source (type scale, spacing, radius, colour, motion) generated into the CSS, SwiftUI and Compose themes; a deliberate typeface choice per platform; light, dark and mono reviewed | Tokens come from one file; screenshots of every brief reviewed on all three platforms | 3 days | done: spec/tokens.json generates the CSS, SwiftUI and Compose tokens (a test fails on drift and checks contrast in all three palettes); each platform's own interface face; light, dark and mono checked on all three, every brief |
| Q5 | Interactive charts on all three platforms: hover and tap tooltips with the exact value, a crosshair on line and area charts, legend toggles, formatted axes, a short draw-in animation, the data as a table for screen readers | Every chart type shows values on hover or tap on web, iOS and Android; 0 axe violations | 5 days | done: all nine chart types on web, SwiftUI and Compose show the values as written on hover or tap (crosshair and dots on lines and areas, a band on bars, the slice on pies, the spoke on radar), legend toggles, a draw-in that respects reduced motion, and a data table per chart for screen readers on the web; sdk/web/test-charts.mjs runs axe on every type at two widths (0 violations), ChartsTest and the Swift tests check picking. Measured on web, SwiftUI on macOS and Compose on the desktop JVM, not yet on an iPhone or Android phone. |
| Q6 | Visuals: an Image component the API resolves to real, licensed images (Wikimedia Commons, Openverse or Unsplash) with credit shown, served through our proxy so viewers' details don't leak; an Icon component from one open icon set; map tiles on by default; media layouts (hero image, image beside text) | Image briefs show real, credited images on all three platforms; no answer loads from an unknown host | 5 days | mostly done: the model asks with ![what it shows](find) and rust/media (msmedia) fills it with a licensed Wikimedia Commons or Openverse photo, credited, through a signed proxy; people, the answer's own made-up things and weak matches get none (98 of 107 requests in the visual briefs filled; no invented image URLs in 264 answers since, against 41 in the media briefs' 16 before; validity 90.2% with prompt v0.9 against 89.7% with v0.6); web, SwiftUI and Compose load images only from the media origin and the app's hosts (sdk/web/test-media.mjs, host tests on both natives); 229 Phosphor icons on Stat and Button; OpenStreetMap tiles under maps through the proxy; photos beside text and full-width lead photos on all three (docs/media.md). The service runs at media.morphscreen.com (a hardened systemd unit behind Caddy; health, tiles and photos checked end to end). Left: a registered Openverse client (the service reads its credentials and renews the token itself; without one Openverse allows 200 searches a day) and a tile provider whose terms allow an API's traffic. The core's HTML follows the same host rule as the SDKs (a server-rendered page never loads an address the model wrote) |
| Q7 | Interactive components that keep their own state on the device and report results as actions: Quiz (instant right or wrong with an explanation, a score), Flashcards (flip, mark known), Poll, Checklist with progress, What-if (sliders that recompute stated formulas) | Each gated like a pack (no validity drop on the regular briefs), eight briefs each in both formats, drawn on all three platforms | 6 days | done: the interactive pack (spec/packs/interactive.json) draws Quiz, Question, Flashcards, Poll, Checklist, WhatIf and Result on web, SwiftUI and Compose, and the core's HTML works with no script (radio buttons, answers behind a disclosure, cards that open). What-if formulas are compiled by the core to postfix (rust/core/src/formula.rs; names, numbers, + - * / ^ %, min, max, round and the like, nothing else) and each SDK runs them, so no SDK evaluates the model's text. A quiz's score and a vote come back as actions that start the model's next turn; ticks and known cards are state the app keeps. Nemotron 3 Ultra on its eight briefs, two runs each: ours 16 of 16 valid, every brief using the component it called for, OpenUI 11 of 16. The gate: the regular briefs with the pack in the prompt 92.4% valid against 89.1% on the same runs without it (OpenUI 77.2%), and the 6 of 92 answers that used an interactive component unasked used one that fit (a lunch poll, follow-up and agenda checklists). Tested by sdk/web/test-interactive.mjs (used as a reader would, axe 0), InteractiveTest on Compose and the formula tests in Swift and the core. Measured on web, SwiftUI on macOS and Compose on the desktop JVM, not yet on an iPhone or Android phone. |
| Q8 | Motion and streaming polish: components appear with short, consistent transitions (motion.dev on the web, springs natively), placeholders for components still streaming, no layout shift, reduced motion respected | Layout shift stays at or below today's 0.010; reduced-motion mode tested | 2 days | done: on the web a top-level Card fades in and rises 4 px and a component replacing its placeholder fades in (motion.dev's animate, the tokens' fast duration), leaving no inline style behind; SwiftUI and Compose fade and offset each block the same way; all of it off with reduced motion. Placeholders take their type's median height, table cells their size from their own length and their column's alignment as rows arrive, and a table shows with its first body row. Layout shift on the benchmark's 20 answers 0.008 in all (OpenUI 0.911), axe 0, our page equal to the core's HTML on 20 of 20. sdk/web/test-motion.mjs checks animations run, none with reduced motion, nothing left inline and no bare table. Measured on web, SwiftUI on macOS and Compose on the desktop JVM, not yet on an iPhone or Android phone. Reduced motion is tested on the web; on SwiftUI and Compose it is in the code but untested. |
| Q9 | AG-UI (github.com/ag-ui-protocol/ag-ui, MIT) in the SDKs: render an answer arriving as AG-UI text events, send actions back as AG-UI user input, sync quiz and form state through AG-UI state events; the Rust core can emit them | An example agent built on an AG-UI framework (LangGraph or Mastra) streams into the web, SwiftUI and Compose SDKs | 3 days | done: the AG-UI 1.0 client is in the core (rust/core/src/agui.rs: each event judged against the protocol's schema, generated from spec/agui/schema.json, then chunks expanded, the stream's order verified, retired shapes translated, JSON Patch applied atomically), so the three SDKs read a stream the same way; the protocol's own 68 conformance streams run in cargo test, 65 pass and 3 test version-gated downgrade shims this client doesn't have. Web connectAgent, SwiftUI AgentConversation/AgentView, Compose AgentConversation/AgentView over HTTP + SSE. A Button, follow-up, form, finished quiz or vote becomes the next user message, worded by the core (action.rs); ticks, known cards, sliders, votes, quiz answers and typed fields are component state under the shared state's `morphscreen` key, sent with each run, and an agent's STATE_SNAPSHOT or STATE_DELTA sets them on all three. The core emits AG-UI too (agui/emit.rs, `mscore agui`). The example agent is LangGraph with the protocol's ag-ui-langgraph adapter (examples/langgraph): it streams into the web page (check.mjs, in CI with a scripted model), into SwiftUI and Compose live (AGENT_URL tests) and from two recorded runs (test/agui/langgraph). With a real model (Nemotron 3 Ultra, free on OpenRouter) all three passed on 18 October: on the web the quiz went back as a turn, the agent answered it with a review, and the tick came back in LangGraph's state. Tests: web test-agent.mjs (axe 0), Swift AgentTests (5), Compose AgentTest (5), core 15 unit tests. The AG-UI client is 36 KB brotli, so the web ships it as morphscreen-agent.wasm (238 KB) beside the 202 KB core. Measured on web, SwiftUI on macOS and Compose on the desktop JVM, not on a phone |
| Q10 | Blind preference test: the same briefs, our answer against OpenUI's and against ChatGPT's screenshots, judged in random order by a vision model and by at least five people who don't know which is which | On the scoreboard (the "Blind preference" row); at least 55% preferred over OpenUI | 3 days | todo; runs after Q11, so it judges the new look |
| Q11 | Visual redesign on the web, with SVG morphs. The look was never designed: it grew out of fixing measured defects (overflow, contrast, layout shift, parity), so it is correct but plain. The review of every component on 2026-10-18 (the gallery: https://claude.ai/artifact/CFHH9frNqMJhqHWzpv12oy) found why it reads basic, generic and stiff: flat type (body and headline both 15 px, titles 17, 21 and 25 px, semibold in 26 rules, only the system font); one blue (#2f5bd3) for accent, info, focus, links and the first chart series, the rest black and grey; no depth (no shadows, only 1 px hairlines or a grey fill, two competing box styles, the same 6 px radius 30 times); one 16 px gap between all blocks and full-width everything (800 px quiz options, stretched tables, tall empty chart frames); native browser controls (date, time, select, file pickers, audio and video players; only progress and switch are custom); almost no response (7 hover rules, 2 transitions); every component a box with its own small title; and small errors (Rating breaks its sentence, a disabled Button looks enabled, Compare's row lines break, Plan feature lists misalign, a Sale badge in info blue, Stepper without minus and plus, the scatter x-axis spaced as categories, Math as plain text, empty map and video boxes, the Quiz answer visible before answering). Work: a direction chosen from 2 or 3 sketches; new tokens (type scale and faces, colour, depth, radius, spacing rhythm); every component redrawn; custom controls in place of the native ones; SVG morphs while streaming (placeholders morph into charts, gauges and maps; charts grow row by row with axes rescaling, lines extending and slices re-splitting; sparklines and progress; a Step's circle into a check; the streaming mark into the first component's icon) and on interaction (a quiz choice into a check or cross, checkboxes, Details plus to minus, legend toggles re-flowing the other series, gauge and What-if arcs, play and pause, copy into check, the tab underline, the flashcard flip); the core prepares morphable shapes (paths with matching cubic segments) so phase M reuses them | The chosen look on every component on the web; the morphs above run with motion.dev, 120 to 280 ms, and turn into plain swaps under reduced motion; layout defects still 0 in light, dark and mono at 390 and 760 px; a state check drives every interactive state (open select and date picker, other month, answered quiz and score, picked and booked slot, sent form, hover during and after streaming, paged carousel) at 1280, 760 and 390 px in light and dark, inside the same page skeleton the components ship in, and finds nothing sticking out, clipped, wrapped where it should not, off-centre, out of line with its row or neighbours, or a tooltip reading data that has not arrived; layout shift at or below 0.010; axe 0; the gallery republished; the 8 errors above fixed | 2 weeks | done 2026-10-20 on the web, in pairing B (IBM Plex, petrol). Every gate measured on the final build: layout audit 0 defects and 0 low-contrast answers on all 177 recorded answers at 390 and 760 px in light, dark and mono (OpenUI 0.69 and 0.31 a phone and chat-column answer); state check 21 states x 3 widths x 2 palettes, 126 runs, 0 problems, in CI; browser benchmark on the 20 standard answers CPU 472 vs 3,988 ms, layout shift 0.004 (gate 0.010), axe 0, the page equal to the server HTML on 20 of 20 (device set: CPU 270 ms, shift 0.018, down from 0.030 before the redesign and caused by a streaming table's columns rebalancing, axe 0, 16 of 16); every listed error fixed with a test; the gallery republished with the live SDK at https://claude.ai/artifact/CFHH9frNqMJhqHWzpv12oy. Built: web tokens and faces, the theme for all 75 components, charts that grow row by row from the core's own partial drawings and re-flow on legend toggles (render_node_without), pie slices that re-split, designed controls over the native ones (select, date, time, stepper, drop zone, audio and video players, carousel, copy), interaction morphs (quiz keys into check or cross, flashcard flip, details plus to minus, tab underline, play to pause, copy to check, score ring, checklist, sliders), arrival motion (count-ups, sparklines, progress, gauges, funnels, done steps), the agent's working mark, and the marks in spec/marks.json for phase M. Against the done-when, honestly: control and icon morphs take 140 to 320 ms, data arrivals (chart rows, gauge sweeps, count-ups) 400 to 600 ms, longer than 120 to 280 by choice since shorter reads as a jump; maps still fade in rather than morph from their placeholder; the core prepares the marks as matching polylines, not cubic segments, and chart shapes are drawn by the core and morphed in the SDK from its data. Size grew: the SDK script is 28.5 KB brotli (17.5 before Q11), the stylesheet 20.9 KB, the WASM core 209.8 KB (MathML added 6 KB), plus about 60 KB of Plex for a typical English answer, loaded once (see C4). History: 2026-10-18 the user named reference products per kind of UI (Linear, Stripe and Vercel for dashboards; Our World in Data, TradingView and Google Finance for charts; Airbnb and Apple for products and carousels; Duolingo, Typeform and Quizlet for quizzes; Notion, Figma and Vercel for pricing; Stripe, GitHub and Airtable for tables; Typeform, Tally and Stripe for forms; Cal.com and Calendly for scheduling; Stripe Docs and Vercel Docs for code; G2 and Trustpilot for ratings; Framer and Codrops for motion). Morphs are part of the redesign; web only for now, the native SDKs in phase M. A sketch of ten components in that direction, in two pairings (A: Mona Sans with cobalt, B: IBM Plex with petrol), is at https://claude.ai/artifact/Fjr1k1LenbCCj9ZyDV1U9g. 2026-10-20: pairing A picked (Mona Sans with cobalt, Martian Mono for code). Two sketch bugs the user found are fixed (the switch highlight drifting when a font arrives mid-slide, and stat sparklines running past their cards), and an audit at 4 widths, light and dark, both pairings, finds nothing sticking out. The user then asked for every bug of that kind; a state check (17 states, 3 widths, light and dark) found and the sketch now fixes 8 more: the date picker inherited the select's option styles (month name on two lines, wide arrow boxes, day numbers 9 to 13 px left of their weekday), a form field beside an error sat 13 px low, a picked time's row stuck out 6 px, Confirm stayed after booking, the chart tooltip read rounds that had not streamed in and had a dead zone over the line labels, the streaming placeholder fell away from the data, carousel cards were cut at the edge and their text rows out of line, and the send button's check never showed (an SVG has no hidden property). Each has a check that fails on the old sketch and passes now. Later on 2026-10-20 the user switched the pick to pairing B (IBM Plex Sans and Mono, petrol #0b7480) and said go: Q11 is in progress. The chart in the sketch now streams as one continuous morph (two-stage critically damped springs; 0 jolts, 0 gridline pops, labels 16 px apart on every frame, measured frame by frame), the model for chart streaming in Q11. Progress by 2026-10-20 evening: tokens, faces and theme for all 75 components; core fixes for every listed error (inline Rating, numeric scatter axis, MathML, tag, plan rows, stepper, disabled button, compare lines, quiz answer hidden until marked); charts grow row by row and re-flow on legend toggles; designed controls (select, date, time, stepper, drop zone, players, carousel, copy) and interaction morphs; marks in spec/marks.json; state check in CI (126 runs, 0 problems). The gates then found and the build fixed: stat changes and follow-up chips as flex (IDs became columns), code bars likewise, a video stage counted as a box, narrow long cells, a QR card too narrow for its ID, tight math tiles, star glyphs at size 0, a citation date split, chart morphs sampling SVG paths (1.9 s on one answer), parity drift from re-formatted attributes, and two buttons whose names lacked their visible text. Data arrivals take 400 to 600 ms (control morphs 140 to 320); the SDK script is 28 KB brotli and the WASM 210 KB. Plex ships inside the web SDK under the SIL Open Font License, loaded from the SDK's own files (no font host), which replaces the earlier rule that answers take the host's system face; an app sets --font to get that back. The new web look lives in a web section of spec/tokens.json that phase M folds into the shared tokens, so SwiftUI and Compose keep their look until then. Review pass 2026-10-21, from your report and a sweep of every component at rest and in each state: "Stream it again" never finished on the three photo samples (the gallery fed a 100 KB inline photo 12 characters at a time; fixed in the gallery), a link or photo still arriving showed as raw markdown in every SDK (fixed in the core, c67bb15), TimeSlots, ToggleGroup and RatingInput sent their first option whatever was picked (fixed with test-forms.mjs in CI, 25c211e), and in 856359d: the Poll letter under its check, a wrong Quiz pick in the accent instead of red, a turned Flashcard taller than its row, slider values mid-track, carousel arrows under different photos, the browser's own Combobox list, a scatter's last point against the edge, the Cart note out of line; then from your next report, a done step that was last in its list painted its whole row in the accent, seen as a blink while Steps streamed and for good in a list with every step done (a fixture of that list now in the state check; a frame-by-frame film of all 72 samples streaming, light and dark, finds no other flash). The state check now catches those kinds (9 problems on the old code, 0 now, 138 runs); layout audit still 0 defects in light, dark and mono; the gallery map now has real tiles |

Exit: preferred over OpenUI in Q10, layout defects at or below OpenUI's on
every platform, every chart, image and interactive component working on
web, iOS and Android, and the redesigned look with SVG morphs on the web
(Q11; iOS and Android get it in phase M).

## Phase G: the API (4 weeks)

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| G1 | Endpoints: OpenAI-compatible `/v1/chat/completions` returning our format, plus `/v1/ui` streaming as AG-UI events (the SDKs read them since Q9); catalog per request or per project; output as AG-UI events, ops, HTML or text | Integration tests for each output; an AG-UI client renders the stream unchanged | 3 days | todo |
| G2 | Server in Rust (axum) using the core natively | Serves the recordings end to end | 2 days | todo |
| G3 | Model layer under the provider agreement (K4): routing, retries, fallbacks, prompt caching where offered, zero data retention | Survives a provider outage in a test | 3 days | todo |
| G4 | Repair loop: diagnostics drive a line-level repair call (after launch, U4 drives it from how answers fail in use) | Repair rate and its latency cost on the scoreboard | 2 days | todo |
| G5 | Accounts, organisations, projects, API keys (stored hashed), rate limits per key, quotas, metering per call and per token | Metering matches provider bills on a test month | 4 days | todo |
| G6 | Postgres for accounts and metering; no prompts or answers stored by default; opt-in debug logs kept 7 days | Retention job tested | 1 day | todo |
| G7 | Security: input limits, abuse controls on the free tier, secrets handling, dependency audit, our own penetration test | Findings fixed or written up | 2 days | todo |
| G8 | Ops on the VPS behind Caddy: latency and error monitoring, alerts to your phone, daily backups, status page, load test (k6) to 50 concurrent streams | Load test passes; restore from backup tested | 2 days | todo |
| G9 | Benchmark against Thesys's API with the same model: time to first component, total time, cost per response | On the scoreboard | 1 day | todo |
| G10 | OpenAPI description of the API, versioned with it and served at a stable URL, so agents, SDK generators and the docs read one contract | The docs' API reference generates from it; a contract test fails when the server and the description differ | 1 day | todo |

Exit: 2 weeks of internal use at 99.5% availability; API overhead under
50 ms at p95 on top of the model.

## Phase H: developer experience (4.5 weeks)

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| H1 | Docs site: getting started per platform, component reference generated from the catalog, custom components guide, API reference, pricing, public benchmark page | Every page reviewed; reference regenerates from the catalog | 5 days | todo |
| H2 | Playground: prompt in, live UI out on the web, QR code that opens the same answer in the iOS and Android demo apps (after launch, designers edit answers here to teach a project's rules, U11) | Works on all three | 3 days | todo |
| H3 | Dashboard: keys, usage, billing, catalog and custom components, diagnostics (which answers failed, what repair did; after launch also failure rates by component and prompt version, U5, and each answer's conformance report, U12) | Usable without help by a beta partner | 4 days | todo |
| H4 | Packaging and publishing: npm `@morphscreen/web` (the DOM SDK with React), a Swift Package with the core as a binary XCFramework (in a public repo of its own while this one is private), the Android AAR on Maven Central (namespace verified by a DNS record on morphscreen.com, signed); semantic versions, a changelog and a release workflow (changesets or release-please); published from CI with npm's trusted publishing, 2FA on the npm org, a beta dist-tag before 1.0. One npm publish serves npm, pnpm, Yarn and bun, and jsDelivr and unpkg mirror it | Installs clean in a fresh project on each platform; the web package works installed with npm, pnpm, Yarn (PnP and node_modules) and bun, under Vite, Next.js (App Router, server rendering) and webpack, with types; size checked in CI | 3 days | todo |
| H5 | Demo apps: web chat, iOS on TestFlight, Android on Play internal testing | Installed by someone outside | 1 day | todo |
| H6 | License: MIT or Apache 2.0 (Apache adds a patent grant) for the SDKs; whether the Rust core ships as source or only compiled; LICENSE in every package, third-party notices kept current (THIRD_PARTY_NOTICES.md), an SBOM per release | Chosen; every published package carries its license and notices; a license check in CI | 1 day | todo |
| H7 | Server packages: `@morphscreen/server` for Node (the prompt, the validator, server HTML through the WASM core) and `morphscreen` on PyPI for Python agents (LangGraph, Pydantic AI, CrewAI), native wheels built with maturin | A Node and a Python backend each build the prompt, validate an answer and render its HTML, in CI | 3 days | todo |
| H8 | The CLI (mscore: check and preview answers) as `npx morphscreen`, a Homebrew formula and release binaries | Installs and runs on macOS, Linux and Windows | 1 day | todo |
| H9 | The repository's own documents: a README at the root and one per package, SECURITY.md (how to report a vulnerability), a support policy, the supported browsers and OS versions, and a note that the SDKs send nothing anywhere | Reviewed; every registry page (npm, PyPI, Swift, Maven) shows its package's README | 1 day | todo |
| H10 | Docs for AI coding tools: llms.txt, every docs page as Markdown, the component reference as one file a coding agent can read. llms.txt is cheap but rarely fetched (research shared 2026-10-21 cites an Ahrefs study: 97% of the files it saw got no requests in May 2026), so agent discovery rests on the skill (O1) and the docs MCP server (O4) | Claude Code and Cursor each build a working integration from the docs alone, timed | 1 day | todo |
| H11 | Migration guides from OpenUI and Thesys C1, and a public examples repo with runnable apps (Next.js, Vite, plain HTML, SwiftUI, Compose, a Python backend) | Each example runs in CI; each guide tried on a real app | 2 days | todo |
| H12 | Security and execution model page: what the SDKs run (no model text is ever evaluated; What-if formulas are compiled by the core), what they load (only the media origin and the app's own hosts), what the API keeps (nothing by default), what a trial token can do | Reviewed; linked from the README, SECURITY.md and the "when to use" page (O5) | 0.5 day | todo |

Exit: a developer who has never seen it gets UI on screen in under 15
minutes on each platform, timed with two real people.

## Phase I: private beta (4 weeks)

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| I1 | Recruit 10 to 20 design partners building AI apps; free credit; weekly call or written check-in; demos booked through Calendly; calls recorded and transcribed with Fathom, with the partner's consent asked at the start, and what they say about MorphScreen (bugs, missing components, confusion, pricing) pulled from the transcripts into the tracker and the issues; a tracker of who, what they build, their stage and the last check-in | 10 signed up; every call's notes in the tracker within a day | ongoing | todo |
| I2 | Measure in production (diagnostics only, no content): validity, repair rate, time to first component, errors per platform (the first data for U3 to U5) | Weekly numbers on the scoreboard | ongoing | todo |
| I3 | Fix every P0 and P1 partners find | None open | ongoing | todo |
| I4 | Support: support@ on the domain (K9), a Discord or Slack for partners, a public issue tracker (a public feedback repo while the code is private), a first-reply target | A partner reports a bug without asking how; every report answered within the target | 1 day | todo |

Exit: at least 5 partners using it every week; no P0 open for 2 weeks.

## Phase J: release gates and launch (2 weeks)

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| J1 | Release gates: every scoreboard axis ahead or tied, or a written reason the comparison doesn't apply (table below) | All green | 2 days | todo |
| J2 | Public benchmark page with the method and the raw answers | Published | 1 day | todo |
| J3 | Pricing live, billing tested with a real card, status page up, alerts on | Real payment and refund done | 1 day | todo |
| J4 | API v1 and SDK 1.0 with a deprecation policy | Tagged and published | 1 day | todo |
| J5 | Launch posts in your voice, with demo videos and GIFs of the morphs (also for the README and the site): Show HN, Product Hunt, X, LinkedIn, and the communities where AI app developers are | Posted | 2 days | todo |
| J6 | Open the repository, when you decide: the git history scanned for secrets, business notes (the K rows, pricing, provider terms) moved somewhere private, CONTRIBUTING with a CLA or DCO, issue and PR templates, a code of conduct | Nothing private anywhere in the public history; a stranger's first PR can be reviewed and merged | 2 days | todo (timing yours) |

| Axis | Today (2026-10-15) | Target at release |
|---|---|---|
| System prompt tokens | ahead (1,121 vs 14,041 for the chat library, 5,017 for the benchmark's) | ahead |
| Validity, full benchmark, Nemotron 3 Ultra | ahead (89.7% vs 81.0% on core v0.6; briefs valid every time 32 vs 26 of 46) | ahead |
| Validity, full benchmark, DeepSeek V4 Flash | behind (91.9% vs 94.4%, v0.1 prompt; rerun needs credit) | ahead |
| Validity, small open model | ahead (70.7% vs 31.5%, Nemotron 3 Nano 30B-A3B) | ahead |
| Blank answers | even on Nemotron (0 vs 0), ahead on the small model (0 vs 4), behind on the DeepSeek pilot (6 vs 3) | at most equal |
| Answer tokens | ahead | ahead |
| Download to show an answer | ahead (about 158 KB brotli with the WASM core vs 787 KB) | ahead |
| Parse and streaming cost | ahead: streaming all briefs 9.1 ms vs 1,190 ms (130x); a finished answer parsed whole only 5.2 vs 5.8 ms (WASM) | at least 5x faster (Rust) |
| Memory while streaming | ahead (18x vs 52x the answer's size) | ahead |
| Time to first component, through the API | not measured (needs G) | ahead of Thesys's API |
| Layout shifts while streaming | ahead (0.010 vs 0.914) | zero |
| Accessibility | ahead (0 vs 610 axe violations) | zero axe violations |
| Blind preference between screenshots | not measured (Q10) | at least 55% over OpenUI |
| Layout defects per answer | web 0.07 at 390 px and 0.02 at 760 (OpenUI 0.69 and 0.31); Compose 0.05 and 0.05; SwiftUI 0.07 and 0.05 (OpenUI's Swift port 0.11 and 0.16) | at or below OpenUI's on every platform |
| Interactive charts, images, quizzes | none of them | all three on every platform |
| Platforms | ahead: HTML, web, SwiftUI, Compose (desktop; Android build pending) vs React and a Swift port in review | web, HTML, iOS, Android vs React |
| Native rendering (SwiftUI) | ahead (1.7 s vs 23.5 s main thread; 0 vs 1 crash) | ahead |
| Device features | ahead | ahead |
| Components | ahead counted the same way (66 vs 63 standalone; 68 vs 84 with parts) | ahead, counted the same way |
| Pack briefs | ahead (92.9% vs 80.4% valid, 112 answers; 65,875 vs 124,582 answer tokens) | ahead |
| Cost per 1,000 responses, same model | not measured (needs G and K4) | ahead |

## Phase K: business and legal (alongside, from week 1)

| Step | What | Done when | When | Status |
|---|---|---|---|---|
| K1 | Pick the name; register the domain, npm and GitHub orgs, store developer names, social handles (the trademark is K8) | Name chosen; domain and orgs held | week 1 | done: MorphScreen; morphscreen.com registered 2026-10-17 (until 2027-10-17), the @morphscreen npm org and the morphscreen GitHub org (the repo is github.com/morphscreen/morphscreen); store developer names and social handles still to take |
| K2 | Company and tax with a CA: sole proprietorship to start fast, or LLP / private limited if you plan to raise; GST registration and a LUT for exported services; a bank account that takes foreign payments | Registered | weeks 1 to 4 | todo |
| K3 | Payments: merchant of record (Paddle, Lemon Squeezy, Dodo Payments; they handle VAT and sales tax for about 5%) or a gateway (Stripe, Razorpay; lower fees, tax is ours); usage billing wired to metering | Real card, refund and failed payment tested | weeks 3 to 6 | todo |
| K4 | Model provider agreement: OpenRouter's and DeepSeek's terms forbid reselling, so bundled tokens need a written deal. Contact DeepSeek, Together, Fireworks and DeepInfra: reseller or enterprise terms, price per million tokens, zero data retention, rate limits; plus a fallback provider | Signed | start week 1, the longest lead time | todo |
| K5 | Pricing: unit economics per response (ours about 2.6k tokens all in, OpenUI about 17.4k on the same briefs); free, starter and growth plans with bundled tokens and overage; at least 60% gross margin; a per-call plan for customers who bring their own key (P2) and the cost of the free trial (P1); compare Thesys ($49 for 25K calls plus the customer's own tokens) and Tambo ($25 for 200K messages) | Price sheet decided | weeks 4 to 8 | todo |
| K6 | Legal: terms of service, privacy policy, acceptable use, data processing agreement, sub-processor list (Calendly and Fathom included, since they hold partners' names and call recordings), SLA; India's DPDP Act and GDPR (camera, location and files make this matter; so does recording calls); App Store and Play privacy labels | Published | weeks 6 to 10 | todo |
| K7 | Accounts and costs: Apple Developer ($99 a year), Google Play ($25 once), Calendly and Fathom (free plans to start), budget for benchmark runs and the beta's bundled tokens | Accounts open, budget set | week 2 | todo |
| K8 | Trademark: search for MorphScreen, then file in India (classes 9 and 42), then the US; note MammoScreen (Therapixel, medical imaging AI) as the nearest existing mark | Filed in India; US filed or decided against | before the beta (I) | todo (yours) |
| K9 | Email on the domain: hello@ and support@, SPF, DKIM and DMARC, a sender for product mail (Resend, Postmark or SES) | Mail from the domain lands in the inbox at Gmail and Outlook; DMARC reports arrive | before N3 | todo |
| K10 | IP assignment: once the company exists (K2), assign the code, the name and the domain from you to it | Signed | with K2 | todo |
| K11 | Startup India (DPIIT) recognition, for the tax benefits | Recognised | after K2 | todo |
| K12 | Credits: AWS Activate, Google for Startups, Microsoft for Startups and the model providers' startup programs, for benchmark runs and the beta's tokens | Applied; what each gives on record | after K2 | todo |
| K13 | Only if you raise: a deck and a data room (the scoreboard, the roadmap, the cap table, the IP assignment) | Ready | before raising | todo |

## Phase N: website and waitlist (2 weeks, start held)

Agreed 2026-10-20 and held until you say go; it has to be live before the
private beta (I) recruits from it. The site lives in this repository and
shows the real SDK, never a mock of it.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| N1 | Landing page in this repo (site/): static HTML in the Q11 look, built from the core's own server HTML, every number read from bench/scoreboard.jsonl at build so none can go stale | 0 layout defects at 390 and 760 px in light and dark (bench/quality/check.js); Lighthouse 95 or more on mobile in every category; checked in Safari and Chrome | 3 days | todo (held) |
| N2 | Live demo: a recorded answer streaming through the real SDK beside OpenUI's renderer, replayable | Runs in Safari, Chrome and Firefox, on a phone too | 2 days | todo (held) |
| N3 | Waitlist or request-access form: a backend on badal-core with rate limits and bot protection, a confirmation email (double opt-in, K9), consent text for India's DPDP Act and GDPR, an export for I1, onboarding emails to people let in | A signup confirmed end to end; rate limits and duplicates tested; someone's data deleted on request | 2 days | todo (held) |
| N4 | Deploy on badal-core behind morphscreen.com: Caddy with TLS, brotli and gzip, security headers (CSP, HSTS), www to the bare domain, a deploy script | SSL Labs A+; every security header set | 1 day | todo (held) |
| N5 | SEO: titles and descriptions, Open Graph images, sitemap and robots, structured data, Search Console and Bing; comparison pages against OpenUI, Thesys C1, A2UI and the Vercel AI SDK's generative UI, each with measured numbers | Indexed; structured data passes Google's test | 2 days | todo (held) |
| N6 | Analytics without cookies, self-hosted (Umami or Plausible) | Visits and signups counted; no consent banner needed | 0.5 day | todo (held) |
| N7 | Blog and changelog: benchmark write-ups and release notes, with RSS | The first two posts up | 1 day | todo (held) |

Later the same site carries the docs (H1), the playground (H2), the public
benchmark page (J2), pricing (J3), the legal pages (K6) and the status page
(G8).

Exit: morphscreen.com live with the landing page, the demo and a working
waitlist; every number on it traces to the scoreboard.

## Phase O: agent-first onboarding (2.5 weeks)

Added 2026-10-21. No one can make an assistant pick MorphScreen, but we can
make it the easiest generative UI SDK for a coding agent to find, try and get
working, and then measure that (R2). The parts that need a published package
ship with H4 and H6.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| O1 | The MorphScreen skill for coding agents: SKILL.md saying when MorphScreen fits and when it doesn't, recipes per stack (Next.js, Vite, plain HTML, SwiftUI, Compose, a Python backend), streaming and custom components, troubleshooting, a verify script and runnable examples; shipped inside the npm package and through Claude Code's plugin marketplace, Codex's skills and Cursor's rules | Claude Code and Codex load it for a generative UI request and follow it without inventing an API, checked on 10 requests each | 3 days | todo |
| O2 | `npx morphscreen init`: finds the framework and the package manager, installs the SDK, wires a renderer and a streamed demo answer, registers two example custom components, then runs O3 | A working streamed answer in a fresh Next.js (App Router), Vite and plain HTML project, with npm, pnpm, Yarn and bun | 3 days | todo |
| O3 | `npx morphscreen doctor`: SDK versions, framework support, the WASM core loading under the app's bundler, environment, renderer setup, custom component schemas, API reach and every known mistake, each with its fix; `--json` for agents | Each known mistake, made on purpose in a test project, is found and named with its fix | 2 days | todo |
| O4 | A docs MCP server, read-only, hosted and runnable with npx: search the docs, a quickstart and a tested example per stack, a component's schema, what works with what, a known error's fix, and two things only we can offer: check an answer with the core's diagnostics per line, and render it to HTML | Listed in the MCP registries; with it, an agent fixes a broken answer and finishes an integration that fails without it | 3 days | todo |
| O5 | "When to use MorphScreen, and when not": the measured reasons (answer tokens, validity, streaming cost, native iOS and Android, layout defects, the security model) and the cases where OpenUI, CopilotKit, the Vercel AI SDK or A2UI fit better | Every claim links to its measurement; every competitor fact checked at its source on the day it goes up | 1 day | todo |

Exit: from a clean Next.js app, Claude Code and Codex each integrate
MorphScreen with a working streamed answer, without help, in at least 18 of
20 runs.

## Phase P: ways to try and pay (2.5 weeks, after G1 to G5)

Added 2026-10-21. With open-source SDKs a developer can pair them with any
model through OpenRouter and write validation and retries themselves; the
research shared that day found the same pressure on OpenUI's paid gateway
(as it reports: free for 3,000 calls, $49 a month for 25,000, $499 for
500,000, tokens at the provider's price, Autofix billed per successful
repair; to be checked at the source before we quote it). So the API has to
earn its price, trying it must cost the developer nothing, and bringing your
own key lets us sell before the provider agreement (K4), since we would not
be reselling tokens.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| P1 | Agent trial without an account: a public endpoint hands out a short-lived token for generation only; a small quota per token, session and IP, capped input and output, one inexpensive model, a daily spend cap that cuts off by itself, little kept; our provider keys never reach the caller | An abuse test (many IPs, replayed tokens, oversized input) stays inside the caps and spend stops at the cap; an agent gets from nothing to a working answer in one sequence of calls | 3 days | todo (budget yours) |
| P2 | Your own key: a customer's OpenRouter, OpenAI, Anthropic or Google key runs the model, stored encrypted and never logged; we charge per call for validation, repair, streaming and monitoring, with no markup on tokens | A key from each of the four works end to end; a revoked key fails with a clear error; a test shows the key never appears in logs or errors | 3 days | todo |
| P3 | Repair on its own: `/v1/repair` takes an answer and the model it came from and returns the repaired answer and what changed, billed only when the result is valid | Works with any model and with the open-source SDK alone; billing counts only successful repairs over a test month | 2 days | todo |
| P4 | Where open source ends: the server package (H7) validates while streaming for free; whether it also asks the app's own model to fix the lines it flags, or that stays in the API (P3), is the line between open source and paid | Decided and written in the docs | 0.5 day | todo (decision yours) |
| P5 | Three ways in: the agent trial, a developer account with a larger free quota, and a production project with quotas, monitoring, billing and support; moving up changes no SDK code | A trial token becomes an account and then a project with no change to the app's code | 1 day | todo |
| P6 | Cost page: cost per 1,000 working interfaces through OpenRouter with OpenUI's SDK, through Thesys's gateway, and through MorphScreen with our tokens and with your own key, from measured tokens and repair rates (ours about 2.6k tokens all in, OpenUI about 17.4k on the same briefs) | Method and numbers published; competitor prices checked at the source on the day | 1 day | todo |
| P7 | OpenRouter's format both ways: your own key (P2) takes an OpenRouter key with OpenRouter's model names (`anthropic/...`, `openai/...`) and passes its `models` fallback list and `provider` routing preferences through as written; and our API speaks OpenRouter's version of the OpenAI chat format, so an app that already calls OpenRouter switches by changing its base URL and keeps its key, model names and fallbacks | OpenRouter's own SDK and the OpenAI SDK pointed at our base URL work unchanged in a recorded app; fallbacks and provider preferences behave as on OpenRouter; usage and cost come back in OpenRouter's fields | 2 days | todo |

Exit: an agent tries MorphScreen without an account inside a hard spend cap;
a customer brings their own key, OpenRouter's included, and an app already on
OpenRouter switches by changing its base URL; a repair is billed only when it
succeeds.

## Phase R: evidence and AI visibility (2 weeks, then monthly)

Added 2026-10-21. The scoreboard compares our format with OpenUI's; this
phase compares whole products on the tasks developers bring, and measures
whether assistants find, describe and successfully use MorphScreen. Same
models, same task wording and the same pass rule for every product, and the
harness is published.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| R1 | Cross-SDK task suite: a dashboard from a prompt, five custom components, a complex form, progressive streaming, malformed model output, a generation cut off midway, adding it to an existing Next.js app, 100 concurrent sessions, cost per working interface; MorphScreen, OpenUI, CopilotKit and the Vercel AI SDK on the same models (multi-turn editing joins it with U2) | Results and harness on the public benchmark page (J2): time to a working result, manual fixes, failed generations, tokens, latency, runtime errors and pass rate per task | 5 days | todo |
| R2 | Agent implementation success: 20 runs per coding agent (Claude Code, Codex, Cursor) per SDK from a clean project with the same request | Success rate, help needed, wrong-API failures and time per run published for every SDK | 3 days | todo |
| R3 | Recommendation tracking: 30 fixed developer questions ("the best generative UI SDK for React", "compare OpenUI with alternatives", ...) asked each month of the assistants we can use, several times each, with the conditions recorded | A monthly report: how often MorphScreen is recommended, described correctly, and its docs found | 2 days, then monthly | todo |
| R4 | Act on R1 to R3: a wrong description fixed where it comes from (docs, comparison pages, registry listings), a failed integration fixed in the SDK, skill or docs, then the run repeated | Every finding has a fix and a rerun | ongoing | todo |
| R5 | Be where agents and developers look: npm keywords and README, the MCP registries for O4, Claude Code's plugin marketplace and Codex's skills for O1, the generative UI lists and directories | Listed in each; R3 shows whether it changed anything | 1 day | todo |

Exit: a public, rerunnable comparison with OpenUI, CopilotKit and the Vercel
AI SDK; a monthly visibility report, acted on.

## Phase S: search, content and press (2.5 weeks, then ongoing)

Added 2026-10-21 at your request. N puts the site up and R measures what
assistants say; this phase earns the attention: search rankings (SEO),
being the answer AI assistants give (GEO), links from sites developers trust,
writing that spreads, and MorphScreen named in articles. Anything published
under your name goes out in your voice, under your public writing rules, and
only after you read it.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| S1 | SEO past the site's own pages (N5): research what developers search for (generative UI, an AI UI SDK, rendering model output as UI, streaming UI in React, SwiftUI or Compose, alternatives to OpenUI and CopilotKit), a page for each intent (use cases, tutorials, comparisons, docs), internal links, Core Web Vitals, and targets for S2 to S5 | 30 searches tracked monthly with our position; every page indexed and passing Core Web Vitals; targets written down | 2 days | todo |
| S2 | GEO, being the answer AI assistants give: every question R3 asks answered directly on one page (a plain statement with the numbers, the date and the method), one product description used everywhere, FAQ and comparison pages with structured data, Markdown copies of pages, and your call on which AI crawlers robots.txt lets in (GPTBot, ClaudeBot, PerplexityBot, Google-Extended) | Every R3 question has its page; the monthly R3 report shows how often assistants name or cite MorphScreen | 2 days | todo |
| S3 | Content on the internet: technical posts (the benchmarks, how the streaming parser works, one Rust core in the browser and on phones, generative UI in each framework), tutorials and short videos of the morphs; two a month on our blog, cross-posted to dev.to, Hashnode and Medium with the original linked as canonical, and shared where developers already talk about this | Two posts a month for three months, each with measured numbers; visits and signups per post tracked (N6) | 4 days, then ongoing | todo |
| S4 | Backlinks, earned only: the awesome lists for generative UI, React, Rust, Swift, Android and LLM apps; the integration pages of the frameworks we adapt to (L2); MCP and skill registries (R5); developer directories (AlternativeTo, StackShare, Product Hunt); example repos and guest posts that link home; no bought links | Referring domains tracked monthly, with each link and where it came from | 2 days, then ongoing | todo |
| S5 | Name in articles: a press kit (logo, screenshots, a one-paragraph description, the benchmark numbers, a short founder bio); pitches to the newsletters and writers who cover developer tools and AI (JavaScript Weekly, React Status, This Week in Rust, iOS Dev Weekly, Android Weekly, TLDR AI, Console.dev, The Changelog), podcast guest spots, and talks where AI app developers gather | Press kit published; every pitch and mention tracked; at least one article or newsletter feature by the launch (J) | 3 days, then ongoing | todo |
| S6 | One monthly growth report: rankings and search traffic (S1), AI citations (R3), referring domains (S4), mentions (S5) and signups by channel (N6) | Every month from the site going live, each number tied to what was done that month | 1 day, then monthly | todo |

Exit: morphscreen.com ranks for the searches developers make about
generative UI, assistants cite it, and links, posts and mentions grow month
on month against the targets set in S1.

## Phase T: design token picker (3.5 weeks)

Added 2026-10-21 at your request. An app's answers should look like the app,
not like us: point the picker at the app's website or its project, and every
answer takes its faces, colours, radius, spacing, depth and motion, made
accessible and complete rather than copied rough. The web can start now; the
SwiftUI and Compose export follows M.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| T1 | One theme format: everything an answer's look depends on (faces and type scale, colour roles in light and dark, radius, spacing, depth, motion) as a W3C Design Tokens (DTCG) file; our own tokens written in it; the web, SwiftUI and Compose SDKs take a theme in that form | Our default theme goes through the format and back unchanged on every platform; the token tests (contrast in light, dark and mono) run on any theme | 2 days | done 2026-10-21: spec/theme.tokens.json (DTCG 2025.10) is now the one theme; `node spec/tokens.ts` generates the web CSS, Tokens.swift and Tokens.kt from it, and `node spec/tokens.ts check <file>` runs the contrast rules on any theme file. Each SDK reads a theme in that form at run time: applyTheme on the web (theme.js, 3.5 KB brotli, so index.js stays 29.3 KB), Theme.use(dtcg:) in SwiftUI, MorphTheme.fromDtcg in Compose; aliases are followed and a broken file names the wrong token. Tests: the file read on each platform equals the built-in theme, render/tokens.css is the theme's CSS byte for byte, the default and a second theme (serif, square corners) pass the contrast check and a low-contrast one fails it, and test-theme.mjs puts the second theme on a page in light and dark, scoped and replaced (b1c595a). The SwiftUI and Compose SDKs now bundle IBM Plex for M1 and M3 |
| T2 | Picking from a website: a headless browser opens the home page and a few inner pages at phone and desktop widths, in light and dark where the site has both, and reads computed styles: body and heading faces with their sizes, weights and line heights; page, surface, text, muted text and borders; the accent from links and primary buttons; the radius of buttons, inputs and cards; shadows; the spacing rhythm; transition timing. Values are grouped into roles, not copied element by element | On 20 real sites of different styles, each picked role matches a designer's reading of the site, checked by hand, with what was found, inferred or guessed listed | 4 days | todo |
| T3 | Picking from the project: a Tailwind config, CSS custom properties, a shadcn/ui or MUI theme, DTCG token files and Figma variables exports, read directly when the project has them, since they are what the site was built from | Each of those inputs from a real project gives the same theme as picking from the site it builds (T2), or a better one | 3 days | todo |
| T4 | From close to right: fill what a site doesn't show (a dark palette for a light-only site, chart series and tone colours in the brand's hue family, focus and disabled states); raise contrast to WCAG AA in light, dark and mono while keeping each hue; keep radius, shadows and spacing inside our layout rules; load faces legally (the site's own font files where their license allows, otherwise the nearest open match, never a copied commercial font) | Every picked theme passes the token tests, and the layout audit finds 0 defects and 0 low-contrast answers on all 177 recorded answers | 3 days | todo |
| T5 | Live in the page: the web SDK's `theme: "inherit"` reads the host page's own computed styles when an answer mounts, so answers match the page they sit in with no setup, and follows the page when it switches between light and dark | On the 20 sites (T2), answers inside the page match the picked theme; layout shift unchanged | 2 days | todo |
| T6 | Review and export: `npx morphscreen theme <url or path>` and a page showing the 46 briefs in the picked theme beside screenshots of the site, every value marked taken, inferred or corrected and editable; export as CSS variables, SwiftUI and Compose tokens and a DTCG file; a `pick_theme` tool in the docs MCP server (O4) | A developer goes from a URL to a reviewed theme in their app in under 5 minutes, timed | 2 days | todo |
| T7 | Does it look native: for each of the 20 sites, screenshots of answers in the picked theme mixed with the site's own components, shown to a vision model and at least five people who say which belong to the site | Answers placed on their own site at least 80% of the time; every miss fed back into T2 and T4 | 2 days | todo |

Exit: point it at a website or a project and answers take that site's look:
on 20 real sites, 0 layout defects and 0 contrast failures, and judges place
an answer on its own site at least 80% of the time.

## Phase M: native redesign, SwiftUI and Compose (3 weeks, after Q11)

Q11 redesigns the web first (decided 2026-10-18). This phase brings iOS and
Android to the same look and motion: the same tokens from spec/tokens.json
and the same morphable shapes from the core, so the three platforms don't
drift apart.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| M1 | SwiftUI: the Q11 tokens and every component redrawn; custom controls where SwiftUI's own don't fit the look | Every brief's screenshots match the web's look; 0 layout defects (nativecheck) in light, dark and mono | 1 week | todo |
| M2 | SwiftUI morphs: the core's morphable shapes as animatable SwiftUI shapes; the same streaming and interaction morphs as the web; off under reduced motion | Every web morph has its SwiftUI match; tests check the shapes and that reduced motion turns them off | 3 days | todo |
| M3 | Compose: the Q11 tokens and every component redrawn | As M1, on Compose (Check.kt) | 1 week | todo |
| M4 | Compose morphs: path morphs from the core's shapes | As M2, on Compose | 3 days | todo |
| M5 | On phones: once D1 and E1 build for devices, the redesign and the morphs checked on an iPhone and an Android phone | Screenshots and frame times from both | 2 days | todo |

Exit: web, iOS and Android look and move alike, with nothing of the old look left.

## Phase L: every agent protocol and every surface (10.5 weeks, after J)

Answers are only useful where people already are. Q9 brings AG-UI, the
event stream agent frameworks send to a frontend; this phase covers the
rest of the places people meet agents in 2026: chat hosts that run
third-party UI in a sandbox (MCP Apps in Claude, ChatGPT and VS Code), other
generative UI formats agents already speak (Google's A2UI, OpenAI's ChatKit
widgets and Open-JSON-UI), the frameworks agents are built with, and
surfaces that aren't a browser at all: Slack and Teams, voice, checkout and
the OS assistant. Each step makes one of them take our answers with no
extra work for the app, and keeps our rules: nothing loads from a host the
app didn't choose, and an action only does what the reader did.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| L1 | MCP Apps (the io.modelcontextprotocol/ui extension, spec 2026-01-26): an MCP server whose tools return our answer with a `ui://` resource (text/html;profile=mcp-app) running the web SDK in the host's sandboxed iframe; actions go back over the Apps bridge as tool calls or follow-up messages; only the media origin loads | The same answers render and their actions round-trip in Claude, VS Code and one more MCP Apps host (ChatGPT, Goose or MCPJam), inside each host's sandbox rules | 4 days | todo |
| L2 | Framework adapters, each a small package with a running example: Vercel AI SDK (message parts and useChat), OpenAI Agents SDK, LangGraph (its UI messages), Mastra, CrewAI, Pydantic AI; each works on the open-source SDK alone or on the API's OpenAI-compatible endpoint (G1) | Every example runs in CI; a fresh Next.js app shows an answer in under 5 minutes, timed on a clean machine | 4 days | todo |
| L3 | A grammar for any model: the catalog exported as a grammar for constrained decoding (Lark for OpenAI's custom-tool grammars, GBNF for llama.cpp, the formats of llguidance and XGrammar for vLLM and SGLang), so a model can't write a broken tag | Valid answers with the grammar on, measured on the small models (Nemotron nano 30B, Gemma): at least 98% | 4 days | todo |
| L4 | A2UI both ways (v0.9.1, v1.0 candidate): read A2UI surfaces into our tree so our SDKs render an A2UI agent, and write our answers as A2UI messages so A2UI's renderers (React, Lit, Angular, Flutter's GenUI SDK) draw ours; advertise the A2A extension in an agent card. This is also our way onto Flutter before a Flutter SDK | A2UI's sample surfaces render in our three SDKs; our 46 briefs render in A2UI's React and Flutter renderers, with what doesn't map listed | 5 days | todo |
| L5 | More frontends: a web component (`<morphscreen-answer>`) for Vue, Svelte, Angular and plain pages; React Native (Expo) on the C core; a terminal renderer; email-safe HTML; plain Markdown for a client that can't draw anything | The 46 briefs on each: the layout checker where there's a layout engine, a reviewed snapshot for terminal and email, and nothing dropped without a fallback | 8 days | todo |
| L6 | Chat apps: Slack Block Kit (with the agent blocks Slack announced in April 2026: card, alert, carousel, data table), Microsoft Teams Adaptive Cards, Discord components; each component maps to the nearest native block and the rest becomes text with a link to the full answer | The 46 briefs posted to a test Slack workspace and Teams tenant, with a report of what mapped, what fell back and what was lost | 4 days | todo |
| L7 | Agents in the browser: the web SDK registers an answer's forms and actions as WebMCP tools (feature-detected; Chrome's preview) so an in-browser agent fills a form or votes through the same path as the reader | Chrome's WebMCP preview drives the inputs and interactive packs through tools; nothing changes where the API is absent | 2 days | todo |
| L8 | Voice: next to the UI, the core gives a spoken track (what to say for each block, numbers read the way people say them, nothing said twice) so a voice agent (OpenAI Realtime, LiveKit, Pipecat) talks while the UI fills in | A LiveKit example speaks and draws 10 briefs; the spoken track judged complete and not redundant | 4 days | todo |
| L9 | Checkout: the commerce pack's actions carry an Agentic Commerce Protocol checkout (OpenAI and Stripe) and an AP2 mandate where the app asks for one, so a cart the model drew hands off to a real checkout and the model never sees a card | A Stripe test-mode purchase completes from a Cart answer on web and iOS | 4 days | todo |
| L10 | The OS assistant: an answer's actions exposed as Android AppFunctions (for Gemini) and Apple App Intents (for Siri), so the system assistant can run them | On devices, Gemini's preview and Siri add an event and cast a vote from an answer | 4 days | todo |
| L11 | OpenUI Lang in: the core reads OpenUI Lang answers into our tree, so an app built on OpenUI's prompt and components switches renderers without changing its prompt, then moves to our format when it likes | OpenUI's own example answers render in our three SDKs, with what doesn't map listed | 4 days | todo |
| L12 | Your own design system: our components drawn with the app's existing library (shadcn/ui, MUI, hosanna-ui) through the custom component registry, so answers look like the rest of the app | The 46 briefs render through the shadcn/ui and MUI mappings with 0 layout defects | 4 days | todo |

In this order: L1 reaches the most people for the least work (one sandboxed
web page runs in Claude, ChatGPT and VS Code), L2 and L3 make it easy and
reliable on any stack and model, and the rest follow. L10 needs devices and
Gemini's AppFunctions preview. Specs move fast here (A2UI went from 0.8 to
a 1.0 candidate this year, and WebMCP's API name changed): each step pins
the version it implements and the scoreboard says which.

Exit: answers render, with their actions working, in at least two MCP Apps
hosts, the A2UI renderers, Slack and Teams, and a voice agent.

## Phase U: living answers (18.5 weeks, after J)

Added 2026-10-22 at your request, for after the first release. Today an
answer is drawn once: a change means a new answer, what the reader did in
the old one is lost, nothing learns from how answers fail in use, and a
team's own rules live only in its prompt. This phase makes answers living
things, from three research directions and one foundation under them:

- Edit in place (U1, U2): the foundation. The model changes the answer the
  reader already has instead of writing a new one. Motivated by
  EvoGenUI-Bench (arXiv 2608.29387, from the research you shared; to be
  read at its source before we quote it), which reports models passing
  most single edits but failing most five-turn episodes.
- Improving from use (U3 to U5): the SDKs report what goes wrong while an
  answer is in use, the API repairs the failing part and learns across
  answers. The idea came as "TeleGen"; no paper by that name could be found
  on 2026-10-22, so it is built on its merits and not cited.
- Shaped by the reader (U6 to U9): Elicitive User Interfaces (arXiv
  2609.23642, Kim, Min, Xia and Kim, 2026) found that an interface which
  draws out preferences surfaces ones users hadn't formed, that
  preferences vary more by person than by task, and that people become
  consistent about how they like to be asked.
- Within a brand's rules (U10 to U12): GUIDE (arXiv 2609.21285, Lee, Wang,
  Moy, Nagubandi and Wu, 2026) adapts a generator from designers' edits
  through prompt optimization and a conformance scorer, and 12
  practitioners preferred its output to a baseline of exemplars and a
  model-written design.md. Our look can't drift (the renderer and the
  theme, T1, fix colours, type, spacing and corners), so the rules here
  are about composition: which components, how dense, how worded.

U1 comes first and U7 can start any time after J. U3 to U5 need real
traffic, so they follow the beta's measurements (I2). U10 to U12 build on
the playground (H2) and the dashboard (H3). U6, U8 and U9 follow U1.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| U1 | Edit an answer in place: stable node ids (today they are by position, so an insertion renumbers everything after it), a patch in the format that names the nodes it replaces, adds after or removes ("add a date filter after the chart" changes only what it must), the core validating a patch like an answer and listing what changed, the SDKs morphing the old nodes into the new ones. What the reader did (quiz answers, typed fields, ticks, slider positions, hidden chart series) stays with the nodes it belongs to, and the answer before each edit is kept, so one action takes an edit back | On the U2 tasks: every edit keeps what the reader did and changes only the nodes it names; a patch split at any point gives the same tree (the conformance suite, B6); answer tokens per edit at most a third of regenerating the answer; undoing an edit restores the answer and its state exactly, on web, SwiftUI and Compose | 4 weeks | todo (after launch) |
| U2 | Multi-turn edit benchmark: five-turn editing tasks (add a filter, keep my colours, compare with last month, fix the phone layout, make the chart interactive), each turn checked by rules the task states. Read EvoGenUI-Bench at its source first and use its tasks if their license allows; otherwise write our own in its shape. Our patches (U1), our format regenerating each turn, and OpenUI regenerating, on the same models | Turn pass rate and whole-episode success for all three, with the harness and raw answers on the public benchmark page (J2); ours with patches ahead of both on whole episodes, or a written reason why not | 1 week | todo (after launch; model runs need a budget) |
| U3 | Health events from the SDKs, off unless the app turns them on and carrying no answer text: a component drawn as a plain list because nothing could draw it, a chart with no numbers, an image refused or failed, a map with no places, a button or follow-up that does nothing, taps again and again on something that isn't tappable, a form refused three times, a field left half done, a What-if result that can't be worked out, a layout defect the on-device checker finds (the web's check.js, Check.kt and nativecheck rules). Each event names the answer, the node, the component type, the rule, the model, the prompt and catalog versions and the platform | Each kind, made on purpose in a test answer, is reported by all three SDKs; a test reads every field of every event and finds no answer text; with reporting off nothing is sent | 1 week | todo (after launch) |
| U4 | Live repair of the failing node: when a health event (U3) or a diagnostic lands on an answer still on screen, the API asks the model to repair that node only (G4's line-level repair, aimed at one node) and sends it as a patch (U1); repair is billed only when it succeeds (P3) | On recorded answers with a planted failure of each U3 kind, the repaired node is valid and the failure gone in at least 80%, the rest of the answer unchanged byte for byte; billing counts only successful repairs over a test month | 1 week | todo (after launch) |
| U5 | Learn across answers: failure rates per 1,000 answers by component, model, prompt version and platform on the dashboard (H3), a weekly list of the worst (each with example diagnostics, never answer text), and every prompt or catalog change checked against the same rates so a regression shows within days | The dashboard shows the rates from the beta's traffic (I2); a prompt change replayed against recorded traffic that raises any rate is flagged automatically; at least one prompt or catalog fix driven by it, its rate measured before and after | 1 week | todo (after launch) |
| U6 | Ask with UI: for a vague request ("help me understand my study progress"), the model answers with `<Choose>`, two or three small real previews (a timeline, a calendar, a table); the reader picks one or parts of several and the pick goes back as the next turn, which expands it. A prompt rule and a gate keep it to requests that are really vague | Gated like a pack: no validity drop on the regular briefs, and `<Choose>` used on at most 1 in 20 clear requests and on most of 20 new briefs written to be vague; on those 20, fewer turns to an accepted answer than without it (simulated readers first, then people), on web, SwiftUI and Compose | 2 weeks | todo (after launch) |
| U7 | Switch a view on the device: Table, Chart, KeyValue and Compare switch among the views their data allows (a table, bars, a line, cards) with no model call, since the data is already in the answer; the core draws each view, so all three platforms match; the reader's choice is reported as state, for the app and for U9 | Every data component in the 46 briefs switches on all three platforms with no network call; 0 layout defects and 0 axe violations in every view; the choice comes back as state | 1.5 weeks | todo (after launch; can start any time after J) |
| U8 | Shape by touching: on any block, pin it (it survives every later edit), remove it, ask for less detail or more like it, or change its type; each is an action carrying the node id, and the model answers with a patch (U1) | On all three platforms each is reachable by pointer, touch, keyboard and screen reader; in the U2 runs pins hold in every patch, and a removed block stays removed | 2 weeks | todo (after launch) |
| U9 | A reader's preferences: what they choose (U6, U7) and change (U8) becomes a short profile ("prefers tables, short answers, no charts on a phone, rather not be asked") that the API puts in the prompt as one line, and how often a reader is offered choices adapts to them. Off unless the app turns it on; kept by the app or by the API per end-user id; the reader can see and delete it (India's DPDP Act and GDPR, K6) | With simulated readers of different tastes on the U2 and U6 tasks, answers match a reader's stated preferences more often with the profile than without; a deletion request removes it everywhere, tested | 1.5 weeks | todo (after launch) |
| U10 | A project's design rules, in two strengths: hard rules compiled into the catalog and validator, so the core enforces them ("never Gauge", "products use our ProductCard", "at most one chart in an answer"; a broken one is a diagnostic and repaired, U4), and soft rules put in the prompt and scored ("titles in sentence case", "lead with the answer") | Rules files for three example projects; hard rules never broken in 200 answers per project (or repaired before they show); each soft rule's conformance measured with and without it | 1.5 weeks | todo (after launch) |
| U11 | Designers teach the rules by editing: in the playground (H2) a designer edits sample answers (swaps a component, deletes a block, reorders, rewords); the edits become proposed rules ("you replaced Table with Compare three times: make that a rule?"), and approved rules re-run the project's sample prompts with the conformance score before and after | At least three designers each teach a project its rules in under 30 minutes, and the score on that project's held-out prompts rises; what they found hard written down (GUIDE's study had 12 practitioners) | 1.5 weeks | todo (after launch; needs designers to test with) |
| U12 | A conformance report on every answer: which rules held and which broke, why, a suggested fix and the smallest node repaired, in the dashboard (H3) and from the API. Scored by the validator, the layout checker and the U10 rule checks; a model judge only for soft rules | On 50 answers labelled by a designer, the report agrees with the designer on at least 90% of rule verdicts; every repair it makes changes only the node it names | 1 week | todo (after launch) |

Exit: answers are edited in place without losing what the reader did (U2:
ahead of regenerating and of OpenUI on whole episodes), failures per 1,000
answers fall month on month (U5), vague requests reach an accepted answer
in fewer turns (U6), and a project's conformance rises after a designer
teaches it (U11).

---


## Order and timing

```
Weeks   1-2   A format freeze               K1 name, K2 company, K4 provider talks, K7 accounts
        3-5   B Rust core                   K3 payments, K5 pricing
        6-8   C web + F packs               K6 legal
        9-11  D iOS + F packs
       12-14  E Android + F packs
       15-21  Q quality and interaction (Q11 web redesign with SVG morphs, then Q10)
       22-25  G API                         K4 signed
       26-28  M native redesign (SwiftUI, Compose)
       29-33  H docs, dashboard, packages (npm, PyPI, Swift, Maven), license
       34-37  I private beta (fixes, last packs)
       38-39  J gates and launch
       40-48  L protocols and surfaces: MCP Apps, adapters, grammar, A2UI, the rest
```

N (website and waitlist, 2 weeks) starts when you say go and has to be live
before I; K9 (email on the domain) comes before it. O (agent onboarding, 2.5
weeks) runs beside H and ships with H4; P (trial, your own key, repair, 2.5
weeks) follows G1 to G5 and comes before I; R (evidence, 2 weeks) runs during
I and then monthly. L grows to 10.5 weeks with L11 and L12. S (search, content
and press) starts once N is live and keeps going, with S5 aimed at the launch
(J). T (design token picker, 3.5 weeks) can start on the web now; its SwiftUI
and Compose export follows M. U (living answers, 18.5 weeks) comes after the
first release, beside L: U1 (edit in place) first, U7 (switching views) any
time, U3 to U5 once real traffic arrives, U10 to U12 with the playground and
dashboard.

Cut line if time runs short: ship web, HTML and iOS, with Android as an early
access preview in the same release. That still leads OpenUI on platforms.

## After the first release

- A small fine-tuned model trained on validated answers, cheaper and faster
  than anything we resell (the long-term moat).
- Interactivity v2: state, conditions, lists, live data.
- Self-hosted and VPC deployment for enterprise.
- More platforms: a native Flutter SDK (until then Flutter draws our answers through A2UI, L4), desktop.
