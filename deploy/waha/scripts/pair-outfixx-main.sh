#!/usr/bin/env bash
# Create/start session outfixx-main and save QR to qr.png (mode 600). Do not log QR bytes.
set -euo pipefail
DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "${DIR}"
set -a
# shellcheck disable=SC1091
source .env
set +a
SESSION="${WAHA_SESSION_NAME:-outfixx-main}"
BASE="http://127.0.0.1:3000"
HDR=(-H "X-Api-Key: ${WAHA_API_KEY}" -H "Accept: application/json")
curl -fsS -X POST "${BASE}/api/sessions" "${HDR[@]}" -H "Content-Type: application/json" \
  -d "{\"name\":\"${SESSION}\",\"start\":true}" >/dev/null 2>&1 || true
curl -fsS -X POST "${BASE}/api/sessions/${SESSION}/start" "${HDR[@]}" >/dev/null || true
for _ in $(seq 1 30); do
  st=$(curl -fsS "${BASE}/api/sessions/${SESSION}" "${HDR[@]}" | python3 -c "import sys,json; print(json.load(sys.stdin).get('status',''))")
  echo "session_status:${st}"
  if [[ "${st}" == "WORKING" ]]; then
    echo "CONNECTED — scan not required."
    exit 0
  fi
  if [[ "${st}" == "SCAN_QR_CODE" ]]; then
    curl -fsS "${BASE}/api/${SESSION}/auth/qr?format=image" -H "X-Api-Key: ${WAHA_API_KEY}" -H "Accept: image/png" \
      -o "${DIR}/qr.png"
    chmod 600 "${DIR}/qr.png"
    echo "QR saved to ${DIR}/qr.png — open via SSH tunnel (see README). WhatsApp → Linked devices → Link a device."
    exit 0
  fi
  sleep 2
done
echo "Pairing not ready yet. Re-run this script or check: docker compose logs --tail=50 waha" >&2
exit 1