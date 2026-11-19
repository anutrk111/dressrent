#!/usr/bin/env bash
# Writes deploy/waha/.env with random credentials (run on server or locally).
set -euo pipefail
DIR="$(cd "$(dirname "$0")/.." && pwd)"
ENV_FILE="${DIR}/.env"
if [[ -f "${ENV_FILE}" ]]; then
  echo "refusing: ${ENV_FILE} already exists (remove manually to regenerate)" >&2
  exit 1
fi
key() { openssl rand -hex 32; }
pass() { openssl rand -hex 24; }
umask 077
cat >"${ENV_FILE}" <<EOF
WAHA_API_KEY=$(key)
WAHA_DASHBOARD_USERNAME=admin
WAHA_DASHBOARD_PASSWORD=$(pass)
WHATSAPP_SWAGGER_USERNAME=admin
WHATSAPP_SWAGGER_PASSWORD=$(pass)
WAHA_PRINT_QR=False
WHATSAPP_DEFAULT_ENGINE=WEBJS
EOF
chmod 600 "${ENV_FILE}"
echo "Wrote ${ENV_FILE} (mode 600). Dashboard password is in that file only — not echoed here."