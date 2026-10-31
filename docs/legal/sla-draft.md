# Service level agreement (draft)

Draft of 2026-10-31, for review. Not legal advice. Today's terms (section
9) promise no uptime during the beta; adopting this means changing that
section to point here. Decisions marked DECIDE are yours.

Before promising anything here, two things should be true, or the promise
can't be measured or kept:

- Health checks from outside the server, with alerts that reach you
  (roadmap Y1). Today the status page checks from the box itself, and
  alerts go nowhere.
- Deploys that don't cut off answers (Y4), since today a deploy restarts
  the API.

---

## 1. What it covers

The API at api.morphscreen.com (chat completions, `/v1/ui`, `/v1/render`
and `/v1/prompt`) for accounts on a paid plan. DECIDE: Build and Scale, or
Scale only. The free plan, the dashboard and the website have no service
level.

## 2. The promise

The API is available at least 99.5% of each calendar month (about 3 hours
and 40 minutes of downtime a month at most). DECIDE: 99.5% for both plans,
or 99.0% on Build and 99.5% on Scale.

A minute counts as down when our checks from outside the server get no
successful answer from `/v1/health` and a test call, from two places, for
the whole minute. The status page at status.morphscreen.com shows the
same checks.

## 3. What doesn't count

- A model, a model provider or OpenRouter failing or being slow: the API
  reports it as the error it is, and it isn't downtime of ours.
- Problems with your own OpenRouter key: no credit, a limit, a revoked
  key.
- Maintenance announced at least 48 hours ahead by mail and on the status
  page, at most 4 hours a month, in 01:00 to 05:00 UTC.
- Calls beyond your plan's limits, and accounts suspended under the terms.
- Features marked beta in the docs.
- Events outside our reasonable control (an outage at Hostinger or in the
  network beyond our server, a natural disaster).

## 4. Credits

If a month falls short, you get a credit on a future invoice, as a share
of that month's fee for the plan:

| Availability that month | Credit |
|---|---|
| below 99.5% | 10% |
| below 99.0% | 25% |
| below 95.0% | 50% |

DECIDE these steps. Ask for a credit at support@morphscreen.com within 30
days of the month's end, naming the times you saw the API down. Credits
are the only remedy for missing this promise, are capped at 50% of the
month's fee, and aren't paid in cash.

## 5. Support

On a paid plan, a first reply to mail at support@morphscreen.com within
one business day (Monday to Friday, India time). A problem that stops
every call gets a reply as soon as we see it, at any hour. DECIDE: whether
"any hour" holds while there's one person on call.
