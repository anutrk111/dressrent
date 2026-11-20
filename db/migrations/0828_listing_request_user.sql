-- The customer who sent the request. Older rows have no account.
ALTER TABLE listing_requests
    ADD COLUMN user_id uuid REFERENCES users (id);
CREATE INDEX listing_requests_user ON listing_requests (user_id);
