-- Session send-attempt scheduling (distinct from message delivery timestamps).
ALTER TABLE whatsapp_session_pacing
    ADD COLUMN IF NOT EXISTS next_send_after timestamptz;

ALTER TABLE whatsapp_outbound_messages
    ADD COLUMN IF NOT EXISTS send_attempt_at timestamptz,
    ADD COLUMN IF NOT EXISTS http_completed_at timestamptz;

CREATE INDEX IF NOT EXISTS whatsapp_outbound_session_fifo_idx
    ON whatsapp_outbound_messages (session_name, created_at, id)
    WHERE state IN ('QUEUED', 'PAUSED');