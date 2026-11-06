CREATE TABLE variants (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    listing_id uuid NOT NULL REFERENCES listings (id),
    size_label text NOT NULL,
    measurements jsonb NOT NULL DEFAULT '{}',
    UNIQUE (listing_id, size_label)
);
CREATE TABLE garment_units (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    variant_id uuid NOT NULL REFERENCES variants (id),
    serial text NOT NULL UNIQUE,
    custody text NOT NULL DEFAULT 'OWNER'
        CHECK (custody IN ('OWNER', 'COMPANY', 'CLEANER', 'STAFF_IN_TRANSIT', 'CUSTOMER')),
    readiness text NOT NULL DEFAULT 'AWAITING_COLLECTION'
        CHECK (readiness IN ('AWAITING_COLLECTION', 'CLEANING', 'READY', 'IN_USE', 'INSPECTION', 'REPAIR', 'RETIRED')),
    condition_revision integer NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX garment_units_variant ON garment_units (variant_id);
