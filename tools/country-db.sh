#!/bin/sh
# DB-IP's free country file (IP to Country Lite, CC BY 4.0: DB-IP is credited
# with a link wherever the results show), for msapi's MORPHSCREEN_COUNTRY_DB.
# This month's, or last month's until this month's is out. Written beside the
# old one and moved over it, so msapi never reads half a file; msapi reads it
# again within the hour. Run monthly (the deploy, G8, sets the timer).
#
#   tools/country-db.sh /var/lib/morphscreen/dbip-country-lite.mmdb
set -eu
out=${1:?usage: tools/country-db.sh FILE}
tmp="$out.new"
last=$(date -u -d '1 month ago' +%Y-%m 2>/dev/null || date -u -v-1m +%Y-%m)
for month in "$(date -u +%Y-%m)" "$last"; do
  if curl -fsS --retry 3 -o "$tmp.gz" "https://download.db-ip.com/free/dbip-country-lite-$month.mmdb.gz" 2>/dev/null; then
    gunzip -f "$tmp.gz"
    # A whole file ends with its metadata, which names the format.
    if [ "$(wc -c < "$tmp")" -gt 1000000 ] && tail -c 100000 "$tmp" | grep -aq "MaxMind.com"; then
      mv -f "$tmp" "$out"
      echo "country file: DB-IP $month, $out"
      exit 0
    fi
    rm -f "$tmp"
    echo "country file: DB-IP $month came incomplete" >&2
  fi
done
rm -f "$tmp" "$tmp.gz"
echo "country file: neither $(date -u +%Y-%m) nor $last could be fetched; the old one stays" >&2
exit 1
