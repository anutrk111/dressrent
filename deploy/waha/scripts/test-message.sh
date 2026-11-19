#!/usr/bin/env bash
# One-off test message (admin use only). Usage: ./test-message.sh 919876543210
set -euo pipefail
PHONE="${1:-}"
if [[ -z "${PHONE}" ]] || [[ ! "${PHONE}" =~ ^[0-9]{10,15}$ ]]; then
  echo "usage: $0 <digits-only phone e.g. 919876543210>" >&2
  exit 2
fi
DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "${DIR}"
set -a
# shellcheck disable=SC1091
source .env
set +a
SESSION="${WAHA_SESSION_NAME:-outfixx-main}"
CHAT="${PHONE}@c.us"
TEXT="Outfixx WAHA test — ignore if unexpected."
curl -fsS -X POST "http://127.0.0.1:3000/api/sendText" \
  -H "X-Api-Key: ${WAHA_API_KEY}" \
  -H "Content-Type: application/json" \
  -d "{\"session\":\"${SESSION}\",\"chatId\":\"${CHAT}\",\"text\":\"${TEXT}\"}" \
  | python3 -c "import sys,json; d=json.load(sys.stdin); print('sent', d.get('id','ok'))"