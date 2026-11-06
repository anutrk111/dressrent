#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
if [[ "${1:-}" != P0 ]]; then
  echo 'Only P0 is implemented. Later phase gates remain in docs/10.' >&2
  exit 2
fi
python3 scripts/verify-p0.py
