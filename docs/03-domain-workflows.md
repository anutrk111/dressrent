# Domain workflows

## Listing application and consent

An Individual application moves through DRAFT, SUBMITTED, NEEDS_INFORMATION, VALUATION_PENDING, OFFERED, OWNER_ACCEPTED, COMPLIANCE_PENDING, APPROVAL_PENDING and APPROVED. REJECTED and WITHDRAWN are terminal outcomes for that revision.

An offer contains valuation, condition evidence, rental pricing rules, deposit, owner percentage, late fee, minimum commitment term and agreement version. Revising monetary terms creates a new offer version and requires new owner acceptance.

Store checkbox acceptance with authenticated actor, server timestamp, exact offer/agreement hash and displayed version. Agreement acceptance fulfills owner consent. Publication is allowed only when all approved checks pass.

Boutiques register, submit configurable documents and receive internal approval. Their staff may draft submissions within their own boutique. Every listing is internally approved. Company inventory follows internal listing approval.

Published lifecycle is ACTIVE, PAUSED, EXPIRING, EXPIRED_DELISTED or SUSPENDED. Renewal starts a new approved term and preserves past terms. Expiry jobs are backed by request-time eligibility checks so a delayed job cannot admit expired bookings.

## Commitment and custody

Term commitment and unit custody are separate.

- Term states record whether the owner has committed a piece for the requested rental dates.
- Custody states identify OWNER, COMPANY, CLEANER, STAFF_IN_TRANSIT or CUSTOMER.
- Readiness states identify AWAITING_COLLECTION, CLEANING, READY, IN_USE, INSPECTION, REPAIR or RETIRED.
- Every physical handover records selected units, source, destination, authenticated staff, OTP event, time and evidence.

Clothing normally returns to the owner after each rental cycle. A new collection task is required for the next rental. Commitment prevents owner withdrawal during the accepted term.

The phrase “collect before booking” needs final interpretation. Proposed design allows booking a future committed owner-held piece with enough collection/cleaning lead time. Immediate delivery requires a physically ready unit. If the business instead requires every piece to be physically ready before any paid booking, the booking eligibility flag must enforce that rule. This item is unresolved and tracked in the decision register.

## Checkout and identity

```mermaid
flowchart TD
  Quote["Dates, sizes, slots and accepted quote"] --> Hold["Atomic item and capacity hold"]
  Hold --> Pay["Gateway captured payment"]
  Pay --> Available{"Allocations valid?"}
  Available -->|Yes| Booking["Confirmed reservation"]
  Available -->|No| Refund["Full refund command"]
  Booking --> KYC{"Identity approved?"}
  KYC -->|Yes| Fulfil["Ready for fulfilment"]
  KYC -->|Pending| Review["Document review and resubmission"]
  Review -->|Approved before deadline| Fulfil
  Review -->|Deadline reached| Cancel["Cancel affected undelivered items and refund"]
```

The browser callback alone cannot confirm paid status. Server verifies capture through trusted gateway events or reconciliation. Duplicate and out-of-order events are safe.

Order-level payment confirms each allocated item. Each item separately carries fulfilment, identity-gate, cancellation and settlement state. Identity approval belongs to the user and may satisfy future orders. Multi-item deadline handling cancels the due undelivered item under the proposed item-level interpretation, while later items may still await verification.

No delivery can proceed with pending/unapproved identity. Corrected documents create a new review revision. Previous decisions remain auditable.

## Slots and OTP handovers

Hold physical inventory and slot capacity together. Capacity belongs to a Raipur slot pool with route/city identifiers available for future expansion.

Proposed capacity unit is one physical customer visit at one address in one slot. Grouped order items share a visit reservation. Separate visits consume capacity separately. Confirm the capacity metric before implementation.

One OTP attests a specific immutable handover manifest. If items are added/removed, revoke that challenge and issue a new one. Delivery, return pickup, owner collection and owner handback are different transfer types. OTPs have short validity, attempt limits and a one-time consumed state.

A customer pickup event stops customer-attributable custody time. Team lateness is recorded separately. Grace hours and daily penalty rounding use the booking's policy version.

## Changes, extensions and replacements

Requests are REQUESTED, APPROVED_AWAITING_CUSTOMER, PAYMENT_PENDING, COMMITTED, DECLINED or EXPIRED.

Keep the original booking active until the replacement reservation or extension commits. Team approval alone cannot grant extra rental time. Extra payment must be captured. Revalidate resources before commit and automatically refund late payment if commitment has become impossible.

A lower-rent date change queues a difference refund. Replacement can retain original price/deposit or propose adjusted amounts. Store explicit customer acceptance and any required collection/refund. Changes to unit, timing or amount create a new accepted item revision with linked agreements.

Sizing requests are allowed within Admin's window measured from delivery OTP. When no replacement is possible, inaccurate measurements/wrong item lead to full refund after collection/assessment. Accurate listing but poor fit uses the accepted fitting refund policy.

## Return and settlement

RETURN_PICKUP_COMPLETED leads to INSPECTION_PENDING, REPORT_SUBMITTED, APPROVAL_PENDING and SETTLEMENT_APPROVED. Settlement records rent refunds, late/damage charges, remaining deposit, owner share and repair/compensation allocation.

Rules:

1. Team provides photos and assessment.
2. Admin or authorized approver decides deductions.
3. Combined customer late and damage deductions cannot exceed item deposit.
4. Refundable deposit and owner payout instructions are created on the assessment day.
5. Refund and payout provider outcomes update independent financial states.
6. Cleaning is company-paid.
7. Owner handback is tracked separately from customer refund completion.
8. Customer receives deduction amount, reason and remaining refund in app and WhatsApp.
9. Item settlements operate independently within a shared original payment.

## Cancellations and non-return

Customer cancellation applies accepted time-band charge to rent only. Return full deposit and remaining rent. Owner receives accepted share of cancellation charge. Company cancellation, stock failure without accepted replacement and identity deadline failure trigger full refund.

Late penalties use accepted grace and daily rules. Customer-missed pickup creates recorded attempts and a team-arranged new slot. Team-caused delay has zero customer late charge.

At Admin-configured non-return age, open an escalation. Admin reviews contact/pickup attempts before forfeiture. Approved non-return allocates the full deposit to owner and rent less commission. If deposit amounts have already been allocated to late fees or refunded, reconcile the remaining deposit and reverse conflicting allocations before finalizing. The same deposit cannot be spent twice.

Returned damage compensation/repair destination is an Admin decision, including surplus. Company-custody loss generates company-funded compensation using approved valuation/agreement.

## Notifications and media deletion

Use durable in-app notifications and independent WhatsApp delivery jobs for booking, identity correction, dispatch/pickup, changes, deductions, refunds, renewal and owner payments. Admin controls return reminder timing and renewal defaults.

Try-on states are QUEUED, RUNNING, SUCCEEDED, FAILED, CANCELLED and DELETED. Quota is reserved before provider dispatch. Refund quota for infrastructure failure according to a versioned operational rule. Deletion removes customer access immediately, invalidates URLs and schedules local/provider cleanup, including late-result deletion for running jobs.
