#!/usr/bin/env bash
# Development-only demo analytics seed. Refuses to run against anything
# non-local or when the env looks like production.
set -euo pipefail
cd "$(dirname "$0")/.."

[ -f .env ] && { set -a; . ./.env; set +a; }
DB="${DATABASE_URL:-}"
RESET="${1:-}"

case "$DB" in
  *127.0.0.1*|*localhost*) ;;
  *) echo "refusing: DATABASE_URL host is not local ($DB)" >&2; exit 2 ;;
esac
if [[ "${APP_ENV:-dev}" == "prod"* || "${TOKEN_SIGNING_KEY:-}" == *"prod"* ]]; then
  echo "refusing: environment looks like production" >&2; exit 2
fi

if psql "$DB" -c 'select 1' >/dev/null 2>&1; then
  run_sql() { psql "$DB" "$@"; }
else
  # Local psql absent or host port unreachable — use the dev container's
  # internal 5432 endpoint.
  CID="$(docker ps --filter 'publish=55432' --format '{{.ID}}' | head -1)"
  [ -n "$CID" ] || { echo "psql failed and no local postgres container" >&2; exit 2; }
  DB_INNER="${DB//127.0.0.1:55432/localhost:5432}"
  run_sql() {
    local a f=""; for a in "$@"; do case "$a" in -f) f="__next__";; esac; done
    # -f FILE reads SQL from the host file via stdin.
    local prev="" file=""
    for a in "$@"; do [ "$prev" = "-f" ] && file="$a"; prev="$a"; done
    if [ -n "$file" ]; then
      docker exec -i "$CID" psql "$DB_INNER" < "$file"
    else
      docker exec -i "$CID" psql "$DB_INNER" "$@"
    fi
  }
fi

if [ "$RESET" = "--reset" ]; then
  run_sql -v ON_ERROR_STOP=1 <<'SQL'
DELETE FROM payouts WHERE business_ref LIKE 'DEMO-%';
DELETE FROM refund_requests WHERE business_ref LIKE 'DEMO-%';
DELETE FROM settlements WHERE order_item_id IN (SELECT id FROM order_items WHERE order_id IN (SELECT id FROM orders WHERE order_ref LIKE 'DEMO-%'));
DELETE FROM cancellations WHERE order_item_id IN (SELECT id FROM order_items WHERE order_id IN (SELECT id FROM orders WHERE order_ref LIKE 'DEMO-%'));
DELETE FROM payment_allocations WHERE payment_id IN (SELECT id FROM payments WHERE order_id IN (SELECT id FROM orders WHERE order_ref LIKE 'DEMO-%'));
DELETE FROM payments WHERE order_id IN (SELECT id FROM orders WHERE order_ref LIKE 'DEMO-%');
DELETE FROM unit_occupancy WHERE holder_id IN (SELECT checkout_session_id FROM orders WHERE order_ref LIKE 'DEMO-%');
DELETE FROM order_items WHERE order_id IN (SELECT id FROM orders WHERE order_ref LIKE 'DEMO-%');
DELETE FROM orders WHERE order_ref LIKE 'DEMO-%';
DELETE FROM tryon_sessions WHERE source_media_id IN (SELECT id FROM media_assets WHERE storage_key LIKE 'demo-media-%');
DELETE FROM media_assets WHERE storage_key LIKE 'demo-media-%';
DELETE FROM checkout_sessions WHERE id NOT IN (SELECT checkout_session_id FROM orders) AND quote_id IN (SELECT id FROM quotes WHERE items::text LIKE '%DEMO%' OR created_at > now() - interval '70 days' AND items='[]');
DELETE FROM quotes WHERE items='[]' AND created_at > now() - interval '70 days';
DELETE FROM garment_units WHERE serial LIKE 'DEMO-%';
DELETE FROM variants WHERE listing_id IN (SELECT id FROM listings WHERE partner_profile_id IN (SELECT id FROM partner_profiles WHERE display_name LIKE 'Demo%'));
DELETE FROM listing_commitments WHERE listing_id IN (SELECT id FROM listings WHERE partner_profile_id IN (SELECT id FROM partner_profiles WHERE display_name LIKE 'Demo%'));
DELETE FROM listing_terms WHERE listing_id IN (SELECT id FROM listings WHERE partner_profile_id IN (SELECT id FROM partner_profiles WHERE display_name LIKE 'Demo%'));
DELETE FROM offers WHERE application_id IN (SELECT id FROM listing_applications WHERE partner_profile_id IN (SELECT id FROM partner_profiles WHERE display_name LIKE 'Demo%'));
DELETE FROM listings WHERE partner_profile_id IN (SELECT id FROM partner_profiles WHERE display_name LIKE 'Demo%');
DELETE FROM listing_applications WHERE partner_profile_id IN (SELECT id FROM partner_profiles WHERE display_name LIKE 'Demo%');
DELETE FROM partner_profiles WHERE display_name LIKE 'Demo%';
SQL
  echo "demo analytics rows removed"
  exit 0
fi

run_sql -v ON_ERROR_STOP=1 -f scripts/seed-analytics-demo.sql
echo "demo analytics data seeded (or already present)"
