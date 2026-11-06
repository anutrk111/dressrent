#!/usr/bin/env bash
# Forward-migration check on a database that ALREADY holds data (not just a
# clean schema): apply migrations up to 0801, seed rows that later migrations
# transform, apply the rest, then assert the backfills and constraints.
# Requires psql and DATABASE_URL pointing at a server where a scratch database
# may be created. Exit 0 = PASS, nonzero = FAIL.
set -euo pipefail
cd "$(dirname "$0")/.."
: "${DATABASE_URL:?DATABASE_URL required}"
base="${DATABASE_URL%/*}"
scratch="mig_check_$$"
admin="$base/postgres"
cleanup() { psql "$admin" -qc "DROP DATABASE IF EXISTS $scratch" >/dev/null 2>&1 || true; }
trap cleanup EXIT
psql "$admin" -qc "CREATE DATABASE $scratch"
db="$base/$scratch"
apply() { psql "$db" -v ON_ERROR_STOP=1 -q <"$1" >/dev/null; }
for f in $(ls db/migrations/*.sql | sort); do
  case "$(basename "$f")" in 0802*) break ;; esac
  apply "$f"
done
psql "$db" -v ON_ERROR_STOP=1 -q <<'SQL'
INSERT INTO slot_instances (id,city_id,kind,slot_range,capacity,reserved_count,confirmed_count)
 SELECT '00000000-0000-0000-0000-0000000000a1',(SELECT id FROM cities LIMIT 1),'DELIVERY',tstzrange(now(),now()+interval '2h','[)'),5,1,1;
INSERT INTO capacity_reservations (slot_id,visit_key,state,holder_id,expires_at) VALUES
 ('00000000-0000-0000-0000-0000000000a1','held','HELD','00000000-0000-0000-0000-0000000000b1',now()+interval '5m'),
 ('00000000-0000-0000-0000-0000000000a1','conf','CONFIRMED','00000000-0000-0000-0000-0000000000b2',now()+interval '5m'),
 ('00000000-0000-0000-0000-0000000000a1','old','EXPIRED','00000000-0000-0000-0000-0000000000b3',now()-interval '5m');
SQL
seen=0
for f in $(ls db/migrations/*.sql | sort); do
  case "$(basename "$f")" in 0802*) seen=1 ;; esac
  [ "$seen" = 1 ] && apply "$f"
done
check() { [ "$(psql "$db" -Atq -c "$1")" = "$2" ] || { echo "FAIL: $3"; exit 1; }; }
check "SELECT count(*) FROM capacity_reservation_refs" 3 "refs backfilled for every reservation"
check "SELECT count(*) FROM capacity_reservation_refs WHERE expires_at IS NULL" 0 "ref expiry backfilled (0803)"
check "SELECT count(*) FROM capacity_reservation_refs WHERE state='RELEASED'" 1 "expired reservation ref marked released"
check "SELECT count(*) FROM booking_policy" 1 "single booking_policy row (0807)"
if psql "$db" -v ON_ERROR_STOP=1 -q -c "INSERT INTO capacity_reservations (slot_id,visit_key,state) VALUES ('00000000-0000-0000-0000-0000000000a1','held','HELD')" >/dev/null 2>&1; then
  echo "FAIL: duplicate ACTIVE visit key was accepted"; exit 1
fi
psql "$db" -v ON_ERROR_STOP=1 -q -c "INSERT INTO capacity_reservations (slot_id,visit_key,state) VALUES ('00000000-0000-0000-0000-0000000000a1','old','HELD')" >/dev/null
echo "MIGRATION_FORWARD_OK"
