// Every step of ROADMAP.md's phases as a GitHub issue, labelled by phase, status and
// area. ROADMAP.md stays the source of truth: run this after changing it and each
// issue's title, text, labels and open or closed state follow. A step whose status
// starts with "done:" is closed; everything else stays open.
//
//   node tools/roadmap-issues.mjs          what would change, nothing written
//   node tools/roadmap-issues.mjs --apply  write it (needs gh, logged in)
//
// Steps open to outside help live in the public repository instead, written
// for contributors (tools/public-steps.json: step -> its issue there). Their
// issues here stay closed, nothing of ROADMAP.md is copied there, and a
// public one is only closed when its step is done.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";

const REPO = "morphscreen/plans";
const PUBLIC_REPO = "morphscreen/morphscreen";
const PUBLIC = JSON.parse(readFileSync(new URL("./public-steps.json", import.meta.url), "utf8"));
const apply = process.argv.includes("--apply");
const roadmap = readFileSync(new URL("../ROADMAP.md", import.meta.url), "utf8").split("\n");

// A cell may hold an escaped pipe (\|), as in a shell command.
const cells = (l) => l.trim().replace(/^\||\|$/g, "").split(/(?<!\\)\|/).map((c) => c.trim().replace(/\\\|/g, "|"));

// The phases at a glance: name, length, what it starts after, its exit gate.
const phases = new Map();
{
  const at = roadmap.findIndex((l) => l.startsWith("| Phase | Name |"));
  for (let i = at + 2; roadmap[i]?.startsWith("|"); i++) {
    const [id, name, weeks, after, gate] = cells(roadmap[i]);
    phases.set(id, { id, name, weeks, after, gate });
  }
}

// Each phase's steps, in the order the roadmap gives them.
const steps = [];
let phase = null;
for (let i = 0; i < roadmap.length; i++) {
  const h = roadmap[i].match(/^## Phase ([A-Z]): (.*)$/);
  if (h) phase = { ...phases.get(h[1]), heading: h[2] };
  else if (roadmap[i].startsWith("## ")) phase = null;
  if (!phase || !roadmap[i].startsWith("| Step |")) continue;
  const head = cells(roadmap[i]);
  for (i += 2; roadmap[i]?.startsWith("|"); i++) {
    const row = cells(roadmap[i]);
    steps.push({ id: row[0], what: row[1], doneWhen: row[2], timeLabel: head[3], time: row[3], status: row[4], phase });
  }
}
const ids = new Set(steps.map((s) => s.id));

// The launch sequence: the launch's steps in order (milestone "1. Web launch"),
// then the stages after it, each a milestone; a step in neither is built.
const LAUNCH = "1. Web launch";
const BUILT = "0. Built";
const launchOrder = new Map(); // step -> its place ("1" to "33", or "yours, before 11")
const stageOf = new Map(); // step -> milestone title
const stages = [[BUILT, "Steps whose done-when held before the web-first plan (2026-10-22)"], [LAUNCH, "Everything selling on the web needs, in the launch sequence's order"]];
{
  const expand = (list) =>
    list.split(",").flatMap((part) => {
      const r = part.trim().match(/^([A-Z])(\d+) to [A-Z](\d+)$/);
      if (!r) return [part.trim()];
      return Array.from({ length: Number(r[3]) - Number(r[2]) + 1 }, (_, k) => `${r[1]}${Number(r[2]) + k}`);
    });
  const at = roadmap.findIndex((l) => l.startsWith("| Order | Step |"));
  for (let i = at + 2; roadmap[i]?.startsWith("|"); i++) {
    const [order, id] = cells(roadmap[i]);
    launchOrder.set(id, order);
    stageOf.set(id, LAUNCH);
  }
  const st = roadmap.findIndex((l) => l.startsWith("| Stage | Steps |"));
  for (let i = st + 2; roadmap[i]?.startsWith("|"); i++) {
    const [name, list, what] = cells(roadmap[i]);
    stages.push([name, what]);
    for (const id of expand(list)) stageOf.set(id, name);
  }
}

// The launch's remaining work in batches: each step labelled with its batch.
const batchOf = new Map(); // step -> [label, what the batch gets done]
const batches = [];
{
  const at = roadmap.findIndex((l) => l.startsWith("| Batch | Steps |"));
  for (let i = at + 2; at >= 0 && roadmap[i]?.startsWith("|"); i++) {
    const [name, list, what] = cells(roadmap[i]);
    const label = `batch ${name.split(".")[0]}`;
    batches.push([label, name, list.split(",").map((x) => x.trim())]);
    for (const id of list.split(",").map((x) => x.trim())) batchOf.set(id, [label, `${name}: ${what}`.slice(0, 100)]);
  }
}

/** done, partial, blocked, held or todo, read from how the roadmap's status begins. */
function state(status) {
  const s = status.toLowerCase();
  if (/^done(:| \d{4}-\d\d-\d\d)/.test(s)) return "done";
  if (/^(done|mostly done|partial|written)/.test(s)) return "partial";
  if (s.startsWith("blocked")) return "blocked";
  if (s.startsWith("todo (held)")) return "held";
  return "todo";
}

// What part of the product each step is about.
const AREAS = {
  spec: "A1 A5 A6 A7 U1 U6",
  benchmark: "A2 A3 A4 C4 C6 D4 E4 Q1 Q2 Q10 G9 R1 R2 R3 T7 U2 U5",
  core: "B1 B2 B3 B4 B5 B6 B7 B8 Q3 U1 U7 U10",
  web: "C1 C2 C3 C4 C5 C6 Q5 Q11 H2 T2 T5 U1 U3 U6 U7 U8 U11 Z6",
  ios: "D1 D2 D3 D4 M1 M2 M5 H5 U1 U3 U6 U7 U8",
  android: "E1 E2 E3 E4 M3 M4 M5 H5 U1 U3 U6 U7 U8",
  packs: "F1 F2 F3 F4 F5 F6 F7 F8 Q7",
  design: "C5 Q4 Q8 Q11 M1 M2 M3 M4 L12 T1 T2 T3 T4 T6 T7 U6 U7 U8 U10 U11 U12 Z1 Z2 Z3 Z4 Z5 Z6",
  media: "Q6",
  integrations: "Q9 L1 L2 L3 L4 L5 L6 L7 L8 L9 L10 L11 L12",
  agents: "O1 O2 O3 O4 O5 O6 R2 R3 R4 R5 W3",
  api: "G1 G2 G3 G4 G5 G6 G10 G11 H3 V1 V2 V3 V4 P1 P2 P3 P5 P7 U4 U5 U9 U10 U12",
  security: "G7 H12 P1 V2",
  ops: "G8 Y1 Y2 Y3 Y4 Y5",
  docs: "F8 H1 H9 H10 H11 H12 G10 O1 O5 Z5",
  packaging: "H4 H6 H7 H8 O2 O3 O6 P4 T6",
  beta: "I1 I2 I3 I4 I5",
  launch: "J1 J2 J3 J4 J5 J6",
  business: "K1 K2 K3 K4 K5 K7 K9 K11 K12 K13 P4 P5 P6 G11 I5",
  legal: "H6 K6 K8 K10 U9 V5",
  website: "J2 N1 N2 N3 N4 N5 N6 N7 O5 P6 S1 S2 V5 V7 Z4",
  growth: "S1 S2 S3 S4 S5 S6 R3 R5",
  analytics: "I2 I5 N6 V1 V4 V5 V6 V7",
  ads: "W1 W2 W3 W4 W5 W6",
};
// Steps that wait on something only the owner can do: money, accounts, devices, people, or a go.
const OWNER = new Set("I1 I5 A2 D1 D3 D4 E1 E3 E4 Q1 Q6 Q10 H5 M5 J5 J6 K2 K3 K4 K5 K6 K7 K8 K9 K10 K11 K12 K13 N1 N2 N3 N4 N5 N6 N7 P1 P4 R3 S2 S3 S4 S5 U2 U11 V5 W1 W6 Y3 Y5".split(" "));

const STATUS_LABELS = {
  done: ["1d7446", "The step's done-when holds"],
  partial: ["e3b65d", "Some of the done-when holds; the issue says what is left"],
  blocked: ["b60205", "Can't move until something outside the work changes"],
  held: ["8b9da0", "Agreed, but not started until the owner says go"],
  todo: ["c5cfce", "Not started"],
};
const labels = new Map();
// GitHub refuses a comma in a label's name.
const phaseLabel = (p) => `phase ${p.id}: ${p.name}`.replace(/,/g, "");
for (const p of phases.values()) labels.set(phaseLabel(p), ["0b7480", `${p.weeks} weeks; starts after ${p.after}`.slice(0, 100)]);
for (const [k, [color, description]] of Object.entries(STATUS_LABELS)) labels.set(`status: ${k}`, [color, description]);
for (const a of Object.keys(AREAS)) labels.set(`area: ${a}`, ["c9e4e7", ""]);
labels.set("needs: owner", ["f9d0c4", "Waits on money, an account, a device, people or a go from the owner"]);
labels.set("launch", ["1d7446", "Needed to sell on the web; in the launch sequence's order"]);
for (const [label, description] of new Map([...batchOf.values()].map(([l, d]) => [l, d]))) labels.set(label, ["5319e7", description]);

// Issue titles, short enough to scan in a list; a step not named here gets its opening phrase.
const TITLES = {
  O6: "Auto integrate: a pull request that puts MorphScreen into an app",
  W2: "Sponsored cards in the format and every SDK",
  W6: "A four-week ads pilot with three apps and three advertisers",
  Y5: "A standby box to fail over to",
  Z1: "MorphScreenUI tokens: black, eight pastels, type and curves",
  Z2: "The MorphScreenUI theme over hosanna-ui, with glass on floating controls",
  Z3: "The dashboard and admin in MorphScreenUI, every state designed",
  Z4: "The status page in MorphScreenUI",
  Z5: "The first three explainers, recorded from the real chat",
  Z6: "The SDK's answers in MorphScreenUI, dark and light",
  A1: "Stop stray `</Card>` closes",
  A2: "Rerun DeepSeek's blank answers with reasoning off",
  A3: "Full generative-ui-bench run on DeepSeek V4 Flash and Nemotron",
  A4: "Small-model baseline (Gemma 4 26B or the closest)",
  A5: "Action protocol v1",
  A6: "Streaming op protocol v1",
  A7: "Spec v1.0-rc: freeze core and device names and semantics",
  B1: "Streaming tokenizer and parser",
  B2: "Catalog loading from pack JSON, customer packs at runtime",
  B3: "Validator with per-line diagnostics for repair",
  B4: "HTML renderer in Rust",
  B5: "Bindings: C ABI for Swift and Kotlin, WASM for web and server",
  B6: "Conformance suite: any split gives the same tree",
  B7: "24 hours of fuzzing with no crash, hang or panic",
  C1: "DOM renderer applying ops from the WASM core or the API",
  C2: "React SDK: `<Answer>`, custom components, CSS token theming",
  C3: "Device features on the web: maps, camera, barcodes, location",
  C4: "Browser benchmarks against OpenUI's React renderer",
  C5: "Answers drop into any app: scoped styles, --ms-* variables, a CSS layer",
  C6: "Embedding test: Tailwind and shadcn/ui, Bootstrap, MUI",
  D1: "Swift package with the core as an XCFramework",
  D2: "All core components in SwiftUI",
  D3: "iOS device pack: MapKit, scanner, camera, location, files",
  D4: "iOS in-app benchmark: main-thread time and memory",
  E1: "Kotlin library with the core over JNI",
  E2: "All core components in Compose",
  E3: "Android device pack: CameraX, ML Kit, map, location, files",
  E4: "Android frame timing and memory benchmark",
  F1: "data pack: KeyValue, Timeline, Gauge, Heatmap, Funnel, Sparkline, Tree",
  F2: "commerce pack: Product, Plan, Cart, Rating, Compare, Price",
  F3: "scheduling pack: Calendar, Event, TimeSlots, Agenda, Countdown",
  F4: "media pack: Video, Audio, Embed, Carousel",
  F5: "docs pack: Code, Diff, Math, FileTree, Citation",
  F6: "inputs pack: RatingInput, Combobox, Time, ToggleGroup, Stepper, Signature",
  F7: "device v2 pack: Contacts, AddToCalendar, Share, VoiceNote, QR",
  F8: "Custom components from TypeScript, Swift and Kotlin",
  Q1: "Quality audit against OpenUI and ChatGPT on every platform",
  Q2: "Layout checker on every rendered answer",
  Q3: "Layout rules in the core for every platform",
  Q4: "One design token source for CSS, SwiftUI and Compose",
  Q5: "Interactive charts on all three platforms",
  Q6: "Real licensed images, icons and map tiles",
  Q7: "Interactive components: Quiz, Flashcards, Poll, Checklist, What-if",
  Q8: "Motion and streaming polish",
  Q9: "AG-UI in the SDKs",
  Q10: "Blind preference test against OpenUI and ChatGPT",
  Q11: "Visual redesign on the web with SVG morphs",
  Q12: "Fixes from answers filmed for the reels",
  Q13: "Answers to use, not just read",
  G1: "API endpoints: OpenAI-compatible chat completions and AG-UI streaming, on the customer's OpenRouter key",
  G2: "API server in Rust (axum) on the core",
  G3: "Model layer through OpenRouter: fallbacks, retries, zero retention",
  G4: "Repair loop driven by diagnostics",
  G5: "Accounts, API keys, rate limits, quotas and metering by calls",
  G6: "Postgres for accounts and metering, no content stored",
  G7: "API security: limits, abuse controls, audit, pen test",
  G8: "Ops: monitoring, alerts, backups, status page, load test",
  G9: "Benchmark against Thesys's API with the same model",
  H1: "Docs site, web first",
  H2: "Playground on the web (native demo apps after launch)",
  H3: "Dashboard: keys, usage, billing, components, diagnostics",
  H4: "Publish @morphscreen/web to npm (Swift and Maven after launch)",
  H5: "Demo apps on the web, TestFlight and Play",
  H6: "Choose the open-source license",
  H7: "Server packages for Node and Python",
  H8: "Ship the CLI: npx, Homebrew and release binaries",
  H9: "README, SECURITY.md and support policy",
  H10: "Docs for AI coding tools (llms.txt)",
  H11: "Migration guides and a public examples repo",
  I1: "Demos (Calendly, 9 PM to 12 AM IST), notes (Fathom) and design partners",
  I2: "Measure in production, diagnostics only",
  I3: "Fix every P0 and P1 the first customers find",
  I4: "Support channels for customers",
  I5: "What converts: a weekly review from Fathom's notes and the funnel",
  J1: "Release gates for the web",
  J2: "Public benchmark page",
  J3: "Pricing live with Dodo; a real payment and refund",
  J4: "API v1 and web SDK 1.0 as a public beta",
  J5: "Launch posts with demo videos",
  J6: "Open the repository",
  K1: "Name, domain, npm and GitHub orgs",
  K2: "Company, PAN, GST and a bank account (Dodo's verification)",
  K3: "Dodo Payments account, verification and payouts",
  K4: "Model provider agreement (bundled tokens, after launch)",
  K5: "Pricing per call",
  K6: "Terms, privacy, refunds and cancellation, DPA (the payment provider's review needs them)",
  K7: "Calendly and Fathom now; developer accounts and budget later",
  K8: "Trademark filing",
  K9: "Email on the domain",
  K10: "Assign the IP to the company",
  K11: "Startup India (DPIIT) recognition",
  K12: "Startup credits",
  K13: "Deck and data room (only if raising)",
  N1: "Landing page with pricing and Book a demo",
  N2: "Live demo beside OpenUI",
  N3: "Sign-up straight to a first API key (no waitlist)",
  N4: "Deploy on morphscreen.com",
  N5: "SEO and comparison pages",
  N6: "Cookieless analytics",
  N7: "Blog and changelog",
  B8: "The validator flags tags it can't read",
  V1: "Tracking plan: the events and numbers we judge by",
  V2: "Admin access: tailnet only, a second factor, an audit log",
  V3: "Admin: sign-ups and accounts",
  V4: "Admin analytics: funnel, retention, revenue, product health",
  V5: "Microsoft Clarity on the website, after consent",
  V6: "Decision log: every change names the number it moves",
  V7: "Experiments on the website with a stopping rule",
  M1: "SwiftUI redesign with the Q11 tokens",
  M2: "SwiftUI morphs",
  M3: "Compose redesign with the Q11 tokens",
  M4: "Compose morphs",
  M5: "Check the redesign and morphs on real phones",
  L1: "MCP Apps",
  L2: "Framework adapters (Vercel AI SDK, LangGraph and more)",
  L3: "A grammar for constrained decoding",
  L4: "A2UI both ways",
  L5: "More frontends: web component, React Native, terminal, email",
  L6: "Chat apps: Slack, Teams and Discord",
  L7: "WebMCP tools for agents in the browser",
  L8: "Voice: a spoken track beside the UI",
  L9: "Checkout through ACP and AP2",
  L10: "OS assistants: AppFunctions and App Intents",
  G11: "Billing with Dodo Payments: plans by calls, checkout over the dashboard, webhooks",
  G10: "OpenAPI description of the API",
  H12: "Security and execution model page",
  L11: "OpenUI Lang in: switch renderers without changing the prompt",
  L12: "Your own design system: shadcn/ui, MUI, hosanna-ui",
  O1: "The MorphScreen skill for coding agents",
  O2: "`npx morphscreen init`",
  O3: "`npx morphscreen doctor`",
  O4: "Docs MCP server with answer checking and rendering",
  O5: "When to use MorphScreen, and when not",
  P1: "Agent trial without an account, inside a hard spend cap",
  P2: "Your own OpenRouter key (other providers after launch)",
  P3: "Repair on its own: `/v1/repair`, billed on success",
  P4: "Decide where open source ends",
  P5: "Trial, developer and production tiers",
  P6: "Cost page: cost per 1,000 working interfaces",
  R1: "Cross-SDK task suite against OpenUI, CopilotKit and the Vercel AI SDK",
  R2: "Agent implementation success rate per SDK",
  R3: "Monthly recommendation tracking across assistants",
  R4: "Act on what the benchmarks and tracking find",
  R5: "Be listed where agents and developers look",
  P7: "OpenRouter's format both ways: your key, or switch by base URL",
  P8: "The model included on paid plans",
  S1: "SEO: searches, a page per intent, rankings tracked",
  S2: "GEO: be the answer AI assistants give",
  S3: "Content: posts, tutorials and videos in your voice",
  S4: "Backlinks, earned only",
  S5: "Name in articles: press kit, newsletters, podcasts, talks",
  S6: "Monthly growth report",
  T1: "One theme format (W3C design tokens) across all SDKs",
  T2: "Pick a theme from a website",
  T3: "Pick a theme from the project (Tailwind, CSS, shadcn/ui, MUI, Figma)",
  T4: "Make a picked theme complete and accessible",
  T5: "`theme: \"inherit\"`: match the host page live",
  T6: "Review and export a picked theme",
  T7: "Does it look native: blind placement test on 20 sites",
  U1: "Edit an answer in place: patches that keep what the reader did",
  U2: "Multi-turn edit benchmark against regenerating and OpenUI",
  U3: "Health events from the SDKs (opt-in, no answer text)",
  U4: "Live repair of the failing node",
  U5: "Learn across answers: failure rates by component, model and prompt",
  U6: "Ask with UI: `<Choose>` alternatives for vague requests",
  U7: "Switch a data component's view on the device",
  U8: "Shape by touching: pin, remove, less detail, change type",
  U9: "A reader's preferences, learned and opt-in",
  U10: "A project's design rules: hard in the core, soft in the prompt",
  U11: "Designers teach the rules by editing answers",
  U12: "Conformance report on every answer and the smallest repair",
};

/** A short title: the one above, or the step's opening phrase. */
function title(s) {
  if (TITLES[s.id]) return `${s.id}: ${TITLES[s.id]}`;
  let t = s.what.split(/(?<=[a-z0-9)`]): |; |\. /)[0];
  if (t.length < 14) t = s.what.split(/; |\. /)[0];
  if (t.length > 90) t = t.slice(0, 90).replace(/[ ,(][^ ,(]*$/, "") + "...";
  return `${s.id}: ${t}`;
}

/** Roadmap text as GitHub markdown: tags, images and mentions shown as written. */
function md(text) {
  return text
    .split(/(`[^`]*`)/)
    .map((part, k) =>
      k % 2
        ? part
        : part
            .replace(/</g, "&lt;")
            .replace(/!\[/g, "!\\[")
            .replace(/(^|[^\w`/])@([a-z0-9][\w-]*(?:\/[\w-]+)?)/g, "$1`@$2`")
            .replace(/(^|[\s(])#(1295)\b/g, "$1thesysdev/openui#$2"),
    )
    .join("");
}

/** The milestone a step belongs to: its stage in the launch sequence, or built. */
function milestoneOf(s) {
  const m = stageOf.get(s.id) ?? (state(s.status) === "done" ? BUILT : null);
  if (!m) throw new Error(`${s.id} is in no stage of the launch sequence and isn't done`);
  return m;
}

function labelsOf(s) {
  const out = [phaseLabel(s.phase), `status: ${state(s.status)}`];
  for (const [a, list] of Object.entries(AREAS)) if (list.split(" ").includes(s.id)) out.push(`area: ${a}`);
  if (OWNER.has(s.id) && state(s.status) !== "done") out.push("needs: owner");
  if (stageOf.get(s.id) === LAUNCH) out.push("launch");
  if (batchOf.has(s.id) && state(s.status) !== "done") out.push(batchOf.get(s.id)[0]);
  return out;
}

function body(s, numbers) {
  const related = [...new Set([s.what, s.doneWhen, s.status].join(" ").match(/\b[A-Z]\d{1,2}\b/g) ?? [])]
    .filter((r) => r !== s.id && ids.has(r) && numbers.has(r))
    .map((r) => `${numbers.get(r)} (${r})`);
  const order = launchOrder.get(s.id);
  const plan = order
    ? /^\d+$/.test(order)
      ? `Launch order: ${order} of ${[...launchOrder.values()].filter((o) => /^\d+$/.test(o)).length} in the web launch (the pinned launch plan).`
      : `Launch: ${order}, alongside the launch sequence (the pinned launch plan).`
    : `Stage: ${milestoneOf(s)}.`;
  return [
    plan,
    "",
    `Phase ${s.phase.id}, ${md(s.phase.heading)}. ${s.phase.after === "now" ? "It runs from now" : `Starts after ${md(s.phase.after)}`}. The phase is done when: ${md(s.phase.gate)}.`,
    "",
    md(s.what),
    "",
    `Done when: ${md(s.doneWhen)}`,
    `${s.timeLabel === "When" ? "When" : "Estimate"}: ${md(s.time)}`,
    "",
    `Where it is: ${md(s.status)}`,
    ...(related.length ? ["", `Related: ${related.join(", ")}`] : []),
    "",
    `This is step ${s.id} of ROADMAP.md, which stays the source of truth; tools/roadmap-issues.mjs keeps this issue in step with it.`,
  ].join("\n");
}

// GitHub.
function gh(args, input) {
  const out = execFileSync("gh", ["api", ...args, ...(input ? ["--input", "-"] : [])], { input: input && JSON.stringify(input), encoding: "utf8", maxBuffer: 64 << 20 });
  return out.trim() ? JSON.parse(out) : null;
}
const pause = () => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 1000);
let writes = 0;
function write(what, args, input) {
  console.log((apply ? "" : "[dry] ") + what);
  if (!apply) return null;
  writes++;
  const r = gh(args, input);
  pause(); // stays under GitHub's limit on content created per minute
  return r;
}

const show = process.argv.indexOf("--show");
if (show > 0) {
  const s = steps.find((x) => x.id === process.argv[show + 1]);
  console.log(title(s) + "\n" + labelsOf(s).join(", ") + "\n\n" + body(s, new Map(steps.map((x, k) => [x.id, k + 1]))));
  process.exit(0);
}

const haveLabels = new Map(gh(["--paginate", `repos/${REPO}/labels?per_page=100`]).map((l) => [l.name, l]));
for (const [name, [color, description]] of labels) {
  const l = haveLabels.get(name);
  if (!l) write(`label + ${name}`, ["-X", "POST", `repos/${REPO}/labels`], { name, color, description });
  else if (l.color !== color || (l.description ?? "") !== description)
    write(`label ~ ${name}`, ["-X", "PATCH", `repos/${REPO}/labels/${encodeURIComponent(name)}`], { color, description });
}

const haveMilestones = new Map(gh(["--paginate", `repos/${REPO}/milestones?state=all&per_page=100`]).map((m) => [m.title, m]));
for (const [title, description] of stages) {
  const m = haveMilestones.get(title);
  if (!m) {
    const made = write(`milestone + ${title}`, ["-X", "POST", `repos/${REPO}/milestones`], { title, description });
    if (made) haveMilestones.set(title, made);
  } else if ((m.description ?? "") !== description) write(`milestone ~ ${title}`, ["-X", "PATCH", `repos/${REPO}/milestones/${m.number}`], { description });
}

const issues = gh(["--paginate", `repos/${REPO}/issues?state=all&per_page=100`]).filter((i) => !i.pull_request);
const byStep = new Map();
for (const i of issues) {
  const m = i.title.match(/^([A-Z]\d{1,2}): /);
  if (m && ids.has(m[1])) byStep.set(m[1], i);
}

// First every step gets its issue, so the second pass can link related steps by number.
for (const s of steps) {
  if (byStep.has(s.id) || PUBLIC[s.id]) continue;
  const made = write(`issue + ${title(s)}`, ["-X", "POST", `repos/${REPO}/issues`], { title: title(s), body: body(s, new Map()), labels: labelsOf(s) });
  if (made) byStep.set(s.id, made);
}
// How an issue body here refers to each step's issue: "#12" here, or the public one's address.
const numbers = new Map([...[...byStep].map(([id, i]) => [id, `#${i.number}`]), ...Object.entries(PUBLIC).map(([id, n]) => [id, `${PUBLIC_REPO}#${n}`])]);

for (const s of steps) {
  if (PUBLIC[s.id]) {
    if (state(s.status) !== "done") continue;
    const p = gh([`repos/${PUBLIC_REPO}/issues/${PUBLIC[s.id]}`]);
    if (p.state === "open") write(`issue ~ ${PUBLIC_REPO}#${p.number} ${s.id} (closed)`, ["-X", "PATCH", `repos/${PUBLIC_REPO}/issues/${p.number}`], { state: "closed", state_reason: "completed" });
    continue;
  }
  const i = byStep.get(s.id);
  if (!i) continue;
  const want = { title: title(s), body: body(s, numbers), labels: labelsOf(s), state: state(s.status) === "done" ? "closed" : "open", milestone: haveMilestones.get(milestoneOf(s))?.number ?? null };
  const have = { title: i.title, body: i.body ?? "", labels: (i.labels ?? []).map((l) => l.name), state: i.state, milestone: i.milestone?.number ?? null };
  const same = want.title === have.title && want.body === have.body && want.state === have.state && want.milestone === have.milestone && [...want.labels].sort().join() === [...have.labels].sort().join();
  if (same) continue;
  write(`issue ~ #${i.number} ${s.id} (${want.state})`, ["-X", "PATCH", `repos/${REPO}/issues/${i.number}`], { ...want, ...(want.state === "closed" ? { state_reason: "completed" } : {}) });
}

// The launch plan: one pinned issue listing the web launch's steps in order, ticked as they finish.
{
  const TITLE = "Launch plan: the web, in order";
  const line = (id) => {
    const st = steps.find((x) => x.id === id);
    const n = numbers.get(id);
    return `- [${state(st.status) === "done" ? "x" : " "}] ${launchOrder.get(id)}. ${n ?? id} ${title(st).replace(/^[A-Z]\d+: /, "")}`;
  };
  const ordered = [...launchOrder.keys()].filter((id) => /^\d+$/.test(launchOrder.get(id)));
  const yours = [...launchOrder.keys()].filter((id) => !/^\d+$/.test(launchOrder.get(id)));
  const planBody = [
    "Decided 2026-10-22: the web goes out first, ready to sell, as a public beta. Customers bring their own OpenRouter key and we charge per call; payments through Dodo Payments as the merchant of record (decided 2026-10-28; Razorpay before); demos booked with Calendly on morphscreen.com/book (9 PM to 12 AM IST) and noted with Fathom. Daily checks: #273.",
    "",
    "The launch, in order:",
    "",
    ...ordered.map(line),
    "",
    "What's left, in batches:",
    "",
    ...batches.map(([, name, ids]) => `- ${name}: ${ids.map((id) => (numbers.get(id) ?? id)).join(", ")}`),
    "",
    "Yours, alongside:",
    "",
    ...yours.map((id) => `- [${state(steps.find((x) => x.id === id).status) === "done" ? "x" : " "}] ${numbers.get(id) ?? id} ${title(steps.find((x) => x.id === id)).replace(/^[A-Z]\d+: /, "")} (${launchOrder.get(id).replace(/^yours, /, "")})`),
    "",
    "After the launch, in this order: " + stages.slice(2).map(([t]) => t).join(", ") + " (each a milestone).",
    "",
    "ROADMAP.md's launch sequence is the source of truth; tools/roadmap-issues.mjs keeps this issue in step with it.",
  ].join("\n");
  const have = issues.find((i) => i.title === TITLE);
  if (!have) {
    const made = write(`issue + ${TITLE}`, ["-X", "POST", `repos/${REPO}/issues`], { title: TITLE, body: planBody, labels: ["launch"] });
    if (made && apply) execFileSync("gh", ["issue", "pin", String(made.number), "-R", REPO]);
  } else if (have.body !== planBody) write(`issue ~ #${have.number} ${TITLE}`, ["-X", "PATCH", `repos/${REPO}/issues/${have.number}`], { body: planBody });
}

const by = (k) => steps.filter((s) => state(s.status) === k).length;
console.log(`${steps.length} steps: ${by("done")} done, ${by("partial")} partial, ${by("blocked")} blocked, ${by("held")} held, ${by("todo")} todo; ${apply ? writes + " writes" : "dry run"}`);
