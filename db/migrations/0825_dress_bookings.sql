-- Website "Enquire now" windows. These are not orders, payments, or listings.
CREATE TABLE dress_bookings (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    dress_id text NOT NULL,
    name text NOT NULL,
    size_label text NOT NULL,
    qty integer NOT NULL CHECK (qty BETWEEN 1 AND 3),
    start_date date NOT NULL,
    end_date date NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    CHECK (char_length(dress_id) BETWEEN 1 AND 40),
    CHECK (char_length(name) BETWEEN 1 AND 80),
    CHECK (char_length(size_label) BETWEEN 1 AND 40),
    CHECK (end_date > start_date)
);
CREATE INDEX dress_bookings_start ON dress_bookings (start_date);
