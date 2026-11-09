#!/usr/bin/env bash
# Validates docs/15-acceptance-evidence.md AT-01..48 matrix integrity.
set -e
f="docs/15-acceptance-evidence.md"

# 1. Exactly AT-01..48, no missing or duplicates.
ids=$(grep -oE "\| AT-[0-9]{2} \|" "$f" | grep -oE "AT-[0-9]{2}" | sort)
expected=$(seq -f "AT-%02g" 1 48 | sort)
dupes=$(echo "$ids" | uniq -d)
[ -z "$dupes" ] || { echo "FAIL: duplicate AT ids: $dupes"; exit 1; }
missing=$(comm -23 <(echo "$expected") <(echo "$ids"))
[ -z "$missing" ] || { echo "FAIL: missing AT ids: $missing"; exit 1; }

# 2. Status must be one of PASS / GAP / BLOCKED (no malformed labels).
bad_status=$(grep -E "^\| AT-[0-9]+" "$f" | grep -vcE "^\| AT-[0-9]+ \|[^|]+\|[^|]+\| (PASS|GAP|BLOCKED) +\|" || true)
[ "$bad_status" = 0 ] || { echo "FAIL: $bad_status rows have invalid status"; grep -E "^\| AT-[0-9]+" "$f" | grep -vE "^\| AT-[0-9]+ \|[^|]+\|[^|]+\| (PASS|GAP|BLOCKED) +\|" | head -5; exit 1; }

# 3. Counts.
pass=$(grep -cE "^\| AT-[0-9]+ .* \| PASS +\|" "$f" || true)
gap=$(grep -cE "^\| AT-[0-9]+ .* \| GAP +\|" "$f" || true)
blocked=$(grep -cE "^\| AT-[0-9]+ .* \| BLOCKED +\|" "$f" || true)
total=$((pass + gap + blocked))
[ "$total" = 48 ] || { echo "FAIL: totals $pass+$gap+$blocked=$total, expected 48"; exit 1; }

# 4. Summary must match rows.
claimed_pass=$(grep -oE "[0-9]+ / 48 automated PASS" "$f" | grep -oE "^[0-9]+" || echo 0)
claimed_gap=$(grep -oE "\*\*[0-9]+ GAP\*\*" "$f" | grep -oE "[0-9]+" | head -1 || echo 0)
claimed_blocked=$(grep -cE "^\| AT-[0-9]+ .* \| BLOCKED +\|" "$f" || true)
[ "$pass" = "$claimed_pass" ] || { echo "FAIL: PASS rows ($pass) != claimed ($claimed_pass)"; exit 1; }
[ "$gap" = "$claimed_gap" ] || { echo "FAIL: GAP rows ($gap) != claimed ($claimed_gap)"; exit 1; }
[ "$blocked" = "$claimed_blocked" ] || { echo "FAIL: BLOCKED rows ($blocked) != claimed ($claimed_blocked)"; exit 1; }
echo "OK: $pass PASS / $gap GAP / $blocked BLOCKED = 48"
