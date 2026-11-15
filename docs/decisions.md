# Decision log

Every change to the site, onboarding, docs, pricing, the prompt or the
product goes in here before it ships, with the number it should move. A
change is judged by that number, not by how it feels (roadmap V6).

## An entry

Each entry has these lines, in this order:

- **Change**: what changed, the day it shipped, and the roadmap step or
  issue it came from.
- **Moves**: the number it should move, and which way. Name it as it's
  measured: a number in docs/tracking.md ("the funnel: a call within 7
  days"), a benchmark column, a Clarity view, Fathom's notes.
- **Before**: that number before the change, with its sample. "None" for
  something new, which is most of the launch.
- **Counts at**: the sample a result needs before it counts (the
  defaults are below). Under it, the entry is a guess still being
  measured, and says so.
- **Read on**: the day to look again.
- **Result**: what happened. The number after, its sample, and what was
  done: kept, changed (a new entry) or undone. Empty until it's read.

The weekly review (roadmap I5) reads every entry whose day has come, from
the admin (V4), Clarity (V5) and Fathom's notes on the calls (I1), and
fills in its result or moves its day on. A change the review makes is a
new entry here.

### When a result counts

A rate means little on a handful of people. Unless an entry sets its own,
a result counts once it has at least:

| A rate over | At least |
|---|---|
| Visits (the site, a page, a version of one) | 500 visits |
| Sign-ups (verified, a key, a first call, paid) | 50 sign-ups |
| Paid accounts (upgrades, yearly, cancellations) | 20 paid accounts |
| Calls (validity, how calls end, time to the first component) | 1,000 calls |
| Benchmark answers | the whole run it names, with its cost |

At these sizes a result can tell a change that doubles a rate from noise,
not a small lift. Two versions shown side by side (V7) need the sample for
each version.

## The launch

The choices the launch makes, set up before it and read in its first
week. None has a number before: the launch is the before for everything
after it.

### The headline

- **Change**: the landing page's headline, at the launch (N1). The words
  go in here when N1 writes them.
- **Moves**: visits to sign-ups, up (the funnel, with N6's visits).
- **Before**: none.
- **Counts at**: 500 visits.
- **Read on**: a week after the launch.
- **Result**:

### The free tier

- **Change**: 3,000 calls a month, 100 a day, of which 100 a month run
  with the model included, so an app can try MorphScreen without an
  OpenRouter account (K5 and P8, decided 2026-10-23 and 24). Those calls
  share a month's budget on our key, $3 while no one pays and $5 more for
  each paying account, and at most three free accounts a day use our key
  from one network (G7, decided 2026-10-26).
- **Moves**: sign-ups that make a call within 7 days, up (the funnel), and
  free accounts that go on to pay within 30 days (the funnel: paid).
- **Before**: none.
- **Counts at**: 50 sign-ups for the first call; 50 sign-ups 30 days old
  for paying.
- **Read on**: a week after the launch for the first call; 30 days after
  for paying.
- **Result**:

### The model included

- **Change**: paid plans run the model on our OpenRouter key, with no key
  of the customer's own needed (P8, decided 2026-10-24): DeepSeek V4.1
  Flash on Baidu, then V4 Flash when that can't serve a call (since
  2026-10-26; V4 Flash alone before).
- **Moves**: first calls on our key (calls.ours: a high share says the
  included model is what gets people started), and what each account
  costs us against what it pays, at a margin of 50% or more (the margin
  per account).
- **Before**: none.
- **Counts at**: 50 accounts with a call for the share; 20 paid accounts
  for the margin.
- **Read on**: a week after the launch, then at the first month's end.
- **Result**:

### The prices

- **Change**: Build at $49 a month ($470 a year) for 25,000 calls, Scale
  at $499 ($4,790 a year) for 500,000; extra calls at $0.002 and $0.001,
  up to twice the month (K5, decided 2026-10-23 and 24). For Indian
  billing addresses, Build at ₹3,999 a month (₹38,390 a year) and Scale
  at ₹39,999 (₹3,83,990 a year), extra calls at ₹0.20 and ₹0.10, plus 18%
  GST (decided 2026-10-26).
- **Moves**: free accounts that pay (the funnel: paid), the share that
  pay yearly, and accounts that reach their month (quota warnings at
  100%), which says whether Build's 25,000 is the right size.
- **Before**: none.
- **Counts at**: 20 paid accounts.
- **Read on**: the first month's end.
- **Result**:

### The onboarding mail

- **Change**: the mail after sign-up, with the first key and the first
  call to make (N3). The words go in here when N3 writes them.
- **Moves**: verified sign-ups that make a key and then a call within 7
  days, up (the funnel).
- **Before**: none.
- **Counts at**: 50 sign-ups.
- **Read on**: a week after the launch.
- **Result**:

### Every pack by default

- **Change**: the API and every SDK load every pack unless an app names
  its own (Q13, decided 2026-10-24), so the components a reader can use
  reach every answer.
- **Moves**: validity in real use (answers: validity), which every pack
  costs on the benchmark, and time to the first component, which a longer
  prompt costs; both should hold where the benchmark had them.
- **Before**: the 46-brief benchmark, 91.3% valid with the core alone and
  87.0% with every pack (2026-10-24); no real use yet.
- **Counts at**: 1,000 calls.
- **Read on**: a week after the launch.
- **Result**:

### Sign-in buttons say what's missing

- **Change**: on app.morphscreen.com/signin, Continue with GitHub and
  Email me a link stay pressable. A press before the terms box is ticked
  marks the box and says to tick it; one before the person check has
  passed says it's still running (2c68cab, 2026-11-06). The consent box
  and Turnstile stay as decided for N3.
- **Moves**: sign-in attempts per sign-in page load (POST /v1/signup and
  /v1/signin/github over GET /v1/signup/status in msapi's log), up; then
  accounts made.
- **Before**: 2026-11-03 to 2026-11-06: about 11 loads by visitors (18
  counted, 7 of them our own checks), 2 attempts (one link asked for and
  never opened, one GitHub sign-in to an account that existed), 0 new
  accounts since the launch.
- **Counts at**: 50 sign-in page loads.
- **Read on**: 2026-11-20.
- **Result**: pending.

### Pages for what developers search

- **Change**: docs pages for search and AI assistants (S1, S2), live
  2026-11-06 (596e56a, 670937a, 5b6725e): Generative UI in React,
  Rendering LLM output as UI, Generative UI SDKs compared (now with
  CopilotKit, the Vercel AI SDK, A2UI, MCP Apps, Tambo and Thesys C1),
  MorphScreen vs CopilotKit, Questions and answers with FAQPage data,
  Express, Hono and LangChain.js. Three template repos linked from them:
  morphscreen/starter-react, starter-nextjs and example-openrouter (H11).
- **Moves**: visitors from search on /docs pages, up; then Search
  Console's impressions and clicks on generative UI queries.
- **Before**: 2026-10-28 to 2026-11-05: 57 visitors from Google on /docs
  pages and 152 from Google in all (the visits table counts a visitor
  once per page and day); 69 on /docs pages from every source.
- **Counts at**: 500 visits.
- **Read on**: 2026-12-04, four weeks for the pages to be crawled and
  ranked.
- **Result**: pending.

### Try it without signing up

- **Change**: morphscreen.com/try (2026-11-15): anyone types a prompt and
  sees the answer drawn as it streams, no account. DeepSeek V4.1 Flash on
  our key, $0.50 a UTC day for every visitor together ("Today's free
  quota is full" past it), 5 prompts a day each (playground.rs). "Try it"
  in the header, and "Try it, no sign-up" as the home page's first button
  in place of Book a demo.
- **Moves**: visitors who see an answer drawn, up from none; then visits
  to sign-ups, up.
- **Before**: 2026-11-01 to 2026-11-14: about 300 visitors (2 to 8 a day
  by the end), 0 sign-ups from outside since the launch, 73 of 77
  visitors since 2026-11-06 leaving from the home page.
- **Counts at**: 500 visits, or 100 prompts on /try; playground_days
  holds the prompts and spend by day.
- **Read on**: 2026-12-15, a month of visits.
- **Result**: pending.

## Before the launch

Changes already measured, kept here so the log starts with its own
examples.

### Answers to use, not just read

- **Change**: the prompt's first rule asks for a component wherever one
  shows a thing better than words; a Product card with buttons; every
  pack by default (Q13, 2026-10-24).
- **Moves**: everyday answers with something the reader can use, up,
  without validity falling (bench/briefs/everyday.ts, 14 questions with
  every pack).
- **Before**: 55% of answers with something to use, 1.0 such components
  an answer, the fitting component 75%, plain paragraphs 28%, valid 83%.
- **Counts at**: the whole everyday run, and the 46-brief benchmark.
- **Read on**: 2026-10-24.
- **Result**: 100% with something to use, 6.7 components an answer, the
  fitting component 94%, plain paragraphs 20%, valid 88%; the 46-brief
  benchmark 87.0% with every pack, level with OpenUI. About $0.16. Kept.

### Fixes from the answers filmed for the reels

- **Change**: photos, maps with coordinates, no hotlinked pictures, and
  the prompt rules that ask for them (Q12, issues #238 to #248,
  2026-10-24).
- **Moves**: answers with a photo where one fits, maps with coordinates,
  fewer hotlinked pictures, validity holding (bench/media-use.ts).
- **Before**: photos 0%, maps 25%, coordinates 0%, 28 hotlinks, valid 78%.
- **Counts at**: the whole media run, and the 46-brief benchmark.
- **Read on**: 2026-10-24.
- **Result**: photos 73%, maps 91%, coordinates 100%, 2 hotlinks, valid
  81%; the 46-brief benchmark 89.1%. About $0.20. Kept.

### No photos of ours

- **Change**: we supply no photos (2026-10-26). The core prompt (v0.10)
  says to show a picture only from an address the conversation gave; the
  API adds the photo line only with the app's own photo key, lists the
  app's own pictures by id, and tells an app with neither (and no image
  hosts) to write no images. The app's pictures fill a component's
  `image="img:3"` too.
- **Moves**: made-up image addresses without a key, photo requests with
  one, the app's pictures on its product cards, validity holding
  (bench/api-run.ts through msapi, bench/media-use.ts).
- **Before**: v0.9 asked every answer for photos: 20 hotlinks in 56
  everyday answers. With v0.10 alone and no key, 10 made-up addresses in
  28. Product cards kept the app's pictures as ids.
- **Counts at**: the everyday questions x 2 with and without a key, three
  shop and hotel questions x 3, and the 46-brief benchmark.
- **Read on**: 2026-10-26.
- **Result**: no key, 0 made-up addresses and 0 find requests in 28,
  valid 27 of 28; a photo key, photos in 44% of answers that want them,
  0 hotlinks; every product card showed the app's picture; the 46-brief
  benchmark 90.2% against 91.3%, the prompt 79 tokens shorter. About
  $0.07. Kept.

### DeepSeek V4.1 Flash, measured

- **Change**: none yet; DeepSeek V4.1 Flash measured against V4 Flash for
  the included model (2026-10-26).
- **Moves**: validity, the components an answer uses, speed and cost per
  answer.
- **Before**: V4 Flash on our route (GMICloud first): the 46 briefs 90.2%
  (83/92) at $0.00026 an answer, median 9.0 s; everyday questions through
  the API valid 27 of 28, 6.9 components to use an answer, maps 6 of 8,
  $0.00040 an answer, median 13.8 s.
- **Counts at**: the 46 briefs x 1 on OpenRouter's default route and on
  Baidu, the everyday questions x 2 on Baidu, reasoning off.
- **Read on**: 2026-10-26.
- **Result**: the default route (out $1.00 a million) 93.5% (43/46) at
  $0.00106 an answer, four times V4, median 5.1 s. On Baidu ($0.054 in,
  $0.215 out) 97.8% (45/46) at $0.00030, median 7.6 s; everyday valid
  27 of 28, but 3.9 components to use an answer and maps 4 of 8, $0.00036
  an answer, median 9.7 s. About $0.07. Not switched: the price holds on
  one provider only, the validity gain is within what repair already
  fixes, and it uses fewer of the components that make an answer usable.

### V4.1 Flash first on our key

- **Change**: a call on our key runs DeepSeek V4.1 Flash on Baidu only,
  then DeepSeek V4 Flash on Baidu, GMICloud or Relace when that can't
  serve it before its first word (2026-10-26, your call after the
  measurement above).
- **Moves**: validity of answers on our key, the cost of an answer, how
  often a call needs its fallback.
- **Before**: V4 Flash alone, GMICloud first: 90.2% on the 46 briefs,
  $0.00040 an everyday answer.
- **Counts at**: calls on our key in production (calls.answered_by, the
  fell-back count in the log), against the measurement above.
- **Read on**: 2026-11-09, two weeks of calls.
- **Result**: pending.

### Buttons under each option, maps from their own entry

- **Change**: prompt v0.11 (f6ec7f010086): the Button rule asks for one
  under each option, place, day or plan, with an example, and Map's own
  entry asks for one whenever an answer suggests places to go, even
  unasked (2026-10-26).
- **Moves**: components to use an answer and maps where wanted on V4.1
  Flash, without validity falling on either model.
- **Before**: V4.1 Flash 3.9 components to use an answer, maps 4 of 8;
  V4 Flash 6.9 and 6 of 8; the 46 briefs V4 90.2%, V4.1 97.8%.
- **Counts at**: the everyday questions x 2 through msapi on both
  models, and the 46 briefs (V4 x 2, V4.1 x 1).
- **Read on**: 2026-10-26.
- **Result**: V4.1 5.2 components and maps 7 of 8, valid 27 of 28, the
  briefs 93.5%; V4 8.9 and 7 of 8, valid 26 of 28, the briefs 92.4%. A
  first try with the Map rule among the rules made Map turn up where it
  isn't loaded (the briefs' core alone): V4.1 fell to 63% with 17 made-up
  components, so the rule moved into Map's entry. About $0.06. Kept.
