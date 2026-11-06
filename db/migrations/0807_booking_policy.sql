-- CR-P0-05: admin-configurable booking guardrails (single row).
-- hold_secs (BR-27) and horizon_days (BR-24) carry the CONFIRMED defaults.
-- Lead time and maximum rental have no confirmed default (BR-24/25: admin
-- defined), so 0 / NULL mean "not constrained" and the row stays provisional.
CREATE TABLE booking_policy (
    id boolean PRIMARY KEY DEFAULT true CHECK (id),
    revision integer NOT NULL DEFAULT 1,
    hold_secs integer NOT NULL DEFAULT 600 CHECK (hold_secs BETWEEN 60 AND 3600),
    horizon_days integer NOT NULL DEFAULT 30 CHECK (horizon_days > 0),
    min_lead_minutes integer NOT NULL DEFAULT 0 CHECK (min_lead_minutes >= 0),
    max_rental_days integer CHECK (max_rental_days IS NULL OR max_rental_days > 0),
    provisional boolean NOT NULL DEFAULT true,
    updated_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO booking_policy DEFAULT VALUES;
