CREATE TABLE media_assets (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_user_id uuid NOT NULL REFERENCES users (id),
    purpose text NOT NULL,
    storage_key text NOT NULL UNIQUE,
    classification text NOT NULL
        CHECK (classification IN ('PUBLIC', 'PRIVATE', 'IDENTITY', 'EVIDENCE')),
    declared_mime text,
    detected_mime text,
    size_bytes bigint,
    state text NOT NULL DEFAULT 'PENDING_UPLOAD'
        CHECK (state IN ('PENDING_UPLOAD', 'UPLOADED', 'FINALIZED', 'QUARANTINED', 'DELETED')),
    retention_deadline timestamptz,
    created_at timestamptz NOT NULL DEFAULT now(),
    finalized_at timestamptz
);
CREATE INDEX media_assets_owner ON media_assets (owner_user_id);
