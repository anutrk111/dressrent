# Controlled WhatsApp garment TRANSFER OTP (not production)

Run only in an approved window. **Do not** leave `WAHA_TRANSFER_OTP=true` for general production traffic.

## Preconditions

- WAHA `outfixx-main` = **WORKING**
- Migration **831** applied via `dr-api migrate` → `MIGRATIONS_CURRENT`
- Test **owner**, **FIELD_STAFF** user, **PICKUP** task, manifest/custody fixtures (see `cr2_staff_otp` / `pickup_fixture`)
- Authorized WhatsApp recipient (test handset only)

## Window (operators)

1. Backup: `pg_dump` + copy `/etc/outfix/api.env`.
2. Set `WAHA_TRANSFER_OTP=true` and restart `outfix-api` only for the window.
3. Staff password-login → `POST /api/v1/staff-tasks/{id}/transfer-otp` with `{"to_custody":"CUSTOMER"}` (or route-appropriate custody).
4. Confirm `whatsapp_outbound_messages.purpose='TRANSFER_OTP'` → **SENT** and `otp_challenges.delivery_state` progression (never log OTP or phone).
5. Complete handover with correct code; exercise wrong code, replay, resend cap, manifest mismatch (mirror `cr2_staff_otp`).
6. Revert `WAHA_TRANSFER_OTP=false`, restart API, verify `POST /api/v1/auth/otp/request` still **200**.

## Regression substitute (CI / local)

`cargo test -p dr-api --features db-tests --test cr2_staff_otp` (13 tests) with `OTP_ADAPTER=mock` — required before any prod flag toggle.