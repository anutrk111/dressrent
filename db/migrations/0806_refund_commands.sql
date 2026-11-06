-- CR-P0-04: refund provider commands, per-allocation limits, reconciliation.
-- money_balances.component is NULL for payment/owner scopes and UNIQUE treats
-- NULLs as distinct, so enforce one balance row per scope explicitly.
CREATE UNIQUE INDEX IF NOT EXISTS money_balances_scope_unique
    ON money_balances (scope_type, scope_id, COALESCE(component, ''));

ALTER TABLE refund_requests
    ADD COLUMN IF NOT EXISTS request_hash bytea,
    ADD COLUMN IF NOT EXISTS attempts integer NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS last_error text,
    ADD COLUMN IF NOT EXISTS updated_at timestamptz NOT NULL DEFAULT now();
ALTER TABLE provider_commands
    ADD COLUMN IF NOT EXISTS request_hash bytea,
    ADD COLUMN IF NOT EXISTS attempts integer NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS last_error text,
    ADD COLUMN IF NOT EXISTS updated_at timestamptz NOT NULL DEFAULT now();

-- Per-item/component funding: one ALLOCATION balance per payment allocation so
-- one item's deposit can never subsidise another item's refund.
INSERT INTO money_balances (scope_type, scope_id, component, funded_paise)
SELECT 'ALLOCATION', a.id, a.component, a.allocated_paise
  FROM payment_allocations a
 WHERE a.order_item_id IS NOT NULL
ON CONFLICT DO NOTHING;

CREATE OR REPLACE VIEW finance_reconciliation_queue AS
    SELECT 'REFUND'::text AS kind, id, business_ref AS reference, state,
           attempts, last_error, amount_paise::bigint AS amount_paise, updated_at
      FROM refund_requests
     WHERE state IN ('UNKNOWN', 'EXECUTING', 'FAILED')
        OR (state = 'RESERVED' AND updated_at < now() - interval '15 minutes')
    UNION ALL
    SELECT 'PAYOUT', id, business_ref, state, 0, NULL, amount_paise::bigint, created_at
      FROM payouts WHERE state IN ('UNKNOWN', 'EXECUTING', 'FAILED')
    UNION ALL
    SELECT 'PAYMENT_EVENT', id, event_id, status, attempts, last_error, NULL::bigint, updated_at
      FROM provider_events
     WHERE status IN ('QUARANTINED', 'DEAD', 'RETRYABLE')
        OR (status = 'PROCESSING' AND updated_at < now() - interval '5 minutes')
    UNION ALL
    SELECT 'PAYMENT_NO_DISPOSITION', id, id::text, state, 0, NULL, amount_paise::bigint, created_at
      FROM payments WHERE state = 'CAPTURED' AND disposition IS NULL;
