-- ID + password login for operations accounts (admin / staff).
-- Customers keep OTP-only login; only accounts provisioned with credentials
-- by an operator can use this path.
ALTER TABLE users
    ADD COLUMN login_id text UNIQUE
        CHECK (login_id IS NULL OR (login_id = lower(login_id) AND length(login_id) BETWEEN 3 AND 64)),
    ADD COLUMN password_hash text,
    ADD COLUMN password_updated_at timestamptz;

-- Durable brute-force state per login id (also tracks unknown ids so the
-- response and lockout behaviour cannot reveal which ids exist).
CREATE TABLE password_login_attempts (
    login_id text PRIMARY KEY,
    failures integer NOT NULL DEFAULT 0 CHECK (failures >= 0),
    window_start timestamptz NOT NULL DEFAULT now(),
    locked_until timestamptz
);
