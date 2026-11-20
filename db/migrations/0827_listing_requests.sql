-- Owner requests to list a piece kept at home. Not an order, payment, or listing.
CREATE TABLE listing_requests (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_name text NOT NULL,
    phone text NOT NULL,
    city text NOT NULL,
    outfit text NOT NULL,
    size_label text NOT NULL,
    note text NOT NULL DEFAULT '',
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (char_length(owner_name) BETWEEN 1 AND 80),
    CHECK (phone ~ '^[0-9]{10}$'),
    CHECK (char_length(city) BETWEEN 1 AND 40),
    CHECK (outfit IN ('Lehenga', 'Saree', 'Fusion wear', 'Sherwani', 'Bandhgala')),
    CHECK (char_length(size_label) BETWEEN 1 AND 40),
    CHECK (char_length(note) <= 400)
);
CREATE INDEX listing_requests_created ON listing_requests (created_at);
