# Running it

The API (msapi) runs on badal-core, a
Hostinger VPS (1 vCPU, 4 GB, CentOS 9, 200.141.2.137), behind the Caddy that
edges every site on the box. Roadmap G8.

## What runs where

| | |
|---|---|
| https://api.morphscreen.com | `morphscreen-api.service`: `/usr/local/bin/msapi serve --addr 10.89.0.1:8780 --origin https://api.morphscreen.com` |
| https://morphscreen.com | the website (roadmap N1): `site/dist.nosync` (`node site/build.mjs`, which reads the prices, the scoreboard and the packs from the repository) synced into `/srv/morphscreen-site` by `bash site/deploy.sh`, served by Caddy (ops/site/Caddyfile.block) with its brotli and gzip copies; `/v1/visit`, the cookieless visit counter (N6), goes to msapi; www.morphscreen.com redirects to it |
| https://app.morphscreen.com | the dashboard for customers (roadmap H3): `dashboard/dist` (`node dashboard/build.mjs`) in `/srv/morphscreen-app`, served by Caddy with `/v1/*` sent to msapi, so the sign-in cookie is this host's; `/privacy` sends readers on to the notice on morphscreen.com. Signing in is a magic link or GitHub |
| the admin | `msapi serve --admin-addr 100.73.64.48:8790`: http://100.73.64.48:8790 on the tailnet only (it turns away any other address besides). Its page is `admin/dist` (`node admin/build.mjs`) copied to `/usr/local/share/morphscreen-admin`. Signing in: an account with the admin role (`msapi admin role EMAIL on`), the link mailed to it (or printed on the box by `msapi admin link EMAIL`, for the first time or with mail down), then a TOTP code, set up with a QR code at the first sign-in (`msapi admin totp-reset EMAIL` for a lost phone). Sessions last 12 hours; every view and action is in `admin_audit` |
| https://status.morphscreen.com | `morphscreen-status.timer`, every minute: `/usr/local/sbin/ms-status` (ops/status) checks the API's health through Caddy, works out uptime, answer times and the share that failed, and writes the page to `/srv/morphscreen-status`, which Caddy serves as files; its checks and each day's numbers are kept in `/var/lib/morphscreen-status` (90 days of checks, every day's numbers for good) |
| settings | `/etc/morphscreen/api.env` (root only): the database URL, `MORPHSCREEN_TRUST_PROXY=1`, `MORPHSCREEN_MEDIA_CACHE`, `MORPHSCREEN_OPENROUTER_KEY` (our key for the included model, roadmap K14), for mail `MORPHSCREEN_MAIL_FROM` and `MORPHSCREEN_SMTP_URL` (the provider's SMTP account, `smtps://user:password@host:465`, the password URL-encoded), and for sign-up `MORPHSCREEN_TURNSTILE_SECRET` (Cloudflare Turnstile's secret key; sign-up stays closed without it and a mail sender), `MORPHSCREEN_APP_URL` (the dashboard, https://app.morphscreen.com: where magic links open and GitHub sends people back) and `MORPHSCREEN_DEMO_URL` (the onboarding mail's Book a demo link), for signing in with GitHub `MORPHSCREEN_GITHUB_CLIENT_ID` and `MORPHSCREEN_GITHUB_CLIENT_SECRET` (a GitHub OAuth app's: homepage https://morphscreen.com, callback https://app.morphscreen.com/v1/signin/github/callback), and for billing `MORPHSCREEN_DODO_API_KEY` (Dodo Payments' API key: a `dodo_test_` key runs against its test mode, where no money moves) and `MORPHSCREEN_DODO_WEBHOOK_SECRET` (the `whsec_` secret of Dodo's webhook at https://api.morphscreen.com/v1/billing/dodo, with the subscription.\*, payment.succeeded, refund.\* and dispute.\* events). Dodo sells as the merchant of record, so prices include their tax and there's no GST setting. Secrets go in with `pbpaste \| bash tools/server-env.sh NAME`, never through a chat or a terminal's output |
| database | `morphscreen` in the box's Postgres 17 container (127.0.0.1:5432), role `morphscreen`; migrations run when msapi starts |
| countries | DB-IP's free country file (IP to Country Lite, CC BY 4.0, credited on the admin's analytics) at `/var/lib/morphscreen-geo/dbip-country-lite.mmdb`, `MORPHSCREEN_COUNTRY_DB` in the settings; `morphscreen-country.timer` (ops/country) fetches the new one on the 3rd of each month with `tools/country-db.sh`, installed as `/usr/local/sbin/ms-country-db` |
| files | what photo searches found, by the app's key hash, in `/var/lib/morphscreen-api` (systemd's state directory) |
| Caddy | the `morphscreen-api` block in `/etc/badal/Caddyfile`, where answers stream as server-sent events, so it flushes at once; the `morphscreen-status` block (ops/status/Caddyfile.block), the `morphscreen-app` block (ops/app/Caddyfile.block) and the `morphscreen-site` block (ops/site/Caddyfile.block), their folders mounted read-only into the Caddy container |
| DNS | the bare domain's, `api`, `status` and `app` A records at Hostinger, `www` a CNAME to the bare domain; mail's MX, SPF, DKIM (Hostinger's three selectors) and DMARC (`p=none`, reports to support@) |

media.morphscreen.com, our photo proxy, was shut down on 2026-10-26: we
supply no photos now (docs/media.md).

The unit runs as a dynamic user with systemd's hardening (no home, a
read-only system, no new privileges, IPv4 and IPv6 sockets only); the API
may use 512 MB and 256 tasks.

## A new version

```sh
cd rust && cargo zigbuild --release -p morphscreen-api --target x86_64-unknown-linux-musl
scp target.nosync/x86_64-unknown-linux-musl/release/msapi badal-core:/tmp/msapi
ssh badal-core 'sudo cp -p /usr/local/bin/msapi /usr/local/bin/msapi.prev && sudo install -m 0755 /tmp/msapi /usr/local/bin/msapi && sudo systemctl restart morphscreen-api && curl -s http://10.89.0.1:8780/v1/health'
```

The binary it replaced stays as `msapi.prev`. To go back to it:

```sh
ssh badal-core 'sudo install -m 0755 /usr/local/bin/msapi.prev /usr/local/bin/msapi && sudo systemctl restart morphscreen-api && curl -s http://10.89.0.1:8780/v1/health'
```

The older binary starts on a database the newer one migrated, since it
applies only the migrations it knows and skips the rest; that holds while no
migration in between drops or renames something it reads.

The dashboard (MorphScreenUI's stylesheet and fonts first, from `node ui/build.mjs`; the dashboard's build copies them in):

```sh
node ui/build.mjs && node dashboard/build.mjs && (cd dashboard/dist && COPYFILE_DISABLE=1 tar --no-xattrs -czf /tmp/app.tgz .)
scp /tmp/app.tgz badal-core:/tmp/app.tgz
ssh badal-core 'sudo rm -rf /var/tmp/morphscreen-app.prev && sudo cp -a /srv/morphscreen-app /var/tmp/morphscreen-app.prev && sudo find /srv/morphscreen-app -mindepth 1 -delete && sudo tar xzf /tmp/app.tgz -C /srv/morphscreen-app --no-same-owner && sudo chcon -R --reference=/var/tmp/morphscreen-app.prev /srv/morphscreen-app'
```

New files there need the folder's SELinux label (the `chcon` above), or Caddy's container can't read them and every path gets the page instead. The folder is emptied in place, never swapped for a new one, since Caddy's container has it bind-mounted and would keep serving the old folder. The build it replaced stays in `/var/tmp/morphscreen-app.prev`; to go back to it:

```sh
ssh badal-core 'sudo find /srv/morphscreen-app -mindepth 1 -delete && sudo cp -a /var/tmp/morphscreen-app.prev/. /srv/morphscreen-app/'
```

The status page: the script, and MorphScreenUI's stylesheet and fonts beside the page it writes (its Caddy block allows its own styles and fonts):

```sh
node ui/build.mjs && (cd ui/dist && COPYFILE_DISABLE=1 tar --no-xattrs -czf /tmp/msui.tgz morphscreenui.css fonts)
scp ops/status/ms-status.py /tmp/msui.tgz badal-core:/tmp/
ssh badal-core 'sudo install -m 0755 /tmp/ms-status.py /usr/local/sbin/ms-status && sudo tar xzf /tmp/msui.tgz -C /srv/morphscreen-status --no-same-owner && sudo chcon -R --reference=/srv/morphscreen-status /srv/morphscreen-status && sudo systemctl start morphscreen-status'
```

The admin (msapi reads its files at each request, so no restart):

```sh
node ui/build.mjs && node admin/build.mjs && (cd admin/dist && COPYFILE_DISABLE=1 tar --no-xattrs -czf /tmp/admin.tgz .)
scp /tmp/admin.tgz badal-core:/tmp/admin.tgz
ssh badal-core 'sudo rm -rf /var/tmp/morphscreen-admin.prev && sudo cp -a /usr/local/share/morphscreen-admin /var/tmp/morphscreen-admin.prev && sudo rm -rf /usr/local/share/morphscreen-admin/* && sudo tar xzf /tmp/admin.tgz -C /usr/local/share/morphscreen-admin --no-same-owner'
```

The admin it replaced stays in `/var/tmp/morphscreen-admin.prev`, to copy back the same way.

A restart drops the answers streaming at that moment; the SDKs show the
part that arrived. Accounts and keys are made with `msapi admin` on the box,
with the settings loaded: `sudo bash -c 'set -a; . /etc/morphscreen/api.env; msapi admin account you@example.com build'`.

## Backups

The box's nightly backup (`badal-backup.timer`, restic, kept 7 days, 4
weeks, 12 months) dumps the `morphscreen` database (`pg_dump -Fc`) and
keeps `/etc/morphscreen` and the status page's history.

A restore was tested on 2026-10-25: the night's kind of dump, restored into
a scratch database, held every row (10 accounts, 18,212 calls) and was
dropped after.

## Health

`badal-healthcheck.timer` checks the box every 15 minutes (disk, backup
age, failed units, memory, certificates) and sends what's wrong to the phone
through ntfy: a failed MorphScreen unit with the rest, and since 2026-10-25
api.morphscreen.com answering its health route through Caddy, and its
certificate (status.morphscreen.com's too, since 2026-10-26). On that day
the box's ntfy was gone (no unit, nothing at its address), so the check
finds problems but has nowhere to send them; you chose to keep it that
way for now. The status page is where an outage shows.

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
