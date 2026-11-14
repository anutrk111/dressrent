-- backfill bounded expiry for tokens issued before the column existed
UPDATE orders SET access_token_expires_at = now() + interval '180 days'
WHERE access_token_hash IS NOT NULL AND access_token_expires_at IS NULL;
