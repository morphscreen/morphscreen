# msapi

The MorphScreen API: an app sends a conversation, a model writes the
answer, and the core reads it as it streams, so what reaches the app has
been checked on the way; an answer with errors is repaired by the same
model before it's sent. docs/api.md is the reference, written from
openapi.json.

```sh
cargo run -p morphscreen-api -- serve --addr 127.0.0.1:8780         # open, no accounts (tests and demos)
MORPHSCREEN_DATABASE_URL=postgres://... cargo run -p morphscreen-api -- serve   # accounts, keys, plans, metering
cargo run -p morphscreen-api -- admin account you@example.com build  # and project, key, plan, usage...
```

`src/main.rs` lists every setting. The ones a deployment needs:
`MORPHSCREEN_DATABASE_URL` (Postgres; migrations run at start),
`MORPHSCREEN_OPENROUTER_KEY` (our key, for the model included on the plans),
`MORPHSCREEN_MEDIA_KEY` (signs photo URLs), `MORPHSCREEN_COUNTRY_DB`
(DB-IP's country file, from tools/country-db.sh) and
`MORPHSCREEN_TRUST_PROXY=1` behind a proxy.

Where things are: `chat.rs`, `ui.rs` and `render.rs` are the three ways in;
`pipeline.rs` runs a model through the core; `photos.rs` fills an
answer's photo requests as it streams; `repair.rs` fixes broken lines; `included.rs` decides whose OpenRouter key a call runs on;
`accounts.rs`, `meter.rs` and `plans.rs` are keys, limits and usage;
`events.rs` and `country.rs` are what docs/tracking.md measures.

Nothing a reader or a model wrote is logged or kept, except a project's
opt-in debug logs (7 days). docs/security.md has what is kept.

```sh
cargo test -p morphscreen-api      # the database tests need MORPHSCREEN_DATABASE_URL
```
