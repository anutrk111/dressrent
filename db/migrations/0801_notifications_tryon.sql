-- WhatsApp notifications ride the existing outbox (mock adapter now).
CREATE TABLE notification_templates (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    key text NOT NULL UNIQUE,
    channel text NOT NULL DEFAULT 'WHATSAPP' CHECK (channel IN ('WHATSAPP', 'SMS')),
    body text NOT NULL,
    active boolean NOT NULL DEFAULT true
);
INSERT INTO notification_templates (key, body) VALUES
    ('otp.login', 'Your DressRent verification code.'),
    ('booking.confirmed', 'Your booking is confirmed.'),
    ('delivery.scheduled', 'Your delivery is scheduled.'),
    ('return.reminder', 'Please return your rental.'),
    ('payout.initiated', 'Your payout has been initiated.');

CREATE TABLE notification_queue (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    template_key text NOT NULL REFERENCES notification_templates (key),
    recipient_user_id uuid NOT NULL REFERENCES users (id),
    payload jsonb NOT NULL DEFAULT '{}',
    state text NOT NULL DEFAULT 'QUEUED'
        CHECK (state IN ('QUEUED', 'SENT', 'FAILED')),
    created_at timestamptz NOT NULL DEFAULT now(),
    sent_at timestamptz
);
-- Virtual try-on: admin-controlled, quota-limited, retention-deleted (O-13).
CREATE TABLE tryon_quota (
    user_id uuid PRIMARY KEY REFERENCES users (id),
    used integer NOT NULL DEFAULT 0 CHECK (used >= 0),
    limit_count integer NOT NULL DEFAULT 3
);
CREATE TABLE tryon_sessions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id uuid NOT NULL REFERENCES users (id),
    source_media_id uuid NOT NULL REFERENCES media_assets (id),
    listing_id uuid REFERENCES listings (id),
    state text NOT NULL DEFAULT 'QUEUED'
        CHECK (state IN ('QUEUED', 'RENDERED', 'EXPIRED', 'DELETED')),
    render_media_id uuid REFERENCES media_assets (id),
    retention_until timestamptz NOT NULL DEFAULT now() + interval '7 days',
    created_at timestamptz NOT NULL DEFAULT now()
);
