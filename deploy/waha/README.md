# Outfixx WAHA (WhatsApp HTTP API)

Isolated Docker deployment under `/opt/outfixx/waha` on the VPS. Binds **127.0.0.1:3000** only — not exposed on the public internet.

## First-time setup (server)

```bash
sudo mkdir -p /opt/outfixx/waha
sudo rsync -a deploy/waha/ /opt/outfixx/waha/   # from dressrent checkout
cd /opt/outfixx/waha
chmod +x scripts/*.sh
./scripts/generate-env.sh
docker compose pull
docker compose up -d
./scripts/pair-outfixx-main.sh
```

## QR pairing (secure)

**Preferred (ops console):** Sign in to the admin app with `integrations.manage`, open **Settings → WhatsApp setting**, choose **Start / refresh pairing**, and scan the on-screen QR when status is **Scan QR to connect**. The browser never talks to WAHA directly; dr-api proxies QR bytes from `127.0.0.1:3000`.

**SSH fallback:**

1. On your laptop:

   ```bash
   ssh -L 13000:127.0.0.1:3000 -i ~/.ssh/id_ed25519 root@<VPS_IP>
   ```

2. Open **http://127.0.0.1:13000/dashboard** and sign in with credentials from `/opt/outfixx/waha/.env` (`WAHA_DASHBOARD_*`), **or** copy `qr.png` from the server with `scp` (file mode 600).

3. WhatsApp on the phone → **Linked devices** → scan QR.

4. Check: `./scripts/health.sh` → `session_status:WORKING`.

## Session persistence

- `./sessions` and `./media` volumes map to host paths — survive `docker compose restart`.
- Backup: `tar czf waha-sessions-backup.tgz sessions media` while container is stopped or quiesced.

## Outfixx backend (optional, not live until configured)

Set on the API host only when WAHA is **WORKING** (do not enable before pairing):

| Variable | Purpose |
|----------|---------|
| `WAHA_BASE_URL` | `http://127.0.0.1:3000` |
| `WAHA_API_KEY` | Same as WAHA `.env` |
| `WAHA_SESSION_NAME` | `outfixx-main` |
| `WAHA_TRANSFER_OTP=true` | Enqueue garment transfer OTPs via WhatsApp |
| `WAHA_MESSAGE_DELAY_MIN_MS` | `5000` |
| `WAHA_MESSAGE_DELAY_MAX_MS` | `7000` |
| `WAHA_QUEUE_RUNNER` | `api` on VPS (only `outfix-api`); set `worker` when `dr-worker` runs and remove API loop |
| `WAHA_TRANSFER_OTP` | `false` until E2E garment transfer OTP passes |

Transfer OTP text is defined in Rust (`whatsapp_outbound::transfer_otp_message`). Customer **LOGIN** OTP stays on `OTP_ADAPTER` — not WAHA.

### Pacing (send-attempt scheduling)

- The queue schedules **send attempts** (HTTP to WAHA), not WhatsApp delivery receipts.
- `whatsapp_session_pacing.next_send_after` is set at **attempt start** with a new random delay in `[WAHA_MESSAGE_DELAY_MIN_MS, WAHA_MESSAGE_DELAY_MAX_MS]` (default 5000–7000).
- The API runner sleeps until `next_send_after` or the next deferred retry (`next_wake_at`) instead of polling every second.
- `send_attempt_at` = HTTP start (transaction commit before WAHA call); `sent_at` / `http_completed_at` = after WAHA accepts the message.
- **Target:** consecutive **attempt-start** intervals in the configured range. **Observed** intervals can include WAHA network latency; `sent_at` gaps are not used for pacing verification.

## Health / recovery

```bash
./scripts/health.sh
docker compose restart waha
./scripts/pair-outfixx-main.sh   # refresh QR if SCAN_QR_CODE
```

## Test message

```bash
./scripts/test-message.sh 9198XXXXXXX   # digits only, authorised test number
```

Admin API (when backend wired): `POST /api/v1/admin/waha/test` with `integrations.manage`.