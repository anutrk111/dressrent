CREATE EXTENSION IF NOT EXISTS pgcrypto;
CREATE EXTENSION IF NOT EXISTS btree_gist;

CREATE TABLE cities (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    name text NOT NULL UNIQUE,
    timezone text NOT NULL,
    active boolean NOT NULL DEFAULT false
);
INSERT INTO cities (name, timezone, active) VALUES ('Raipur', 'Asia/Kolkata', true);

CREATE TABLE audit_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    actor_id uuid,
    event_type text NOT NULL,
    aggregate_id uuid,
    payload jsonb NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE FUNCTION reject_audit_mutation() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'AUDIT_APPEND_ONLY';
END;
$$;
CREATE TRIGGER audit_append_only BEFORE UPDATE OR DELETE OR TRUNCATE ON audit_events
FOR EACH STATEMENT EXECUTE FUNCTION reject_audit_mutation();

CREATE TABLE outbox_events (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    event_type text NOT NULL,
    payload jsonb NOT NULL,
    state text NOT NULL DEFAULT 'PENDING' CHECK (state IN ('PENDING','PROCESSING','DONE','DEAD')),
    attempts integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    lease_until timestamptz,
    lease_token uuid,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX outbox_ready ON outbox_events (next_attempt_at, created_at) WHERE state IN ('PENDING','PROCESSING');
CREATE TABLE processed_events (
    consumer text NOT NULL,
    event_id uuid NOT NULL REFERENCES outbox_events(id),
    processed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (consumer, event_id)
);
CREATE TABLE idempotency_records (
    actor_id uuid NOT NULL,
    operation text NOT NULL,
    key text NOT NULL CHECK (length(key) BETWEEN 1 AND 128),
    request_hash bytea NOT NULL,
    response jsonb NOT NULL,
    status_code integer NOT NULL CHECK (status_code BETWEEN 100 AND 599),
    created_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (actor_id, operation, key)
);
CREATE TABLE scheduled_commands (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind text NOT NULL,
    payload jsonb NOT NULL,
    due_at timestamptz NOT NULL,
    state text NOT NULL DEFAULT 'PENDING' CHECK (state IN ('PENDING','DISPATCHED','DEAD')),
    outbox_event_id uuid UNIQUE REFERENCES outbox_events(id)
);
CREATE INDEX scheduled_due ON scheduled_commands (due_at) WHERE state = 'PENDING';
CREATE TABLE provider_commands (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    provider text NOT NULL,
    operation text NOT NULL,
    business_ref text NOT NULL UNIQUE,
    payload jsonb NOT NULL,
    state text NOT NULL DEFAULT 'PENDING' CHECK (state IN ('PENDING','SUBMITTING','UNKNOWN','SUCCEEDED','FAILED')),
    provider_reference text,
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE policy_definitions (key text PRIMARY KEY, description text NOT NULL);
CREATE TABLE policy_versions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    policy_key text NOT NULL REFERENCES policy_definitions(key),
    revision integer NOT NULL CHECK (revision > 0),
    schema_version integer NOT NULL DEFAULT 1,
    scope text NOT NULL DEFAULT 'GLOBAL',
    effective_at timestamptz NOT NULL DEFAULT now(),
    payload jsonb NOT NULL,
    provisional boolean NOT NULL,
    UNIQUE(policy_key, scope, revision)
);
CREATE TABLE decision_records (
    id text PRIMARY KEY,
    status text NOT NULL CHECK (status IN ('PROPOSED','CONFIRMED')),
    proposal text NOT NULL,
    confirmed_by uuid,
    confirmed_at timestamptz,
    confirmation_text text,
    CHECK (status <> 'CONFIRMED' OR (confirmed_by IS NOT NULL AND confirmed_at IS NOT NULL AND confirmation_text IS NOT NULL))
);
CREATE TABLE feature_flags (key text PRIMARY KEY, enabled boolean NOT NULL DEFAULT false, revision integer NOT NULL DEFAULT 1);
INSERT INTO feature_flags (key, enabled) VALUES ('tryon', false);
INSERT INTO policy_definitions (key, description) VALUES ('customer_identity_after_captured_payment','BR-36 customer document collection follows server-verified captured payment');
INSERT INTO policy_versions (policy_key, revision, payload, provisional) VALUES ('customer_identity_after_captured_payment',1,'{"trigger":"AFTER_CAPTURED_PAYMENT","source":"BR-36","status":"CONFIRMED"}',false);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-01','PROPOSED','Allow paid future booking of approved committed stock with collection/cleaning lead time, require READY for immediate dispatch');
INSERT INTO policy_definitions (key,description) VALUES ('O-01','Provisional decision O-01');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-01',1,jsonb_build_object('proposal','Allow paid future booking of approved committed stock with collection/cleaning lead time, require READY for immediate dispatch','decision','O-01'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-02','PROPOSED','Start on first publication and use one calendar month in Asia/Kolkata, retain accepted start/end instants');
INSERT INTO policy_definitions (key,description) VALUES ('O-02','Provisional decision O-02');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-02',1,jsonb_build_object('proposal','Start on first publication and use one calendar month in Asia/Kolkata, retain accepted start/end instants','decision','O-02'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-03','PROPOSED','Require full rental interval within approved term and obtain renewal before opening later dates');
INSERT INTO policy_definitions (key,description) VALUES ('O-03','Provisional decision O-03');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-03',1,jsonb_build_object('proposal','Require full rental interval within approved term and obtain renewal before opening later dates','decision','O-03'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-04','PROPOSED','Use physical visits, group same-address/same-slot items');
INSERT INTO policy_definitions (key,description) VALUES ('O-04','Provisional decision O-04');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-04',1,jsonb_build_object('proposal','Use physical visits, group same-address/same-slot items','decision','O-04'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-05','PROPOSED','Cancel only due undelivered item and refund it, allow later items to remain pending until own deadline');
INSERT INTO policy_definitions (key,description) VALUES ('O-05','Provisional decision O-05');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-05',1,jsonb_build_object('proposal','Cancel only due undelivered item and refund it, allow later items to remain pending until own deadline','decision','O-05'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-06','PROPOSED','Obtain new supplier acceptance for changed earnings, deposit/valuation commitments or term length');
INSERT INTO policy_definitions (key,description) VALUES ('O-06','Provisional decision O-06');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-06',1,jsonb_build_object('proposal','Obtain new supplier acceptance for changed earnings, deposit/valuation commitments or term length','decision','O-06'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-07','PROPOSED','Reverse unpaid payable, use approved company adjustment/recovery workflow if paid, never silently debit supplier');
INSERT INTO policy_definitions (key,description) VALUES ('O-07','Provisional decision O-07');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-07',1,jsonb_build_object('proposal','Reverse unpaid payable, use approved company adjustment/recovery workflow if paid, never silently debit supplier','decision','O-07'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-08','PROPOSED','Apply the approved damage workflow before final refund, show accepted policy');
INSERT INTO policy_definitions (key,description) VALUES ('O-08','Provisional decision O-08');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-08',1,jsonb_build_object('proposal','Apply the approved damage workflow before final refund, show accepted policy','decision','O-08'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-09','PROPOSED','Team records reason and proposes new instants/quote before customer acceptance');
INSERT INTO policy_definitions (key,description) VALUES ('O-09','Provisional decision O-09');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-09',1,jsonb_build_object('proposal','Team records reason and proposes new instants/quote before customer acceptance','decision','O-09'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-10','PROPOSED','Admin approval explicitly selects ledger destination under configured rules');
INSERT INTO policy_definitions (key,description) VALUES ('O-10','Provisional decision O-10');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-10',1,jsonb_build_object('proposal','Admin approval explicitly selects ledger destination under configured rules','decision','O-10'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-11','PROPOSED','Reverse/reallocate prior late-fee entries where required, full deposit allocated once to owner');
INSERT INTO policy_definitions (key,description) VALUES ('O-11','Provisional decision O-11');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-11',1,jsonb_build_object('proposal','Reverse/reallocate prior late-fee entries where required, full deposit allocated once to owner','decision','O-11'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-12','PROPOSED','Keep accepted booking and open operational exception, replacements/refund require approved workflow');
INSERT INTO policy_definitions (key,description) VALUES ('O-12','Provisional decision O-12');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-12',1,jsonb_build_object('proposal','Keep accepted booking and open operational exception, replacements/refund require approved workflow','decision','O-12'),true);
INSERT INTO decision_records (id,status,proposal) VALUES ('O-13','PROPOSED','Define reference delivery time and policy for accepted reschedules');
INSERT INTO policy_definitions (key,description) VALUES ('O-13','Provisional decision O-13');
INSERT INTO policy_versions (policy_key,revision,payload,provisional) VALUES ('O-13',1,jsonb_build_object('proposal','Define reference delivery time and policy for accepted reschedules','decision','O-13'),true);
