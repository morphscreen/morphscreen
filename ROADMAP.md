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

A paid API that turns a model's answer into UI from one format, sold first
on the web (the web SDK and server-rendered HTML); iOS and Android, with the
device's own camera, maps, scanning, location and files, follow after the
launch. Customers send messages with their own OpenRouter key, which pays
for the model; we return a validated, streaming UI and charge per call, not
per token (decided 2026-10-22). Bundled tokens can come later, under a
provider agreement (K4). The SDKs are open source (decided 2026-10-20) and
the business is the API; the repository stays private until we choose to
open it (J6). Which license, and whether the Rust core ships as source or
only compiled, is settled in H6 before the first publish.

## Decisions already made

| Decision | Choice |
|---|---|
| Format | Markdown plus JSX-style tags (spec/format.md) |
| Core | Rust first: no_std + alloc, C ABI and WASM |
| Source | SDKs open source, the API closed; the repository private until J6 (decided 2026-10-20) |
| Launch | The web first, ready to sell, opened to everyone as a public beta with no private stage; iOS and Android after the launch (decided 2026-10-22) |
| Model tokens | Paid plans include the model: DeepSeek V4 Flash with reasoning off, on our OpenRouter key, up to about 8,000 tokens in and 4,000 out a call; free accounts get 100 such calls a month to try it without an OpenRouter account; any other model runs on the customer's own key, which counts the same (decided 2026-10-24; OpenRouter confirmed by email the same day that this is building their service into our product, section 5.1, not reselling access, section 7, on two conditions: customers agree to the model's terms, and we answer for their use). Before that, 2026-10-22 to 24, only the customer's own key |
| Payments | Razorpay (decided 2026-10-22) |
| The customer's key | Sent with each request in `Authorization`, as apps already send it to OpenRouter, passed on and never stored or logged; our own key in `X-MorphScreen-Key` (decided 2026-10-22) |
| Reasoning | DeepSeek V4 Flash answers with reasoning off unless the app sets its own; a repair never reasons, whatever the app set (decided 2026-10-23, A2) |
| Renders | `/v1/render` (an answer the app kept, drawn again with no model) is free but counted, within a fair-use limit set with the prices (decided 2026-10-22) |
| Name | MorphScreen (K1, 2026-10-17) |
| Quality bar | Benchmark every step; ahead of OpenUI on every axis at release |
| Analytics | An admin dashboard of our own (sign-ups, the funnel, revenue, what fails), Microsoft Clarity on the website for visitors who consent, cookieless counts of every visit, and every change judged by the number it moves, not by feel (decided 2026-10-22, phase V) |
| Prices | Free: 3,000 calls a month, 100 a day; Build $49 a month for 25,000 calls; Scale $499 a month for 500,000 calls; 20% off yearly (decided 2026-10-23, K5, beside Thesys C1's 3K free, $49 for 25K and $499 for 500K, its tokens also paid apart); a call is an answer that came back; renders apart, free within fair use |
| Logo | The Notch: a screen whose top folds in to make the M, with the S cut out of it; ink #0e1013 on light, #eceef2 on dark; the name in IBM Plex Sans SemiBold, outlined. Not registered, the name is (K8); the files go into the site (N1) and the press kit (S5) (decided 2026-10-23) |
| Packs | Every pack by default in the API and the SDKs (an app that names its packs gets those; [] is core alone, a prompt about half as long): the components readers can use (quizzes, maps, carousels, product cards) reach every answer (decided 2026-10-24, Q13) |
| Demos and calls | Calendly's free plan to book demos, offered 9 PM to 12 AM IST daily (8:30 to 11:30 AM in San Francisco, 11:30 AM to 2:30 PM in New York); Fathom's free tier records and transcribes the calls, and its notes drive a weekly look at what converts (decided 2026-10-21 and 22) |

## Launch sequence: web first

Decided 2026-10-22: the first goal is to sell on the web as soon as it is
production ready, opened to everyone as a public beta. Customers bring
their own OpenRouter key and we charge per call; payments go through
Razorpay; demos are booked with Calendly and noted with Fathom. Only what
selling needs comes before the launch, in this order (re-ordered
2026-10-25 at your request: the quickest steps first, keeping only the
orders that are forced, like a live server before what needs one); iOS, Android and
everything else follow it. The GitHub issues carry the same order: each
step's milestone and its place in the pinned launch plan.

| Order | Step | Why the launch needs it | Est. |
|---|---|---|---|
| 1 | G2 | The server, in Rust on the core | 2 days |
| 2 | G1 | The endpoints customers call | 3 days |
| 3 | P2 | The customer's OpenRouter key runs the model | 2 days |
| 4 | P7 | An app already on OpenRouter switches by changing its base URL | 2 days |
| 5 | G3 | Fallbacks and retries through OpenRouter | 2 days |
| 6 | G4 | Repair: what a call buys beyond the model's own answer | 2 days |
| 7 | G10 | The API's contract, which the docs and SDK generators read | 1 day |
| 8 | G5 | Accounts, API keys, rate limits, quotas and metering by calls | 4 days |
| 9 | G6 | Postgres; no prompts or answers kept by default | 1 day |
| 10 | V1 | The events and numbers we judge by, defined once, written by the server | 1 day |
| 11 | Q12 | Fixes from answers filmed for the reels: the web map, photos, sliders, the date, streaming placeholders (issues #238 to #248) | 5 days |
| 12 | Q13 | Answers to use, not just read: components where they show a thing better than words, a Product card with buttons, every pack by default | 1.5 days |
| 13 | P8 | The model included on paid plans, and 100 calls a month to try it free: DeepSeek V4 Flash on our OpenRouter key | 1.5 days |
| 14 | H12 | What the SDKs run and load, and what the API keeps | 0.5 day |
| 15 | V6 | The decision log: every change names the number it moves | 0.5 day |
| 16 | B8 | The validator flags tags it can't read, so a broken answer never passes as valid | 1 day |
| 17 | H9 | READMEs, SECURITY.md and a support policy | 1 day |
| 18 | C3 | The web SDK works in Safari and Firefox, not just Chrome | 1 day left |
| 19 | V2 | The admin, ours only: the tailnet, a second factor, an audit log | 1 day |
| 20 | G8 | Deployed on the VPS behind Caddy, monitored, backed up, load tested | 2 days |
| 21 | G7 | Security: limits, abuse controls, secrets, our own penetration test | 2 days |
| 22 | Q6 | Photos filled in live answers (msapi calls the media rewrite as an answer streams), and photos and map tiles allowed at production traffic (an Openverse client, a tile provider, or maps off at launch) | 1.5 days and yours |
| 23 | C5 | Answers drop into any app: styles scoped to the answer, variables named `--ms-*`, in a CSS layer | 2 days |
| 24 | C6 | A test that answers and the host app leave each other's styles alone (Tailwind and shadcn/ui, Bootstrap, MUI) | 1 day |
| 25 | N3 | Sign-up straight to a first API key | 2 days |
| 26 | V3 | The admin: every sign-up and account, with what they did | 1.5 days |
| 27 | N2 | The live demo | 2 days |
| 28 | G11 | Billing with Razorpay | 3 days |
| 29 | N1 | The landing page, with pricing and Book a demo | 3 days |
| 30 | N4 | The site deployed and secured | 1 day |
| 31 | H3 | The dashboard: keys, usage, billing, what failed | 4 days |
| 32 | H6 | The license, before anything is published (yours to decide) | 1 day |
| 33 | H4 | `@morphscreen/web` on npm | 2 days |
| 34 | H1 | Docs for the web and the API | 3 days |
| 35 | H2 | The playground, on the web | 3 days |
| 36 | N5 | Search basics and the comparison pages | 2 days |
| 37 | N6 | Analytics without cookies | 0.5 day |
| 38 | V4 | The admin: the funnel, retention, revenue and what fails | 2.5 days |
| 39 | V5 | Microsoft Clarity on the website, after consent | 1 day |
| 40 | B7 | The final 24-hour fuzz run, on the finished core: the sixth ended clean (91.7M answers, 0 failures) on a core one refcount change older | 1 day, run last |
| 41 | J1 | Release gates, for the web | 2 days |
| 42 | J2 | The public benchmark page | 1 day |
| 43 | J3 | Pricing live; a real payment and refund through Razorpay | 1 day |
| 44 | J4 | API v1 and the web SDK 1.0, as a public beta | 1 day |
| 45 | J5 | The launch posts | 2 days |
| yours, before 28 | K2 | Company, PAN, bank account and GST: Razorpay's KYC asks for them | weeks 1 to 3 |
| yours, before 28 | K3 | The Razorpay account, its KYC and international cards | weeks 1 to 3 |
| yours, before 28 | K5 | The prices per call | week 3 |
| yours, before 29 | K6 | Terms, privacy, refunds and cancellation, contact: the site and Razorpay need them | weeks 1 to 4 |
| yours, before 25 | K9 | Email on the domain, for sign-up and support mail | week 4 |
| yours, before 13 | K14 | OpenRouter for the included model: auto top-up on, a credit limit on the key, the key given to the server (never in chat) | 10 minutes |
| yours, now | K7 | Calendly, Fathom and a Microsoft Clarity project, all free | now |
| yours, not blocking | K8 | The trademark filed in India | when you can |

About 14 focused weeks of building, with your steps alongside from now.
From launch day the public beta (phase I) runs: demos, notes, fixes,
support and a weekly look at what converts.

After the launch, in this order:

| Stage | Steps | What |
|---|---|---|
| 2. Public beta | I1, I2, I3, I4, I5, V7 | From launch day: demos with Calendly and Fathom, measuring, fixing, support, what converts, experiments on the site |
| 3. Growth | O1 to O5, P1, P3, P4, P5, P6, H7, H8, H10, H11, N7, R1 to R5, S1 to S6, F1, Q1, Q8, Q10, Q11, C4 | Agents finding and using it, trying it without an account, the evidence, search and press, the bundle smaller |
| 4. iOS and Android | D1 to D4, E1 to E4, M1 to M5, H5 | The native SDKs, from the native-redesign branch (M1 to M4 begun 2026-10-21) |
| 5. Design token picker | T2 to T7 | Answers that take an app's own look |
| 6. Bundled tokens and more models | K4, G9, A2, A3, A4 | Selling tokens under a provider deal; DeepSeek and Gemma runs |
| 7. Every protocol and surface | L1 to L12 | MCP Apps, adapters, a grammar, A2UI, chat apps, voice and the rest |
| 8. Living answers | U1 to U12 | Edit in place, improving from use, shaped by readers, a brand's rules |
| 9. When you decide | K10, K11, K12, K13, J6 | The company's paperwork after K2, credits, raising, opening the repository |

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

Estimates are focused working weeks: about 14 to the web launch (the
launch sequence above), with your steps alongside; after it about 25 more
for growth, iOS and Android and the token picker, then L and U.

## Phases at a glance

| Phase | Name | Weeks | Starts after | Exit gate | Stage |
|---|---|---|---|---|---|
| A | Format freeze | 1.5 | now | Validity at or above OpenUI on the full benchmark; spec v1.0-rc | built (A4 on Gemma after the launch) |
| B | Rust core | 3 | A | Streaming 5x faster than OpenUI; conformance and fuzzing clean | built (B8, then B7's final run on the finished core, just before the release gates) |
| C | Web renderer and React SDK | 2.5 | B | Ahead of OpenUI's React renderer on every browser metric; answers drop into any app's page | built (C3, C5 and C6 for the launch; C4 after) |
| F | Component packs and custom components | 4, alongside C to E | A | More components than OpenUI; every pack gated | built |
| Q | Quality and interaction | 7 | A to F | Preferred over OpenUI in blind tests; layout defects at or below OpenUI's; interactive charts, quizzes and real images on every platform; AG-UI streams render; a designed look with SVG morphs on the web (Q11) | built (Q6's last part for the launch; Q1, Q10, and Q8 and Q11's layout-shift gate after) |
| G | The API | 4 | B, Q | 99.5% for 2 weeks; under 50 ms p95 overhead | launch (G9 after) |
| P | Ways to try and pay | 2.5 | G1 (P2 and P7 for the launch) | An agent tries MorphScreen without an account inside a hard spend cap; a customer brings their own model key, OpenRouter's included, and an app already on OpenRouter switches by changing its base URL; a repair is billed only when it succeeds | launch: P2, P7; the rest after |
| H | Developer experience | 4.5 | C, G (the web steps for the launch) | New developer has UI on screen in under 15 minutes | launch: H1 to H4, H6, H9, H12; the rest after |
| K | Business and legal | runs alongside from week 1 | now | Company, Razorpay, per-call pricing, legal pages and email ready for the launch; the provider deal (K4) after it, for bundled tokens | launch: K2, K3, K5 to K9; the rest after |
| N | Website and sign-up | 2 | now (go given 2026-10-22) | morphscreen.com live with the landing page, a live demo and working sign-up; every number from the scoreboard | launch (N7 after) |
| V | Admin, analytics and decisions from data | 1.5 | G5 and G6 (V4 and V5 with N) | Every launch number (visits, sign-ups, first calls, paid plans, failures) on the admin and matching its source; Clarity recording only visitors who consent, with nothing personal in a recording; every change after the launch names the number it moves | launch (V7 after) |
| J | Release gates and launch | 2 | G, P2, P7, H's web steps, N, K's launch steps | Every web scoreboard axis ahead or tied; a real payment and refund through Razorpay; morphscreen.com and the API live, secured and monitored; the public beta open | launch (J6 when you decide) |
| I | Public beta and first customers | from launch day | J | At least 5 paying customers; no P0 open for 2 weeks; a weekly note on what converts | public beta, from launch day |
| O | Agent-first onboarding | 2.5 | the launch; ships with H4 and H6 | From a clean Next.js app, Claude Code and Codex each integrate MorphScreen with a working streamed answer, unaided, in at least 18 of 20 runs | after the launch |
| R | Evidence and AI visibility | 2, then monthly | O | A public, rerunnable comparison with OpenUI, CopilotKit and the Vercel AI SDK on the same tasks and models; a monthly report of how often assistants recommend and correctly describe MorphScreen | after the launch |
| S | Search, content and press | 2.5, then ongoing | the launch (N5 covers the basics before it) | morphscreen.com ranks for the searches developers make about generative UI and assistants cite it (R3); links from relevant sites, posts in your voice and mentions in articles and newsletters, each tracked monthly against targets set in S1 | after the launch |
| D | iOS (SwiftUI) | 3 | the launch | All core and device components native; ahead in the in-app bench | after the launch |
| E | Android (Compose) | 3 | the launch | All core and device components native; frame and memory bench | after the launch |
| M | Native redesign (SwiftUI and Compose) | 3 | the launch; Q11, D, E | The iOS and Android SDKs look and move like the web after Q11: the same tokens and the same SVG morphs, shaped once by the core; 0 layout defects in light, dark and mono | after the launch |
| T | Design token picker | 3.5 | the launch for the web; M for SwiftUI and Compose | Point it at a website or a project and answers take that site's look: on 20 real sites, 0 layout defects and 0 contrast failures, and judges place an answer on its own site at least 80% of the time | after the launch (T1 built) |
| L | Every agent protocol and every surface | 10.5 | J | Answers render in MCP Apps hosts, A2UI renderers, Slack and Teams, voice agents and the OS assistants; a grammar keeps small models valid | after the launch |
| U | Living answers | 18.5 | J; U1 first, beside L | Answers are edited in place without losing what the reader did, repair themselves from how they are used, take shape from readers' choices and stay within a brand's rules: each measured against regenerating and against OpenUI | after the launch |

Where it stands on 2026-10-22, checked against each step's "done when"
rather than the work put in. "Native" so far means SwiftUI on macOS and
Compose on the desktop JVM: nothing has run on an iPhone or an Android
phone, and Android has never been compiled for a device.

| Phase | State |
|---|---|
| A | Done: A2 (2026-10-23: DeepSeek V4 Flash answers with reasoning off unless the app sets its own), A3 on Nemotron 3 Ultra and DeepSeek V4 Flash; A4 on a stand-in (Nemotron 3 Nano), not Gemma |
| B | Done except B8 (the validator flags tags it can't read, added 2026-10-23) and B7's final run: each 24-hour fuzz found a bug until the fixes held (a chart's negative width, then a code block cut inside a character; both fixed with tests); the sixth ran its full 24 hours clean on 53f5c8d (91.7M answers, 0 failures, 2026-10-23), and the core has changed since only by a refcount type; the last run waits for the finished core (decided 2026-10-23) |
| C | Done in Chrome; Safari untested (C3); the size target is missed (C4); the stylesheet styles the whole page and its variable names clash with apps' own (C5, C6, added 2026-10-22) |
| D | SwiftUI on macOS done; never built with Xcode for iOS (D1), device features never run on an iPhone (D3), benchmark macOS only (D4) |
| E | Partial: Compose on the desktop JVM; no Android build (E1 needs the Android SDK set up), device features not compiled (E3), no phone benchmark (E4) |
| F | Packs done on web, macOS and the desktop JVM; Android waits on E1; the all-packs gate's "none unasked" rule fails (F1) |
| Q | Q12 and Q13 done 2026-10-24 (the fixes from the reels' answers, issues #238 to #248; answers to use, not just read, every pack by default); Q2 to Q5, Q7 and Q9 done on web, macOS and the desktop JVM; Q8 too until 2026-10-22, when the web began drawing components as their lines stream in and layout shift rose to 0.014 against its 0.010 gate (yours: raise the gate, or hold tables in streaming rows back); Q11 done on the web (2026-10-20: the IBM Plex and petrol look on all 75 components with SVG morphs; 0 layout defects in three palettes, layout shift 0.004, axe 0, parity 20 of 20; the same layout-shift gate missed since 2026-10-22); Q1 lacks the ChatGPT screenshots; Q6 lacks an Openverse client and a tile provider; Q10 todo, next, and now judges the new look |
| G to J | G2, G1, P2, P7 (2026-10-22), G3, G4, G10 and G6 (2026-10-23) done, G5 built with its warning mail waiting on K9: msapi on the core, with chat completions, AG-UI and render, models on the customer's own OpenRouter key in OpenRouter's own format, retries before the first word, repair, its OpenAPI description and contract test, accounts, keys, plans and metering on Postgres; V1 built as far as the steps before it allow (2026-10-23), its sign-up and payment events firing with N3 and G11; Q12, fixes from the answers filmed for the reels (issues #238 to #248), and Q13, answers to use rather than read, done 2026-10-24; P8, the model included on paid plans, done 2026-10-24 (your K14 left: top-up, a limit, the key on the server); the launch order re-ordered 2026-10-25, quickest first: H12 and V6 written 2026-10-25 (your review left), B8 done the same day, H9 written but for SECURITY.md and the support policy (your contact and response times), C3 next (Safari needs your Allow Remote Automation, Firefox a download), V2 waiting on N3's sign-in and K9's mail, G8 on your go-ahead to deploy, so Q6's live photos were done meanwhile (2026-10-25; its Openverse client and tile provider yours), then billing with Razorpay (it needs your K2 and K3); the rest not started |
| L | Not started; after the launch |
| U | Not started; added 2026-10-22 at your request for after the first release: edit in place, runtime feedback (the TeleGen idea), elicitive UI and designer-taught rules (GUIDE) |
| K | K1 done (name, domain, npm and GitHub orgs); trademark (K8) and the rest todo |
| M | After the launch (decided 2026-10-22). M1 to M4 were begun 2026-10-21 and are parked on the native-redesign branch: on SwiftUI the theme, faces, core components, forms, the interactive pack and charts drawn from the core's SVG; on Compose the theme and fonts. The side-by-side sheets found a SwiftUI form bug, fixed on main (356059e) |
| N | Not started; go given 2026-10-22 with the web-first launch (sign-up instead of a waitlist). A first landing page built 2026-10-16 to 18 in a separate worktree, never committed or deployed, was deleted on 2026-10-20 at your request |
| V | V1 partial (2026-10-23): the tracking plan, its events and each call's quality in Postgres; the rest not started. Added 2026-10-22 at your request: an admin dashboard with sign-ups and analytics, Microsoft Clarity on the website, and changes made from the numbers rather than by feel (V1 to V6 in the launch sequence, V7 after) |
| O, P, R | Not started; added 2026-10-21 from research on how coding agents find and choose SDKs and on the pressure open-source SDKs put on a paid gateway. P2 and P7 are now launch steps |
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
| A2 | Rerun the DeepSeek pilot's blank answers with reasoning off | Blanks at or below OpenUI's; if so, reasoning off becomes the API default for that model | 1 day | done 2026-10-23: the whole benchmark rerun with reasoning off for both formats (DeepSeek V4 Flash through OpenRouter, GMI Cloud first, then Relace, then Baidu, never Streamlake; bench/raw/deepseek-v4-flash-noreason, $0.11): blank answers 0 vs OpenUI's 0, against 4 vs 3 with reasoning on; valid 89.1% vs 84.8% (93.5% vs 91.8% with reasoning on), 100% after repair against 95.7%, answers about a sixth of the tokens (1,169 against 6,653 output tokens with reasoning). Decided 2026-10-23: DeepSeek V4 Flash answers with reasoning off unless the app sets its own (rust/api/src/openrouter.rs), and a repair never reasons, whatever the app set |
| A3 | Full generative-ui-bench run: 46 briefs x 4, both formats, DeepSeek V4 Flash and Nemotron (needs model credit; the first pilot cost about $40) | Raws committed, scored, on the scoreboard | 1 day | done 2026-10-23, on both models: Nemotron 3 Ultra (46 x 4, core v0.6), 89.7% vs 81.0%, 32 vs 26 briefs valid every time; and 2026-10-23 on DeepSeek V4 Flash (bench/raw/deepseek-v4-flash, the current prompt, its reasoning left on as the benchmark has it, $0.51): 93.5% vs 91.8% valid, 34 vs 31 briefs valid every time, 4 vs 3 blank, 896 vs 1,020 answer tokens; 95.7% after repair |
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
| B7 | Fuzzing with cargo-fuzz | 24 hours with no crash, hang or panic | 1 day | partial: hour-long runs with every pack on; the first found a date panic (fixed, with a test), the next ran 14.06M mutated answers with 0 failures. The first 24-hour run (2026-10-18 to 19, every pack, with and without the image rule) did 187.3M mutated answers and found 3 panics, all one bug: Columns nested deeper than an answer should go left a chart a negative width and the horizontal chart's label room panicked (fixed: cells hand charts and maps at least 160 px; regression test in core/tests/layout.rs; the HTML of all 1,730 recorded answers unchanged). The second 24-hour run (2026-10-19 to 20) found one more panic at 131.2M answers (a Code block whose first line began with a narrow no-break space, cut through the middle when shared indentation was stripped; fixed in 9b70e9e with a test) and was stopped at 154.3M answers, 70,800 s in, since it tested a core from before Q11. Checking the core in a debug build then found two formula bugs the fuzz could not reach: commands nested without braces recursed without a limit (3,000 levels overflowed a 1 MB stack, a browser's WASM stack) and nested accents doubled the text each time (2^n characters). Both fixed with tests; the HTML of all 1,730 recorded answers unchanged. The fuzzer now also draws nodes as they close, open charts after each chunk and charts with a series off, as the web SDK does (one mutant in four; about 960 answers a second). The third 24-hour run, on e0aafd7, started 2026-10-20 at 23:02 IST and stopped after 9,000 s (9.1M answers, 0 failures) when the Claude Code session that had started it ended, so it does not count. The fourth, on the same build, ran in a session of its own and reached 7.0M answers with 0 failures before it was stopped at 6,600 s, because the core changed (c67bb15, links and photos held back while they stream; 856359d, scatter margins). The fifth, on 4805f67, ended clean after its full 86,400 s (91.6M answers) but on a core from before the streaming change. The sixth, on 53f5c8d, started 2026-10-22 at 11:59 IST, ran its full 86,400 s and ended 2026-10-23 with 91,694,641 mutated answers and 0 failures. Since then the core changed only in G2's swap of the shared catalog's Rc for an Arc (7 lines, no parsing, validation or rendering logic). Decided 2026-10-23: the last 24-hour run waits for the finished core, after the rest of the launch work and before the release gates; B7 is done when it ends with 0 failures |
| B8 | The validator flags a tag it can't read: a line opening a known component that isn't a valid tag (the format's signature notation written into an answer, `<Stat label! value! ...>`, an attribute without its `=` or its quotes), shown as text and passing as valid today; the same rule in the core and the TypeScript validator (found 2026-10-23 measuring repair, which already names such lines) | Every such line in bench/raw gets a diagnostic on its own line; the core and the TypeScript validator agree on every raw (the parity test); conformance clean; the benchmarks rescored and the scoreboard rerun | 1 day | done 2026-10-25: the core's parser reports unreadable-tag on the line where a known component's < opens a line it can't read as a tag (outside code and table rows, streamed or whole), and the TypeScript validator the same; repair now uses that error instead of finding the lines itself. Over the 4,391 recorded answers, all 79 lines repair's old rule finds get it on their own line, none missed, plus one it couldn't see (a Button with a JSX style={{...}}, shown as text). Parity holds on every recorded answer; conformance clean. Rescored, the change alone (the committed validator, then B8): DeepSeek V4 Flash with reasoning off unchanged (89.1%, 87.0% with every pack, 91.3% core alone: no such tags), with reasoning on 93.5% to 92.9%, Nemotron 3 Ultra v09 90.2% to 89.7%, the small model 70.7% to 66.3% (12 answers). Some stored results were older than earlier validator fixes and moved up when rescored (nemotron-full-v04 79.9% to 89.1%, the every-pack gate 88.0% to 91.3%); the scoreboard is rerun on all of it |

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
| C4 | Browser benchmarks against OpenUI's React renderer: time to first component, layout shifts while streaming, memory, accessibility (axe), bundle size | On the scoreboard; zero axe violations; under 40 KB brotli without MapLibre | 2 days | partial: on the scoreboard (2026-10-22, with components drawn as they stream: CPU 655 vs 5,841 ms, layout shift 0.014 vs 0.914, axe 0 vs 595; 2026-10-20, after Q11: 472 vs 3,988 ms, 0.004 vs 0.914, 0 vs 608); size target missed and further off after Q11 and the live drawing: 30.5 KB JS (29.3 before it), 21.6 KB CSS and a 211.3 KB WASM core (brotli), plus about 60 KB of IBM Plex for a typical English answer, against 40 KB JS and 100 KB WASM (on 2026-10-17 it was 14 KB JS and 202 KB WASM; Q11 added the controls, the morph engine and chart growth to the JS, MathML to the WASM). Splitting the pickers and players into a chunk loaded on first use would take about 9 KB off the script. It was 145 KB on 15 October; of the 57 KB since, about 26.5 KB is the Phosphor icon table (Q6: 90 KB of paths, 22.7 KB brotli, and the name aliases) and about 31 KB new code (Q3 layout rules, Q6 photos and the image rule, Q7 formulas and the interactive pack, Q8 tables). LTO and one codegen unit were already on, and wasm-opt -Oz or --converge change it by under 0.3 KB, so the way down is structural: icons out of the WASM (fetched when an answer uses one, or sent by the API), and packs as separate builds. The AG-UI client (Q9, 36 KB) ships as a second build, morphscreen-agent.wasm (238 KB), so pages without an agent don't carry it |
| C5 | Answers drop into any app: every rule of the stylesheet scoped to the answer's container (today bare `*`, `body`, `h1` to `h6`, `p`, `a`, `code`, `table`, `input`, `select`, `img` and `details` are styled page-wide, so importing it restyles the host app), the custom properties renamed `--ms-*` (today `--accent`, `--ink`, `--line`, `--surface`, `--font`, `--r` and `--s1` sit on `:root`, and shadcn/ui's own `--accent` is overwritten), all of it in a CSS `@layer morphscreen` so an app's styles override ours without a specificity fight; the page styles a server-rendered answer needs (body background, the page column) in a small file of their own; the theme format (T1) writing the new names | No rule in morphscreen.css reaches outside the answer's container; no custom property without the `--ms-` prefix; the web tests, the state check and the layout audit unchanged on our own pages | 2 days | todo |
| C6 | An embedding test in CI: answers streamed into pages built with Tailwind and shadcn/ui, Bootstrap and MUI, at 390 and 1280 px, light and dark | Every host element outside the answer keeps its computed styles with and without the SDK; every answer looks the same as on our own page (the state check's rules); fails on today's stylesheet | 1 day | todo |

Exit: ahead of OpenUI's React renderer on every browser metric.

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
| Q6 | Visuals: an Image component the API resolves to real, licensed images (Wikimedia Commons, Openverse or Unsplash) with credit shown, served through our proxy so viewers' details don't leak; an Icon component from one open icon set; map tiles on by default; media layouts (hero image, image beside text) | Image briefs show real, credited images on all three platforms; no answer loads from an unknown host | 5 days | mostly done: the model asks with ![what it shows](find) and rust/media (msmedia) fills it with a licensed Wikimedia Commons or Openverse photo, credited, through a signed proxy; people, the answer's own made-up things and weak matches get none (98 of 107 requests in the visual briefs filled; no invented image URLs in 264 answers since, against 41 in the media briefs' 16 before; validity 90.2% with prompt v0.9 against 89.7% with v0.6); web, SwiftUI and Compose load images only from the media origin and the app's hosts (sdk/web/test-media.mjs, host tests on both natives); 229 Phosphor icons on Stat and Button; OpenStreetMap tiles under maps through the proxy; photos beside text and full-width lead photos on all three (docs/media.md). The service runs at media.morphscreen.com (a hardened systemd unit behind Caddy; health, tiles and photos checked end to end). Left: a registered Openverse client (the service reads its credentials and renews the token itself; without one Openverse allows 200 searches a day) and a tile provider whose terms allow an API's traffic. Live answers filled 2026-10-25 (found 2026-10-24 with Q12: until then only msmedia's batch rewrite filled them, so through the API a photo showed as its description): msapi fills an answer's find requests as it streams, chat completions streamed or whole and AG-UI alike (rust/api/src/photos.rs); text goes on as it comes but from a request's ![ to the end of its line, each search starts when its ) arrives, the model is read on while a line waits so later searches start early, and the line goes on with what was found within 3 s of its end (MORPHSCREEN_PHOTO_WAIT); a slower search leaves find and runs on into the cache. Tested with stand-in searches (any chunking gives the same answer; code, the app's own hosts and nothing found stay as written; two 300 ms searches take 300 ms, not 600) and end to end through the API from the cache; ten real requests with an empty cache took 1.3 to 9.6 s, half under 1.8, four over 3. Not filled: a Product's image="find", which has nowhere to show the credit CC BY needs (yours: give Product a credit, or keep its photos to the app's own hosts). The core's HTML follows the same host rule as the SDKs (a server-rendered page never loads an address the model wrote) |
| Q7 | Interactive components that keep their own state on the device and report results as actions: Quiz (instant right or wrong with an explanation, a score), Flashcards (flip, mark known), Poll, Checklist with progress, What-if (sliders that recompute stated formulas) | Each gated like a pack (no validity drop on the regular briefs), eight briefs each in both formats, drawn on all three platforms | 6 days | done: the interactive pack (spec/packs/interactive.json) draws Quiz, Question, Flashcards, Poll, Checklist, WhatIf and Result on web, SwiftUI and Compose, and the core's HTML works with no script (radio buttons, answers behind a disclosure, cards that open). What-if formulas are compiled by the core to postfix (rust/core/src/formula.rs; names, numbers, + - * / ^ %, min, max, round and the like, nothing else) and each SDK runs them, so no SDK evaluates the model's text. A quiz's score and a vote come back as actions that start the model's next turn; ticks and known cards are state the app keeps. Nemotron 3 Ultra on its eight briefs, two runs each: ours 16 of 16 valid, every brief using the component it called for, OpenUI 11 of 16. The gate: the regular briefs with the pack in the prompt 92.4% valid against 89.1% on the same runs without it (OpenUI 77.2%), and the 6 of 92 answers that used an interactive component unasked used one that fit (a lunch poll, follow-up and agenda checklists). Tested by sdk/web/test-interactive.mjs (used as a reader would, axe 0), InteractiveTest on Compose and the formula tests in Swift and the core. Measured on web, SwiftUI on macOS and Compose on the desktop JVM, not yet on an iPhone or Android phone. |
| Q8 | Motion and streaming polish: components appear with short, consistent transitions (motion.dev on the web, springs natively), placeholders for components still streaming, no layout shift, reduced motion respected | Layout shift stays at or below today's 0.010; reduced-motion mode tested | 2 days | partial since 2026-10-22: the layout-shift gate is missed, 0.014 on the 20 answers (below). Done until then: on the web a top-level Card fades in and rises 4 px and a component replacing its placeholder fades in (motion.dev's animate, the tokens' fast duration), leaving no inline style behind; SwiftUI and Compose fade and offset each block the same way; all of it off with reduced motion. Placeholders take their type's median height, table cells their size from their own length and their column's alignment as rows arrive, and a table shows with its first body row. Layout shift on the benchmark's 20 answers 0.008 in all (OpenUI 0.911), axe 0, our page equal to the core's HTML on 20 of 20. sdk/web/test-motion.mjs checks animations run, none with reduced motion, nothing left inline and no bare table. Measured on web, SwiftUI on macOS and Compose on the desktop JVM, not yet on an iPhone or Android phone. Reduced motion is tested on the web; on SwiftUI and Compose it is in the code but untested. On 2026-10-22 streaming stopped reading as a skeleton loader on the web. A component still streaming is drawn from its complete lines (the core's partial HTML; a chart or map from its complete rows) instead of a breathing tile until it closes. A row of columns is on the page at once, its cells filling slots set from the core's plan (two for cards, four for small tiles, one for a wide table), so a cell never moves as later ones arrive; when the row closes the cells glide to its final columns. Text is patched in place from the core's HTML, so a photo keeps its element (not fetched and decoded again at close) and a line keeps its breaks, and a block wraps plainly until it closes. Over the 73 component samples at 12 characters per 30 ms, the longest a placeholder showed with nothing new went from 950 to 267 ms (samples over 300 ms: 24 to 0; time waiting in all 16.1 to 2.6 s; no long tasks before or after, so image decoding was never the stall). sdk/web/test-stream.mjs, in CI, streams 16 of them and checks at most 400 ms, every photo kept and the page equal to the core's HTML; on the old code all 16 fail. The cost on the benchmark: layout shift 0.004 to 0.014 on the 20 answers and 0.018 to 0.036 on the 16 device answers, because tables inside rows of columns now stream on the page (the old renderer kept a row off-page until it closed) and their columns re-balance a few pixels as longer rows arrive (0.0002 to 0.002 a shift), and one row goes to a single column when a six-column table arrives in its second cell (d3-stock, 0.017); CPU 515 to 655 ms and the median JS heap 494 to 541 KB, since rows of columns are now laid out while they stream. Sizing those tables to their content while streaming made it worse (0.05 on b3-clinic, from the stretch at close). Yours to decide: accept about 0.015 as the gate, or hold tables in streaming rows back until they close, which brings the wait back for them. |
| Q9 | AG-UI (github.com/ag-ui-protocol/ag-ui, MIT) in the SDKs: render an answer arriving as AG-UI text events, send actions back as AG-UI user input, sync quiz and form state through AG-UI state events; the Rust core can emit them | An example agent built on an AG-UI framework (LangGraph or Mastra) streams into the web, SwiftUI and Compose SDKs | 3 days | done: the AG-UI 1.0 client is in the core (rust/core/src/agui.rs: each event judged against the protocol's schema, generated from spec/agui/schema.json, then chunks expanded, the stream's order verified, retired shapes translated, JSON Patch applied atomically), so the three SDKs read a stream the same way; the protocol's own 68 conformance streams run in cargo test, 65 pass and 3 test version-gated downgrade shims this client doesn't have. Web connectAgent, SwiftUI AgentConversation/AgentView, Compose AgentConversation/AgentView over HTTP + SSE. A Button, follow-up, form, finished quiz or vote becomes the next user message, worded by the core (action.rs); ticks, known cards, sliders, votes, quiz answers and typed fields are component state under the shared state's `morphscreen` key, sent with each run, and an agent's STATE_SNAPSHOT or STATE_DELTA sets them on all three. The core emits AG-UI too (agui/emit.rs, `mscore agui`). The example agent is LangGraph with the protocol's ag-ui-langgraph adapter (examples/langgraph): it streams into the web page (check.mjs, in CI with a scripted model), into SwiftUI and Compose live (AGENT_URL tests) and from two recorded runs (test/agui/langgraph). With a real model (Nemotron 3 Ultra, free on OpenRouter) all three passed on 18 October: on the web the quiz went back as a turn, the agent answered it with a review, and the tick came back in LangGraph's state. Tests: web test-agent.mjs (axe 0), Swift AgentTests (5), Compose AgentTest (5), core 15 unit tests. The AG-UI client is 36 KB brotli, so the web ships it as morphscreen-agent.wasm (238 KB) beside the 202 KB core. Measured on web, SwiftUI on macOS and Compose on the desktop JVM, not on a phone |
| Q10 | Blind preference test: the same briefs, our answer against OpenUI's and against ChatGPT's screenshots, judged in random order by a vision model and by at least five people who don't know which is which | On the scoreboard (the "Blind preference" row); at least 55% preferred over OpenUI | 3 days | todo; runs after Q11, so it judges the new look |
| Q11 | Visual redesign on the web, with SVG morphs. The look was never designed: it grew out of fixing measured defects (overflow, contrast, layout shift, parity), so it is correct but plain. The review of every component on 2026-10-18 (the gallery: https://claude.ai/artifact/CFHH9frNqMJhqHWzpv12oy) found why it reads basic, generic and stiff: flat type (body and headline both 15 px, titles 17, 21 and 25 px, semibold in 26 rules, only the system font); one blue (#2f5bd3) for accent, info, focus, links and the first chart series, the rest black and grey; no depth (no shadows, only 1 px hairlines or a grey fill, two competing box styles, the same 6 px radius 30 times); one 16 px gap between all blocks and full-width everything (800 px quiz options, stretched tables, tall empty chart frames); native browser controls (date, time, select, file pickers, audio and video players; only progress and switch are custom); almost no response (7 hover rules, 2 transitions); every component a box with its own small title; and small errors (Rating breaks its sentence, a disabled Button looks enabled, Compare's row lines break, Plan feature lists misalign, a Sale badge in info blue, Stepper without minus and plus, the scatter x-axis spaced as categories, Math as plain text, empty map and video boxes, the Quiz answer visible before answering). Work: a direction chosen from 2 or 3 sketches; new tokens (type scale and faces, colour, depth, radius, spacing rhythm); every component redrawn; custom controls in place of the native ones; SVG morphs while streaming (placeholders morph into charts, gauges and maps; charts grow row by row with axes rescaling, lines extending and slices re-splitting; sparklines and progress; a Step's circle into a check; the streaming mark into the first component's icon) and on interaction (a quiz choice into a check or cross, checkboxes, Details plus to minus, legend toggles re-flowing the other series, gauge and What-if arcs, play and pause, copy into check, the tab underline, the flashcard flip); the core prepares morphable shapes (paths with matching cubic segments) so phase M reuses them | The chosen look on every component on the web; the morphs above run with motion.dev, 120 to 280 ms, and turn into plain swaps under reduced motion; layout defects still 0 in light, dark and mono at 390 and 760 px; a state check drives every interactive state (open select and date picker, other month, answered quiz and score, picked and booked slot, sent form, hover during and after streaming, paged carousel) at 1280, 760 and 390 px in light and dark, inside the same page skeleton the components ship in, and finds nothing sticking out, clipped, wrapped where it should not, off-centre, out of line with its row or neighbours, or a tooltip reading data that has not arrived; layout shift at or below 0.010; axe 0; the gallery republished; the 8 errors above fixed | 2 weeks | partial since 2026-10-22: its layout-shift gate is missed, 0.014 against 0.010, since streaming began drawing components as their lines arrive (Q8). Done 2026-10-20 on the web, in pairing B (IBM Plex, petrol). Every gate measured on the final build: layout audit 0 defects and 0 low-contrast answers on all 177 recorded answers at 390 and 760 px in light, dark and mono (OpenUI 0.69 and 0.31 a phone and chat-column answer); state check 21 states x 3 widths x 2 palettes, 126 runs, 0 problems, in CI; browser benchmark on the 20 standard answers CPU 472 vs 3,988 ms, layout shift 0.004 (gate 0.010), axe 0, the page equal to the server HTML on 20 of 20 (device set: CPU 270 ms, shift 0.018, down from 0.030 before the redesign and caused by a streaming table's columns rebalancing, axe 0, 16 of 16); every listed error fixed with a test; the gallery republished with the live SDK at https://claude.ai/artifact/CFHH9frNqMJhqHWzpv12oy. Built: web tokens and faces, the theme for all 75 components, charts that grow row by row from the core's own partial drawings and re-flow on legend toggles (render_node_without), pie slices that re-split, designed controls over the native ones (select, date, time, stepper, drop zone, audio and video players, carousel, copy), interaction morphs (quiz keys into check or cross, flashcard flip, details plus to minus, tab underline, play to pause, copy to check, score ring, checklist, sliders), arrival motion (count-ups, sparklines, progress, gauges, funnels, done steps), the agent's working mark, and the marks in spec/marks.json for phase M. Against the done-when, honestly: control and icon morphs take 140 to 320 ms, data arrivals (chart rows, gauge sweeps, count-ups) 400 to 600 ms, longer than 120 to 280 by choice since shorter reads as a jump; maps still fade in rather than morph from their placeholder; the core prepares the marks as matching polylines, not cubic segments, and chart shapes are drawn by the core and morphed in the SDK from its data. Size grew: the SDK script is 28.5 KB brotli (17.5 before Q11), the stylesheet 20.9 KB, the WASM core 209.8 KB (MathML added 6 KB), plus about 60 KB of Plex for a typical English answer, loaded once (see C4). History: 2026-10-18 the user named reference products per kind of UI (Linear, Stripe and Vercel for dashboards; Our World in Data, TradingView and Google Finance for charts; Airbnb and Apple for products and carousels; Duolingo, Typeform and Quizlet for quizzes; Notion, Figma and Vercel for pricing; Stripe, GitHub and Airtable for tables; Typeform, Tally and Stripe for forms; Cal.com and Calendly for scheduling; Stripe Docs and Vercel Docs for code; G2 and Trustpilot for ratings; Framer and Codrops for motion). Morphs are part of the redesign; web only for now, the native SDKs in phase M. A sketch of ten components in that direction, in two pairings (A: Mona Sans with cobalt, B: IBM Plex with petrol), is at https://claude.ai/artifact/Fjr1k1LenbCCj9ZyDV1U9g. 2026-10-20: pairing A picked (Mona Sans with cobalt, Martian Mono for code). Two sketch bugs the user found are fixed (the switch highlight drifting when a font arrives mid-slide, and stat sparklines running past their cards), and an audit at 4 widths, light and dark, both pairings, finds nothing sticking out. The user then asked for every bug of that kind; a state check (17 states, 3 widths, light and dark) found and the sketch now fixes 8 more: the date picker inherited the select's option styles (month name on two lines, wide arrow boxes, day numbers 9 to 13 px left of their weekday), a form field beside an error sat 13 px low, a picked time's row stuck out 6 px, Confirm stayed after booking, the chart tooltip read rounds that had not streamed in and had a dead zone over the line labels, the streaming placeholder fell away from the data, carousel cards were cut at the edge and their text rows out of line, and the send button's check never showed (an SVG has no hidden property). Each has a check that fails on the old sketch and passes now. Later on 2026-10-20 the user switched the pick to pairing B (IBM Plex Sans and Mono, petrol #0b7480) and said go: Q11 is in progress. The chart in the sketch now streams as one continuous morph (two-stage critically damped springs; 0 jolts, 0 gridline pops, labels 16 px apart on every frame, measured frame by frame), the model for chart streaming in Q11. Progress by 2026-10-20 evening: tokens, faces and theme for all 75 components; core fixes for every listed error (inline Rating, numeric scatter axis, MathML, tag, plan rows, stepper, disabled button, compare lines, quiz answer hidden until marked); charts grow row by row and re-flow on legend toggles; designed controls (select, date, time, stepper, drop zone, players, carousel, copy) and interaction morphs; marks in spec/marks.json; state check in CI (126 runs, 0 problems). The gates then found and the build fixed: stat changes and follow-up chips as flex (IDs became columns), code bars likewise, a video stage counted as a box, narrow long cells, a QR card too narrow for its ID, tight math tiles, star glyphs at size 0, a citation date split, chart morphs sampling SVG paths (1.9 s on one answer), parity drift from re-formatted attributes, and two buttons whose names lacked their visible text. Data arrivals take 400 to 600 ms (control morphs 140 to 320); the SDK script is 28 KB brotli and the WASM 210 KB. Plex ships inside the web SDK under the SIL Open Font License, loaded from the SDK's own files (no font host), which replaces the earlier rule that answers take the host's system face; an app sets --font to get that back. The new web look lives in a web section of spec/tokens.json that phase M folds into the shared tokens, so SwiftUI and Compose keep their look until then. Review pass 2026-10-21, from your report and a sweep of every component at rest and in each state: "Stream it again" never finished on the three photo samples (the gallery fed a 100 KB inline photo 12 characters at a time; fixed in the gallery), a link or photo still arriving showed as raw markdown in every SDK (fixed in the core, c67bb15), TimeSlots, ToggleGroup and RatingInput sent their first option whatever was picked (fixed with test-forms.mjs in CI, 25c211e), and in 856359d: the Poll letter under its check, a wrong Quiz pick in the accent instead of red, a turned Flashcard taller than its row, slider values mid-track, carousel arrows under different photos, the browser's own Combobox list, a scatter's last point against the edge, the Cart note out of line; then from your next report, a done step that was last in its list painted its whole row in the accent, seen as a blink while Steps streamed and for good in a list with every step done (a fixture of that list now in the state check; a frame-by-frame film of all 72 samples streaming, light and dark, finds no other flash). The state check now catches those kinds (9 problems on the old code, 0 now, 138 runs); layout audit still 0 defects in light, dark and mono; the gallery map now has real tiles |
| Q12 | Fixes from answers filmed for the reels (2026-10-23, issues #238 to #248, on DeepSeek V4 Flash with every pack): the live web map's tiles blocked because the media routes send no CORS headers (#248); no date in the prompt, so answers guess the year (#246); Agenda's time running into its text at phone width (#242); a What-if's Results inside a Columns showing a dash (#239); a slider value off its step snapping on the next input while its label keeps the old value (#240); sliders with no unit or number formatting (#241); grey placeholders filling the screen while a long answer streams (#243); photos hotlinked from other sites instead of asked for with find (#244), the wrong photo found for short alt text (#247), media almost never used (#245), and Map written with addresses and no coordinates, a list on the web (#238) | Each issue's case in a test that fails before its fix and passes after; the prompt changes measured on DeepSeek V4 Flash: validity held, photos asked for with find and found right, maps with coordinates, media where a person would want it | 5 days | done 2026-10-24, each issue with a test that fails on the old code: media answers say any origin may read them, so a live map's fetch() of tiles works (#248); the API puts today's date after the prompt (#246); Agenda's rows share one time column as wide as the longest time, and the state check now finds text that can't wrap running out of its box (#242); a What-if's sliders and Results count wherever they sit inside it, in the core, the web, SwiftUI and Compose (#239: "—" before, $2,023 now); a slider value off its step is put on it once in the core, so the input, its label and the Results agree (#240); Slider takes a unit, shown as a Result's is ($400,000, 6.5%), on all three (#241); a chart in a row of Columns still streaming is drawn at the row's two-across width and grows as its rows arrive (#243: a dashboard's placeholders on screen 76% of frames before, 15% now, each 100 to 150 ms instead of 1.3 s); the media rewrite asks for a photo linked from another site by its alt text (#244); the photo picker turns down products, comparisons and the view from a thing (#247: Mars, Venus and Earth from space right on Commons today; 1 of 50 bench requests changed, for the better). The prompt pass, on DeepSeek V4 Flash with every pack over everyday questions (bench/briefs/everyday.ts, bench/media-use.ts): photos where wanted 0% to 73%, maps for places 25% to 91%, with coordinates 0% to 100%, hotlinks 28 to 2, none where not wanted, valid 78% to 81%; the 46-brief benchmark holds at 89.1% against OpenUI's 84.8%; about $0.20 in all |
| Q13 | Answers to use, not just read (asked 2026-10-24: more media, cards with buttons as a shopping assistant shows them, quizzes, maps and other things to interact with, rather than text): the prompt's first rule asks for a component wherever one shows a thing better than words and a Button with ask where the reader would act next; each pack component's entry says when it fits; Product takes Buttons inside (a catalog's "actions": true on a text component, open to an app's own components too) and a count of ratings; the API and every SDK load every pack unless an app names its packs ("all"; [] is core alone) | On DeepSeek V4 Flash, more answers with something to use and the component a question calls for, validity held | 1.5 days | done 2026-10-24: 14 everyday questions with every pack, before and after: answers with something to use 55% to 100%, 1.0 to 6.7 such components an answer, the fitting component (Products, a Quiz or Flashcards, a Compare) 75% to 94%, plain paragraphs 28% to 20%, valid 83% to 88%; the 46-brief benchmark 91.3% with the core alone, and 87.0% with every pack, level with OpenUI's 87.0% on the same briefs (the price of more components: chart data and tabs left open, which repair takes on). Product, Plan and Event names take the heading level under their surroundings (axe found a Product's h4 under a section's h2). The TS validator now agrees with the core on Buttons in a Product, a Badge or Button in a sentence, and a Result anywhere in its WhatIf. Photos asked for on a Product (image="find") wait for Q6, which fills find requests in live answers. About $0.16 on OpenRouter |

Exit: preferred over OpenUI in Q10, layout defects at or below OpenUI's on
every platform, every chart, image and interactive component working on
web, iOS and Android, and the redesigned look with SVG morphs on the web
(Q11; iOS and Android get it in phase M).

## Phase G: the API (4 weeks)

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| G1 | Endpoints: OpenAI-compatible `/v1/chat/completions` returning our format, the model run on the customer's own OpenRouter key (P2), plus `/v1/ui` streaming as AG-UI events (the SDKs read them since Q9); catalog per request or per project; output as AG-UI events, ops, HTML or text | Integration tests for each output; an AG-UI client renders the stream unchanged | 3 days | done 2026-10-22: rust/api serves `/v1/chat/completions` (OpenAI's request and response, whole or as chunks with usage; our options in a `morphscreen` object, every other field passed on to the model; output text or HTML; the core's verdict on the response or its last chunk), `/v1/ui` (AG-UI ending with a `morphscreen.verdict` CUSTOM event, or the op stream) and `/v1/render` (a kept answer as HTML, ops or the tree, no model); packs and the app's own components per request; an AG-UI conversation turned into chat messages after our system prompt. Integration tests check each output against the core on all 1,730 recordings (rust/api/tests/endpoints.rs, each also failing when the server is broken on purpose), and the web SDK draws 36 of them unchanged in Chrome with their verdict (sdk/web/test-api.mjs). Catalogs per project come with projects (G5); the model runs on the customer's key with P2, next |
| G2 | Server in Rust (axum) using the core natively | Serves the recordings end to end | 2 days | done 2026-10-22: rust/api (msapi) serves POST /v1/ui (AG-UI in and out over SSE), the media routes, request ids, logs without content, a 1 MB body limit, keep-alives and a clean stop; recorded answers play as models (replay/<folder>/<answer>) at their recorded pace. All 1,730 recordings come back as written (rust/api/tests/runs.rs) and 36 drawn by the web SDK in Chrome end as the core's HTML (sdk/web/test-api.mjs). Time the server adds to a whole answer with no model time, Apple M5: p50 2.0 ms and p95 7.8 ms one at a time, p50 15 ms and p95 60 ms fifty at once. The full suite and CI pass (f15eee4) |
| G3 | Model layer through the customer's OpenRouter key (P2, P7): OpenRouter's own fallbacks (its `models` list) and provider routing, our retries when a stream breaks, prompt caching where the model offers it; what OpenRouter's providers keep left to the customer's OpenRouter settings and the app's own `provider` preferences (decided 2026-10-23: asking for zero data retention by default rules out every free model); bundled tokens under a provider agreement (K4) only after the launch | Survives a provider outage in a test (a fallback model answers) | 2 days | done 2026-10-23: fallbacks are OpenRouter's (the app's `models`, passed on); ours are retries while nothing has reached the app, up to two more tries 0.5 s and 1.5 s apart: OpenRouter down or timing out, a rate limit of 5 s or less (a longer one goes back to the app with its Retry-After), or a stream that fails before its first word; after the first word a failure is reported, since a retry would show the answer twice. Our system prompt is marked for caching where the model caches only what is marked (Claude, Gemini, or either in the fallbacks); OpenAI's and DeepSeek's cache by themselves. rust/api/tests/openrouter.rs: an outage at open, a stream failing before its first word and a one-second rate limit each answer once, whole and streamed; a provider down and a fallback model from `models` answering; three tries then a 502 for a provider down throughout; the marks per model; each test fails when retrying is switched off or allowed after the first word. The marks were checked against the stand-in only: what they save is unmeasured until a paid run on Claude or Gemini |
| G4 | Repair loop: diagnostics drive a line-level repair call (after launch, U4 drives it from how answers fail in use) | Repair rate and its latency cost on the scoreboard | 2 days | done 2026-10-23: on by default, `repair: false` to turn it off (decided 2026-10-23). An answer the core finds errors in is mended first with no model where its nesting is broken; then the same model, on the customer's key, sees the answer with its lines numbered and each problem in plain words (which component, which lines, what to do), and replies with the fixed lines only. A fix must lie inside a flagged component, the lines around a flagged line or the stretch broken nesting spans, and replace at most 60 lines; a reply cut off by its token limit is never used; each result is kept only when it leaves fewer problems. Up to five rounds within 30 s (MORPHSCREEN_REPAIR_LIMIT). A whole answer comes back repaired; a streamed chat completion carries the repaired text in its last chunk; AG-UI puts it in place with a snapshot; the op stream resets. A blank answer gets one fresh try. On the scoreboard (bench/repair.mjs): with a fast model, DeepSeek V4 Flash through OpenRouter (GMI Cloud first, then Relace, then Baidu, never Streamlake), every answer with errors was made valid: 73 of 73 recorded failures of other models and 24 of 24 of its own benchmark answers, 2.3 s at the median and 5.3 s at p95, $0.011 for all of them. What got it there (2026-10-23): no reasoning for a fix (a model left to think spent its whole allowance on it), each problem named with its component, its lines and what to do, broken nesting mended with no model (the core's reading written out, or edit by edit, also after each model fix), tags the core couldn't read counted as problems, up to five rounds, a warmer retry after a rejected reply. On free models that think first the 30 s limit decides it: Nemotron 26 of 73, Gemma 4 31B through Google 10 of 73. Not repaired, by design: answers cut off at the token limit, and blank ones (those get a fresh try, not measured here) |
| G5 | Accounts, organisations, projects, API keys (stored hashed, sent as `X-MorphScreen-Key` beside the customer's OpenRouter key), rate limits per key, quotas and metering by calls (we price per call, not per token: the customer's OpenRouter key pays for the model); renders (`/v1/render`, no model) counted apart and free within a fair-use limit (decided 2026-10-22) | Call counts match the request log over a test week; a plan's quota stops calls at its limit with a clear error, and an email warns before it | 4 days | partial since 2026-10-23: one owner to an account at the launch (teams after), projects in it, keys per project (`ms_live_...`, shown once, kept as a SHA-256 with a 12-character prefix), sent as `X-MorphScreen-Key`; with a database every request needs one (401 morphscreen_key_required or _invalid, 403 account_suspended). Each request is let in against its plan (rust/api/src/meter.rs): requests a minute and answers at once per key (429 rate_limited, too_many_streams), calls a day on the free tier (429 daily_limit_reached, Retry-After to midnight UTC) and a month (402 plan_quota_reached), renders a month apart (429 render_limit_reached); a call counts when an answer came back, its count and its line in `calls` written in one transaction; 80% and 100% of a month queue a warning once each. `msapi admin` makes accounts, projects, keys and plans until sign-up (N3) and the admin (V2, V3). rust/api/tests/accounts.rs on Postgres, in CI and locally: keys in and out, every limit reached, a failed call not counted, 40 calls at once and a week of calls recorded at their own dates each matching the call log to the call, the database left with only the key's hash. Left: the warnings are queued, not mailed, until the sender (K9) |
| G6 | Postgres for accounts and metering; no prompts or answers stored by default; opt-in debug logs kept 7 days | Retention job tested | 1 day | done 2026-10-23: rust/api/src/db.rs and migrations/ (named by the time they were written, applied once each in order at start, servers starting together taking turns on an advisory lock); a call's line holds who, when, the endpoint and model, how it ended, whether it counted, never the prompt or the answer; a project that opts in keeps them 7 days, an hourly job deleting older ones (tested: 8 days gone, 6 kept); a connection waited for 5 s at most |
| G7 | Security: input limits, abuse controls on the free tier, secrets handling, dependency audit, our own penetration test, the admin (V2) included | Findings fixed or written up | 2 days | todo |
| G8 | Ops on the VPS behind Caddy: latency and error monitoring, alerts to your phone, daily backups, status page, load test (k6) to 50 concurrent streams | Load test passes; restore from backup tested | 2 days | todo |
| G9 | Benchmark against Thesys's API with the same model: time to first component, total time, cost per response | On the scoreboard | 1 day | todo |
| G10 | OpenAPI description of the API, versioned with it and served at a stable URL, so agents, SDK generators and the docs read one contract | The docs' API reference generates from it; a contract test fails when the server and the description differ | 1 day | done 2026-10-23: rust/api/openapi.json (OpenAPI 3.1, 8 paths and 16 schemas: every request, response, streamed event and error, the media routes too) is built into msapi and served at `GET /v1/openapi.json`, its version the server's. One route list builds the router; the contract test (rust/api/tests/contract.rs) holds the server to the description: the routes are its paths, and every operation, its errors too, answers with a status it lists and a body (each event of a stream as well) its schema allows; breaking either side alone fails it (a field dropped from a response, a status taken out of the description, both tried). docs/api.md is written from it by tools/api-reference.mjs, checked in CI, for the docs site (H1) |
| G11 | Billing with Razorpay (decided 2026-10-22): plans by calls a month (K5) as Razorpay Subscriptions, checkout from the dashboard (H3), webhooks checked by their signature and handled once each (renewals, failed payments with retries and mail, cancellations, refunds), GST invoices (K2), a plan change taking effect at once and the quota (G5) following the plan; built and tested in Razorpay's test mode first | Every flow passes end to end in test mode (subscribe, renew, fail and recover, cancel, refund, change plan) with webhooks replayed and sent twice; then one real payment and refund (J3) | 3 days | todo |

Exit: 2 weeks of internal use at 99.5% availability; API overhead under
50 ms at p95 on top of the model.

## Phase P: ways to try and pay (2.5 weeks, after G1 to G5)

Added 2026-10-21. With open-source SDKs a developer can pair them with any
model through OpenRouter and write validation and retries themselves; the
research shared that day found the same pressure on OpenUI's paid gateway
(as it reports: free for 3,000 calls, $49 a month for 25,000, $499 for
500,000, tokens at the provider's price, Autofix billed per successful
repair; to be checked at the source before we quote it). So the API has to
earn its price, trying it must cost the developer nothing, and bringing your
own key lets us sell before the provider agreement (K4), since we would not
be reselling tokens. Decided 2026-10-22: we launch on the customer's own
OpenRouter key and price per call, so P2 (OpenRouter only at first) and P7
are part of the launch; the rest follow it.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| P1 | Agent trial without an account: a public endpoint hands out a short-lived token for generation only; a small quota per token, session and IP, capped input and output, one inexpensive model, a daily spend cap that cuts off by itself, little kept; our provider keys never reach the caller | An abuse test (many IPs, replayed tokens, oversized input) stays inside the caps and spend stops at the cap; an agent gets from nothing to a working answer in one sequence of calls | 3 days | todo (budget yours) |
| P2 | Your own key, OpenRouter only at the launch (decided 2026-10-22; OpenAI, Anthropic and Google keys after): the customer's OpenRouter key runs the model, sent with each request as `Authorization: Bearer sk-or-...` and passed to OpenRouter, never stored and never logged (decided 2026-10-22, in place of keeping it encrypted); our own API key rides in `X-MorphScreen-Key` (G5); we charge per call for validation, repair, streaming and monitoring, with no markup on tokens | An OpenRouter key works end to end; a revoked or out-of-credit key fails with a clear error; a test shows the key never appears in logs or errors | 2 days | done 2026-10-22: rust/api/src/openrouter.rs opens the model on the caller's key before our response starts, so OpenRouter's refusals come back as statuses (401 key refused, 402 out of credit, 429 with its Retry-After, 400, 404, 502) and failures once streaming come back in the stream (an error chunk, a cut stream, a model silent past its deadline); the key is taken out of any error text. Tested against a stand-in that answers as OpenRouter does, including a test that runs msapi and reads its log for the key (rust/api/tests/openrouter.rs), and live on your key with a free model (Nemotron 3 Ultra: two answers valid, cost 0.0, the key in no response or log line) and a made-up key (401, "User not found"). Out of credit was checked against the stand-in only: your account is $0.197 overdrawn, and a real check would need a paid call. Tools are turned down with a clear error until they work |
| P3 | Repair on its own: `/v1/repair` takes an answer and the model it came from and returns the repaired answer and what changed, billed only when the result is valid | Works with any model and with the open-source SDK alone; billing counts only successful repairs over a test month | 2 days | todo |
| P4 | Where open source ends: the server package (H7) validates while streaming for free; whether it also asks the app's own model to fix the lines it flags, or that stays in the API (P3), is the line between open source and paid | Decided and written in the docs | 0.5 day | todo (decision yours) |
| P5 | Three ways in: the agent trial, a developer account with a larger free quota, and a production project with quotas, monitoring, billing and support; moving up changes no SDK code | A trial token becomes an account and then a project with no change to the app's code | 1 day | todo |
| P6 | Cost page: cost per 1,000 working interfaces through OpenRouter with OpenUI's SDK, through Thesys's gateway, and through MorphScreen with our tokens and with your own key, from measured tokens and repair rates (ours about 2.6k tokens all in, OpenUI about 17.4k on the same briefs) | Method and numbers published; competitor prices checked at the source on the day | 1 day | todo |
| P7 | OpenRouter's format both ways: your own key (P2) takes an OpenRouter key with OpenRouter's model names (`anthropic/...`, `openai/...`) and passes its `models` fallback list and `provider` routing preferences through as written; and our API speaks OpenRouter's version of the OpenAI chat format, so an app that already calls OpenRouter switches by changing its base URL and adding one header for our key (`X-MorphScreen-Key`, decided 2026-10-22), and keeps its key, model names and fallbacks | OpenRouter's own SDK and the OpenAI SDK pointed at our base URL work unchanged in a recorded app; fallbacks and provider preferences behave as on OpenRouter; usage and cost come back in OpenRouter's fields | 2 days | done 2026-10-22: responses and chunks carry OpenRouter's own generation id, the model that answered (a fallback from `models` shows), the provider, its whole usage object (cost and token details) and the model's reasoning; `models`, `provider` and every other field go through as written; the app's own HTTP-Referer, X-OpenRouter-Title and categories reach OpenRouter, so it keeps its credit there, and our key never does; errors, before a stream and inside one, take the shape both SDKs read (the status as `code`, our reason as `type`, OpenRouter's category in `metadata.error_type`), and a body over the limit is one of them. test/api-sdks.mjs runs an app on OpenAI's SDK (7.42.0) and one on OpenRouter's (1.5.3) against msapi and a stand-in for OpenRouter: answers whole and streamed, usage and cost, a fallback's model, failures part way, and 401, 402 and 429 as each SDK's own error classes, 20 checks in CI; both SDKs also ran live through msapi to OpenRouter on a free model. The switch is the base URL plus one header for our key, as decided; with OpenRouter's SDK the header goes in through its HTTP client's hook, a few lines |
| P8 | The model included on paid plans (decided 2026-10-24): a request without the customer's own key runs DeepSeek V4 Flash on our OpenRouter key (held on the server only), reasoning off, at most about 8,000 tokens of conversation in and 4,000 out, routed only to providers that keep no prompts for training; any other model asks for the customer's key; free accounts get 100 such calls a month; paid plans run past their month at $0.002 and $0.001 a call, up to twice the month; each call's line records whose key paid and what it cost, so the admin shows the margin per account; the key's balance checked every hour with a warning before it runs out | A call with no key answers on ours with the model fixed, its limits held and its cost recorded; a free account stops at 100 such calls; a paid one runs on past its month, counted as extra; our key never in a log or a response | 1.5 days | done 2026-10-24: rust/api/src/included.rs decides whose key runs a call (the customer's from Authorization, any model; else ours, on an account, for the included model, which it fits: model fixed, reasoning off, max_tokens at most 4,000, providers in our order with data_collection deny, no fallbacks), and repairs run on the same key; the free plan's 100 calls a month on our key, paid plans past their month as extra up to twice it (402 included_calls_used, extra_limit_reached; 413 conversation_too_long; 400 model_needs_your_key); calls.ours and calls.cost, usage_daily.included (migration 20261024100000); docs/tracking.md's margin per account; the balance looked at hourly, a credit_low event at most once a day. Tested on Postgres with a stand-in OpenRouter (7 tests: our key used and never shown, limits held, the free trial and the extra stop, a long conversation turned away, the low balance said), and once live: DeepSeek V4 Flash served by GMI Cloud with data_collection deny, a valid answer for $0.000149, recorded as ours, the key nowhere in the log; the first balance check found $8.66 left, under the $10 warning |

Exit: an agent tries MorphScreen without an account inside a hard spend cap;
a customer brings their own key, OpenRouter's included, and an app already on
OpenRouter switches by changing its base URL; a repair is billed only when it
succeeds.

## Phase H: developer experience (4.5 weeks)

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| H1 | Docs site, web first: getting started on the web, a copy-paste snippet each for React and Next.js, Vue and Nuxt, Svelte and SvelteKit, Angular and plain HTML (on Next.js, Nuxt, SvelteKit, Remix and Astro the SDK runs in the browser only, so each snippet shows that framework's client-only form; a page with a strict Content Security Policy needs `'wasm-unsafe-eval'`), and from a Node or Python backend calling the API, bringing your OpenRouter key, the component reference generated from the catalog, custom components, the API reference (G10), pricing, the public benchmark page; iOS and Android pages after the launch | Every page reviewed; the reference regenerates from the catalog; a developer follows getting started to a streamed answer | 3 days | todo |
| H2 | Playground, on the web at the launch: prompt in with your OpenRouter key, live UI out, the answer's source beside it; after the launch, a QR code that opens the same answer in the iOS and Android demo apps, and designers editing answers there to teach a project's rules (U11) | Works in Chrome, Safari and Firefox at the launch; in the iOS and Android demo apps with D and E | 3 days | todo |
| H3 | Dashboard, the customer's (ours is the admin, V2 to V4): keys, usage, billing, catalog and custom components, diagnostics (which answers failed, what repair did; after launch also failure rates by component and prompt version, U5, and each answer's conformance report, U12) | Usable without help by a beta partner | 4 days | todo |
| H4 | Packaging and publishing, web first: npm `@morphscreen/web` (the DOM SDK with React and theme.js), semantic versions, a changelog and a release workflow (changesets or release-please), published from CI with npm's trusted publishing, 2FA on the npm org, a beta dist-tag before 1.0; one npm publish serves npm, pnpm, Yarn and bun, and jsDelivr and unpkg mirror it. After the launch, with D and E: the Swift Package (the core as a binary XCFramework, in a public repo of its own while this one is private) and the Android AAR on Maven Central (namespace verified by a DNS record on morphscreen.com, signed) | The web package installs clean in a fresh project with npm, pnpm, Yarn (PnP and node_modules) and bun, under Vite, Next.js (App Router, server rendering), webpack, the Angular CLI, Nuxt and SvelteKit, the WASM core loading in each, with types; size checked in CI | 2 days | todo |
| H5 | Demo apps: web chat, iOS on TestFlight, Android on Play internal testing | Installed by someone outside | 1 day | todo |
| H6 | License: MIT or Apache 2.0 (Apache adds a patent grant) for the SDKs; whether the Rust core ships as source or only compiled; LICENSE in every package, third-party notices kept current (THIRD_PARTY_NOTICES.md), an SBOM per release | Chosen; every published package carries its license and notices; a license check in CI | 1 day | todo |
| H7 | Server packages: `@morphscreen/server` for Node (the prompt, the validator, server HTML through the WASM core) and `morphscreen` on PyPI for Python agents (LangGraph, Pydantic AI, CrewAI), native wheels built with maturin | A Node and a Python backend each build the prompt, validate an answer and render its HTML, in CI | 3 days | todo |
| H8 | The CLI (mscore: check and preview answers) as `npx morphscreen`, a Homebrew formula and release binaries | Installs and runs on macOS, Linux and Windows | 1 day | todo |
| H9 | The repository's own documents: a README at the root and one per package, SECURITY.md (how to report a vulnerability), a support policy, the supported browsers and OS versions, and a note that the SDKs send nothing anywhere | Reviewed; every registry page (npm, PyPI, Swift, Maven) shows its package's README | 1 day | partial 2026-10-25: a README at the root (what it is, the API and the web SDK in two snippets, what's where, the docs, where each SDK runs and what CI tests it on, privacy, how to work on it) and one each for the web SDK, SwiftUI, Compose, the core, the API and the media service, every snippet checked against the code; each says what the SDK loads and that it sends nothing of its own (writing them found two things docs/security.md lacked, now in it: SwiftUI's maps are MapKit's, with Apple's tiles, and on iOS and Android a place given only by its address goes to the phone's geocoder). Left: SECURITY.md and the support policy, which need your contact address and response times; the registry pages with H4 (npm) and after the launch (Swift, Maven) |
| H10 | Docs for AI coding tools: llms.txt, every docs page as Markdown, the component reference as one file a coding agent can read. llms.txt is cheap but rarely fetched (research shared 2026-10-21 cites an Ahrefs study: 97% of the files it saw got no requests in May 2026), so agent discovery rests on the skill (O1) and the docs MCP server (O4) | Claude Code and Cursor each build a working integration from the docs alone, timed | 1 day | todo |
| H11 | Migration guides from OpenUI and Thesys C1, and a public examples repo with runnable apps (Next.js, Vite, plain HTML, SwiftUI, Compose, a Python backend) | Each example runs in CI; each guide tried on a real app | 2 days | todo |
| H12 | Security and execution model page: what the SDKs run (no model text is ever evaluated; What-if formulas are compiled by the core), what they load (only the media origin and the app's own hosts), what the API keeps (nothing by default), what a trial token can do | Reviewed; linked from the README, SECURITY.md and the "when to use" page (O5) | 0.5 day | written 2026-10-25, your review left: docs/security.md, with the exceptions said plainly (OpenStreetMap's tiles for an app's live map when it gives no media origin; video and audio from the answer's own address, once the reader presses play; SwiftUI's maps from Apple, and a place given only by its address sent to the phone's geocoder on iOS and Android, both added with H9) and no trial token until P1. Its test, rust/core/tests/security.rs, fills every attribute of every component in every pack with 17 attacks and puts raw script, frames and handlers in the text: it found links a browser reads as javascript: (a tab or line break inside the scheme, a control character before it) getting past the core's check and the TS copy, now fixed in both (the test fails on the old check and passes on the new; the TS validator also reports unsafe-url now, as the core does). The README and SECURITY.md link to it with H9, the O5 page with O5 |

Exit: a developer who has never seen it gets UI on screen in under 15
minutes on each platform, timed with two real people.

## Phase K: business and legal (alongside, from week 1)

| Step | What | Done when | When | Status |
|---|---|---|---|---|
| K1 | Pick the name; register the domain, npm and GitHub orgs, store developer names, social handles (the trademark is K8) | Name chosen; domain and orgs held | week 1 | done: MorphScreen; morphscreen.com registered 2026-10-17 (until 2027-10-17), the @morphscreen npm org and the morphscreen GitHub org (the repo is github.com/morphscreen/morphscreen); store developer names and social handles still to take |
| K2 | Company and tax with a CA: sole proprietorship to start fast, or LLP / private limited if you plan to raise; PAN and a bank account that takes foreign payments (Razorpay's KYC asks for the business details, K3); GST registration when it applies and a LUT for exported services | Registered; Razorpay's KYC has what it needs | weeks 1 to 3 | todo (yours) |
| K3 | Payments with Razorpay (decided 2026-10-22): the account and its KYC (K2's business details, PAN, bank account), international cards turned on so customers abroad can pay, the website pages its review asks for (terms, privacy, refunds and cancellation, contact, pricing: K6, N1), settlement to the bank; the integration is G11 | Account active with international payments; real card, refund and failed payment tested (J3) | weeks 1 to 3 | partial since 2026-10-25: the account exists and its test-mode keys work (kept in ~/.config/razorpay/test.env, never in the repository); Razorpay wants the website it verified, upnest.app, live with terms and conditions, privacy, refunds and contact pages (waiting on your business details); then morphscreen.com added as a website with N1 |
| K4 | Model provider agreement, only for bundled tokens after the launch (we launch on the customer's own OpenRouter key and price per call, decided 2026-10-22): OpenRouter's and DeepSeek's terms forbid reselling, so bundled tokens need a written deal. Contact DeepSeek, Together, Fireworks and DeepInfra: reseller or enterprise terms, price per million tokens, zero data retention, rate limits; plus a fallback provider | Signed | after the launch | todo |
| K5 | Pricing per call (decided 2026-10-22: the customer's OpenRouter key pays for the model, so we sell calls, not tokens): a free tier of some calls a month, then plans by calls a month with overage or a hard stop; what a call includes (validation, streaming, repair, the dashboard); the fair-use limit on renders, which are free but counted (decided 2026-10-22); compare Thesys ($49 for 25K calls plus the customer's own tokens) and Tambo ($25 for 200K messages), checked at the source on the day; what a call costs us (the VPS, bandwidth, the media service), so every plan keeps at least 60% gross margin | Price sheet decided, in rupees and dollars | before G11 | partial since 2026-10-23: in dollars, decided: free 3,000 calls a month and 100 a day on the customer's own key, 100 of them with the model included (10 requests a minute, 2 answers at once); Build $49 a month for 25,000 calls, Scale $499 a month for 500,000, every one with the model included (decided 2026-10-24), extra calls past the month $0.002 on Build and $0.001 on Scale (decided 2026-10-24), the free tier stopping at its limits; 20% off a year paid at once ($470 and $4,790); renders free to ten times a plan's calls; in rust/api/src/plans.rs. Thesys C1, checked at thesys.dev/pricing on 2026-10-23: 3K free, $49 for 25K, $499 for 500K, then $0.002 and $0.001 a call, tokens at the provider's rates. Planning assumes 50% profit per customer after every cost (decided 2026-10-24): costed for Build with the model included on our key (if OpenRouter agrees), it comes to 59% to 80% (GST inside the price for India, none on exports under an LUT, Razorpay 3% abroad and 2% at home, tokens at $0.00048 an answer measured, servers, $20 to win a customer over 12 months), so 50% leaves room; Scale at full use would fall to about 40% with the model included, so its included calls would be capped. Left, yours: the rupee prices; the plans' names (Build is Thesys's too) |
| K6 | Legal: terms of service, privacy policy, refund and cancellation policy and a contact page (Razorpay's review asks for them, K3), acceptable use, data processing agreement, sub-processor list (OpenRouter, Razorpay, Calendly, Fathom and Microsoft Clarity included, since they handle customers' requests, payments, names, call recordings and recordings of visits to the site), SLA; India's DPDP Act and GDPR (camera, location and files make this matter; so do recording calls and visits to the site, V5); App Store and Play privacy labels after the launch; the terms make customers agree to OpenRouter's terms and the model's own (DeepSeek V4 Flash is MIT) and forbid misuse, as OpenRouter asks (sections 5.1, 5.2, 5.5) | Published on the site before the launch | weeks 1 to 4 | todo |
| K7 | Accounts and costs: Calendly and Fathom free plans now (I1) and a Microsoft Clarity project for the website (V5, free); after the launch, Apple Developer ($99 a year), Google Play ($25 once) and a budget for benchmark runs | Calendly, Fathom and Clarity open now; the rest when D and E start | now, then after the launch | todo |
| K8 | Trademark: search for MorphScreen, then file in India (classes 9 and 42), then the US; note MammoScreen (Therapixel, medical imaging AI) as the nearest existing mark | Filed in India; US filed or decided against | when you can; not blocking the launch | todo (yours) |
| K9 | Email on the domain: hello@ and support@, SPF, DKIM and DMARC, a sender for product mail (Resend, Postmark or SES) | Mail from the domain lands in the inbox at Gmail and Outlook; DMARC reports arrive | before N3 | todo |
| K10 | IP assignment: once the company exists (K2), assign the code, the name and the domain from you to it | Signed | with K2 | todo |
| K11 | Startup India (DPIIT) recognition, for the tax benefits | Recognised | after K2 | todo |
| K12 | Credits: AWS Activate, Google for Startups, Microsoft for Startups and the model providers' startup programs, for benchmark runs and the beta's tokens | Applied; what each gives on record | after K2 | todo |
| K13 | Only if you raise: a deck and a data room (the scoreboard, the roadmap, the cap table, the IP assignment) | Ready | before raising | todo |
| K14 | OpenRouter for the included model (P8): auto top-up on, so paid calls never stop for want of credit; a credit limit on the key as a ceiling; the key put on the server as MORPHSCREEN_OPENROUTER_KEY (never pasted into chat); the Model Terms read for each model we include (DeepSeek V4 Flash is MIT) | Top-up and limit set; the server answering on the key | before P8 | todo (yours) |

## Phase N: website and sign-up (2 weeks)

Agreed 2026-10-20; go given 2026-10-22 with the web-first launch. It has to
be live for the launch (J), with sign-up open: the public beta has no
waitlist. The site lives in this repository and shows the real SDK, never a
mock of it.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| N1 | Landing page in this repo (site/): static HTML in the Q11 look, built from the core's own server HTML, every number read from bench/scoreboard.jsonl at build so none can go stale; pricing (K5), Book a demo (Calendly, I1) and the pages Razorpay's review needs (K6) | 0 layout defects at 390 and 760 px in light and dark (bench/quality/check.js); Lighthouse 95 or more on mobile in every category; checked in Safari and Chrome | 3 days | todo |
| N2 | Live demo: a recorded answer streaming through the real SDK beside OpenUI's renderer, replayable | Runs in Safari, Chrome and Firefox, on a phone too | 2 days | todo |
| N3 | Sign-up for the public beta (no waitlist): email with a magic link, a backend on badal-core with rate limits and bot protection, consent text for India's DPDP Act and GDPR, an account and a first API key at once (G5), onboarding mail with getting started and Book a demo (K9, I1), someone's data deleted on request | A sign-up goes from the landing page to a first API call end to end; rate limits and duplicates tested; a deletion request removes everything | 2 days | todo |
| N4 | Deploy on badal-core behind morphscreen.com: Caddy with TLS, brotli and gzip, security headers (CSP, HSTS), www to the bare domain, a deploy script | SSL Labs A+; every security header set | 1 day | todo |
| N5 | SEO: titles and descriptions, Open Graph images, sitemap and robots, structured data, Search Console and Bing; comparison pages against OpenUI, Thesys C1, A2UI and the Vercel AI SDK's generative UI, each with measured numbers | Indexed; structured data passes Google's test | 2 days | todo |
| N6 | Analytics without cookies, self-hosted (Umami or Plausible), so every visit is counted whether or not the visitor accepts Clarity (V5); the admin reads its numbers (V4) | Visits and sign-ups counted with no cookie set | 0.5 day | todo |
| N7 | Blog and changelog: benchmark write-ups and release notes, with RSS | The first two posts up | 1 day | todo |

Later the same site carries the docs (H1), the playground (H2), the public
benchmark page (J2), pricing (J3), the legal pages (K6) and the status page
(G8).

Exit: morphscreen.com live with the landing page, the demo and working
sign-up; every number on it traces to the scoreboard.

## Phase V: admin, analytics and decisions from data (1.5 weeks)

Added 2026-10-22 at your request. The customer's dashboard is H3; this is
ours: who signs up, what they do, what pays, what fails, how people use the
website, and a rule that changes are judged by the numbers, not by feel.
It keeps no prompts or answers (G6) and no raw IP addresses.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| V1 | Tracking plan: one file naming every event and every number we judge by, with its exact definition and where it comes from. The server writes the events to Postgres (G6), never a prompt or an answer: where a sign-up came from (referrer and UTM), signed up, email verified, key created, first call, calls per account per day (from metering, G5), plan started, renewed, payment failed, cancelled, refunded (G11), and for each call the model, prompt version, validity, repair, errors by component and time to first component (the numbers I2 needs); a country read from the IP at the edge, the IP itself not kept | Every event fires exactly once in an end-to-end test from sign-up to a refund in Razorpay's test mode; every number in the file has the query that computes it | 1 day | partial since 2026-10-23: docs/tracking.md names every event and number with its definition, its source and its query (recurring revenue's comes with G11, visits are N6's); each fact is kept once, so `events` (migration 20261023143000) holds only what no table keeps, written in the transaction of the change it records: plan_changed, account_suspended, account_restored and debug_logs_changed fire now, signed_up and email_verified with N3, plan_started, plan_renewed, payment_failed, plan_cancelled and refunded with G11. Each call's line adds the prompt's version, the model that answered, the model's own validity and its errors by component, the repair's rounds and the time to the first component. The country comes from DB-IP's free country file (CC BY 4.0, credited where it shows; tools/country-db.sh fetches it monthly, msapi reads it again when it changes), the address never kept; a sign-up's source travels in the sign-up link, nothing stored in the browser. Tested on Postgres locally and in CI: each change one event and no change none, a call's line with its quality and nothing it said, every query in the plan run over a sign-up, a payment and a broken answer, the plan's events the server's, its quota limits the plans'. Left: the end-to-end test from sign-up to a refund, with N3 and G11 |
| V2 | Admin access: a separate admin app on the API server (G2), for us only: an admin role on accounts, a second factor (a passkey or TOTP) on top of the magic link, reachable only over the tailnet (badal-core is already on Tailscale), sessions that expire, every admin view and action in an audit log | An account without the role and any request from outside the tailnet get nothing (tested both ways); every action shows in the audit log | 1 day | todo |
| V3 | Sign-ups and accounts in the admin: every sign-up with when, where from (V1), country, consent given, verified or not, first key, first call, plan and calls this month, with search and filters; an account's page with its projects, keys (the prefix only, never the key), usage, payments and refunds (G11) and support notes; actions, each in the audit log: resend the magic link, suspend and restore, raise a quota or give a plan free, export or delete someone's data on request (N3) | A new account shows within a minute with its source; suspend, a free plan, export and delete each tested end to end | 1.5 days | todo |
| V4 | Analytics in the admin, read from V1's events: the funnel (visits from N6, sign-ups, verified, a first key, a first call within 7 days, active in week 2, paid) with the drop between each step, by source and country; weekly cohorts and how many stay; calls per day, the top accounts and how near each is to its quota; revenue from Razorpay (G11): monthly recurring revenue, new, churned, failed payments, refunds; product health in production (I2): validity, repair rate, errors by component, model and prompt version, time to first component at p50 and p95; each chart showing its definition from V1 | Over a test week a script checks every number against its source (the request log, Razorpay's dashboard, the database) and they match; the admin loads in under a second on a phone | 2.5 days | todo |
| V5 | Microsoft Clarity on the website (the landing page, pricing, docs and sign-up; not the customer dashboard, which shows keys and usage): session recordings, heatmaps, rage and dead clicks, scroll depth, sessions tagged with their funnel step so drop-offs can be watched. Masking strict, so no email, key or typed text is ever recorded. Clarity sets cookies and has enforced consent for visitors from the EEA, the UK and Switzerland since 2025-10-31, so a consent banner for every visitor passes the choice to Clarity's consent API (v2) and the script loads only after a yes, once the page is idle (N1's Lighthouse 95 must hold); N6 still counts every visit. The CSP (N4) allows Clarity's hosts; Clarity is named in the privacy policy and the sub-processor list (K6) | Recordings and heatmaps show for visitors who said yes; before a yes no Clarity cookie is set and no request goes to Clarity; a recording of the sign-up form shows no email; Lighthouse still 95 or more on mobile | 1 day | todo |
| V6 | Decisions from data: a decision log in the repository where every change to the site, onboarding, docs, pricing, the prompt or the product names the number it should move, the number before, the day to read it again and what happened; a minimum sample written down before a result counts, and below it the change is logged as a guess still being measured; the weekly review (I5) works from the admin (V4), Clarity (V5) and Fathom's notes (I1). Set up before the launch with the launch's own choices in it (the headline, the free tier, the onboarding mail), to be read in the first week | The log holds the launch's choices with the number each should move; the first weekly review after the launch gives a number for every change it makes | 0.5 day | written 2026-10-25, your review left: docs/decisions.md, each entry the change, the number it moves, the number before, the sample it counts at, the day to read it and the result; the samples a result needs unless an entry sets its own (500 visits, 50 sign-ups, 20 paid accounts, 1,000 calls, a whole benchmark run); the launch's choices in it (the headline, the free tier, the model included, the prices, the onboarding mail, every pack by default), the headline's and the mail's words to go in with N1 and N3; Q12 and Q13 in it as the first entries read; test/decisions.test.ts keeps every entry's lines in order. The second half of the done-when is the first weekly review after the launch |
| V7 | Experiments on the website: two versions of a page or a step (a headline, the pricing layout, an onboarding mail) shown at random, the version recorded with V1's events, a winner called only by a two-proportion test at the sample set beforehand; at the public beta's traffic a test may take weeks, so this starts when the site sees enough visits | One test run to a decision, its sample, test and result in the decision log | 1 day | todo |

Exit: every launch number is on the admin and matches its source; Clarity
records only visitors who said yes, with nothing personal in a recording;
every change after the launch names the number it moves.

## Phase J: release gates and launch (2 weeks)

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| J1 | Release gates for the web: every web scoreboard axis ahead or tied, or a written reason the comparison doesn't apply (table below; the native axes count after the launch) | All green | 2 days | todo |
| J2 | Public benchmark page with the method and the raw answers | Published | 1 day | todo |
| J3 | Pricing live with Razorpay (G11), billing tested with a real card, status page up, alerts on | A real payment and refund done through Razorpay | 1 day | todo |
| J4 | API v1 and the web SDK 1.0, as a public beta, with a deprecation policy | Tagged and published | 1 day | todo |
| J5 | Launch posts in your voice, with demo videos and GIFs of the morphs (also for the README and the site): Show HN, Product Hunt, X, LinkedIn, and the communities where AI app developers are | Posted | 2 days | todo |
| J6 | Open the repository, when you decide: the git history scanned for secrets, business notes (the K rows, pricing, provider terms) moved somewhere private, CONTRIBUTING with a CLA or DCO, issue and PR templates, a code of conduct | Nothing private anywhere in the public history; a stranger's first PR can be reviewed and merged | 2 days | todo (timing yours) |

| Axis | Today (2026-10-15) | Target at release |
|---|---|---|
| System prompt tokens | ahead (1,121 vs 14,041 for the chat library, 5,017 for the benchmark's) | ahead |
| Validity, full benchmark, Nemotron 3 Ultra | ahead (89.7% vs 81.0% on core v0.6; briefs valid every time 32 vs 26 of 46) | ahead |
| Validity, full benchmark, DeepSeek V4 Flash | ahead (93.5% vs 91.8%; 95.7% after repair; reasoning off 89.1% vs 84.8%, 100% after repair; 2026-10-23) | ahead |
| Validity, small open model | ahead (70.7% vs 31.5%, Nemotron 3 Nano 30B-A3B) | ahead |
| Blank answers | even on Nemotron (0 vs 0), ahead on the small model (0 vs 4), behind on DeepSeek V4 Flash with its reasoning on (4 vs 3), even with it off (0 vs 0) | at most equal |
| Answer tokens | ahead | ahead |
| Download to show an answer | ahead (about 158 KB brotli with the WASM core vs 787 KB) | ahead |
| Parse and streaming cost | ahead: streaming all briefs 9.1 ms vs 1,190 ms (130x); a finished answer parsed whole only 5.2 vs 5.8 ms (WASM) | at least 5x faster (Rust) |
| Memory while streaming | ahead (18x vs 52x the answer's size) | ahead |
| Time to first component, through the API | not measured (needs G) | ahead of Thesys's API |
| Layout shifts while streaming | ahead (0.014 vs 0.914) | zero |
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

## Phase I: public beta and first customers (from launch day)

Decided 2026-10-22: no private beta. The launch (J) opens MorphScreen to
everyone as a public beta, and this phase runs from that day: demos,
measuring, fixing, support, and learning what converts.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| I1 | Demos and design partners: Book a demo on the site (N1) and in onboarding mail (N3), through Calendly's free plan (one 30-minute event, offered 9 PM to 12 AM IST daily, which is 8:30 to 11:30 AM in San Francisco and 11:30 AM to 2:30 PM in New York; Calendly adds the video link and sends the confirmation and reminders); each call recorded and transcribed with Fathom's free tier, the person's consent asked at the start; what they say (their app, objections, missing components, confusion, pricing) pulled from the transcript into the tracker and the issues within a day; 10 to 20 design partners building AI apps, with free calls, a weekly check-in, and a tracker of who, what they build, their stage and the last check-in | Calendly and Fathom set up and tried with one booked call; 10 design partners signed up; every call's notes in the tracker within a day | ongoing | todo |
| I2 | Measure in production (diagnostics only, no content): validity, repair rate, time to first component, errors per platform, from V1's events and shown on the admin (V4) (the first data for U3 to U5) | Weekly numbers on the scoreboard | ongoing | todo |
| I3 | Fix every P0 and P1 the first customers find | None open | ongoing | todo |
| I4 | Support: support@ on the domain (K9), a Discord or Slack for customers, a public issue tracker (a public feedback repo while the code is private), a first-reply target | A customer reports a bug without asking how; every report answered within the target | 1 day | todo |
| I5 | What converts: each week, from Fathom's notes, the admin's funnel (visits, sign-ups, a first API call, a first paid plan: V4, from N6, G5 and G11) and Clarity's recordings of where people stop (V5), the objections heard, what convinced people and where they dropped off, each turned into a change to the site, the docs, onboarding or pricing, its effect measured the week after | A weekly note from the first week after launch, every change tied to a number before and after | 1 hour a week | todo |

Exit: at least 5 paying customers; no P0 open for 2 weeks; a weekly note on what converts.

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

## Phase M: native redesign, SwiftUI and Compose (3 weeks, after Q11)

Q11 redesigns the web first (decided 2026-10-18). This phase brings iOS and
Android to the same look and motion: the same tokens from spec/tokens.json
and the same morphable shapes from the core, so the three platforms don't
drift apart.

| Step | What | Done when | Est. | Status |
|---|---|---|---|---|
| M1 | SwiftUI: the Q11 tokens and every component redrawn; custom controls where SwiftUI's own don't fit the look | Every brief's screenshots match the web's look; 0 layout defects (nativecheck) in light, dark and mono | 1 week | todo (after the launch): about half done on the native-redesign branch (2026-10-22): Plex and the theme's type steps, the core components, forms, the interactive pack, and charts drawn from the core's own SVG; the packs, media, device and agent views left |
| M2 | SwiftUI morphs: the core's morphable shapes as animatable SwiftUI shapes; the same streaming and interaction morphs as the web; off under reduced motion | Every web morph has its SwiftUI match; tests check the shapes and that reduced motion turns them off | 3 days | todo (after the launch): some morphs on the native-redesign branch (plus to minus, checks drawing in, quiz keys into a check or cross, the card flip, charts morphing between drawings) |
| M3 | Compose: the Q11 tokens and every component redrawn | As M1, on Compose (Check.kt) | 1 week | todo (after the launch): the theme and Plex only (on main, T1) |
| M4 | Compose morphs: path morphs from the core's shapes | As M2, on Compose | 3 days | todo |
| M5 | On phones: once D1 and E1 build for devices, the redesign and the morphs checked on an iPhone and an Android phone | Screenshots and frame times from both | 2 days | todo |

Exit: web, iOS and Android look and move alike, with nothing of the old look left.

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

Decided 2026-10-22: the web goes out first, ready to sell, as a public
beta. The launch sequence near the top orders every step it needs.

```
Weeks   1-3   G API: server, endpoints, the customer's OpenRouter key and format, fallbacks, repair, OpenAPI
        4-5   G accounts, keys, quotas by calls, Postgres; the tracking plan (V1); Razorpay billing (G11)
        6-8   H dashboard; the admin: access, sign-ups and accounts (V2, V3); G security; G deploy and
              monitoring; Safari; photos and maps for production; styles that drop into any app (C5)
              and the embedding test (C6)
        9-10  H license, npm package, READMEs, security page, docs, playground
       11-12  N landing page, demo, sign-up, deploy, search basics, analytics; the admin's analytics (V4);
              Clarity (V5)
       13-14  the decision log (V6); J gates, benchmark page, a real payment and refund, v1, launch posts
       15+    I public beta: demos (Calendly, 9 PM to 12 AM IST), notes (Fathom), fixes, support, what
              converts, experiments on the site (V7)
Yours, from now: K2 company and GST, K3 Razorpay account and KYC, K5 prices per call,
              K6 legal pages, K9 email, K7 Calendly, Fathom and Clarity, K8 trademark (not blocking)
After:        growth (O, R, S, the rest of H and P), iOS and Android (D, E, M, from the
              native-redesign branch), the token picker (T), bundled tokens (K4, G9),
              then L and U
```

If time runs short before the launch: the playground (H2) and the
comparison pages in N5 can follow in the first weeks of the public beta.

## After the first release

- A small fine-tuned model trained on validated answers, cheaper and faster
  than anything we resell (the long-term moat).
- Interactivity v2: state, conditions, lists, live data.
- Self-hosted and VPC deployment for enterprise.
- More platforms: a native Flutter SDK (until then Flutter draws our answers through A2UI, L4), desktop.
