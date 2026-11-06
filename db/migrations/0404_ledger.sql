CREATE TABLE ledger_accounts (
    key text PRIMARY KEY,
    description text NOT NULL
);
INSERT INTO ledger_accounts (key, description) VALUES
    ('GATEWAY_CLEARING', 'Funds held at gateway'),
    ('BANK_CLEARING', 'Bank settlement'),
    ('DEFERRED_RENTAL', 'Unearned rental income'),
    ('CUSTOMER_DEPOSIT_LIABILITY', 'Refundable customer deposits'),
    ('CUSTOMER_REFUND_PAYABLE', 'Refunds owed to customers'),
    ('OWNER_PAYABLE', 'Owner/boutique payables'),
    ('COMPANY_RENTAL_REVENUE', 'Company share of rent'),
    ('CANCELLATION_FEE', 'Earned cancellation charges'),
    ('CLEANING_EXPENSE', 'Company-paid cleaning'),
    ('COMPENSATION', 'Owner compensation payable');

CREATE TABLE ledger_transactions (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    business_ref text NOT NULL UNIQUE,
    idempotency_key text,
    reverses_id uuid REFERENCES ledger_transactions (id),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE ledger_entries (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    transaction_id uuid NOT NULL REFERENCES ledger_transactions (id),
    account_key text NOT NULL REFERENCES ledger_accounts (key),
    debit_paise bigint NOT NULL DEFAULT 0 CHECK (debit_paise >= 0),
    credit_paise bigint NOT NULL DEFAULT 0 CHECK (credit_paise >= 0),
    subject_id uuid
);
-- Deferred per-transaction balance enforcement.
CREATE OR REPLACE FUNCTION ledger_transaction_balanced() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    PERFORM set_config('app.ledger_check', '1', true);
    RETURN NULL;
END; $$;
CREATE FUNCTION check_ledger_balance() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE total bigint;
BEGIN
    SELECT COALESCE(SUM(debit_paise - credit_paise),0) INTO total
    FROM ledger_entries WHERE transaction_id = NEW.transaction_id;
    IF total <> 0 THEN RAISE EXCEPTION 'LEDGER_UNBALANCED'; END IF;
    RETURN NEW;
END; $$;
