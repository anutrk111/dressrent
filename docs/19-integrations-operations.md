# Integrations operations (provider configuration)

The Ops Console `/integrations` page manages per-category provider
configuration (OTP, PAYMENT, PAYOUT, WHATSAPP, STORAGE, TRYON) through
`/api/v1/admin/integrations*` behind the `integrations.manage` permission.

## Secret storage

- Secrets (API keys, tokens, key secrets, webhook secrets) are sealed with
  AES-256-GCM (`crates/dr-integrations/src/secret_box.rs`). The associated
  data binds each ciphertext to `category + provider + environment`, so a
  ciphertext cannot be moved to a different row context.
- The API never returns secret values. Responses carry `secret_hints`
  (masked display strings) only; PUT semantics are keep (omit) / replace
  (string) / remove (null or empty). Changing provider or environment drops
  all stored secrets by design.
- Audit events (`integrations.create|update|delete|test|enable|disable`)
  record key names and non-secret setting names only — never values,
  ciphertext, URLs with credentials, or raw provider responses.

## Key provisioning

- `INTEGRATIONS_ENCRYPTION_KEY`: 64 hex chars (32 bytes). Required in
  staging/production by the startup guard; optional in development (writes
  and tests then fail `ENCRYPTION_KEY_UNAVAILABLE` while reads keep
  working). It must differ from `TOKEN_SIGNING_KEY`
  (`ENCRYPTION_KEY_REUSED` otherwise) — access tokens and stored secrets
  have independent blast radii.
- `INTEGRATIONS_ENCRYPTION_KEY_ID`: key id stamped on each row (default
  `k1`). `INTEGRATIONS_ENCRYPTION_KEY_PREVIOUS` / `_PREVIOUS_ID` hold the
  prior key during rotation so old rows still decrypt.

## Backup and rotation

- Back up `INTEGRATIONS_ENCRYPTION_KEY` (and `_PREVIOUS*`) in the same
  vault as `TOKEN_SIGNING_KEY`. Losing the key makes stored secrets
  unrecoverable — rows must be re-entered. The database alone is not
  sufficient to restore integrations.
- Rotate without downtime: set `_PREVIOUS` to the old key and
  `_PREVIOUS_ID` to its id, set the main key/id to the new values, restart,
  then run `cargo run -p dr-api -- rotate-integrations-key`. The command
  re-seals every row under keys the keyring can open and is idempotent.
  Afterwards the previous key can be dropped.
- Never log, audit, or return key material; startup failures use fixed
  codes (`INTEGRATION_CONFIG_UNREADABLE`, `INTEGRATION_CONFIG_INVALID`).

## Activation semantics

Saved configuration is bookkeeping until a real adapter ships. The runtime
view always reports the `*_ADAPTER` in use, whether the saved revision is
loaded, and `restart_required` when an enabled row changed after boot.
`release_ready` additionally requires an enabled, VERIFIED, LIVE,
non-mock row for OTP/PAYMENT/PAYOUT/WHATSAPP/STORAGE (and TRYON when the
feature is on) before a staging/production boot — the gate currently fails
closed because no real provider adapters exist yet (docs/11).
