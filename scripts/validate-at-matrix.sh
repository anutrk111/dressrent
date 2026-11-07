#!/usr/bin/env bash
# Validates docs/15-acceptance-evidence.md: row counts must equal the summary.
set -e
f="docs/15-acceptance-evidence.md"
pass=$(grep -c "| PASS |" "$f" || true)
gap=$(grep -c "| GAP |" "$f" || true)
blocked=$(grep -c "| BLOCKED" "$f" || true)
# BLOCKED appears in the legend + AT-42 row + summary; count table rows only.
blocked_rows=$(grep -cE "^\| AT-[0-9]+.*BLOCKED" "$f" || true)
claimed_pass=$(grep -oE "[0-9]+ / 48 automated PASS" "$f" | grep -oE "^[0-9]+")
claimed_gap=$(grep -oE "[0-9]+ GAP" "$f" | grep -oE "[0-9]+" | head -1)
echo "rows: PASS=$pass GAP=$gap BLOCKED=$blocked_rows"
echo "claimed: PASS=$claimed_pass GAP=$claimed_gap"
[ "$pass" = "$claimed_pass" ] || { echo "FAIL: PASS rows ($pass) != claimed ($claimed_pass)"; exit 1; }
[ "$gap" = "$claimed_gap" ] || { echo "FAIL: GAP rows ($gap) != claimed ($claimed_gap)"; exit 1; }
echo "OK"
