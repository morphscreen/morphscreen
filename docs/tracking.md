# Tracking plan

Every number we judge MorphScreen by, defined once: what it counts, where
it comes from and the query that computes it. The admin (V4) charts these
queries and shows each one's definition from here; the decision log (V6)
names them. `cargo test --test tracking` runs every query below against the
database and checks that the events listed here are the ones the server
writes (`rust/api/src/events.rs`).

## What's kept, and what never is

- Never kept: a prompt, an answer, an IP address, an API key. The exceptions
  are a project's own opt-in debug logs (its prompts and answers, deleted
  after 7 days) and a key's SHA-256, which is how a key is checked.
- A country, two letters, read from the address a sign-up came from with
  DB-IP's free country file (IP to Country Lite, CC BY 4.0). Its licence asks
  for credit wherever the results show, so the admin's country column and the
  privacy policy say "IP geolocation by [DB-IP](https://db-ip.com)".
  `tools/country-db.sh` fetches the month's file.
- Each fact is kept once. Where a table already records something, numbers
  read it from that table, and `events` holds only what no table keeps.

| Fact | Where it's kept |
|---|---|
| An account and when it was made | `accounts.created_at` |
| A project, and whether it keeps debug logs | `projects` |
| A key made, last used, revoked | `api_keys.created_at`, `last_used`, `revoked_at` |
| A request let in, and how it ended | `calls`, one line each |
| Calls and renders per account per day, and the calls on our key | `usage_daily` |
| A quota warning at 80% and 100% of a month | `quota_warnings` |
| Everything else below | `events` |

A **call** is a line in `calls` that counted (`counted`, an answer came
back, finished or cut off) on a model endpoint (`endpoint` isn't `render`).
That's what plans sell and what the numbers below count. Renders count
apart, against their fair-use limit. A request turned away before it was
let in (no key, a limit reached) leaves no line; the request log has it.

## Events

| Event | When | Written by | Props | Fires |
|---|---|---|---|---|
| `signed_up` | An account is made by signing up, not by hand | Sign-up (N3) | `ref`, `utm_source`, `utm_medium`, `utm_campaign`, `utm_term`, `utm_content`; the event's `country` | With N3 |
| `email_verified` | The account's magic link is opened for the first time | Sign-up (N3) | | With N3 |
| `plan_changed` | An account's plan or billing period changes; setting the one it has isn't a change | `msapi admin plan`, then billing (G11) | `from`, `to`, `was_yearly`, `yearly`, `by` | Now |
| `account_suspended` | An account is suspended | `msapi admin suspend`, then abuse controls (G7) | `by` | Now |
| `account_restored` | A suspended account is let back in | `msapi admin restore` | `by` | Now |
| `debug_logs_changed` | A project turns its debug logs on or off | `msapi admin debug`, then the dashboard (H3) | `on`, `by` | Now |
| `plan_started` | A paid plan's first payment goes through | Billing (G11) | `plan`, `yearly`, `amount`, `currency`, `subscription`, `payment` (Dodo's ids) | With G11 |
| `plan_renewed` | Each later payment goes through | Billing (G11) | as `plan_started` | With G11 |
| `payment_failed` | A renewal's payment fails: the subscription goes past due, or on hold once Dodo stops retrying | Billing (G11) | `plan`, `subscription`, `as` (`subscription.past_due` or `subscription.on_hold`) | With G11 |
| `plan_cancelled` | A paid plan is cancelled; it runs to the end of what was paid (said once, when it's asked for, or when Dodo ends it without our asking) | Billing (G11) | `plan`, `yearly`, `ends`, `subscription` | With G11 |
| `refunded` | Money goes back | Billing (G11) | `amount`, `currency`, `refund`, `payment` (Dodo's ids) | With G11 |
| `credit_low` | Our OpenRouter key's balance falls under its warning, said at most once a day | The server's hourly check (P8) | `left`, `alert` (dollars) | Now |
| `free_budget_reached` | The free plan's month on our key is spent, so its calls with the model included pause; said each time it's crossed | The server's check each minute (G7) | `spent`, `budget` (dollars), `paying` (the accounts that raised the budget) | Now |
| `subscription_duplicated` | Two subscriptions charge one account at once (two checkouts both paid); we're mailed, to refund and cancel one | Billing (G11) | `kept`, `other` (Dodo's subscription ids) | Now |

Each event is written in the same transaction as the change it records, so
it happens exactly once or not at all. `amount` is in the currency's
smallest unit (cents, paise), tax included, as Dodo gives it.

Where a sign-up came from travels in the sign-up link, never in the
visitor's browser: the landing page adds `ref` (the host of the site that
sent the visitor, when it's another site) and its own `utm_*` tags to its
sign-up links, and the sign-up form sends them on. No cookie and no storage,
so no consent is needed for it.

## A call's line

| Column | What it holds |
|---|---|
| `at`, `ms` | When the request was let in, and how long it took to the end |
| `endpoint` | `chat`, `ui` or `render` |
| `model` | The model the request asked for |
| `answered_by` | The model that answered, as OpenRouter said (a fallback, it may be); empty for recordings |
| `outcome` | `done`, `cut` (at the model's length limit), `failed` (the model failed), `gone` (the reader left), or the error that turned it down after it was let in |
| `counted` | Whether it counts against the plan: `done` and `cut` do |
| `valid`, `repaired` | The answer the reader got: valid by the core's checks, and whether a repair made it so (empty when no repair ran) |
| `prompt` | The system prompt's version: the first 12 hex digits of its SHA-256 |
| `model_valid` | The model's own answer, before any repair: valid or not |
| `model_errors` | Its errors, each with the component it's in: `[{"component": "Table", "class": "unknown-prop"}]` |
| `repair_rounds` | How many times the repair asked the model, when it ran |
| `first_ms` | Streamed calls only: from the request being let in to the first component the core could draw |
| `ours` | It ran on our OpenRouter key, the model included in the plan (P8), rather than the customer's own |
| `cost` | What the model cost in dollars, the answer and any repair together, as OpenRouter reported it (on the customer's key, theirs to pay; on ours, ours) |

The platform a call came from (web, iOS, Android) is only the web at the
launch; it becomes a column when the native SDKs (D, E) send their name.

## The numbers

Each query reads the last 30 or 90 days, in UTC. Groups under 20 answers
are left out where models or prompts are compared: too few to tell apart.

### The funnel

**Visits**, by week, where they came from and country: people on the
website, counted without cookies (rust/api/src/visits.rs), once a day each,
and the pages they saw, each once a day. The source is the UTM source, then
the referring site, then `direct`, as for sign-ups.

```sql
SELECT date_trunc('week', day) AS week, source, country,
       sum(visitors) AS visitors, sum(pages) AS pages
FROM visits
WHERE day >= current_date - 90
GROUP BY 1, 2, 3
ORDER BY 1, 4 DESC;
```

**Pages**, over the last 30 days: how many visitors each page was the first
they saw that day, and how many saw it at all.

```sql
SELECT path, sum(visitors) AS first_page_of, sum(pages) AS seen_by
FROM visits
WHERE day >= current_date - 30
GROUP BY 1
ORDER BY 3 DESC;
```

**Sign-ups**, by week, where they came from and country. The source is the
UTM source when there is one, then the referring site, then `direct`.

```sql
SELECT date_trunc('week', at) AS week,
       coalesce(props->>'utm_source', props->>'ref', 'direct') AS source,
       coalesce(country, '--') AS country,
       count(*) AS sign_ups
FROM events
WHERE name = 'signed_up' AND at >= now() - interval '90 days'
GROUP BY 1, 2, 3
ORDER BY 1, 4 DESC;
```

**The funnel**, per week of sign-up and source: signed up, verified their
email, made a key, made a call within 7 days of signing up, made one in
their second week (days 7 to 13), and paid (a `plan_started`, ever).

```sql
WITH s AS (
    SELECT account_id, at, coalesce(props->>'utm_source', props->>'ref', 'direct') AS source
    FROM events
    WHERE name = 'signed_up' AND at >= now() - interval '90 days'
)
SELECT date_trunc('week', s.at) AS week, s.source,
       count(*) AS signed_up,
       count(*) FILTER (WHERE EXISTS (SELECT 1 FROM events v WHERE v.name = 'email_verified' AND v.account_id = s.account_id)) AS verified,
       count(*) FILTER (WHERE EXISTS (SELECT 1 FROM api_keys k JOIN projects p ON p.id = k.project_id WHERE p.account_id = s.account_id)) AS made_a_key,
       count(*) FILTER (WHERE EXISTS (SELECT 1 FROM calls c WHERE c.account_id = s.account_id AND c.counted AND c.endpoint <> 'render' AND c.at < s.at + interval '7 days')) AS called_in_week_1,
       count(*) FILTER (WHERE EXISTS (SELECT 1 FROM calls c WHERE c.account_id = s.account_id AND c.counted AND c.endpoint <> 'render' AND c.at >= s.at + interval '7 days' AND c.at < s.at + interval '14 days')) AS called_in_week_2,
       count(*) FILTER (WHERE EXISTS (SELECT 1 FROM events p WHERE p.name = 'plan_started' AND p.account_id = s.account_id)) AS paid
FROM s
GROUP BY 1, 2
ORDER BY 1, 3 DESC;
```

**Who stays**: for each week's sign-ups, how many made a call in each week
after (week 0 is the week from signing up), up to week 8.

```sql
WITH s AS (
    SELECT account_id, at, date_trunc('week', at) AS cohort
    FROM events
    WHERE name = 'signed_up'
),
size AS (
    SELECT cohort, count(*) AS accounts FROM s GROUP BY cohort
),
a AS (
    SELECT DISTINCT s.cohort, c.account_id, floor(extract(epoch FROM c.at - s.at) / 604800)::int AS week
    FROM calls c JOIN s ON s.account_id = c.account_id
    WHERE c.counted AND c.endpoint <> 'render' AND c.at >= s.at
)
SELECT a.cohort, size.accounts, a.week, count(*) AS calling,
       round(100.0 * count(*) / size.accounts, 1) AS percent
FROM a JOIN size ON size.cohort = a.cohort
WHERE a.week <= 8
GROUP BY 1, 2, 3
ORDER BY 1, 3;
```

### Use

**Calls a day**, renders apart, and how many accounts called.

```sql
SELECT day, sum(calls) AS calls, sum(renders) AS renders,
       count(*) FILTER (WHERE calls > 0) AS accounts_calling
FROM usage_daily
WHERE day > (now() AT TIME ZONE 'utc')::date - 30
GROUP BY day
ORDER BY day;
```

**Active accounts**: accounts with a call in the last 7 days, and in the
last 28.

```sql
SELECT count(DISTINCT account_id) FILTER (WHERE day > (now() AT TIME ZONE 'utc')::date - 7) AS active_7_days,
       count(DISTINCT account_id) FILTER (WHERE day > (now() AT TIME ZONE 'utc')::date - 28) AS active_28_days
FROM usage_daily
WHERE calls > 0;
```

**The top accounts this month**, and how much of their plan's month each
has used. The limits are the plans' (`rust/api/src/plans.rs`); the test
checks they match.

```sql
WITH limits (plan, monthly) AS (VALUES ('free', 3000), ('build', 25000), ('scale', 500000)),
m AS (
    SELECT account_id, sum(calls) AS calls
    FROM usage_daily
    WHERE day >= date_trunc('month', now() AT TIME ZONE 'utc')::date
    GROUP BY account_id
)
SELECT a.email, a.plan, m.calls, l.monthly,
       round(100.0 * m.calls / l.monthly, 1) AS percent_used
FROM m JOIN accounts a ON a.id = m.account_id JOIN limits l ON l.plan = a.plan
ORDER BY m.calls DESC
LIMIT 50;
```

**Quota warnings**, by month: accounts that reached 80% and 100% of their
month.

```sql
SELECT month, percent, count(*) AS accounts, count(sent_at) AS mailed
FROM quota_warnings
GROUP BY 1, 2
ORDER BY 1, 2;
```

### Money

**Monthly recurring revenue**: each subscription paying now (active, or
past due while Dodo retries), its price a cycle as billing recorded it from
its product (a yearly one's over twelve), by currency, in the currency's
whole units. Prices include their tax, which Dodo works out by the
customer's country, so this is before Dodo takes tax and its fee out. No
price is written here, so a new price can't leave it behind; check it
against Dodo's dashboard.

```sql
SELECT s.currency, count(*) AS paying,
       round(sum(s.price / 100.0 / CASE WHEN s.yearly THEN 12 ELSE 1 END), 2) AS monthly_recurring
FROM subscriptions s
WHERE s.status IN ('active', 'past_due')
GROUP BY 1
ORDER BY 1;
```

**Payments**, by month: new paid plans, renewals, failed payments,
cancellations and refunds, with their amounts (in the currency's smallest
unit, cents or paise).

```sql
SELECT date_trunc('month', at) AS month, name, props->>'currency' AS currency,
       count(*) AS times, sum((props->>'amount')::numeric) AS amount
FROM events
WHERE name IN ('plan_started', 'plan_renewed', 'payment_failed', 'plan_cancelled', 'refunded')
  AND at >= now() - interval '90 days'
GROUP BY 1, 2, 3
ORDER BY 1, 2;
```

**Plan changes and suspensions**, by month.

```sql
SELECT date_trunc('month', at) AS month, name,
       props->>'from' AS from_plan, props->>'to' AS to_plan, count(*) AS times
FROM events
WHERE name IN ('plan_changed', 'account_suspended', 'account_restored')
GROUP BY 1, 2, 3, 4
ORDER BY 1, 2;
```

### Margin (P8)

**What each account cost us this month**: calls on our key, their model
cost, and what the plan brings in, a month's price (a yearly plan's over
twelve) plus extra calls past the month. The prices are the plans'
(`rust/api/src/plans.rs`).

```sql
WITH price (plan, month, yearly, extra, monthly) AS (VALUES ('free', 0, 0, 0, 3000), ('build', 49, 470, 0.002, 25000), ('scale', 499, 4790, 0.001, 500000)),
m AS (
    SELECT account_id, count(*) FILTER (WHERE counted) AS calls, count(*) FILTER (WHERE ours AND counted) AS ours, coalesce(sum(cost) FILTER (WHERE ours), 0) AS cost
    FROM calls
    WHERE endpoint <> 'render' AND at >= date_trunc('month', now() AT TIME ZONE 'utc')
    GROUP BY account_id
)
SELECT a.email, a.plan, m.calls, m.ours, round(m.cost::numeric, 4) AS model_cost,
       round((CASE WHEN a.yearly THEN p.yearly / 12.0 ELSE p.month END + greatest(m.calls - p.monthly, 0) * p.extra)::numeric, 2) AS brings_in
FROM m JOIN accounts a ON a.id = m.account_id JOIN price p ON p.plan = a.plan
ORDER BY model_cost DESC
LIMIT 50;
```

**Calls on our key**, a day: how many, what they cost, and the mean.

```sql
SELECT date_trunc('day', at) AS day, count(*) AS calls, round(sum(cost)::numeric, 4) AS cost,
       round((sum(cost) / nullif(count(*), 0))::numeric, 6) AS per_call
FROM calls
WHERE ours AND at >= now() - interval '30 days'
GROUP BY 1
ORDER BY 1;
```

### Answers (I2)

**Validity**, a day: of the answers that finished, the share the reader got
valid, and the share the model wrote valid on its own.

```sql
SELECT date_trunc('day', at) AS day, count(*) AS answers,
       round(100.0 * count(*) FILTER (WHERE valid) / count(*), 1) AS valid_percent,
       round(100.0 * count(*) FILTER (WHERE model_valid) / count(*), 1) AS model_valid_percent
FROM calls
WHERE outcome = 'done' AND endpoint <> 'render' AND at >= now() - interval '30 days'
GROUP BY 1
ORDER BY 1;
```

**How calls end**: done, cut off at the length limit, failed, left by the
reader, or turned down after being let in.

```sql
SELECT outcome, count(*) AS calls,
       round(100.0 * count(*) / sum(count(*)) OVER (), 1) AS percent
FROM calls
WHERE endpoint <> 'render' AND at >= now() - interval '30 days'
GROUP BY 1
ORDER BY 2 DESC;
```

**Repair**: of the finished answers the model wrote broken and a repair
tried, the share it made valid, and the rounds that took.

```sql
SELECT count(*) FILTER (WHERE NOT model_valid) AS broken,
       count(*) FILTER (WHERE NOT model_valid AND repaired IS NOT NULL) AS tried,
       count(*) FILTER (WHERE NOT model_valid AND repaired) AS repaired,
       round(100.0 * count(*) FILTER (WHERE NOT model_valid AND repaired)
             / nullif(count(*) FILTER (WHERE NOT model_valid AND repaired IS NOT NULL), 0), 1) AS repair_percent,
       round(avg(repair_rounds) FILTER (WHERE repaired), 2) AS rounds_when_repaired
FROM calls
WHERE outcome = 'done' AND endpoint <> 'render' AND at >= now() - interval '30 days';
```

**Errors by component**: the models' own errors, by the component they
were in and their class.

```sql
SELECT coalesce(e->>'component', '(outside a component)') AS component, e->>'class' AS class,
       count(*) AS errors, count(DISTINCT c.id) AS answers
FROM calls c, jsonb_array_elements(c.model_errors) e
WHERE c.at >= now() - interval '30 days'
GROUP BY 1, 2
ORDER BY 3 DESC
LIMIT 50;
```

**By model and prompt version**: validity before and after repair, and the
time to the first component.

```sql
SELECT coalesce(answered_by, model) AS model, prompt, count(*) AS answers,
       round(100.0 * count(*) FILTER (WHERE model_valid) / count(*), 1) AS model_valid_percent,
       round(100.0 * count(*) FILTER (WHERE valid) / count(*), 1) AS valid_percent,
       percentile_cont(0.5) WITHIN GROUP (ORDER BY first_ms) AS first_ms_p50
FROM calls
WHERE outcome = 'done' AND endpoint <> 'render' AND at >= now() - interval '30 days'
GROUP BY 1, 2
HAVING count(*) >= 20
ORDER BY 3 DESC;
```

**Time to the first component**, a day, at the median and the 95th
percentile, over streamed calls.

```sql
SELECT date_trunc('day', at) AS day, count(*) AS streamed,
       percentile_cont(0.5) WITHIN GROUP (ORDER BY first_ms) AS p50_ms,
       percentile_cont(0.95) WITHIN GROUP (ORDER BY first_ms) AS p95_ms
FROM calls
WHERE first_ms IS NOT NULL AND at >= now() - interval '30 days'
GROUP BY 1
ORDER BY 1;
```
