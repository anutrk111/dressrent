-- Race-safe media upload claim (review fix): UPLOADING state + claim timestamp.
ALTER TABLE media_assets DROP CONSTRAINT media_assets_state_check;
ALTER TABLE media_assets ADD CONSTRAINT media_assets_state_check
    CHECK (state IN ('PENDING_UPLOAD','UPLOADING','UPLOADED','FINALIZED','QUARANTINED','DELETED'));
ALTER TABLE media_assets ADD COLUMN upload_claimed_at timestamptz;
ALTER TABLE media_assets ADD COLUMN upload_claim_token uuid;
