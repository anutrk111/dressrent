-- P0 adapter foundation: richer status model, new categories, driver metadata.
-- Forward-only; existing rows keep working (new columns nullable/defaulted).

-- 1) Widen category set: add NOTIFICATION (SMS) and ANALYTICS.
ALTER TABLE integration_configs DROP CONSTRAINT integration_configs_category_check;
ALTER TABLE integration_configs ADD CONSTRAINT integration_configs_category_check
    CHECK (category IN ('PAYMENT','PAYOUT','WHATSAPP','STORAGE','TRYON','OTP','NOTIFICATION','ANALYTICS'));

-- 2) Status model: keep legacy values valid, add the P0 lifecycle states.
--    CONNECTION_VERIFIED = probe succeeded; FLOW_VERIFIED = representative
--    sandbox flow succeeded; ACTIVE = enabled at verified revision;
--    DEGRADED = runtime errors; DISABLED = explicitly off.
ALTER TABLE integration_configs DROP CONSTRAINT integration_configs_status_check;
ALTER TABLE integration_configs ADD CONSTRAINT integration_configs_status_check
    CHECK (status IN ('CONFIGURED_UNTESTED','TESTING','VERIFIED','ERROR',
                      'NOT_CONFIGURED','DRAFT','TEST_FAILED','CONNECTION_VERIFIED',
                      'FLOW_VERIFIED','ACTIVE','DEGRADED','DISABLED'));

-- 3) Driver/health metadata.
ALTER TABLE integration_configs
    ADD COLUMN driver_version text,
    ADD COLUMN last_error_class text,          -- sanitized operational error class only
    ADD COLUMN last_verified_at timestamptz,   -- last FLOW_VERIFIED success
    ADD COLUMN health jsonb NOT NULL DEFAULT '{}'; -- sanitized runtime health snapshot

-- 4) Idempotency for retriable provider operations is enforced by callers;
--    record the dedupe window expectation per config for auditability.
ALTER TABLE integration_configs
    ADD COLUMN webhook_secret_hint text;       -- masked display only, never the secret
