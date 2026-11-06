CREATE TABLE payments (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    checkout_session_id uuid NOT NULL REFERENCES checkout_sessions (id),
    order_id uuid REFERENCES orders (id),
    provider_order_id text,
    provider_payment_id text,
    amount_paise bigint NOT NULL CHECK (amount_paise > 0),
    state text NOT NULL DEFAULT 'CREATED'
        CHECK (state IN ('CREATED', 'CAPTURED', 'REFUND_PENDING', 'REFUNDED', 'FAILED')),
    verified_by text CHECK (verified_by IN ('EVENT', 'RECONCILIATION')),
    captured_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (checkout_session_id)
);
CREATE TABLE payment_allocations (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    payment_id uuid NOT NULL REFERENCES payments (id),
    order_item_id uuid REFERENCES order_items (id),
    component text NOT NULL CHECK (component IN ('RENT', 'DEPOSIT')),
    allocated_paise bigint NOT NULL CHECK (allocated_paise >= 0),
    item_index integer
);
CREATE TABLE provider_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    provider text NOT NULL,
    event_id text NOT NULL,
    event_type text,
    payload_hash bytea NOT NULL,
    payload jsonb NOT NULL,
    processed_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (provider, event_id)
);
