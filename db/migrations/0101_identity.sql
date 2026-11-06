CREATE TABLE users (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    mobile text NOT NULL UNIQUE,
    display_name text,
    status text NOT NULL DEFAULT 'ACTIVE' CHECK (status IN ('ACTIVE', 'SUSPENDED')),
    is_admin boolean NOT NULL DEFAULT false,
    admin_pin_hash bytea,
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE otp_challenges (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    purpose text NOT NULL CHECK (purpose IN ('LOGIN', 'ADMIN_FACTOR', 'TRANSFER')),
    subject_mobile text NOT NULL,
    transfer_id uuid,
    manifest_hash bytea,
    code_hash bytea NOT NULL,
    expires_at timestamptz NOT NULL,
    attempt_count integer NOT NULL DEFAULT 0 CHECK (attempt_count >= 0),
    max_attempts integer NOT NULL DEFAULT 5 CHECK (max_attempts > 0),
    consumed_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX otp_challenges_subject ON otp_challenges (subject_mobile, created_at);

CREATE TABLE sessions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id),
    family_id uuid NOT NULL,
    refresh_hash bytea NOT NULL UNIQUE,
    generation integer NOT NULL DEFAULT 0 CHECK (generation >= 0),
    expires_at timestamptz NOT NULL,
    rotated_to uuid REFERENCES sessions (id),
    revoked_at timestamptz,
    revoke_reason text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX sessions_user ON sessions (user_id);
