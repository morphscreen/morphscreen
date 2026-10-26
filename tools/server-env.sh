#!/usr/bin/env bash
# Sets one of msapi's settings on the server from standard input, so a
# secret goes from your clipboard to /etc/morphscreen/api.env without
# showing in a terminal or a chat (roadmap K14, K9):
#   pbpaste | bash tools/server-env.sh MORPHSCREEN_OPENROUTER_KEY
#   pbpaste | bash tools/server-env.sh MORPHSCREEN_SMTP_URL
# An OpenRouter key is checked with OpenRouter first. The API restarts with
# it and must answer its health check; until it does, the old settings are
# kept in api.env.prev.
set -euo pipefail
name="${1:?which setting, like MORPHSCREEN_OPENROUTER_KEY}"
case "$name" in MORPHSCREEN_[A-Z_]*) ;; *) echo "msapi's settings are named MORPHSCREEN_..."; exit 1 ;; esac
value="$(tr -d '\r\n')"
[ -n "$value" ] || { echo "nothing came on standard input"; exit 1; }
if [ "$name" = MORPHSCREEN_OPENROUTER_KEY ]; then
  # The key goes to curl on standard input, not in its arguments.
  said="$(printf 'Authorization: Bearer %s\n' "$value" | curl -fsS -H @- https://openrouter.ai/api/v1/key)" || { echo "OpenRouter turned the key down"; exit 1; }
  echo "OpenRouter knows it: $(printf '%s' "$said" | python3 -c 'import json,sys; d=json.load(sys.stdin)["data"]; print(d["label"], "| credit limit:", d["limit"])')"
fi
printf '%s' "$value" | ssh badal-core "set -e
v=\$(cat); f=/etc/morphscreen/api.env
sudo cp -p \$f \$f.prev
sudo sed -i '/^$name=/d' \$f
printf '%s=%s\n' '$name' \"\$v\" | sudo tee -a \$f >/dev/null
sudo systemctl restart morphscreen-api; sleep 2
if systemctl is-active morphscreen-api >/dev/null && curl -fsS https://api.morphscreen.com/v1/health >/dev/null; then
  sudo rm \$f.prev; echo 'set: the API restarted and answers'
else
  echo 'the API did not come back: the old settings are in api.env.prev'; exit 1
fi
sudo journalctl -u morphscreen-api -n 8 --no-pager -o cat | grep -E '^(mail|the model included|credit low)' || true"
