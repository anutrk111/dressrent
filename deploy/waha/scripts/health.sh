#!/usr/bin/env bash
set -euo pipefail
DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "${DIR}"
set -a
# shellcheck disable=SC1091
source .env
set +a
SESSION="${WAHA_SESSION_NAME:-outfixx-main}"
echo "== docker =="
docker compose ps
echo "== waha health =="
curl -fsS -o /dev/null -w "http_ping:%{http_code}\n" http://127.0.0.1:3000/ping
echo "== session ${SESSION} =="
status=$(curl -fsS -H "X-Api-Key: ${WAHA_API_KEY}" "http://127.0.0.1:3000/api/sessions/${SESSION}" | python3 -c "import sys,json; d=json.load(sys.stdin); print(d.get('status','UNKNOWN'))" 2>/dev/null || echo "UNREACHABLE")
echo "session_status:${status}"