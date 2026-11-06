CREATE TABLE listing_applications (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    partner_profile_id uuid NOT NULL REFERENCES partner_profiles (id),
    category_id uuid NOT NULL REFERENCES categories (id),
    submitted_by uuid NOT NULL REFERENCES users (id),
    state text NOT NULL DEFAULT 'DRAFT' CHECK (state IN (
        'DRAFT', 'SUBMITTED', 'NEEDS_INFORMATION', 'VALUATION_PENDING',
        'OFFERED', 'OWNER_ACCEPTED', 'COMPLIANCE_PENDING', 'APPROVAL_PENDING',
        'APPROVED', 'REJECTED', 'WITHDRAWN')),
    evidence jsonb NOT NULL DEFAULT '[]',
    revision integer NOT NULL DEFAULT 1,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX listing_applications_partner ON listing_applications (partner_profile_id);

CREATE TABLE condition_reports (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    application_id uuid NOT NULL REFERENCES listing_applications (id),
    type text NOT NULL DEFAULT 'BASELINE',
    revision integer NOT NULL DEFAULT 1,
    media jsonb NOT NULL DEFAULT '[]',
    notes text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE valuation_reports (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    application_id uuid NOT NULL REFERENCES listing_applications (id),
    version integer NOT NULL DEFAULT 1,
    valuation_paise bigint NOT NULL CHECK (valuation_paise >= 0),
    condition_report_id uuid REFERENCES condition_reports (id),
    created_by uuid NOT NULL REFERENCES users (id),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (application_id, version)
);

CREATE TABLE offers (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    application_id uuid NOT NULL REFERENCES listing_applications (id),
    version integer NOT NULL DEFAULT 1,
    rent_paise bigint NOT NULL CHECK (rent_paise > 0),
    deposit_paise bigint NOT NULL CHECK (deposit_paise >= 0),
    owner_share_bps integer NOT NULL CHECK (owner_share_bps BETWEEN 0 AND 10000),
    daily_late_paise bigint NOT NULL DEFAULT 0 CHECK (daily_late_paise >= 0),
    min_commitment_days integer NOT NULL DEFAULT 30 CHECK (min_commitment_days > 0),
    agreement_id uuid NOT NULL REFERENCES agreement_versions (id),
    expires_at timestamptz NOT NULL,
    state text NOT NULL DEFAULT 'OPEN'
        CHECK (state IN ('OPEN', 'ACCEPTED', 'SUPERSEDED', 'EXPIRED')),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (application_id, version)
);
CREATE TABLE offer_acceptances (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    offer_id uuid NOT NULL UNIQUE REFERENCES offers (id),
    actor_user_id uuid NOT NULL REFERENCES users (id),
    offer_hash bytea NOT NULL,
    agreement_hash bytea NOT NULL,
    accepted_at timestamptz NOT NULL DEFAULT now()
);
