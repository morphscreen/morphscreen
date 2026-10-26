#!/usr/bin/env bash
# Refreshes the throwaway domains sign-up turns down (rust/api/data/
# disposable-domains.txt, roadmap N3), from the disposable-email-domains
# project's blocklist (CC0). Check the diff, then rebuild msapi.
#   bash tools/disposable-domains.sh
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
out="$here/../rust/api/data/disposable-domains.txt"
tmp="$(mktemp)"
curl -fsSL https://raw.githubusercontent.com/disposable-email-domains/disposable-email-domains/main/disposable_email_blocklist.conf -o "$tmp"
# Domains only, one a line; a list that shrank by more than a tenth is held back.
bad="$(grep -cvE '^[a-z0-9.-]+$' "$tmp" || true)"
[ "$bad" = 0 ] || { echo "the list has $bad lines that aren't domains; not taken"; rm "$tmp"; exit 1; }
old="$(wc -l < "$out")"; new="$(wc -l < "$tmp")"
[ "$new" -ge $((old * 9 / 10)) ] || { echo "the list went from $old to $new domains; not taken"; rm "$tmp"; exit 1; }
mv "$tmp" "$out"
echo "$old to $new throwaway domains"
