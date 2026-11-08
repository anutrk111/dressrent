#!/usr/bin/env bash
# AT-44: disposable backup/restore drill.
#
# Safety contract:
# - ONLY creates/drops databases named `at44_<rand>_{src,dst}` — never touches
#   any pre-existing database.
# - Refuses a production-like target (no localhost/container match required;
#   PGHOST/CONTAINER must point at a dev instance).
# - set -euo pipefail + ON_ERROR_STOP=1 + cleanup trap for drill-created DBs.
set -euo pipefail

# ---- Config ------------------------------------------------------------------
# The drill requires the dev postgres container (local dev only).
CONTAINER="${DRILL_CONTAINER:-dressrent-dev-postgres-1}"
RUN="at44_$(date +%s)_$$"           # unique run id — DBs we create and clean up
SRC="${RUN}_src"
DST="${RUN}_dst"

if [ -z "${PGDATABASE_DEV:-}" ] && ! docker ps --format '{{.Names}}' 2>/dev/null | grep -q "^${CONTAINER}$"; then
  echo "FAIL: dev container ${CONTAINER} not running — this drill is dev-only" >&2
  exit 1
fi
# Refuse production-like targets explicitly.
case "$CONTAINER" in *prod*|*staging*) echo "FAIL: refusing a production-like target" >&2; exit 1;; esac

cleanup() {
  for d in "$SRC" "$DST"; do
    docker exec "$CONTAINER" psql -U dressrent -d postgres -v ON_ERROR_STOP=1 \
      -c "DROP DATABASE IF EXISTS $d;" >/dev/null 2>&1 || true
  done
}
trap cleanup EXIT   # remove only the DBs this drill created

P() { docker exec "$CONTAINER" psql -U dressrent -v ON_ERROR_STOP=1 "$@"; }

echo "== 0. Populate disposable source $SRC =="
P -d postgres -c "CREATE DATABASE $SRC;"
docker exec "$CONTAINER" pg_dump -U dressrent -s dressrent | docker exec -i "$CONTAINER" psql -v ON_ERROR_STOP=1 -U dressrent -d "$SRC" -q

docker exec -i "$CONTAINER" psql -v ON_ERROR_STOP=1 -U dressrent -d "$SRC" <<'SQL'
INSERT INTO users (id,mobile) VALUES
  ('a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11','+919000000001'),
  ('a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a12','+919000000002');
INSERT INTO sessions (id,user_id,family_id,refresh_hash,expires_at) VALUES
  ('d0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11','a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11','e0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11','\xDEADBEEF',now()+interval '7 days');
INSERT INTO cities (id,name,timezone,active) VALUES
  ('c0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11','Raipur','Asia/Kolkata',true);
SQL

echo "== 1. Backup =="
docker exec "$CONTAINER" pg_dump -U dressrent -Fc -f "/tmp/${RUN}.dump" "$SRC"
docker exec "$CONTAINER" ls -la "/tmp/${RUN}.dump"

echo "== 2. Restore into $DST =="
P -d postgres -c "CREATE DATABASE $DST;"
docker exec "$CONTAINER" pg_restore -U dressrent -d "$DST" "/tmp/${RUN}.dump"

echo "== 3. Verify =="
fail=0
for spec in "users 2" "sessions 1" "cities 1"; do
  set -- $spec
  t=$1; w=$2
  n=$(docker exec "$CONTAINER" psql -U dressrent -d "$DST" -tAc "SELECT count(*) FROM $t;")
  [ "$n" = "$w" ] || { echo "FAIL: $t=$n want $w"; fail=1; }
  echo "  $t=$n (want $w)"
done
orph=$(docker exec "$CONTAINER" psql -U dressrent -d "$DST" -tAc \
  "SELECT count(*) FROM sessions s WHERE NOT EXISTS(SELECT 1 FROM users u WHERE u.id=s.user_id);")
[ "$orph" = "0" ] || { echo "FAIL: orphaned sessions=$orph"; fail=1; }
echo "  orphaned sessions=$orph (want 0)"
[ "$fail" = 0 ] || exit 1
echo "PASS: restore drill verified ($SRC -> $DST)"
