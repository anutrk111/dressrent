# WAHA / API rollback (Outfix VPS)

## API only (WAHA queue + migration 0830)

1. Restore previous binary: keep a copy before deploy, e.g. `cp /opt/outfix-api/dr-api /opt/outfix-api/dr-api.bak.$(date +%Y%m%d)`.
2. Roll back binary: `install -m 755 /opt/outfix-api/dr-api.bak.YYYYMMDD /opt/outfix-api/dr-api`
3. In `/etc/outfix/api.env` remove or comment: `WAHA_*` keys; set nothing that enables transfer WhatsApp.
4. `systemctl restart outfix-api`
5. Migration 0830 is additive (new tables only). Roll back code without dropping tables is safe.

## WAHA container

```bash
cd /opt/outfixx/waha
docker compose stop    # leaves Outfix nginx/api untouched
```

Restore: `docker compose up -d`

## Sessions backup

```bash
cd /opt/outfixx/waha
tar czf "/root/waha-sessions-$(date +%Y%m%d%H%M).tgz" sessions media
```