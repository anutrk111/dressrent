CREATE TABLE partner_profiles (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    type text NOT NULL CHECK (type IN ('INDIVIDUAL', 'BOUTIQUE', 'COMPANY')),
    owner_user_id uuid REFERENCES users (id),
    display_name text NOT NULL DEFAULT '',
    status text NOT NULL DEFAULT 'ACTIVE' CHECK (status IN ('ACTIVE', 'SUSPENDED')),
    created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE boutiques (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    partner_profile_id uuid NOT NULL UNIQUE REFERENCES partner_profiles (id),
    city_id uuid REFERENCES cities (id),
    status text NOT NULL DEFAULT 'PENDING_APPROVAL'
        CHECK (status IN ('PENDING_APPROVAL', 'APPROVED', 'SUSPENDED')),
    created_at timestamptz NOT NULL DEFAULT now()
);
