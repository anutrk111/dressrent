-- CR-2-03: operational review queue — commitments affected by an admin
-- serviceability/policy change are flagged for review, not silently kept or
-- silently cancelled (AT-45).
CREATE TABLE ops_reviews (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind text NOT NULL CHECK (kind IN ('PINCODE_DISABLED', 'SLOT_CAPACITY', 'POLICY_CHANGE')),
    subject_id uuid NOT NULL,
    reason text NOT NULL,
    state text NOT NULL DEFAULT 'OPEN' CHECK (state IN ('OPEN', 'RESOLVED')),
    created_at timestamptz NOT NULL DEFAULT now(),
    resolved_at timestamptz,
    resolved_by uuid REFERENCES users (id)
);
CREATE INDEX ops_reviews_open ON ops_reviews (state) WHERE state = 'OPEN';
