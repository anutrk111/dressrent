CREATE TABLE listings (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    application_id uuid NOT NULL UNIQUE REFERENCES listing_applications (id),
    partner_profile_id uuid NOT NULL REFERENCES partner_profiles (id),
    category_id uuid NOT NULL REFERENCES categories (id),
    design_id uuid REFERENCES designs (id),
    publication_state text NOT NULL DEFAULT 'ACTIVE'
        CHECK (publication_state IN ('ACTIVE', 'PAUSED', 'EXPIRING', 'EXPIRED_DELISTED', 'SUSPENDED')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE listing_terms (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    listing_id uuid NOT NULL REFERENCES listings (id),
    revision integer NOT NULL DEFAULT 1,
    rent_paise bigint NOT NULL,
    deposit_paise bigint NOT NULL,
    owner_share_bps integer NOT NULL,
    daily_late_paise bigint NOT NULL DEFAULT 0,
    rounding_policy text NOT NULL DEFAULT 'CEIL_DAY',
    agreement_id uuid NOT NULL REFERENCES agreement_versions (id),
    UNIQUE (listing_id, revision)
);
CREATE TABLE listing_commitments (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    listing_id uuid NOT NULL REFERENCES listings (id),
    term_no integer NOT NULL DEFAULT 1,
    start_at timestamptz NOT NULL,
    end_at timestamptz NOT NULL,
    state text NOT NULL DEFAULT 'ACTIVE' CHECK (state IN ('ACTIVE', 'EXPIRED')),
    accepted_offer_id uuid NOT NULL REFERENCES offers (id),
    UNIQUE (listing_id, term_no)
);
CREATE INDEX listing_commitments_listing ON listing_commitments (listing_id);
CREATE TABLE renewal_requests (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    commitment_id uuid NOT NULL REFERENCES listing_commitments (id),
    actor_user_id uuid NOT NULL REFERENCES users (id),
    state text NOT NULL DEFAULT 'ACCEPTED' CHECK (state IN ('PENDING', 'ACCEPTED', 'DECLINED')),
    requested_at timestamptz NOT NULL DEFAULT now(),
    decided_at timestamptz
);
