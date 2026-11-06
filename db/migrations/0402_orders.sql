CREATE TABLE orders (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    order_ref text NOT NULL UNIQUE,
    user_id uuid NOT NULL REFERENCES users (id),
    checkout_session_id uuid NOT NULL REFERENCES checkout_sessions (id),
    state text NOT NULL DEFAULT 'CONFIRMED'
        CHECK (state IN ('CONFIRMED', 'PARTIALLY_CANCELLED', 'CANCELLED', 'COMPLETED')),
    created_at timestamptz NOT NULL DEFAULT now()
);
-- Visits group same-address same-slot items into one physical visit (O-04 PROPOSED).
CREATE TABLE visits (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    slot_id uuid NOT NULL REFERENCES slot_instances (id),
    kind text NOT NULL CHECK (kind IN ('DELIVERY', 'PICKUP')),
    address_key text NOT NULL,
    address_snapshot jsonb NOT NULL DEFAULT '{}',
    state text NOT NULL DEFAULT 'SCHEDULED'
        CHECK (state IN ('SCHEDULED', 'COMPLETED', 'CANCELLED')),
    item_refcount integer NOT NULL DEFAULT 1 CHECK (item_refcount >= 0),
    UNIQUE (slot_id, address_key)
);
CREATE TABLE order_items (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    order_id uuid NOT NULL REFERENCES orders (id),
    unit_id uuid NOT NULL REFERENCES garment_units (id),
    term_revision integer NOT NULL DEFAULT 1,
    delivery_visit_id uuid REFERENCES visits (id),
    pickup_visit_id uuid REFERENCES visits (id),
    rental_range tstzrange NOT NULL,
    occupied_range tstzrange NOT NULL,
    rent_paise bigint NOT NULL CHECK (rent_paise >= 0),
    deposit_paise bigint NOT NULL CHECK (deposit_paise >= 0),
    state text NOT NULL DEFAULT 'CONFIRMED'
        CHECK (state IN ('CONFIRMED', 'FULFILLING', 'DELIVERED', 'RETURNED', 'SETTLED', 'CANCELLED')),
    item_revision integer NOT NULL DEFAULT 1
);
CREATE INDEX order_items_order ON order_items (order_id);
