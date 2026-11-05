# Database design

Logical PostgreSQL design. This is an implementation blueprint, not an applied migration.

## Entity relationships

```mermaid
erDiagram
  USERS ||--o{ PARTNER_PROFILES : owns
  PARTNER_PROFILES ||--o{ LISTINGS : supplies
  LISTINGS ||--o{ LISTING_TERMS : versions
  LISTINGS ||--o{ VARIANTS : groups
  VARIANTS ||--o{ GARMENT_UNITS : contains
  USERS ||--o{ ORDERS : places
  ORDERS ||--o{ ORDER_ITEMS : contains
  ORDER_ITEMS }o--|| GARMENT_UNITS : reserves
  ORDER_ITEMS }o--|| LISTING_TERMS : accepts
  ORDER_ITEMS ||--o{ RESERVATIONS : occupies
  ORDERS ||--o{ PAYMENTS : funded_by
  PAYMENTS ||--o{ PAYMENT_ALLOCATIONS : allocates
  ORDER_ITEMS ||--o{ INSPECTIONS : assessed_by
  ORDER_ITEMS ||--o{ SETTLEMENTS : settles
```

## Table groups

| Group | Tables and key fields |
| --- | --- |
| Users/access | users(id, mobile, status), sessions(user_id, refresh_hash, expiry), roles, permissions, role_bindings(user_id, role_id, city_id, boutique_id), boutique_memberships |
| OTP | otp_challenges(id, purpose, subject_id, manifest_hash, code_hash, expiry, attempt_count, consumed_at) |
| Partners | partner_profiles(id, type INDIVIDUAL/BOUTIQUE/COMPANY, owner_user_id), boutiques, registration_applications, compliance_requirements(version, category, required), document_reviews |
| Identity | identity_submissions(user_id, revision, private_media_id, status), verification_decisions(reviewer, reason, time), customer_verification(user_id, approved_revision) |
| Listings | listing_applications(partner_id, category_id, revision, state), valuation_reports(application_id, version, valuation_paise, condition_report_id), offers(version, amount rules, agreement_id), offer_acceptances(actor, offer_id, agreement_hash, accepted_at) |
| Catalog | categories(parent_id, measurement_rules), designs, listings(partner_id, design_id, publication_state), variants(listing_id, size_label, measurements), garment_units(variant_id, serial, condition_revision, custody, readiness) |
| Terms | listing_terms(listing_id, revision, price_rule_id, deposit_paise, owner_share_bps, daily_late_paise, rounding_policy_id, agreement_id), listing_commitments(start_at, end_at, state, accepted_offer), renewal_requests |
| Calendar | unit_blocks(unit_id, range, reason, creator), reservations(unit_id, occupied_range, rental_range, state, expires_at, item_id, checkout_id), buffer_policy_versions |
| Serviceability | cities(timezone), serviceable_pincodes(city_id, active), slot_templates, slot_instances(start_at, end_at, kind, capacity), visits(address_snapshot, slot_id, state), visit_items, capacity_reservations |
| Checkout/order | carts, checkout_sessions(user_id, quote_revision, expiry, state), quotes(amounts, resource snapshot, policy revisions, expires_at), orders, order_items(unit_id, term_revision_id, delivery_visit_id, pickup_visit_id, rent_paise, deposit_paise, state) |
| Changes | change_requests(item_id, kind, revision, proposed_resources, quote_id, status), customer_change_acceptances |
| Payments | payments(order_id, provider_order_id, provider_payment_id, amount, state), payment_allocations(payment_id, item_id, component, allocated_paise), provider_events(provider, event_id, payload_hash, processed_at) |
| Finance | ledger_accounts, ledger_transactions(reference, idempotency_key), ledger_entries(transaction_id, account_id, debit_paise, credit_paise), refund_requests, refund_allocations, payout_requests, beneficiary_revisions, payout_attempts |
| Fulfilment | tasks(type, assignee_id, state, due_at, item_id), custody_transfers, transfer_items, pickup_attempts(customer_ready, team_arrival, outcome, evidence), cleaning_jobs(cost_paise, ready_at), maintenance_jobs |
| Assessment | condition_reports(unit_id, type, revision, media), inspections(item_id, report_id, proposed_damage, proposed_late, status), deduction_approvals, settlements(item_id, revision, approved_at), settlement_allocations, compensation_cases |
| Configuration | policy_definitions, policy_versions(effective_at, scope, payload, schema_version), agreement_versions, public_ui_config, feature_flags |
| Messaging | notification_events, user_notifications, channel_deliveries, message_templates, communication_preferences |
| Try-on/media | media_assets(classification, owner, retention_deadline, deletion_state), tryon_jobs, quota_reservations, provider_deletion_requests |
| Reliability | outbox_events, processed_events, scheduled_commands, idempotency_records, audit_events |

## Required integrity rules

- Use UUID identifiers and readable order/task references. Money is integer paise in INR and percentages are integer basis points.
- Every physical unit belongs to exactly one variant and supplier profile.
- Immutable terms and evidence revisions are referenced by accepted booking snapshots. Store display labels and address snapshots to retain history.
- Use a composite unique key for provider name and provider event ID. Preserve provider payload hash to detect inconsistent duplicates.
- Idempotency key uniqueness includes actor, operation and key. A changed request body with the same key returns conflict.
- Refund allocations cannot exceed captured amounts less already refunded/pending allocations. Reserve refund capacity transactionally.
- A settlement's total deposit allocations cannot exceed its funded deposit. Item deposits cannot fund another item's damage.
- Every posted ledger transaction balances debits and credits. Corrections use linked reversal entries.
- An active unit reservation overlaps neither another active unit reservation nor an applicable hard block. Consider a single occupancy table for both reservations and blocks to enforce one exclusion constraint.
- Active occupancy predicate uses stored state such as HELD or CONFIRMED. Expiry processing marks holds EXPIRED.
- Slot capacity is changed under row lock, with reserved plus confirmed visits less than or equal to capacity. Grouped visits maintain reference counts so cancelling one item does not release another item's visit.
- OTP consumption uses an atomic unused-to-used transition and the immutable transfer manifest.
- Only one successful settlement version may be current per item. Subsequent financial corrections require reversal and a new version.
- Soft deletion of listings preserves orders, consent, audit and money history. Personal-media deletion uses independent retention rules.

## Booking snapshots

Each order item references exact listing terms, customer agreement version, cancellation policy, fitting policy, duration rounding, grace/late rules, owner share and buffer policy. Store the calculated occupied interval as well as the version that produced it.

Admin changes to future buffers or capacity cannot silently invalidate confirmed reservations. Preview conflicts and route affected bookings into the readiness/change workflow.

## Conceptual ledger

| Event | Debit | Credit |
| --- | --- | --- |
| Captured payment | Gateway clearing | Deferred rental and customer deposit liability |
| Earned rent settlement | Deferred rental | Owner payable and company rental revenue |
| Customer deposit refund approval | Customer deposit liability | Customer refund payable |
| Damage/late approval | Customer deposit liability | Approved compensation/repair/company allocation |
| Non-return forfeiture | Customer deposit liability | Owner compensation payable |
| Refund completion | Customer refund payable | Gateway clearing or bank clearing |
| Owner payout completion | Owner payable | Bank clearing |
| Company-paid cleaning | Cleaning expense | Bank/vendor payable |

Gateway fees and tax entries require finance-defined treatment. Keep these accounts explicit before production calculations. Company-owned stock has no external owner payable and its rent is company revenue.

## Migration order

Identity and access → partners/media → catalog/terms → unit occupancy and slots → orders/payments → fulfilment → inspection/ledger → notifications/try-on. Enforce foreign keys, constraints and migration rollback/roll-forward procedures before enabling public writes.
