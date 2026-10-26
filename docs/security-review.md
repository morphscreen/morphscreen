# Security review

Our own review before the launch (roadmap G7): the dependencies, every
input's limits, the secrets, and a test of the live services. A finding is
fixed, or written up here with why it can wait.

## 2026-10-26

Scope: msapi at api.morphscreen.com (chat completions, AG-UI, render,
sign-up, billing), the admin on the tailnet, status.morphscreen.com, the
web SDK's dependencies, the box's settings for them. The test was light:
no load against production, which shares the box with other sites.

### Fixed

| Finding | Fix |
|---|---|
| rustls-webpki 0.103.15 could accept distrusted intermediates (RUSTSEC-2026-0382) | 0.103.16 |
| webpki-roots 1.0.9 trusted distrusted emSign intermediates (RUSTSEC-2026-0381) | 1.0.11; cargo audit now finds nothing in 256 crates |
| A key of any shape cost a database lookup, so a flood of made-up keys loaded Postgres | Only a key shaped as we make them (`ms_live_` and 48 hex) is looked up |
| Opening a sign-in link had no limit per network | 60 a day per network (a /24 or a /48), as sign-ups have 10 |
| The admin's body limit was axum's default | 64 KB, stated |
| Two first subscriptions to a plan at once could each make a Razorpay plan and leave one unknown, so its payments couldn't set the plan (found by tests/billing.rs) | The plan kept first is everyone's; a webhook falls back to the plan the subscription was made for |
| The free plan's calls on our key had no ceiling but our balance | A month's budget ($3, and $5 more per paying account) and three free accounts a day per network (G7's own) |

### Written up

- **MapLibre GL before 6.16** has a critical XSS bypass in its HTML
  sanitizer. The web SDK gives MapLibre no HTML: markers are elements
  with text set as text, the credit is our own text, MapLibre's
  attribution control is off. So it isn't reachable through us. An app
  that hands the SDK its MapLibre should use 6.16 or later for its own
  sake (docs/media.md says so). Fixed in our own tools on 2026-10-26:
  the SDK's test tools are on MapLibre 6.16.0.
- **Puppeteer 24's chain** (extract-zip, basic-ftp, proxy-agent, zod: 9
  high) was only in the tools that drive our own test pages on this
  machine, and never shipped. Fixed on 2026-10-26: Puppeteer 25.13.0, and
  `npm audit` in the tools finds nothing. Every web suite passed before
  and after the move.

### Checked, nothing found

- TLS 1.2 and 1.3 only (1.0 and 1.1 refused), Let's Encrypt to
  2027-01-23, HSTS for a year with subdomains, plain HTTP sent on with a
  308, no Server header. A name the box doesn't serve gets no TLS at all.
- Every method a route doesn't take answers 405; no CORS headers, so no
  other site's page can call the API from a browser.
- Malformed JSON, JSON nested 5,000 deep and a body past 1 MiB are each
  turned down with a plain error (400, 400, 413) and nothing of the
  server's insides.
- No key, a malformed key, an SQL injection in the key and an OpenRouter
  key in its place each get 401; queries are parameterised throughout.
- Sign-up answers 503 until Turnstile and a mail sender are set; billing
  401 without a session; the webhook turns away a forged signature
  (tests/billing.rs) and is closed until Razorpay is set.
- The admin: no connection from the internet to the box's public address
  on its port, and no admin routes on api.morphscreen.com; from the
  tailnet, the page and an API that asks to sign in.
  tests/admin.rs: nothing from outside the tailnet, nothing without the
  role, codes not used twice, sessions ending.
- status.morphscreen.com: `..` and encoded `..` give 404, a NUL 400, the
  script and state 404, POST 405; no script on the page and a CSP that
  allows none.
- Secrets: none in the repository or its history (one key of zeros in a
  test); `/etc/morphscreen/api.env` root's only; msapi runs as a
  throwaway user on a read-only system with no new privileges, a system
  call filter and 512 MB.

### Not covered yet

- Rate limits under load on production (needs a quiet hour and your OK).
- The sign-up page itself (Turnstile's widget, FingerprintJS) with N1.
- GST invoices with K2.
