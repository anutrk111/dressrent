-- Desk bookings are entered in ops. Website rows stay the Enquire now path.
ALTER TABLE dress_bookings
    ADD COLUMN source text NOT NULL DEFAULT 'website'
        CHECK (source IN ('website', 'desk'));
