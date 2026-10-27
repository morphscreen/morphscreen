#!/usr/bin/env bash
# Puts site/dist on badal-core as /srv/morphscreen-site (roadmap N4): built
# fresh, sent as one archive, then synced into the folder in place, since
# Caddy's container has that folder bind-mounted (a folder swapped in would
# be a different one to it). The pages go last, so none points at an asset
# not there yet. The Caddy block is ops/site/Caddyfile.block (docs/operations.md).
#
#   bash site/deploy.sh
set -euo pipefail
cd "$(dirname "$0")/.."
node site/build.mjs
archive=$(mktemp -t morphscreen-site).tgz
(cd site/dist && COPYFILE_DISABLE=1 tar --no-xattrs -czf "$archive" .)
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
