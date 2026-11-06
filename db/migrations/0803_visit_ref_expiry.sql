-- CR-P0-01 stabilization (forward-only; 0802 is already applied on main).
-- 1) Each checkout's reference carries its OWN expiry, so a session that
--    joined a shared visit is not expired by the creator's deadline.
ALTER TABLE capacity_reservation_refs ADD COLUMN IF NOT EXISTS expires_at timestamptz;
UPDATE capacity_reservation_refs ref
   SET expires_at = r.expires_at
  FROM capacity_reservations r
 WHERE r.id = ref.reservation_id AND ref.expires_at IS NULL;
-- 2) A cancelled/completed physical visit must not block reuse of its key.
ALTER TABLE visits DROP CONSTRAINT IF EXISTS visits_slot_id_address_key_key;
CREATE UNIQUE INDEX IF NOT EXISTS visits_active_key
    ON visits (slot_id, address_key) WHERE state = 'SCHEDULED';
