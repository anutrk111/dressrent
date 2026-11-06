CREATE TABLE carts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE cart_items (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    cart_id uuid NOT NULL REFERENCES carts (id) ON DELETE CASCADE,
    unit_id uuid NOT NULL REFERENCES garment_units (id),
    payload jsonb NOT NULL DEFAULT '{}'
);
CREATE TABLE quotes (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id),
    revision integer NOT NULL DEFAULT 1,
    items jsonb NOT NULL,
    total_rent_paise bigint NOT NULL,
    total_deposit_paise bigint NOT NULL,
    expires_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE checkout_sessions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id),
    quote_id uuid NOT NULL REFERENCES quotes (id),
    agreement_version_id uuid NOT NULL REFERENCES agreement_versions (id),
    state text NOT NULL DEFAULT 'HELD'
        CHECK (state IN ('HELD', 'CONFIRMED', 'EXPIRED', 'RELEASED', 'REFUND_PENDING', 'REFUNDED')),
    hold_expires_at timestamptz NOT NULL,
    revision integer NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX checkout_sessions_state ON checkout_sessions (state, hold_expires_at);
