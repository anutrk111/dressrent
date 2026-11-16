# Provider Operations Runbook (P7)

Scope: credentials, rotation, test/live activation, provider outage,
retry/reconciliation, storage migration, backup/restore, rollback.
All provider drivers are code-reviewed only — no sandbox/live evidence
exists yet. Nothing here claims production readiness.

## 1. Credentials

- Secrets live ONLY in `integration_configs.secret_ciphertext` (AES-GCM
  via `INTEGRATIONS_ENCRYPTION_KEY`/`_ID`, optional `_PREVIOUS` rotation
  slot) or deploy-time env vars (`S3_*`, `GA4_*`, `INTEGRATIONS_*`).
- Never commit keys, webhook secrets, OTPs, or signed URLs. Read APIs
  return `secret_hints` (masked) only.
- Startup fails closed when: `APP_ENV` absent/invalid in production,
  enabled config cannot decrypt, mock/dev adapters configured, weak
  signing keys, or required real adapters missing.

## 2. Rotation

- `POST /api/v1/admin/integrations/{category}` PUT bumps `revision` and
  resets `verified_revision` — LIVE enablement re-requires verification.
- Keyring rotation: set `INTEGRATIONS_ENCRYPTION_KEY_PREVIOUS`(+`_ID`)
  before switching `INTEGRATIONS_ENCRYPTION_KEY`; `rotate_key` re-seals
  rows at startup.
- Webhook secrets: update provider dashboard AND config together;
  signature failures spike is the alert signal.

## 3. Test → Live activation

- Status model: NOT_CONFIGURED → DRAFT → CONNECTION_VERIFIED (probe) →
  FLOW_VERIFIED (real sandbox flow) → ACTIVE. Probe success NEVER sets
  `verified_revision`; LIVE requires `status=VERIFIED/FLOW_VERIFIED` AND
  `verified_revision=revision`.
- LIVE enablement requires explicit `confirm_live` + audit reason.

## 4. Provider outage

- Payment: unknown outcome → `provider_commands.state=UNKNOWN` →
  reconciliation queue (`GET /api/v1/finance/reconciliation`); NEVER a
  second charge via another gateway. Refund retry uses `business_ref`
  idempotency (provider-side receipt dedupe).
- Worker: outbox claims pause per scope via `worker_controls`; DLQ
  retry is DB-guarded (DEAD + expired lease only); money/notification
  kinds blocked pending per-kind review.
- Storage: media finalize failures leave assets non-FINALIZED —
  try-on/identity flows reject them; retry upload claim is token-fenced.

## 5. Retry / reconciliation

- Outbox: at-least-once + handler idempotency + `provider_events`
  dedupe on `(provider,event_id)`; Razorpay dedupe key = sha256(raw).
- Reconciliation: `request_refund_reconcile` re-queues UNKNOWN refunds;
  `dispatch_refund` looks up provider state before resending.

## 6. Storage migration

- S3Store is path-style, private-bucket; media keys are immutable
  per-attempt (`…/{asset}/{claim_token}`). Migration = copy objects +
  update `STORAGE` config revision; rollback = revert revision. Never
  expose identity/evidence via public URLs — downloads are API-proxied.

## 7. Backup / restore

- Postgres: `pg_dump` per deploy checklist; `provider_events` +
  `outbox_events` are the recovery source of truth for in-flight money.
- MinIO/S3: versioning enabled on private buckets; test restore quarterly.

## 8. Release gates (not yet met)

- [ ] Razorpay sandbox evidence (order/webhook/refund/reconciliation)
- [ ] S3 sandbox bucket verification (upload/finalize/replay/outage)
- [ ] WhatsApp template approval + delivery webhook
- [ ] OTP/SMS vendor decision (docs/11) — BLOCKED on business input
- [ ] Try-on vendor decision — BLOCKED
- [ ] GA4 measurement_id/api_secret + consent tagging verified
- [ ] Company-stock settlement rules — open business decision
- [ ] Migration 0822/0823/0824 applied in target env (code-reviewed only)
- [ ] `cargo run -p dr-api -- check-invariants` clean post-migrate
