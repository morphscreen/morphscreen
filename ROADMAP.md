# Roadmap to the first commercial release

Working name houndUI until the real name is picked (step B1). Written
2026-10-11; update it as steps finish, and keep the dates honest.

## What we're releasing

A paid API that turns a model's answer into native UI on every platform from
one format: web, server-rendered HTML, iOS and Android, with the device's own
camera, maps, scanning, location and files. Customers send messages, we
return a validated, streaming UI. We supply the model tokens. Closed source:
SDKs ship as compiled binaries or minified packages under a proprietary
license.

## Decisions already made

| Decision | Choice |
|---|---|
| Format | Markdown plus JSX-style tags (spec/format.md) |
| Core | Rust first: no_std + alloc, C ABI and WASM |
| Source | Everything closed |
| Model tokens | Bundled in our price (needs a provider agreement, B4) |
| Name | A new one before anything public (B1) |
| Quality bar | Benchmark every step; ahead of OpenUI on every axis at release |

## Where we are (done)

- Format v0.3: 25 core components, 1,048-token prompt, lenient validation with
  notes, aliases, one tone vocabulary.
- Catalog from packs plus customer components (spec/catalog.ts), with JSON
  Schema / Zod import and a renderer hook for customer components.
- Device pack: Map, Camera, Scan, Location, File, with no-JavaScript web
  fallbacks.
- Prototype HTML renderer (TypeScript), comparison pages against OpenUI's chat
  library, and the scoreboard (bench/SCOREBOARD.md): ahead on 9 axes, behind
  on 3, even on 1, 7 not measured.

## How every step is judged

Each step below ends with a gate. A step is done when its exit criteria hold
and `node bench/scoreboard.ts` shows no axis got worse. A prompt or catalog
change needs a fresh model run before its numbers count. The release itself
is gated on the scoreboard (section R).

Estimates are focused working weeks: about 27 in all, so roughly 6 months at
full time (release around April 2027) or 8 at 30 hours a week (around June
2027).

---

## Track E: engineering

### E1. Format release candidate (1.5 weeks)

Close the correctness gap before the format is frozen into Rust.

- [ ] Stop the stray `</Card>` (our most common error): find the pattern in
      the raws, try a prompt rule and an example change, keep whichever wins
      on a fresh run.
- [ ] Rerun the DeepSeek pilot's blank answers with reasoning off; if blanks
      drop to OpenUI's level, reasoning off becomes the API default for that
      model.
- [ ] Full generative-ui-bench run: 46 briefs x 4 repeats, both formats,
      DeepSeek V4 Flash and Nemotron. Needs model credit (the first pilot cost
      about $40).
- [ ] Small-model baseline: Gemma 4 26B (or the closest available), both
      formats. Published numbers put OpenUI Lang between 30% and 50% valid on
      that model, depending on who measured.
- [ ] Action protocol v1: what a client sends back when a form is submitted
      or a button pressed (field values, files as uploads, location as
      coordinates), and how that becomes the next model turn.
- [ ] Streaming op protocol v1: open, text, close, diag as JSON lines over
      SSE; finished nodes never change; ids by position.
- [ ] Spec v1.0-rc: freeze names and semantics of everything in core and
      device.

Exit: validity at or above OpenUI on the full benchmark with both models;
blank answers no more than OpenUI's; spec v1.0-rc tagged.

### E2. Rust core (3 weeks)

One implementation of the format that every platform runs.

- [ ] Streaming tokenizer and parser: text chunks in, ops out, proportional
      to the new text only (never re-reads what it already processed).
- [ ] Catalog loading from the same pack JSON; customer packs at runtime.
- [ ] Validator with the TypeScript prototype's rules; diagnostics per line
      for repair.
- [ ] HTML renderer in Rust: theme, SVG charts, device fallbacks (port of
      render/html.ts).
- [ ] Bindings: C ABI (Swift, Kotlin), WASM (web, server).
- [ ] Conformance suite: every recorded answer, split at every point, gives
      the same tree as parsing it whole; Rust and the TypeScript reference
      agree on every raw in bench/raw.
- [ ] Fuzzing (cargo-fuzz) for 24 hours with no crash, hang or panic.

Exit, measured on the scoreboard:
- streaming all briefs at least 5x faster than OpenUI's streaming parser
  (today: our naive prototype 141 ms, OpenUI 1,023 ms);
- the 42 recordings from the #1295 work in under 30 ms (lang-core in V8: 74);
- memory while streaming under 2x the answer's size;
- WASM under 100 KB brotli.

### E3. Renderers: write once, run everywhere (8 to 9 weeks, staged)

Every core and device component on every platform, native where it matters.

E3a. Web (2.5 weeks)
- [ ] DOM renderer applying ops from the WASM core or the API stream.
- [ ] React SDK: `<Answer>` with streaming, custom component registry,
      theming through CSS tokens.
- [ ] Device: MapLibre with OpenStreetMap tiles (loaded only when a Map
      appears), camera through capture inputs, `BarcodeDetector`,
      Geolocation.
- [ ] Benchmarks against OpenUI's React renderer in the same browser: time to
      first component, layout shifts while streaming, memory, accessibility
      (axe: zero violations), bundle size (target under 40 KB brotli without
      MapLibre).

E3b. iOS, SwiftUI (3 weeks)
- [ ] Swift package with the core as an XCFramework.
- [ ] All core components; device pack on MapKit, VisionKit
      `DataScannerViewController`, camera and PhotosPicker,
      `LocationButton`, `fileImporter`.
- [ ] In-app benchmark (the CFRunLoop method from the #1295 work): main-thread
      time and memory per streamed answer, against OpenUI's Swift port numbers.

E3c. Android, Compose (3 weeks)
- [ ] Kotlin library with the core over JNI (UniFFI).
- [ ] All core components; device pack on CameraX, ML Kit barcode scanning,
      a map without per-request fees (osmdroid or MapLibre), fused location,
      `OpenDocument`.
- [ ] Frame timing and memory benchmark per streamed answer.

E3d. Cross-platform conformance (with each of the above)
- [ ] The same recordings rendered on every platform and screenshot-reviewed;
      a coverage matrix (component x platform) that must be 100% for core and
      device before release.

Exit: coverage matrix complete; each platform's numbers ahead of OpenUI where
a comparison exists.

### E4. Component packs (4 weeks, interleaved with E3)

More components without making every app's prompt longer.

| Pack | Components (first cut) |
|---|---|
| data | KeyValue, Timeline, Gauge, Heatmap, Funnel, Sparkline, Tree |
| commerce | Product, Plan, Cart, Rating, Compare, Price |
| scheduling | Calendar, Event, TimeSlots, Agenda, Countdown |
| media | Video, Audio, Embed (allow-listed hosts only), Carousel |
| docs | Code, Diff, Math, FileTree, Citation |
| inputs | RatingInput, Combobox, Time, ToggleGroup, Stepper, Signature |
| device v2 | Contacts pick, AddToCalendar, Share, VoiceNote, QR (show a code) |

For each pack:
- [ ] Definition in spec/packs, following the one-meaning-per-attribute rule.
- [ ] Gate run on the regular briefs: no worse validity, no pack component
      where none was asked for.
- [ ] Eight pack briefs, both formats; every requested feature delivered.
- [ ] Renderers on all four platforms, screenshots reviewed.

Customer components:
- [ ] Register from TypeScript, Swift and Kotlin; Zod / JSON Schema import;
      versioned in the dashboard.
- [ ] Walkthrough measured: a new custom component on screen in under 10
      minutes from the docs.

Exit: more distinct components than OpenUI's chat library (counted the same
way for both) and every pack gated.

### E5. The API (4 weeks)

- [ ] Endpoints: OpenAI-compatible `/v1/chat/completions` returning our
      format, plus `/v1/ui` streaming ops; the catalog (packs plus custom set)
      chosen per request or per project; output as ops, HTML or text.
- [ ] Server in Rust (axum) using the core natively.
- [ ] Model layer under the provider agreement (B4): routing, retries,
      fallbacks, prompt caching where offered, zero data retention.
- [ ] Repair loop: diagnostics drive a line-level repair call; measure how
      often it fixes the answer and what it costs in latency.
- [ ] Accounts, organisations, projects, API keys (stored hashed), rate
      limits per key, quotas, metering per call and per token.
- [ ] Postgres for accounts and metering; no prompts or answers stored by
      default, opt-in debug logs kept 7 days.
- [ ] Security: input limits, abuse controls on the free tier, secrets
      handling, dependency audit, our own penetration test before the beta.
- [ ] Ops on the VPS behind Caddy: monitoring (latency p50/p95, error rate),
      alerts to your phone, daily backups, a status page, load test (k6) to
      50 concurrent streams.
- [ ] Benchmark against Thesys's API with the same model: time to first
      component, total time, cost per response.

Exit: 2 weeks of internal use at 99.5% availability; API overhead under
50 ms at p95 on top of the model.

### E6. Developer experience (3 weeks)

- [ ] Docs site: getting started per platform, component reference generated
      from the catalog, custom components guide, API reference, pricing, the
      public benchmark page.
- [ ] Playground: prompt in, live UI out on the web, with a QR code that opens
      the same answer in the iOS and Android demo apps.
- [ ] Dashboard: keys, usage, billing, catalog and custom components,
      diagnostics (which answers failed, what repair did).
- [ ] Packaging: npm (proprietary license, minified), Swift Package with a
      binary XCFramework, Maven AAR; semantic versions and a changelog.
- [ ] Demo apps: web chat, iOS on TestFlight, Android on Play internal testing.

Exit: a developer who has never seen it gets UI on screen in under 15 minutes
on each platform (timed with two real people).

---

## Track B: business and legal (starts now, runs alongside)

### B1. Name (week 1)
- [ ] Pick the name (.com free on 2026-10-11: tesselui, glintui, quillui,
      hounddraw; or your own).
- [ ] Trademark search in India (IP India) and the US (USPTO) for software
      and SaaS classes (9 and 42); file in India once picked.
- [ ] Register the domain, npm organisation, GitHub organisation, App Store
      and Play developer names, and social handles.

### B2. Company and tax (weeks 1-4, with a CA)
- [ ] Choose the entity: sole proprietorship to start fast, or LLP / private
      limited if you plan to raise.
- [ ] GST registration, and a LUT so exports of the service aren't charged GST.
- [ ] Business bank account that takes foreign payments.

### B3. Payments (weeks 3-6)
- [ ] Choose between a merchant of record (Paddle, Lemon Squeezy, Dodo
      Payments: they handle VAT and sales tax worldwide for a fee around 5%)
      and a gateway (Stripe, Razorpay: lower fees, but tax is ours).
- [ ] Usage-based billing wired to metering; test the whole path with a real
      card, including refunds and failed payments.

### B4. Model provider agreement (start now; the longest lead time)
- [ ] OpenRouter and DeepSeek's own terms forbid reselling model access, so
      bundled tokens need a written agreement. Contact DeepSeek, Together,
      Fireworks and DeepInfra sales: reseller or enterprise terms, price per
      million tokens, zero data retention, rate limits.
- [ ] A fallback provider under the same kind of terms.

### B5. Pricing (weeks 4-8)
- [ ] Unit economics per response at each provider's price: our answers run
      about 2.6k tokens all in, OpenUI's about 17.4k on the same briefs.
- [ ] Plans with bundled tokens: a free tier, a starter and a growth plan,
      overage per call; target gross margin at least 60%.
- [ ] Compare against Thesys (Build $49 for 25K calls plus the customer's own
      token bill) and Tambo ($25 for 200K messages).

### B6. Legal documents (weeks 6-10)
- [ ] Terms of service, privacy policy, acceptable use policy, data
      processing agreement, list of sub-processors, SLA for paid plans.
- [ ] India's DPDP Act and GDPR for customers' end users (camera, location
      and files make this matter); App Store and Play privacy labels for the
      demo apps.

### B7. Developer accounts and costs
- [ ] Apple Developer ($99 a year), Google Play ($25 once).
- [ ] Budget for benchmark runs (every prompt change needs a run) and for the
      beta's bundled tokens.

---

## Track R: release

### R1. Private beta (4 weeks)
- [ ] 10 to 20 design partners building AI apps; free credit; a weekly call or
      written check-in.
- [ ] Measure in production (diagnostics only, no content): validity, repair
      rate, time to first component, errors per platform.
- [ ] Fix every P0 and P1 they find.

Exit: at least 5 partners using it every week, no P0 open for 2 weeks.

### R2. Release gates: ahead of OpenUI everywhere

Release is blocked until each axis is ahead or tied on the scoreboard, or has
a written reason why the comparison doesn't apply.

| Axis | Today | Target |
|---|---|---|
| System prompt tokens | ahead (1,048 vs 14,041) | ahead |
| Validity, full benchmark, DeepSeek V4 Flash | behind (91.9% vs 94.4%, old prompt) | ahead |
| Validity, small open model | not measured | ahead |
| Blank answers | behind (6 vs 3) | at most equal |
| Answer tokens | ahead (about half) | ahead |
| Download to show an answer | ahead (5 KB vs 787 KB) | ahead |
| Parse and streaming cost | ahead (prototype) | at least 5x faster (Rust) |
| Memory while streaming | not measured | ahead |
| Time to first component, through the API | not measured | ahead of Thesys's API |
| Layout shifts while streaming | not measured | zero |
| Accessibility | not measured | zero axe violations |
| Blind preference between screenshots | not measured | at least 50% |
| Platforms | even today | web, HTML, iOS, Android vs React |
| Device features | ahead (26 of 26 vs 0) | ahead |
| Components | behind (30 vs 84) | ahead, counted the same way |
| Cost per 1,000 responses, same model | not measured | ahead |

### R3. Launch (2 weeks)
- [ ] Public benchmark page with the method and the raw answers, so anyone
      can check it.
- [ ] Pricing live, billing tested, status page up, alerts on.
- [ ] API v1 and SDK 1.0 with a deprecation policy.
- [ ] Launch posts in your voice: Show HN, Product Hunt, X, LinkedIn, and the
      communities where AI app developers are.

---

## Order and timing

```
Weeks   1-2   E1 format RC                 B1 name, B2 company, B4 provider talks
        3-5   E2 Rust core                 B3 payments, B5 pricing
        6-8   E3a web + E4 packs           B6 legal
        9-11  E3b iOS + E4 packs
       12-14  E3c Android + E4 packs
       15-18  E5 API                       B4 signed
       19-21  E6 docs, dashboard, SDKs
       22-25  R1 private beta (fixes, last packs)
       26-27  R2 gates, R3 launch
```

The critical path is E1 → E2 → E3 → E5 → R1, plus B4: without a signed
provider agreement there is nothing to sell, so it starts in week 1.

Cut line if time runs short: ship web, HTML and iOS with Android as an early
access preview in the same release. That still leads OpenUI on platforms.

## After the first release

- A small fine-tuned model trained on validated answers, cheaper and faster
  than anything we resell (the long-term moat).
- Interactivity v2: state, conditions, lists, live data.
- Self-hosted and VPC deployment for enterprise.
- More platforms: Flutter, desktop.
