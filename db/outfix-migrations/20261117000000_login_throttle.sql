CREATE TABLE IF NOT EXISTS admin_login_attempts (
    bucket text PRIMARY KEY,
    fails integer NOT NULL DEFAULT 0,
    window_start timestamptz NOT NULL
);
CREATE INDEX IF NOT EXISTS admin_login_attempts_window ON admin_login_attempts (window_start);
