#!/usr/bin/env bash
set -euo pipefail
if [[ $# -lt 1 || -z "$1" ]]; then
  echo 'Usage: cargo-test-filter.sh FILTER [cargo options]' >&2
  exit 64
fi
filter="$1"
shift
python3 scripts/test-filter.py "$filter" "$@"
