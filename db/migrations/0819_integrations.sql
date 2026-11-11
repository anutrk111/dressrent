CREATE TABLE integration_configs (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  category text NOT NULL UNIQUE CHECK (category IN ('PAYMENT','PAYOUT','WHATSAPP','STORAGE','TRYON','OTP')),
  provider text NOT NULL,
  environment text NOT NULL CHECK (environment IN ('DEVELOPMENT','SANDBOX','LIVE')),
  settings jsonb NOT NULL DEFAULT '{}',        -- non-secret string values only
  secret_hints jsonb NOT NULL DEFAULT '{}',    -- {field: masked display string}
  secret_ciphertext bytea, secret_nonce bytea, key_id text,
  status text NOT NULL CHECK (status IN ('CONFIGURED_UNTESTED','TESTING','VERIFIED','ERROR')),
  enabled boolean NOT NULL DEFAULT false,
  revision bigint NOT NULL DEFAULT 1 CHECK (revision > 0),
  verified_revision bigint,
  last_test_at timestamptz, last_test_code text, last_test_message text, testing_started_at timestamptz,
  created_by uuid REFERENCES users (id), updated_by uuid REFERENCES users (id),
  created_at timestamptz NOT NULL DEFAULT now(), updated_at timestamptz NOT NULL DEFAULT now(),
  CHECK ((secret_ciphertext IS NULL) = (secret_nonce IS NULL) AND (secret_ciphertext IS NULL) = (key_id IS NULL)),
  CHECK (NOT enabled OR status IN ('CONFIGURED_UNTESTED','VERIFIED','TESTING')),
  CHECK (NOT (enabled AND environment = 'LIVE') OR (status IN ('VERIFIED','TESTING') AND verified_revision = revision))
);
INSERT INTO permissions (key, description) VALUES ('integrations.manage', 'Configure provider integrations and credentials');
INSERT INTO role_permissions (role_key, permission_key) VALUES ('ADMIN', 'integrations.manage');
