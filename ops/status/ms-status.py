#!/usr/bin/env python3
"""MorphScreen's status page (roadmap G8), run every minute on the box.

It asks the API for its health through Caddy, as a customer would, and
records the answer in checks.log; works out the last day's and month's
answer times and failures from the calls table; once a day keeps
yesterday's numbers in days.log (kept over time, whatever happens to the
calls table later); and writes the page to /srv/morphscreen-status, which
Caddy serves at status.morphscreen.com. The page shows uptime, times and
the share of answers that failed, never how many calls there were.

    sudo /usr/local/sbin/ms-status
"""

import datetime as dt
import html
import json
import os
import subprocess
import time
import urllib.request

STATE = "/var/lib/morphscreen-status"
WEB = "/srv/morphscreen-status"
HEALTH = "https://api.morphscreen.com/v1/health"
KEEP = 90  # days of checks and bars

# Answers the API brought back (cut at the length limit counts) and ones the
# model failed; a reader leaving and a request turned down are neither.
NUMBERS = """
SELECT json_build_object(
  'answers', count(*) FILTER (WHERE outcome IN ('done', 'cut')),
  'failed', count(*) FILTER (WHERE outcome = 'failed'),
  'first_p50', percentile_cont(0.5) WITHIN GROUP (ORDER BY first_ms) FILTER (WHERE outcome = 'done'),
  'first_p95', percentile_cont(0.95) WITHIN GROUP (ORDER BY first_ms) FILTER (WHERE outcome = 'done'),
  'whole_p50', percentile_cont(0.5) WITHIN GROUP (ORDER BY ms) FILTER (WHERE outcome = 'done'),
  'whole_p95', percentile_cont(0.95) WITHIN GROUP (ORDER BY ms) FILTER (WHERE outcome = 'done'))
FROM calls WHERE endpoint <> 'render' AND at >= {start} AND at < {end}
"""


def check():
    """The health route's answer through Caddy: up or not, and how long it took."""
    t0 = time.monotonic()
    try:
        with urllib.request.urlopen(HEALTH, timeout=10) as r:
            up = r.status == 200 and r.read(16).strip() == b"ok"
    except Exception:
        up = False
    return up, round((time.monotonic() - t0) * 1000)


def numbers(start, end):
    sql = NUMBERS.format(start=start, end=end)
    out = subprocess.run(["podman", "exec", "postgres", "psql", "-U", "badal", "-d", "morphscreen", "-Atc", sql], capture_output=True, text=True, timeout=30)
    if out.returncode != 0:
        return None
    return json.loads(out.stdout.strip())


def read_checks(now):
    """The last KEEP days of checks: (epoch, up)."""
    path = os.path.join(STATE, "checks.log")
    if not os.path.exists(path):
        return []
    since = now - KEEP * 86400
    rows = []
    with open(path) as f:
        for line in f:
            p = line.split()
            if len(p) >= 2 and p[0].isdigit() and int(p[0]) >= since:
                rows.append((int(p[0]), p[1] == "1"))
    return rows


def trim(now):
    """Keeps KEEP days of checks: the log is cut once its oldest line is a day past that."""
    path = os.path.join(STATE, "checks.log")
    with open(path) as f:
        lines = f.readlines()
    since = now - KEEP * 86400
    if lines and int(lines[0].split()[0]) < since - 86400:
        write(path, "".join(l for l in lines if int(l.split()[0]) >= since))


def write(path, text):
    tmp = path + ".tmp"
    with open(tmp, "w") as f:
        f.write(text)
    os.replace(tmp, path)


def uptime(rows):
    return None if not rows else 100.0 * sum(up for _, up in rows) / len(rows)


def pct(v):
    if v is None:
        return "no checks yet"
    return "100%" if v == 100 else f"{v:.2f}%"


def secs(ms):
    return "none yet" if ms is None else f"{ms / 1000:.1f} s"


def main():
    os.makedirs(STATE, exist_ok=True)
    os.makedirs(WEB, exist_ok=True)
    now = int(time.time())
    up, ms = check()
    with open(os.path.join(STATE, "checks.log"), "a") as f:
        f.write(f"{now} {int(up)} {ms}\n")
    trim(now)
    rows = read_checks(now)

    today = dt.datetime.fromtimestamp(now, dt.timezone.utc).date()
    days_path = os.path.join(STATE, "days.log")
    days = {}
    if os.path.exists(days_path):
        with open(days_path) as f:
            for line in f:
                d = json.loads(line)
                days[d["day"]] = d
    yesterday = today - dt.timedelta(days=1)
    if str(yesterday) not in days and rows and rows[0][0] < now - 86400:
        start = int(dt.datetime.combine(yesterday, dt.time(), dt.timezone.utc).timestamp())
        n = numbers(f"to_timestamp({start})", f"to_timestamp({start + 86400})")
        if n is not None:
            day_rows = [r for r in rows if start <= r[0] < start + 86400]
            days[str(yesterday)] = {"day": str(yesterday), "uptime": uptime(day_rows), "checks": len(day_rows), **n}
            with open(days_path, "a") as f:
                f.write(json.dumps(days[str(yesterday)]) + "\n")

    def since(seconds):
        return [r for r in rows if r[0] >= now - seconds]

    first = rows[0][0] if rows else now
    windows = [("the last 24 hours", "now() - interval '24 hours'"), ("the last 30 days", "now() - interval '30 days'")]
    tables = [(name, numbers(start, "now()")) for name, start in windows]

    # One bar a day for KEEP days: that day's uptime from its checks.
    bars = []
    for k in range(KEEP - 1, -1, -1):
        d = today - dt.timedelta(days=k)
        start = int(dt.datetime.combine(d, dt.time(), dt.timezone.utc).timestamp())
        u = uptime([r for r in rows if start <= r[0] < start + 86400])
        tone = "none" if u is None else "good" if u >= 99.9 else "some" if u >= 99 else "bad"
        label = f"{d:%d %b}: " + ("no checks" if u is None else pct(u))
        bars.append(f'<span class="bar {tone}" title="{html.escape(label)}"></span>')

    def table(name, n):
        if not n or not n["answers"] and not n["failed"]:
            return f"<h2>Answers in {name}</h2><p class=\"quiet\">None yet.</p>"
        failed = 100.0 * n["failed"] / (n["answers"] + n["failed"])
        return (
            f"<h2>Answers in {name}</h2><table>"
            f"<tr><th></th><th>Half under</th><th>95% under</th></tr>"
            f"<tr><td>First words</td><td>{secs(n['first_p50'])}</td><td>{secs(n['first_p95'])}</td></tr>"
            f"<tr><td>Whole answer</td><td>{secs(n['whole_p50'])}</td><td>{secs(n['whole_p95'])}</td></tr>"
            f"</table><p>Failed: {failed:.2f}% of answers</p>"
        )

    checked = dt.datetime.fromtimestamp(now, dt.timezone.utc)
    started = dt.datetime.fromtimestamp(first, dt.timezone.utc)

    def window(name, seconds):
        # Until the checks go back that far, the figure is only since they began.
        return name if first <= now - seconds + 120 else f"Since {started:%d %b}"
    state = "up" if up else "down"
    headline = "The API is answering" if up else "The API isn't answering"
    page = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="refresh" content="60">
<title>MorphScreen status</title>
<meta name="description" content="Whether the MorphScreen API is answering, its uptime and how fast its answers come.">
<style>
:root {{ --bg: #ffffff; --ink: #0e1013; --ink2: #4a4f57; --line: #e3e5e8; --good: #1f7a4d; --good-tint: #e6f2ec; --some: #9a6a00; --bad: #b42318; --bad-tint: #fbeae8; --none: #d7dadf; color-scheme: light }}
@media (prefers-color-scheme: dark) {{ :root {{ --bg: #0e1013; --ink: #eceef2; --ink2: #a6abb3; --line: #2a2e34; --good: #3fb37f; --good-tint: #13281e; --some: #d9a530; --bad: #f0625a; --bad-tint: #2d1514; --none: #2f333a; color-scheme: dark }} }}
body {{ margin: 0; background: var(--bg); color: var(--ink); font: 15px/1.5 -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif }}
main {{ max-width: 680px; margin: 0 auto; padding: 40px max(16px, env(safe-area-inset-right, 0px)) 48px max(16px, env(safe-area-inset-left, 0px)) }}
h1 {{ font-size: 15px; font-weight: 600; margin: 0 0 24px }}
h2 {{ font-size: 15px; font-weight: 600; margin: 32px 0 8px }}
.now {{ display: flex; align-items: center; gap: 10px; padding: 14px 16px; border-radius: 4px; font-size: 18px; font-weight: 600 }}
.now.up {{ background: var(--good-tint) }} .now.down {{ background: var(--bad-tint) }}
.dot {{ width: 10px; height: 10px; border-radius: 50%; flex: none }}
.up .dot {{ background: var(--good) }} .down .dot {{ background: var(--bad) }}
.quiet, .note {{ color: var(--ink2) }}
.quiet {{ margin: 8px 0 0 }}
.bars {{ display: grid; grid-template-columns: repeat({KEEP}, 1fr); gap: 2px; height: 32px; margin-top: 8px }}
.bar {{ border-radius: 1px }} .bar.good {{ background: var(--good) }} .bar.some {{ background: var(--some) }} .bar.bad {{ background: var(--bad) }} .bar.none {{ background: var(--none) }}
.ends {{ display: flex; justify-content: space-between; color: var(--ink2); font-size: 13px; margin-top: 4px }}
dl {{ display: grid; grid-template-columns: repeat(3, 1fr); gap: 8px; margin: 8px 0 0 }}
dt {{ color: var(--ink2); font-size: 13px }} dd {{ margin: 0; font-size: 18px; font-variant-numeric: tabular-nums }}
table {{ border-collapse: collapse; width: 100% }}
th, td {{ text-align: left; padding: 6px 0; border-bottom: 1px solid var(--line); font-variant-numeric: tabular-nums }}
th {{ color: var(--ink2); font-weight: 400; font-size: 13px }}
.note {{ font-size: 13px; margin-top: 40px; border-top: 1px solid var(--line); padding-top: 16px }}
a {{ color: inherit }}
</style>
</head>
<body>
<main>
<h1>MorphScreen status</h1>
<div class="now {state}"><span class="dot"></span>{headline}</div>
<p class="quiet">Checked {checked:%d %b %Y, %H:%M} UTC. Checked every minute, from our server through the same address apps use.</p>
<h2>Uptime</h2>
<dl>{''.join(f"<div><dt>{window(name, seconds)}</dt><dd>{pct(uptime(since(seconds)))}</dd></div>" for name, seconds in [("24 hours", 86400), ("30 days", 30 * 86400), (f"{KEEP} days", KEEP * 86400)])}</dl>
<div class="bars" role="img" aria-label="Uptime for each of the last {KEEP} days">{''.join(bars)}</div>
<div class="ends"><span>{KEEP} days ago</span><span>Today</span></div>
{''.join(table(name, n) for name, n in tables)}
<p class="note">Checks since {started:%d %b %Y}. Times are measured at our server: from a request to the model's first words, and to the end of the answer. Something wrong? support@morphscreen.com</p>
</main>
</body>
</html>
"""
    write(os.path.join(WEB, "index.html"), page)


if __name__ == "__main__":
    main()
