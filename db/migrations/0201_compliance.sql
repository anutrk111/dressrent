CREATE TABLE registration_applications (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    applicant_user_id uuid NOT NULL REFERENCES users (id),
    type text NOT NULL CHECK (type IN ('INDIVIDUAL', 'BOUTIQUE')),
    boutique_name text,
    documents jsonb NOT NULL DEFAULT '[]',
    state text NOT NULL DEFAULT 'DRAFT'
        CHECK (state IN ('DRAFT', 'SUBMITTED', 'NEEDS_INFORMATION', 'APPROVED', 'REJECTED')),
    revision integer NOT NULL DEFAULT 1,
    partner_profile_id uuid REFERENCES partner_profiles (id),
    decision_reason text,
    created_at timestamptz NOT NULL DEFAULT now(),
    decided_at timestamptz
);
CREATE TABLE compliance_requirements (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    revision integer NOT NULL DEFAULT 1,
    subject text NOT NULL,
    required jsonb NOT NULL DEFAULT '[]',
    effective_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (subject, revision)
);
CREATE TABLE document_reviews (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    application_id uuid NOT NULL REFERENCES registration_applications (id),
    document_key text NOT NULL,
    media_id uuid REFERENCES media_assets (id),
    status text NOT NULL DEFAULT 'PENDING'
        CHECK (status IN ('PENDING', 'ACCEPTED', 'REJECTED')),
    reviewer_user_id uuid REFERENCES users (id),
    reason text,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (application_id, document_key)
);

INSERT INTO permissions (key, description) VALUES
    ('valuation.review', 'Assess evidence and record valuations'),
    ('catalog.manage', 'Manage company inventory and catalog data');
INSERT INTO role_permissions (role_key, permission_key)
    SELECT 'ADMIN', key FROM permissions WHERE key IN ('valuation.review', 'catalog.manage');
