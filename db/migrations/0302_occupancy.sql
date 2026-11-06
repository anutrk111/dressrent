CREATE TABLE buffer_policy_versions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    revision integer NOT NULL DEFAULT 1,
    prep_hours integer NOT NULL DEFAULT 24,
    clean_hours integer NOT NULL DEFAULT 48,
    maintenance_hours integer NOT NULL DEFAULT 0,
    effective_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO buffer_policy_versions (revision) VALUES (1);

-- One occupancy table for reservations and blocks so a single exclusion
-- constraint protects against overlaps (docs/04). State is stored, never
-- derived from now(), inside the predicate.
CREATE TABLE unit_occupancy (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    unit_id uuid NOT NULL REFERENCES garment_units (id),
    kind text NOT NULL DEFAULT 'RESERVATION' CHECK (kind IN ('RESERVATION', 'BLOCK')),
    occupied_range tstzrange NOT NULL,
    rental_range tstzrange,
    state text NOT NULL DEFAULT 'HELD'
        CHECK (state IN ('HELD', 'CONFIRMED', 'EXPIRED', 'RELEASED', 'ACTIVE_BLOCK')),
    holder_type text,
    holder_id uuid,
    expires_at timestamptz,
    revision integer NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT now(),
    EXCLUDE USING gist (unit_id WITH =, occupied_range WITH &&)
        WHERE (state IN ('HELD', 'CONFIRMED', 'ACTIVE_BLOCK'))
);
CREATE INDEX unit_occupancy_holder ON unit_occupancy (holder_id) WHERE holder_id IS NOT NULL;
