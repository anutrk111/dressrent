-- Cloth-owner Google identity. Phone stays required. Older rows have neither.
ALTER TABLE users ADD COLUMN email text;
ALTER TABLE users ADD COLUMN google_sub text;
ALTER TABLE users ADD CONSTRAINT users_email_shape CHECK (
    email IS NULL OR (
        char_length(email) BETWEEN 3 AND 120
        AND position('@' in email) > 1
        AND position(' ' in email) = 0
    )
);
ALTER TABLE users ADD CONSTRAINT users_google_sub_len CHECK (
    google_sub IS NULL OR char_length(google_sub) BETWEEN 1 AND 255
);
CREATE UNIQUE INDEX users_google_sub_unique ON users (google_sub) WHERE google_sub IS NOT NULL;

ALTER TABLE listing_requests ADD COLUMN email text;
ALTER TABLE listing_requests ADD COLUMN photo_media_id uuid REFERENCES media_assets (id);
ALTER TABLE listing_requests ADD CONSTRAINT listing_requests_email_len CHECK (
    email IS NULL OR char_length(email) <= 120
);
