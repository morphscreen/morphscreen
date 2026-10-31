# Data processing agreement (draft)

Draft of 2026-10-31, for review before it's published at
morphscreen.com/dpa. Not legal advice; have a lawyer read it before it
goes live. Decisions marked DECIDE are yours.

---

This agreement is part of the terms of service between you, the customer,
and Nandishwar Singh, a sole proprietor trading as MorphScreen, at Ward
number 5, Hiranagar, Jammu and Kashmir 184142, India ("MorphScreen",
"we"). It applies when we process personal data for you through the API.
If it conflicts with the terms, this agreement wins on data protection.

## 1. Who does what

For the conversations your app sends to the API and the answers that come
back, you decide why and how the data is processed, and we process it for
you: you're the controller (the data fiduciary under India's Digital
Personal Data Protection Act, 2023) and we're your processor.

For your account itself (your email address, sign-in, billing, how you use
the dashboard) we're the controller, and the privacy notice covers it, not
this agreement.

## 2. What we process

- Purpose: to run the API for you: pass each call's conversation to the
  model that answers it, check and repair the answer, and return it for
  your app to draw.
- Data: whatever personal data your app or your users put in a
  conversation, and whatever the model writes back. We don't ask for any.
- People: your app's users, and anyone they mention.
- How long: only while a call runs. We don't keep prompts or answers,
  except a project's prompts and answers for 7 days while you have its
  debug logs turned on in the dashboard; they're deleted after that.
  We never train models on them.

Don't send the API special categories of data (health, biometrics,
children's data and the like) unless you've checked that this agreement
and the model you choose fit that use.

## 3. Our commitments

We will:

1. process the data only to run the service for you, as the terms and
   your use of the API set out, unless a law requires otherwise (and then
   we'll tell you first, where the law allows);
2. keep it confidential: only Nandishwar Singh, and anyone we bring in
   later under a duty of confidentiality, can reach it;
3. protect it with the measures in Annex 1;
4. use only the sub-processors in section 4;
5. help you answer requests from your users to see, correct or delete their
   data, as far as we hold any (usually none, since we don't keep prompts
   or answers);
6. tell you without undue delay, and where we can within 72 hours, after
   we become aware of a breach affecting your data, with what we know and
   what we're doing about it;
7. help you with impact assessments and with questions from regulators,
   as far as it concerns our processing;
8. delete your data when the account ends: debug logs go with the
   account, and backups age out within 12 months, as the privacy notice
   says;
9. give you the information you need to check that we keep to this
   agreement. DECIDE: we answer a reasonable security questionnaire once a
   year; on-site audits only if a regulator requires one, at your cost.

## 4. Sub-processors

You agree to the sub-processors listed at morphscreen.com/subprocessors.
For your data, the ones that matter are:

- OpenRouter, which passes each call to the model that answers it. On our
  model key we only use providers that don't keep or train on the data;
  with your own OpenRouter key, your OpenRouter settings and the model
  provider's terms apply, and that part is between you and OpenRouter.
- Hostinger, which rents us the server in India where the API runs and
  where debug logs are kept.

We'll update that page and mail you at least 14 days before adding or
replacing a sub-processor that would see your data (DECIDE: 14 or 30
days). If you object on reasonable data-protection grounds, tell us
before the change takes effect; if we can't meet the objection, you can
end the paid plan affected and we refund the unused part of it. We hold
each sub-processor to data-protection terms at least as protective as
these.

## 5. Transfers

The API runs in India, and OpenRouter and the model providers it reaches
may process a call in other countries, including the United States.
Where the GDPR or UK GDPR applies to your data, the European Commission's
standard contractual clauses (module 2, controller to processor) and the
UK addendum apply to transfers to us, filled in with the details of this
agreement. DECIDE with a lawyer: whether to incorporate the clauses this
way or offer a signed copy on request.

## 6. Liability and term

This agreement lasts as long as we process your data. Each party's
liability under it is subject to the limits in the terms. Nothing here
limits a liability the law doesn't let us limit.

## Annex 1: security measures

- Encryption in transit: TLS on every endpoint (rated A+ by SSL Labs);
  mail goes out only over TLS.
- No content kept by default: prompts and answers pass through memory and
  aren't stored or logged. A request's log line holds its id, route,
  status and timing; a call's adds the model, the answer's size, how it
  ended and the core's verdict, never the text. Debug logs are opt-in per
  project and kept 7 days.
- Keys: API keys are stored only as SHA-256 hashes; the model and payment
  keys are on the server only, readable by root.
- Access: one person administers the service. The admin is reachable only
  over a private network (Tailscale), with a second factor and an audit
  log of every action.
- Accounts are separated in the database: every query is scoped to the
  signed-in account, and the dashboard can only reach its own.
- Abuse limits: requests a minute and streams at once per key, limits per
  network on sign-ups, Cloudflare Turnstile on sign-up and sign-in.
- Backups: nightly, encrypted (restic), kept 7 days, then weekly for 4
  weeks and monthly for 12 months. DECIDE: an off-site copy (roadmap Y3)
  before customers rely on it; today the backups sit on the same server.
- Updates: dependencies audited (cargo audit), security fixes deployed as
  soon as they're tested.
- Reporting: security problems to support@morphscreen.com, acknowledged
  within 3 working days (morphscreen.com/security).
