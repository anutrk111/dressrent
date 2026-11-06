-- Customer-purpose submissions are gated by post-payment eligibility (P5,
-- docs/10 section 8). Supplier-purpose submissions arrive with partner
-- applications (P2). No P1 endpoint creates submissions; tables land now so
-- later phases only add referencing columns and services.
CREATE TABLE identity_submissions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id),
    purpose text NOT NULL CHECK (purpose IN ('CUSTOMER_BOOKING', 'SUPPLIER_APPLICATION')),
    revision integer NOT NULL CHECK (revision > 0),
    media_id uuid REFERENCES media_assets (id),
    status text NOT NULL DEFAULT 'PENDING_REVIEW'
        CHECK (status IN ('PENDING_REVIEW', 'APPROVED', 'REJECTED')),
    trigger_order_id uuid,
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (user_id, purpose, revision)
);
CREATE TABLE verification_decisions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    submission_id uuid NOT NULL REFERENCES identity_submissions (id),
    reviewer_user_id uuid NOT NULL REFERENCES users (id),
    decision text NOT NULL CHECK (decision IN ('APPROVED', 'REJECTED')),
    reason text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE customer_verification (
    user_id uuid PRIMARY KEY REFERENCES users (id),
    approved_submission_id uuid NOT NULL REFERENCES identity_submissions (id),
    approved_at timestamptz NOT NULL DEFAULT now()
);
