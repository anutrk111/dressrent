#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-}" in
  P0) python3 scripts/verify-p0.py ;;
  P1) python3 scripts/verify-p1.py ;;
  P2) python3 scripts/verify-p2.py ;;
  P3) python3 scripts/verify-p3.py ;;
  P4) python3 scripts/verify-p4.py ;;
  P5) python3 scripts/verify-p5.py ;;
  P6) python3 scripts/verify-p6.py ;;
  P7) python3 scripts/verify-p7.py ;;
  P8) python3 scripts/verify-p8.py ;;
  P9) python3 scripts/verify-p9.py ;;
  P10) python3 scripts/verify-p10.py ;;
  *) echo "All phases P0–P10 are implemented. Later phase gates remain in docs/10." >&2; exit 2 ;;
esac
