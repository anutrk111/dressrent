CREATE TABLE categories (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    parent_id uuid REFERENCES categories (id),
    name text NOT NULL UNIQUE,
    measurement_rules jsonb NOT NULL DEFAULT '{}'
);
INSERT INTO categories (name, measurement_rules) VALUES
    ('Sherwani', '{"required_photos":4,"measurement_photo":true}'),
    ('Lehenga', '{"required_photos":4,"measurement_photo":true}'),
    ('Suit', '{"required_photos":3,"measurement_photo":true}');

CREATE TABLE designs (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    category_id uuid NOT NULL REFERENCES categories (id),
    name text NOT NULL,
    UNIQUE (category_id, name)
);

CREATE TABLE agreement_versions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind text NOT NULL CHECK (kind IN ('SUPPLIER', 'CUSTOMER')),
    version text NOT NULL,
    body_hash bytea NOT NULL,
    effective_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (kind, version)
);
INSERT INTO agreement_versions (kind, version, body_hash) VALUES
    ('SUPPLIER', 'v1', decode('9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08', 'hex')),
    ('CUSTOMER', 'v1', decode('9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08', 'hex'));
