# Screens and permissions

## Customer navigation

Home and category discovery → listing details → size and measurement acceptance → dates/slots → optional try-on → cart → quote and rental agreement → single gateway payment → ID submission if needed → order tracking.

Additional screens include saved addresses, item cancellation preview, change/extension request, replacement acceptance, return reminders, inspection/deduction summary, item refunds and try-on deletion.

Every listing shows approved size/measurements, condition photos, rent calculation, deposit, late rules and accepted rental period. Checkout displays per-item amounts and one order total. Identity review status is visible after payment.

## Individual Owner navigation

Apply to rent out clothing, OTP verification, ID submission, required-photo checklist, valuation status, information requests, offer review, checkbox agreement acceptance, compliance status, approved listings, commitment expiry/renewal, custody history and earnings/payout status.

Owners see their listing commitments and rental history. They cannot independently change availability or approved commercial terms.

## Boutique navigation

Business registration, configurable document checklist, approval status, staff membership, design/size/piece submission, requests for clearer evidence, listing offers/terms, approval status, commitment renewal, custody and payouts.

Staff membership grants only the specified boutique scope. Boutique employees cannot assign internal marketplace roles or approve their own listing.

## Staff Mode

Assigned work list, task route/address/slot, garment manifest, owner collection, cleaning intake/ready updates where authorized, customer delivery, pickup attempts, return photos/assessment and owner handback.

Task detail reveals only operationally necessary customer data. The staff app does not reveal identity-document images by default.

A grouped transfer lists selected items before requesting OTP. OTP confirms only that exact transfer. Failed attempts record cause, customer readiness and team delay.

## Admin portal modules

| Module | Main controls |
| --- | --- |
| Operations overview | Upcoming deliveries, pickup backlog, cleaning readiness, identity deadlines, expiring commitments |
| Partner compliance | Individual ID, boutique documents, correction/rejection and approval |
| Valuation desk | Required photos, size/measurement review, valuation and offer revisions |
| Catalog and inventory | Categories, designs, sizes, serial units, evidence and publication approvals |
| Calendar | Unit occupancy, buffers, maintenance, lead time, horizon and maximum durations |
| Serviceability and slots | Cities, active pincodes, slot templates and shared Raipur capacity |
| Dispatch | Assignments, reassignments, OTP transfers, failed visits and rebooking |
| Assessment | Baseline/return comparison, approved damage/late amounts and allocation |
| Finance | Payment allocation, deposits, refund queues, UPI payables, reconciliation and ledger |
| Agreements and rules | Owner terms, customer terms, policy versions and acceptance records |
| Renewals | Seven-day reminder default, confirmation, expiry and delisting |
| Try-on | Enable flag, quota, spend limit, retention and deletion failures |
| Messaging | App/WhatsApp templates, return reminder schedule, delivery failures |
| Content | Category imagery, business contact details, help and policy copy |
| Security and audit | Role grants, scope, approval reasons, access and activity history |

## Permission matrix

| Action | Customer | Supplier owner | Boutique staff | Assigned field staff | Authorized internal role | Admin |
| --- | --- | --- | --- | --- | --- | --- |
| Book and pay | Own | Own customer use | Own customer use | Own customer use | Own customer use | Own customer use |
| Submit clothing | Own application | Own | Granted boutique | Only if separately granted | Catalog scope | Yes |
| Accept supplier agreement | If supplier owner | Own | No | No | No impersonation | No impersonation |
| Manage boutique members | No | Own boutique | No | No | No unless internal support grant | Audited administration |
| Approve compliance | No | No | No | No | Compliance scope | Yes |
| Set rent/deposit | No | No | No | No | Pricing scope | Yes |
| Set owner percentage | No | No | No | No | Only explicit grant | Yes |
| Publish listings | No | No | No | No | Publication scope | Yes |
| Manage availability/slots | No | No | No | No | Calendar scope | Yes |
| Perform handovers | Recipient only | Recipient only | Verified recipient if allowed | Assigned tasks | Explicit operations scope | Explicit assignment |
| Submit assessment | No | No | No | Assigned tasks | Inspection scope | Yes |
| Approve deductions | No | No | No | Only with explicit approval role | Finance/assessment scope | Yes |
| Approve refunds/payouts | No | No | No | No | Finance scope | Yes |
| Read identity images | Own | Own | No | No | Verification scope | Audited access |
| Change system rules | No | No | No | No | Explicit policy scope | Yes |

Permissions compose with city, supplier/boutique and task scopes. UI visibility never substitutes for backend authorization. Proposal requires an extra review for staff self-approval if the same person submits and approves an assessment. Whether this must be mandatory remains an open staffing decision.

## Reports

Revenue separates rent, refundable deposits, earned cancellation fees and deductions. Owner payable is shown separately from company income. Operational reports cover utilization by physical unit, readiness delays, customer/team lateness, repeat damage, expiry, stock by custody, refund/payout processing and settlement differences.

All reports retain accepted booking terms, enabling past bookings to reconcile after Admin changes.
