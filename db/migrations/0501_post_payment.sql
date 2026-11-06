-- customer_verification already exists from 0105; approvals write there.
CREATE TABLE change_requests (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    order_item_id uuid NOT NULL REFERENCES order_items (id),
    kind text NOT NULL CHECK (kind IN ('RESCHEDULE', 'EXTENSION')),
    requested_by uuid NOT NULL REFERENCES users (id),
    old_range tstzrange NOT NULL,
    new_range tstzrange,
    state text NOT NULL DEFAULT 'APPLIED'
        CHECK (state IN ('APPLIED', 'REJECTED', 'CANCELLED')),
    created_at timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE cancellations (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    order_item_id uuid NOT NULL REFERENCES order_items (id),
    requested_by uuid NOT NULL REFERENCES users (id),
    reason text,
    refund_request_id uuid REFERENCES refund_requests (id),
    created_at timestamptz NOT NULL DEFAULT now()
);
