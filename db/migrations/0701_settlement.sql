-- Return inspection → deductions → settlement → payouts (docs/03, BR-51..56).
CREATE TABLE inspections (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    order_item_id uuid NOT NULL REFERENCES order_items (id),
    inspector_id uuid NOT NULL REFERENCES users (id),
    outcome text NOT NULL CHECK (outcome IN ('CLEAN', 'DAMAGED', 'MISSING_PART', 'NOT_RETURNED')),
    evidence jsonb NOT NULL DEFAULT '[]',
    notes text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE deductions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    inspection_id uuid NOT NULL REFERENCES inspections (id),
    component text NOT NULL CHECK (component IN ('LATE_FEE', 'REPAIR', 'CLEANING', 'NON_RETURN')),
    paise bigint NOT NULL CHECK (paise >= 0)
);
-- Owner-level settlement of one order item (BR-51): earned rent share minus
-- deductions allocated per component.
CREATE TABLE settlements (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    order_item_id uuid NOT NULL UNIQUE REFERENCES order_items (id),
    owner_id uuid NOT NULL REFERENCES partner_profiles (id),
    owner_share_paise bigint NOT NULL,
    company_share_paise bigint NOT NULL,
    deductions_paise bigint NOT NULL DEFAULT 0,
    owner_payable_paise bigint NOT NULL,
    state text NOT NULL DEFAULT 'OPEN' CHECK (state IN ('OPEN', 'PAID', 'VOID')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE deduction_allocations (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    deduction_id uuid NOT NULL REFERENCES deductions (id),
    component text NOT NULL,
    paise bigint NOT NULL CHECK (paise >= 0)
);
CREATE TABLE payouts (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_ref text NOT NULL UNIQUE,
    owner_id uuid NOT NULL REFERENCES partner_profiles (id),
    settlement_id uuid REFERENCES settlements (id),
    amount_paise bigint NOT NULL CHECK (amount_paise > 0),
    state text NOT NULL DEFAULT 'RESERVED'
        CHECK (state IN ('RESERVED', 'EXECUTING', 'UNKNOWN', 'COMPLETED', 'FAILED')),
    provider_payout_id text,
    created_at timestamptz NOT NULL DEFAULT now()
);
INSERT INTO permissions (key, description) VALUES
    ('inspection.review', 'Record return inspections and deductions'),
    ('payout.execute', 'Initiate owner payouts');
INSERT INTO role_permissions (role_key, permission_key)
    SELECT 'ADMIN', key FROM permissions WHERE key IN ('inspection.review', 'payout.execute');
