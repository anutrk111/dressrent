#!/usr/bin/env bash
# AT-44: disposable backup/restore drill.
#
# Safety contract:
# - Positively requires the dev postgres container by name prefix — any other
#   target refuses immediately.
# - Only creates/drops databases named `at44_<rand>_{src,dst}` tracked as
#   created BY THIS RUN. Pre-existing databases are never touched.
# - set -euo pipefail, ON_ERROR_STOP=1, cleanup trap for run-owned resources.
set -euo pipefail

# ---- Positively identify the disposable target --------------------------------
EXPECTED_CONTAINER="dressrent-dev-postgres-1"
CONTAINER="${DRILL_CONTAINER:-$EXPECTED_CONTAINER}"

# Reject anything that isn't the dev container — no name-substring checks.
if [ "$CONTAINER" != "$EXPECTED_CONTAINER" ]; then
  echo "FAIL: target '$CONTAINER' is not the authorized dev instance" >&2
  exit 1
fi
if ! docker ps --format '{{.Names}}' 2>/dev/null | grep -qx "$CONTAINER"; then
  echo "FAIL: dev container $CONTAINER is not running" >&2
  exit 1
fi
# Double-check it's the postgres image, not a look-alike.
img=$(docker inspect -f '{{.Config.Image}}' "$CONTAINER" 2>/dev/null || true)
case "$img" in postgres:*) ;; *) echo "FAIL: $CONTAINER is not a postgres image ($img)" >&2; exit 1;; esac

# ---- Unique, run-owned resources ---------------------------------------------
RUN="at44_$(date +%s%N | cut -c1-14)"
SRC="${RUN}_src"; DST="${RUN}_dst"; DUMP="/tmp/${RUN}.dump"
created_src=""; created_dst=""

cleanup() {
  # Drop only DBs this run actually created; remove the dump.
  [ -n "$created_dst" ] && docker exec "$CONTAINER" psql -U dressrent -d postgres \
    -c "DROP DATABASE IF EXISTS $created_dst;" >/dev/null 2>&1 || true
  [ -n "$created_src" ] && docker exec "$CONTAINER" psql -U dressrent -d postgres \
    -c "DROP DATABASE IF EXISTS $created_src;" >/dev/null 2>&1 || true
  docker exec "$CONTAINER" rm -f "$DUMP" >/dev/null 2>&1 || true
}
trap cleanup EXIT

P() { docker exec "$CONTAINER" psql -U dressrent -v ON_ERROR_STOP=1 "$@"; }

echo "== 0. Disposable source $SRC =="
P -d postgres -c "CREATE DATABASE $SRC;"; created_src="$SRC"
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
docker exec "$CONTAINER" pg_dump -U dressrent -Fc -f "$DUMP" "$SRC"
docker exec "$CONTAINER" ls -la "$DUMP"

echo "== 2. Restore into $DST =="
P -d postgres -c "CREATE DATABASE $DST;"; created_dst="$DST"
docker exec "$CONTAINER" pg_restore -U dressrent -d "$DST" "$DUMP"

echo "== 3. Verify =="
fail=0
for spec in "users 2" "sessions 1" "cities 1"; do
  set -- $spec
  n=$(docker exec "$CONTAINER" psql -U dressrent -d "$DST" -tAc "SELECT count(*) FROM $1;")
  [ "$n" = "$2" ] || { echo "FAIL: $1=$n want $2"; fail=1; }
  echo "  $1=$n (want $2)"
done
orph=$(docker exec "$CONTAINER" psql -U dressrent -d "$DST" -tAc \
  "SELECT count(*) FROM sessions s WHERE NOT EXISTS(SELECT 1 FROM users u WHERE u.id=s.user_id);")
[ "$orph" = "0" ] || { echo "FAIL: orphaned sessions=$orph"; fail=1; }
echo "  orphaned sessions=$orph (want 0)"
[ "$fail" = 0 ] || exit 1
echo "PASS: restore drill verified"
