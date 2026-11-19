-- Durable WhatsApp outbound queue (WAHA pacing + idempotency).
CREATE TABLE whatsapp_session_pacing (
    session_name text PRIMARY KEY,
  last_sent_at timestamptz,
  paused_until timestamptz,
  updated_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE whatsapp_outbound_messages (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    idempotency_key text NOT NULL UNIQUE,
    session_name text NOT NULL,
    recipient_e164 text NOT NULL,
    body text NOT NULL,
    purpose text NOT NULL CHECK (purpose IN ('TRANSFER_OTP', 'TEST')),
    state text NOT NULL DEFAULT 'QUEUED' CHECK (state IN ('QUEUED', 'SENDING', 'SENT', 'FAILED', 'PAUSED')),
    attempts int NOT NULL DEFAULT 0,
    max_attempts int NOT NULL DEFAULT 5,
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    last_error text,
    provider_message_id text,
    context jsonb NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now(),
    sent_at timestamptz
);

CREATE INDEX whatsapp_outbound_due_idx ON whatsapp_outbound_messages (next_attempt_at)
    WHERE state IN ('QUEUED', 'PAUSED');

INSERT INTO whatsapp_session_pacing (session_name) VALUES ('outfixx-main')
    ON CONFLICT (session_name) DO NOTHING;