# API contract blueprint

Proposed REST base is /api/v1. Endpoint names below are design contracts. They are not live endpoints.

All write responses include resource ID, revision and request ID. Errors have stable code, safe message and field details. All list APIs are paginated.

## Identity and partner operations

| Method/path | Actor | Behavior |
| --- | --- | --- |
| POST /auth/otp/request | Public | Rate-limited OTP challenge |
| POST /auth/otp/verify | Public | Session creation with verified phone |
| POST /auth/refresh | Session | Rotating refresh |
| GET /me | User | Profile and effective capabilities |
| POST /media/upload-intents | User | Scoped, expiring upload authorization |
| POST /media/{id}/finalize | Owner of upload | Validate upload and classify visibility |
| POST /partner-applications | User | Individual or boutique application |
| POST /partner-applications/{id}/submit | Applicant | Freeze submission revision |
| POST /partner-applications/{id}/decisions | Compliance permission | Approve, reject or request information |
| POST /boutiques/{id}/members | Boutique owner | Grant limited boutique permissions |
| POST /me/identity-submissions | Paid customer / applicant | Private corrected-document revision |
| POST /identity-submissions/{id}/decisions | Verification permission | Persist reviewer decision |

## Catalog, valuation and renewal

| Method/path | Actor | Behavior |
| --- | --- | --- |
| POST /listing-applications | Individual/boutique/staff | Category-specific photos, sizes and measurements |
| POST /listing-applications/{id}/submit | Applicant | Submit evidence |
| POST /listing-applications/{id}/valuations | Valuation permission | Versioned assessment |
| POST /listing-applications/{id}/offers | Offer permission | Versioned commercial offer |
| POST /offers/{id}/acceptances | Supplier owner | Required agreement checkbox and exact version |
| POST /listings/{id}/publication-decisions | Publication permission | Verify all gates before publish |
| GET /catalog | Public | Filters, serviceability and discovery |
| GET /listings/{id} | Public | Approved media, measurements, terms and availability |
| GET /listings/{id}/availability | Public | Size/date eligibility and available slots |
| POST /listings/{id}/renewal-acceptances | Supplier owner | Explicit commitment renewal consent |
| POST /units/{id}/blocks | Availability permission | Controlled blocks with conflict handling |
| POST /policy-versions | Scoped Admin permission | Validate and publish future policy version |

A listing can be publicly visible while unavailable on preparation dates. Calendar responses distinguish committed term eligibility, unit occupancy and actual readiness. Never expose identity evidence in public catalog output.

## Quote, hold, payment and booking

| Method/path | Actor | Behavior |
| --- | --- | --- |
| POST /quotes | Customer | Recalculate item rent, deposit, dates, slots and terms |
| POST /checkout-sessions | Customer | Accept quote/agreements and atomically hold resources |
| POST /checkout-sessions/{id}/payment-orders | Customer | Idempotent gateway order creation |
| GET /checkout-sessions/{id} | Customer | Poll authoritative hold/payment outcome |
| POST /integrations/payments/webhook | Verified provider | Durable signed payment/refund event |
| GET /orders/{id} | Customer / scoped staff | Item-level and overall status |
| POST /order-items/{id}/cancellation-quotes | Customer | Show accepted policy calculation |
| POST /order-items/{id}/cancellations | Customer | Consent to cancellation calculation |
| POST /order-items/{id}/change-requests | Customer | Date, slot, size or extension request |
| POST /change-requests/{id}/decisions | Scoped team | Approve or reject proposal |
| POST /change-requests/{id}/acceptances | Customer | Accept exact proposed terms |
| POST /change-requests/{id}/payment-orders | Customer | Additional payment if required |

Original checkout processes all held items atomically. A late capture after hold expiry either confirms all requested allocations or creates a full-refund command. Before-payment edits require a new quote accepted by the customer.

A delivery slot is represented by a stable identifier and exact planned rental instants. Do not let clients invent times outside offered slots.

## Fulfilment and assessment

| Method/path | Actor | Behavior |
| --- | --- | --- |
| POST /tasks/{id}/assignments | Dispatcher | Assign or reassign staff |
| GET /staff/tasks | Staff | Assigned workload |
| POST /tasks/{id}/attempts | Assigned staff | Arrival, readiness and failure evidence |
| POST /transfers | Assigned staff | Freeze unit/item manifest |
| POST /transfers/{id}/otp-challenges | Assigned staff | Send purpose-bound OTP to correct recipient |
| POST /transfers/{id}/confirmations | Assigned staff | Consume OTP and commit custody change |
| POST /cleaning-jobs/{id}/readiness | Cleaning permission | Record actual clean/ready status |
| POST /order-items/{id}/inspections | Assigned staff | Photos and assessment submission |
| POST /inspections/{id}/decisions | Deduction permission | Approve values, reason and allocation |
| POST /non-return-cases/{id}/decisions | Authorized Admin | Review attempts and approve forfeiture |
| POST /settlements/{id}/refunds | Finance permission | Queue validated refund amount |
| POST /payouts/{id}/manual-confirmations | Finance permission | Record UPI reference with duplicate protection |

Same-day workers schedule approved refunds/payouts automatically. The finance endpoints handle authorized exceptions and retries, and must not allow duplicate settlement spending.

## Try-on and notifications

| Method/path | Actor | Behavior |
| --- | --- | --- |
| POST /tryon/jobs | Customer | Verify consent, feature status, quota and spend limit |
| GET /tryon/jobs/{id} | Owning customer | Status and short-lived result access |
| DELETE /tryon/jobs/{id} | Owning customer | Revoke access and schedule erasure |
| GET /notifications | User | Durable app inbox |
| POST /notifications/{id}/read | User | Mark own item read |

## Reliability contract

- Require Idempotency-Key for checkout, payment creation, changes, cancellations, settlements, refunds and payouts.
- Same key/body returns the prior result. Same key/different body returns 409.
- Use expected_revision on approval/configuration mutations. Stale updates return 409.
- Validate webhook signature over original request bytes. Store event before processing. Return success for safely persisted duplicates.
- Retry external calls with bounded backoff and provider reference lookup. Unknown outcomes enter reconciliation.
- Use 400 for malformed input, 401 for missing session, 403 for insufficient scope, 404 for inaccessible resources, 409 for business conflict and 422 for field/business validation.
- Changes in quote revision or total require customer acceptance before capture initiation.
- The eventual OpenAPI specification must cover schemas, enums, examples, errors, pagination, authentication and capability requirements before generated clients are used.
