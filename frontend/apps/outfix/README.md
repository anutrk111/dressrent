# Outfix — Specimen Fashion Rental Site

Fresh-design full-stack specimen built from reverse-engineered rental-app materials
(extracted APK evidence on the Desktop). Local demo only — **do not deploy publicly**:
product names, images and the Outfix logo are extracted proprietary assets.

## Stack

- **Frontend:** Next.js 16 App Router (`apps/outfix` in the dressrent pnpm workspace)
- **Backend:** Rust axum + sqlx at `apps/outfix/backend/` (port 8788)
- **Database:** PostgreSQL `outfix` DB on the shared `dressrent-dev-postgres`
  docker container (port 55432)

## Run

```bash
# 1. Backend (first run migrates + seeds 16 products from seed-data/)
cd apps/outfix/backend   # from repo root
cp .env.example .env   # set DATABASE_URL, OUTFIX_ADMIN_KEY, JWT_SECRET
cargo run               # listens on :8788

# 2. Frontend
cd ~/Desktop/dressrent
pnpm install
pnpm --filter @dressrent/outfix dev   # http://localhost:3400
```

Admin console: http://localhost:3400/admin — passcode = `OUTFIX_ADMIN_KEY`
(dev default `outfix-admin`).

## Demo boundaries

Payments and customer OTP are **simulated** and labelled as such. Admin auth is
a single env passcode issuing a 12h JWT — specimen-grade, not production
security. No real provider credentials exist.

## API surface

Public: `GET /api/v1/catalog`, `GET /api/v1/categories`,
`GET /api/v1/products/{slug}`, `POST /api/v1/orders`, `GET /api/v1/orders/{id}`.

Admin (Bearer JWT): `POST /api/v1/admin/login`, `GET /api/v1/admin/dashboard`,
`GET|POST /api/v1/admin/products`, `PUT /api/v1/admin/products/{id}`,
`GET /api/v1/admin/orders`, `PATCH /api/v1/admin/orders/{id}/status`,
`GET /api/v1/admin/deposits`, `POST /api/v1/admin/deposits/{id}/settle`.
