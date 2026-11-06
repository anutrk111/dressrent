-- CR-2-02: durable worker state for notifications, try-on renders and payouts.
-- notification_queue/tryon_sessions rows are their own durable records
-- (non-financial); payouts get the refund-style provider_commands link
-- because a lost UPI response must never pay an owner twice (AT-36).
ALTER TABLE notification_queue
    ADD COLUMN IF NOT EXISTS attempts integer NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS last_error text;

ALTER TABLE tryon_sessions
    DROP CONSTRAINT IF EXISTS tryon_sessions_state_check,
    ADD COLUMN IF NOT EXISTS provider_reference text,
    ADD COLUMN IF NOT EXISTS attempts integer NOT NULL DEFAULT 0;
ALTER TABLE tryon_sessions
    ADD CONSTRAINT tryon_sessions_state_check
        CHECK (state IN ('QUEUED', 'RENDERED', 'EXPIRED', 'DELETED', 'FAILED'));

ALTER TABLE payouts
    ADD COLUMN IF NOT EXISTS provider_command_id uuid REFERENCES provider_commands (id),
    ADD COLUMN IF NOT EXISTS attempts integer NOT NULL DEFAULT 0,
    ADD COLUMN IF NOT EXISTS last_error text,
    ADD COLUMN IF NOT EXISTS updated_at timestamptz NOT NULL DEFAULT now();

-- Hard backstop for the order.confirmed fan-out dedupe (one booking
-- confirmation per order per customer even under concurrent dispatch).
CREATE UNIQUE INDEX IF NOT EXISTS notification_booking_confirmed_once
    ON notification_queue (recipient_user_id, (payload ->> 'order_id'))
    WHERE template_key = 'booking.confirmed';
