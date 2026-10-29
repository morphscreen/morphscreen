#!/usr/bin/env bash
# Puts site/dist.nosync on badal-core as /srv/morphscreen-site (roadmap N4): built
# fresh, sent as one archive, then synced into the folder in place, since
# Caddy's container has that folder bind-mounted (a folder swapped in would
# be a different one to it). The pages go last, so none points at an asset
# not there yet. The Caddy block is ops/site/Caddyfile.block (docs/operations.md).
#
#   bash site/deploy.sh
set -euo pipefail
cd "$(dirname "$0")/.."
node site/build.mjs
node site/cards.mjs
# Nothing goes out with a page or a page's share card missing, or a sync
# conflict's copy in it: the sync below deletes on the server whatever isn't here.
missing=$(grep -o '<loc>https://morphscreen.com[^<]*' site/dist.nosync/sitemap.xml | sed 's|<loc>https://morphscreen.com||; s|^/$|/index|; s|$|.html|' | while read -r p; do [ -f "site/dist.nosync$p" ] || echo "$p"; done)
missing="$missing$(grep -rhoE 'property="og:image" content="https://morphscreen.com/[^"]+' site/dist.nosync --include='*.html' | sed 's|.*https://morphscreen.com||' | sort -u | while read -r p; do [ -f "site/dist.nosync$p" ] || echo " $p"; done)"
copies=$(find site/dist.nosync -name '* [0-9]*' | head -5)
if [ -n "$missing$copies" ]; then
  echo "site/dist.nosync isn't whole; nothing deployed. Missing: ${missing:-none}. Conflict copies: ${copies:-none}" >&2
  exit 1
fi
archive=$(mktemp -t morphscreen-site).tgz
(cd site/dist.nosync && COPYFILE_DISABLE=1 tar --no-xattrs -czf "$archive" .)
scp -q "$archive" badal-core:/tmp/morphscreen-site.tgz
ssh badal-core 'set -e
  sudo rm -rf /tmp/morphscreen-site.new && mkdir -p /tmp/morphscreen-site.new
  tar xzf /tmp/morphscreen-site.tgz -C /tmp/morphscreen-site.new 2>/dev/null
  sudo mkdir -p /srv/morphscreen-site
  sudo rsync -a --no-owner --no-group --exclude "*.html" --exclude "*.html.*" /tmp/morphscreen-site.new/ /srv/morphscreen-site/
  sudo rsync -a --no-owner --no-group --delete /tmp/morphscreen-site.new/ /srv/morphscreen-site/
  sudo chown -R root:root /srv/morphscreen-site
  sudo chcon -R --reference=/srv/morphscreen-app /srv/morphscreen-site
  rm -rf /tmp/morphscreen-site.new /tmp/morphscreen-site.tgz'
rm -f "$archive"
echo "morphscreen.com: deployed"
