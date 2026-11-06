-- CR-P0-02: durable, idempotent capture disposition and one-order-per-session.
ALTER TABLE payments
    ADD COLUMN IF NOT EXISTS disposition text
        CHECK (disposition IN ('CONFIRMED', 'FULL_REFUND_PENDING')),
    ADD COLUMN IF NOT EXISTS provider_event_id text,
    ADD COLUMN IF NOT EXISTS currency text NOT NULL DEFAULT 'INR';
-- A provider payment reference maps to exactly one internal payment.
CREATE UNIQUE INDEX IF NOT EXISTS payments_provider_payment_unique
    ON payments (provider_payment_id)
    WHERE provider_payment_id IS NOT NULL AND provider_payment_id <> '';
-- At most one order per checkout session (exactly-once business effect).
CREATE UNIQUE INDEX IF NOT EXISTS orders_checkout_session_unique
    ON orders (checkout_session_id);
-- Backfill dispositions for payments captured before this migration.
UPDATE payments p SET disposition = 'CONFIRMED'
 WHERE p.state = 'CAPTURED' AND p.disposition IS NULL AND p.order_id IS NOT NULL;
UPDATE payments p SET disposition = 'FULL_REFUND_PENDING'
 WHERE p.state = 'CAPTURED' AND p.disposition IS NULL AND p.order_id IS NULL;
