#!/usr/bin/env bash
# Is the settings folder of PlotTracer 2 in use? With `write FOLDER` it puts there what 2.9 keeps: agents switched on, and
# their key. With `ask`, PlotTracer has to answer to that key, and to refuse another. It can only do so having read both.
set -euo pipefail
key=$(printf 'abc123%.0s' 1 2 3 4 5 6 7 8)  # 48 hexadecimal digits, as 2.9 makes them
if [ "$1" = write ]; then
  mkdir -p "$2"
  echo '{ "agentsEnabled": true, "pointsPerTrace": 321, "decimalComma": true }' > "$2/settings.json"
  printf %s "$key" > "$2/agent-token"
  chmod 600 "$2/agent-token"
  exit
fi
ask() {
  curl -s -o /dev/null -w '%{http_code}' -X POST http://127.0.0.1:47821/mcp -H "Authorization: Bearer $1" \
    -H 'Content-Type: application/json' -H 'Accept: application/json, text/event-stream' \
    -d '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"upgrade","version":"1"}}}' || true
}
for _ in $(seq 40); do
  got=$(ask "$key")
  if [ "$got" = 200 ]; then break; fi
  sleep 1
done
other=$(ask not-the-key)
echo "with the key kept from 2.9: $got; with another: $other"
[ "$got" = 200 ] && [ "$other" = 401 ]
