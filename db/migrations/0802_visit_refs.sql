-- INV-03 fix: a physical visit can be referenced by several checkouts, and a
-- visit_key must be reusable after expiry. Move holder references to a join
-- table and replace the blanket unique with a partial active index.
CREATE TABLE capacity_reservation_refs (
    reservation_id uuid NOT NULL REFERENCES capacity_reservations (id),
    holder_id uuid NOT NULL,
    state text NOT NULL DEFAULT 'HELD' CHECK (state IN ('HELD', 'CONFIRMED', 'RELEASED')),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (reservation_id, holder_id)
);
ALTER TABLE capacity_reservations DROP CONSTRAINT IF EXISTS capacity_reservations_slot_id_visit_key_key;
INSERT INTO capacity_reservation_refs (reservation_id, holder_id, state)
    SELECT id, holder_id,
           CASE state WHEN 'CONFIRMED' THEN 'CONFIRMED' WHEN 'HELD' THEN 'HELD' ELSE 'RELEASED' END
    FROM capacity_reservations WHERE holder_id IS NOT NULL;
ALTER TABLE capacity_reservations ALTER COLUMN holder_id DROP NOT NULL;
CREATE UNIQUE INDEX capacity_reservations_active_key
    ON capacity_reservations (slot_id, visit_key) WHERE state IN ('HELD', 'CONFIRMED');
