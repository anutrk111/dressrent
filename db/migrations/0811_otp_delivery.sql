-- CR-2-07 review fixes: tracked delivery state for transfer OTPs and a
-- resend cap. delivery_state is NULL for non-TRANSFER challenges.
ALTER TABLE otp_challenges
    ADD COLUMN delivery_state text
        CHECK (delivery_state IS NULL OR delivery_state IN ('QUEUED', 'SENT', 'FAILED')),
    ADD COLUMN resend_no integer NOT NULL DEFAULT 0 CHECK (resend_no >= 0);
