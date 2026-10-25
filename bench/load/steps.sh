#!/usr/bin/env bash
# One load level after another (bench/load/load.js), the server sampled
# alongside (sample.py, installed on the box as /usr/local/sbin/ms-sample);
# stops when more than 1% of answers fail or the 95th percentile takes over
# twice its recorded time. Writes k6-<level>.json and server-<level>.csv to OUT.
#   KEYS=keys.txt OUT=/tmp/load LEVELS="10 50 100 200 300" bash bench/load/steps.sh
set -u
here="$(cd "$(dirname "$0")" && pwd)"
out="${OUT:-/tmp/morphscreen-load}"
mkdir -p "$out"
for v in ${LEVELS:-10 25 50 100 150 200 300}; do
  ssh badal-core "sudo /usr/local/sbin/ms-sample 135" > "$out/server-$v.csv" 2>/dev/null &
  sp=$!
  (cd "$here" && k6 run --quiet -e KEYS="$KEYS" -e VUS="$v" -e DURATION=2m --summary-export "$out/k6-$v.json" load.js > "$out/k6-$v.txt" 2>&1)
  wait $sp
  ok=$(python3 -c "
import json; d=json.load(open('$out/k6-$v.json'))['metrics']
c=d['complete']['value']; s=d.get('slowdown',{}).get('p(95)',99)
print('stop' if c<0.99 or s>2 else 'go', round(c,4), round(s,2))")
  echo "$v streams: $ok"
  case "$ok" in stop*) break;; esac
  sleep 20
done
