-- P6 company-owned inventory: first-class ownership path separate from
-- partner offer acceptance. Partner fields become nullable ONLY for
-- COMPANY rows; PARTNER rows keep both required. No fabricated
-- partner_profile_id — company stock attributes to the platform itself.
ALTER TABLE listings ALTER COLUMN partner_profile_id DROP NOT NULL;
ALTER TABLE listings ALTER COLUMN application_id DROP NOT NULL;
ALTER TABLE listings
    ADD COLUMN ownership text NOT NULL DEFAULT 'PARTNER'
        CHECK (ownership IN ('PARTNER', 'COMPANY')),
    ADD COLUMN custody_note text,
    ADD COLUMN intake_reference text;
ALTER TABLE listings ADD CONSTRAINT listings_ownership_integrity CHECK (
    (ownership = 'PARTNER' AND partner_profile_id IS NOT NULL AND application_id IS NOT NULL)
    OR (ownership = 'COMPANY' AND partner_profile_id IS NULL)
);
-- Company stock enters as DRAFT pending publication review; partner
-- listings keep their existing ACTIVE-on-approval lifecycle.
ALTER TABLE listings DROP CONSTRAINT listings_publication_state_check;
ALTER TABLE listings ADD CONSTRAINT listings_publication_state_check
    CHECK (publication_state IN ('DRAFT','ACTIVE','PAUSED','EXPIRING','EXPIRED_DELISTED','SUSPENDED'));
CREATE INDEX listings_ownership ON listings (ownership) WHERE ownership = 'COMPANY';
