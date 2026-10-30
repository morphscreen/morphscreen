#!/bin/sh
# Product Hunt's badge on morphscreen.com, served from the site so a visit
# never loads anything from Product Hunt: its upvote count fetched here
# every 10 minutes (morphscreen-ph-badge.timer). Only a plain SVG goes out.
set -eu
out=/srv/morphscreen-site/producthunt.svg
tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT
curl -fsS --max-time 20 'https://api.producthunt.com/widgets/embed-image/v1/featured.svg?post_id=1297547&theme=dark' -o "$tmp"
head -c 300 "$tmp" | grep -q '<svg' || exit 1
if grep -qiE '<script|<foreignObject|href=|on[a-z]+=' "$tmp"; then exit 1; fi
# The count: a number, or ??? while Product Hunt hides counts early in a launch.
count=$(grep -o '<tspan[^>]*>[^<]*</tspan>' "$tmp" | tail -1 | sed 's/<[^>]*>//g')
printf '%s' "$count" | grep -qE '^([0-9][0-9,]*|\?\?\?)$' || exit 1
cmp -s "$tmp" "$out" && exit 0
install -m 0644 -o root -g root "$tmp" "$out"
# The deploy's compressed copies would be the old count.
rm -f "$out.br" "$out.gz"
chcon --reference=/srv/morphscreen-site "$out"
