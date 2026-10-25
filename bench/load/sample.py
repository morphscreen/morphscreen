#!/usr/bin/env python3
# Samples the box every 5 s for the MorphScreen load test: total CPU busy,
# msapi's CPU and memory, Caddy's and Postgres's CPU, the load average.
import os, sys, time
def total():
    v = list(map(int, open("/proc/stat").readline().split()[1:]))
    return sum(v), v[3] + v[4]
def procs(name):
    out = []
    for p in os.listdir("/proc"):
        if p.isdigit():
            try:
                if open(f"/proc/{p}/comm").read().strip() == name: out.append(p)
            except OSError: pass
    return out
def ticks(pids):
    t = 0
    for p in pids:
        try:
            f = open(f"/proc/{p}/stat").read().rsplit(")", 1)[1].split()
            t += int(f[11]) + int(f[12])
        except OSError: pass
    return t
def rss(pids):
    r = 0
    for p in pids:
        try: r += int(open(f"/proc/{p}/statm").read().split()[1]) * 4096
        except OSError: pass
    return r
hz = os.sysconf("SC_CLK_TCK"); n = os.cpu_count()
end = time.time() + float(sys.argv[1])
names = ["msapi", "caddy", "postgres"]
prev_t = total(); prev = {k: ticks(procs(k)) for k in names}
print("t,busy%,msapi%,msapi_MB,caddy%,postgres%,load1", flush=True)
while time.time() < end:
    time.sleep(5)
    t = total(); dt = t[0] - prev_t[0]; busy = 100 * (dt - (t[1] - prev_t[1])) / max(dt, 1)
    cur = {k: ticks(procs(k)) for k in names}
    pct = {k: 100 * (cur[k] - prev[k]) / hz / 5 / n for k in names}
    print(f"{time.strftime('%H:%M:%S')},{busy:.0f},{pct['msapi']:.0f},{rss(procs('msapi'))/1e6:.0f},{pct['caddy']:.0f},{pct['postgres']:.0f},{os.getloadavg()[0]:.2f}", flush=True)
    prev_t, prev = t, cur
