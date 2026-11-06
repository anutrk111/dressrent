-- CR-P0-03: provider_events becomes an explicit inbox with a processing state
-- machine. The outbox (lease, SKIP LOCKED, bounded backoff, DEAD) is the
-- durable work queue; this table is the per-event record and reconciliation
-- source. Error codes only - never payloads or secrets.
ALTER TABLE provider_events
    ADD COLUMN IF NOT EXISTS status text NOT NULL DEFAULT 'RECEIVED'
        CHECK (status IN ('RECEIVED', 'PROCESSING', 'PROCESSED', 'RETRYABLE', 'QUARANTINED', 'DEAD')),
    ADD COLUMN IF NOT EXISTS attempts integer NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS last_error text,
    ADD COLUMN IF NOT EXISTS updated_at timestamptz NOT NULL DEFAULT now();
UPDATE provider_events SET status = 'PROCESSED' WHERE processed_at IS NOT NULL AND status = 'RECEIVED';
CREATE INDEX IF NOT EXISTS provider_events_open
    ON provider_events (status) WHERE status NOT IN ('PROCESSED');
