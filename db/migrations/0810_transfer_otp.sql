-- CR-2-07 Phase A: idempotent transfer OTP — one live challenge per
-- (task, manifest) so repeat requests return the same challenge.
CREATE UNIQUE INDEX otp_challenges_transfer_live
    ON otp_challenges (transfer_id, manifest_hash)
    WHERE purpose = 'TRANSFER' AND consumed_at IS NULL;
