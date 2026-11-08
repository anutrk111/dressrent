#!/usr/bin/env bash
# AT-44: disposable backup/restore drill.
# Creates a populated source (schema + fixture rows), dumps it, restores
# into a fresh DB, verifies referential integrity + key counts.
set -e
C=dressrent-dev-postgres-1
SRC=dressrent_drill_src; DST=dressrent_drill_dst

echo "== 0. Populate source =="
docker exec $C psql -U dressrent -d postgres -c "DROP DATABASE IF EXISTS $SRC;" >/dev/null
docker exec $C psql -U dressrent -d postgres -c "CREATE DATABASE $SRC;" >/dev/null
# Copy schema from dev DB.
docker exec $C pg_dump -U dressrent -s dressrent | docker exec -i $C psql -U dressrent -d $SRC -q
# Minimal fixture: a user + partner + city + booking chain.
docker exec -i $C psql -U dressrent -d $SRC <<'SQL'
INSERT INTO users (id,mobile) VALUES ('a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11','+919000000001');
INSERT INTO sessions (id,user_id,family_id,refresh_hash,expires_at) VALUES ('d0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11','a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11','e0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11','\xDEADBEEF',now()+interval '7 days');
INSERT INTO cities (id,name,timezone,active) VALUES ('c0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11','Raipur','Asia/Kolkata',true);
SQL

echo "== 1. Backup =="
docker exec $C pg_dump -U dressrent -Fc -f /tmp/dr.dump $SRC
docker exec $C ls -la /tmp/dr.dump

echo "== 2. Restore =="
docker exec $C psql -U dressrent -d postgres -c "DROP DATABASE IF EXISTS $DST;" >/dev/null
docker exec $C psql -U dressrent -d postgres -c "CREATE DATABASE $DST;" >/dev/null
docker exec $C pg_restore -U dressrent -d $DST /tmp/dr.dump

echo "== 3. Verify =="
for t in users sessions cities; do
  n=$(docker exec $C psql -U dressrent -d $DST -tAc "SELECT count(*) FROM $t;")
  echo "  $t restored=$n (expect >=1)"
done
orph=$(docker exec $C psql -U dressrent -d $DST -tAc "SELECT count(*) FROM sessions s WHERE NOT EXISTS(SELECT 1 FROM users u WHERE u.id=s.user_id);")
echo "  orphaned sessions: $orph (expect 0)"
echo "DONE"
