-- P0-03: durable admin second-factor state. One row per factor challenge
-- (the consumed login OTP challenge id carried in the factor token jti).
CREATE TABLE admin_factor_attempts (
    challenge_id uuid PRIMARY KEY,
    user_id uuid NOT NULL REFERENCES users (id),
    attempt_count integer NOT NULL DEFAULT 0 CHECK (attempt_count >= 0),
    consumed_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    last_attempt_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX admin_factor_attempts_user ON admin_factor_attempts (user_id, last_attempt_at);
