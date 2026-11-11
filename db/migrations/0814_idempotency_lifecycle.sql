-- Lifecycle states for crash-safe idempotency (P0-02):
--   0  PENDING/RESERVED (effect running or lost)
--  -1  CLAIMED/EXECUTING (single reconciler holds execution right)
--  -2  FAILED_WITH_PROVEN_ROLLBACK (audit kept; key reclaimable)
--  >0  COMMITTED HTTP status code receipt
ALTER TABLE idempotency_records
    DROP CONSTRAINT idempotency_records_status_code_check;
ALTER TABLE idempotency_records
    ADD CONSTRAINT idempotency_records_status_code_check
    CHECK (status_code IN (-2, -1, 0) OR status_code BETWEEN 100 AND 599);
