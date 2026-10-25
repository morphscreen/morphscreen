# Running it

The API (msapi) and the media service (msmedia) run on badal-core, a
Hostinger VPS (1 vCPU, 4 GB, CentOS 9, 200.141.2.137), behind the Caddy that
edges every site on the box. Roadmap G8.

## What runs where

| | |
|---|---|
| https://api.morphscreen.com | `morphscreen-api.service`: `/usr/local/bin/msapi serve --addr 10.89.0.1:8780 --origin https://api.morphscreen.com` |
| https://media.morphscreen.com | `morphscreen-media.service`: `/usr/local/bin/msmedia serve --addr 10.89.0.1:8790` (the photos for answers made before the API served them) |
| settings | `/etc/morphscreen/api.env` and `media.env` (root only): the database URL, the media key (the same in both, so either verifies the other's photo links), `MORPHSCREEN_TRUST_PROXY=1`. Not yet: `MORPHSCREEN_OPENROUTER_KEY`, our key for the included model (roadmap K14); until it's set, a call without the customer's own OpenRouter key is refused with an error saying so |
| database | `morphscreen` in the box's Postgres 17 container (127.0.0.1:5432), role `morphscreen`; migrations run when msapi starts |
| files | photos the API fetched in `/var/lib/morphscreen-api` (systemd's state directory) |
| Caddy | the `morphscreen-api` and `morphscreen-media` blocks in `/etc/badal/Caddyfile`; answers stream as server-sent events, so the API's block flushes at once |
| DNS | `api` and `media` A records at Hostinger |

Both units run as a dynamic user with systemd's hardening (no home, a
read-only system, no new privileges, IPv4 and IPv6 sockets only); the API
may use 512 MB and 256 tasks.

## A new version

```sh
cd rust && cargo zigbuild --release -p morphscreen-api --target x86_64-unknown-linux-musl
scp target.nosync/x86_64-unknown-linux-musl/release/msapi badal-core:/tmp/msapi
ssh badal-core 'sudo install -m 0755 /tmp/msapi /usr/local/bin/msapi && sudo systemctl restart morphscreen-api && curl -s http://10.89.0.1:8780/v1/health'
```

A restart drops the answers streaming at that moment; the SDKs show the
part that arrived. Accounts and keys are made with `msapi admin` on the box,
with the settings loaded: `sudo bash -c 'set -a; . /etc/morphscreen/api.env; msapi admin account you@example.com build'`.

## Backups

The box's nightly backup (`badal-backup.timer`, restic, kept 7 days, 4
weeks, 12 months) dumps the `morphscreen` database (`pg_dump -Fc`) and
keeps `/etc/morphscreen`.

A restore was tested on 2026-10-25: the night's kind of dump, restored into
a scratch database, held every row (10 accounts, 18,212 calls) and was
dropped after.

## Health

`badal-healthcheck.timer` checks the box every 15 minutes (disk, backup
age, failed units, memory, certificates) and sends what's wrong to the phone
through ntfy: a failed MorphScreen unit with the rest, and since 2026-10-25
api.morphscreen.com and media.morphscreen.com answering their health routes
through Caddy, and their certificates. On that day the box's ntfy was gone
(no unit, nothing at its address), so the check finds problems but has
nowhere to send them.

## Load

Measured 2026-10-25 from a laptop over the internet (bench/load: k6 and a
sampler on the box). Readers each stream one answer after another from a
recorded model at its recorded pace (DeepSeek V4 Flash's benchmark answers,
8.7 s at the median), with accounts and metering on, so everything but the
model runs as in production: TLS at Caddy, the core reading every answer,
a call written to Postgres. Scale keys, two minutes a level.

| Streams at once | Answers a minute | Failed | First byte, p50 / p95 | Time over recorded, p95 / p99 | Box CPU, mean / max | msapi CPU |
|---|---|---|---|---|---|---|
| 200 | 1,247 | 0 | 36 ms | 1.08 | 43% | 10% |
| 300 | 1,868 | 0 | 40 ms | 1.08 | 56% | 14% |
| 400 | 2,460 | 0 | 41 / 855 ms | 1.10 / 1.19 | 66% | 17% |
| 500 | 3,043 | 0 | 96 / 1,218 ms | 1.14 / 1.27 | 79% | 21% |
| 600 | 3,291 | 0 | 254 / 1,634 ms | 1.50 / 2.30 | 82 / 95% | 21% |
| 700 | 3,402 | 21 of 6,805 | 302 / 1,989 ms | 2.02 / 4.51 | 83 / 93% | 22% |

Up to 500 answers at once they arrive within 14% of their recorded time at
the 95th percentile; from 600 the box's one CPU is full and they lag; it
tops out near 3,400 answers a minute. msapi is about a fifth of the CPU, its
memory under 60 MB; Caddy's TLS is about as much, Postgres a little, the
rest the kernel and the box's other sites.

The same day, before two changes, the box topped out near 2,000 answers a
minute (400 at once: the 95th percentile twice its recorded time; 500: 19
of 4,050 timed out). The changes, at 300 at once: the model's text
gathered into one piece per 50 ms after the first (source.rs: a few tokens
a piece became a few pieces a batch, so far fewer events for msapi, Caddy
and the kernel), and mimalloc in place of musl's allocator in the static
build. msapi went from 7.6 to 4.5 ms of CPU an answer, the whole box from
25.6 to 17.9 ms, the first byte from 107 to 40 ms at the median.

In customers (an estimate from these numbers, not a measurement): a Build
customer using all 25,000 calls in working hours (22 days, 10 hours) makes
about 1.9 calls a minute, a quarter of a stream at once on average and about
one at its peak hour; so 500 streams is about 500 Build customers all at
their peak together, many more in practice. A Scale customer (500,000 calls)
is about twenty Build ones; a free one (100 a day) a fraction of one.
