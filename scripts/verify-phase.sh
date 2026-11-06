#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-}" in
  P0) python3 scripts/verify-p0.py ;;
  P1) python3 scripts/verify-p1.py ;;
  P2) python3 scripts/verify-p2.py ;;
  *) echo "Only P0–P2 are implemented. Later phase gates remain in docs/10." >&2; exit 2 ;;
esac
