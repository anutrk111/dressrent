CREATE TABLE serviceable_pincodes (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    city_id uuid NOT NULL REFERENCES cities (id),
    pincode text NOT NULL,
    active boolean NOT NULL DEFAULT true,
    UNIQUE (city_id, pincode)
);
CREATE TABLE slot_templates (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    city_id uuid NOT NULL REFERENCES cities (id),
    kind text NOT NULL CHECK (kind IN ('DELIVERY', 'PICKUP')),
    start_time time NOT NULL,
    end_time time NOT NULL,
    active boolean NOT NULL DEFAULT true
);
CREATE TABLE slot_instances (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    city_id uuid NOT NULL REFERENCES cities (id),
    kind text NOT NULL CHECK (kind IN ('DELIVERY', 'PICKUP')),
    slot_range tstzrange NOT NULL,
    capacity integer NOT NULL CHECK (capacity > 0),
    reserved_count integer NOT NULL DEFAULT 0 CHECK (reserved_count >= 0),
    confirmed_count integer NOT NULL DEFAULT 0 CHECK (confirmed_count >= 0),
    CHECK (reserved_count + confirmed_count <= capacity),
    CHECK (lower(slot_range) < upper(slot_range))
);
CREATE INDEX slot_instances_range ON slot_instances (city_id, slot_range);
-- Capacity reservation keyed by visit (O-04 PROPOSED: one physical visit
-- per address per slot; grouped items share it via visit_key).
CREATE TABLE capacity_reservations (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    slot_id uuid NOT NULL REFERENCES slot_instances (id),
    visit_key text NOT NULL,
    state text NOT NULL DEFAULT 'HELD' CHECK (state IN ('HELD', 'CONFIRMED', 'EXPIRED', 'RELEASED')),
    holder_id uuid,
    expires_at timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (slot_id, visit_key)
);
