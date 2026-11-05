# Acceptance and failure scenarios

These are required future checks. They have not been executed against application code. Documentation review is not application validation.

| ID | Scenario | Required outcome |
| --- | --- | --- |
| AT-01 | Individual submits required photos, receives offer and checks agreement | Correct offer version accepted, compliance/publication gates still enforced |
| AT-02 | Blurry measurement photo | Reviewer requests replacement evidence before approval |
| AT-03 | Boutique unapproved or employee lacks scope | Submission/publication commands denied as appropriate |
| AT-04 | Multiple sizes and units | Separate units can rent concurrently, same unit cannot overlap |
| AT-05 | Commitment expires without renewal | Public eligibility ends at expiry even if scheduled job is late |
| AT-06 | Future rental extends past accepted term | Booking rejected until required renewal is approved under proposed term policy |
| AT-07 | Owner-held stock with preparation lead time | Eligibility follows resolved custody policy and creates collection/cleaning tasks |
| AT-08 | Two customers race for one unit | Exactly one active allocation wins |
| AT-09 | Two checkouts race for last slot visit | Capacity remains within limit |
| AT-10 | Hold expiration worker runs late | Database transaction expires stale hold safely before reuse |
| AT-11 | Payment succeeds while browser is closed | Verified provider event confirms once |
| AT-12 | Duplicate/out-of-order payment webhook | One financial result and one set of inventory allocations |
| AT-13 | Late capture after expired hold | Fresh atomic availability check, all held items confirmed or full refund obligation |
| AT-14 | One pre-payment item becomes unavailable | Customer edits quote and accepts new total before payment |
| AT-15 | Multi-item order with different slots | One payment, independent item dates, deposits and states |
| AT-16 | Cancel one item | Only its accepted rental policy charged and full item deposit refunded |
| AT-17 | Pending refund retried or response lost | No duplicate refund, total remains within capture |
| AT-18 | ID rejected after payment | Corrected document may be resubmitted, delivery remains blocked |
| AT-19 | ID still pending at first delivery deadline | Due item cancelled/refunded and later-item behavior follows approved interpretation |
| AT-20 | Previously approved identity | Future booking reuses valid approval |
| AT-21 | Grouped OTP delivery with one item absent | OTP confirms only selected present items |
| AT-22 | OTP reused, stale or manifest changed | Transfer cannot complete |
| AT-23 | Staff calls another assignee's task | Denied by assignment scope |
| AT-24 | Team arrives late and customer was ready | No customer late penalty |
| AT-25 | Customer misses pickup | Attempts recorded, new slot scheduled, grace/daily rules applied |
| AT-26 | Grace expires or duration is 26 hours | Accepted rounding policy produces deterministic amount |
| AT-27 | Unpaid extension | Original return deadline remains active |
| AT-28 | Payment for change arrives after proposed slot is lost | Original booking preserved, extra money refunded |
| AT-29 | Lower-priced approved date change | Correct rent difference refunded, deposit unchanged |
| AT-30 | Wrong measurements and no replacement | Full contractual refund after return assessment |
| AT-31 | Correct measurements but fit issue | Accepted fitting-policy rent refund and deposit handling |
| AT-32 | Cleaning delayed into next booking | Operations exception and approved replacement or full refund |
| AT-33 | Damage plus late fee exceeds deposit | Total approved customer deductions capped by item deposit |
| AT-34 | Admin changes rules after confirmation | Past booking quote/policy values remain reproducible |
| AT-35 | Customer returns one of several items | Its refund/payout is queued that day without waiting for others |
| AT-36 | UPI payout response unknown | Reconcile reference before retry, owner is not paid twice |
| AT-37 | Customer cancellation | Owner share computed from earned cancellation charge |
| AT-38 | Non-return after prior penalty allocation | Full-deposit owner allocation reconciles prior entries without double spending |
| AT-39 | Company/cleaner loses clothing | Company-funded compensation case separate from customer deposit |
| AT-40 | Repair cost below approved deduction | Admin-directed surplus allocation balances ledger |
| AT-41 | Customer deletion during running try-on | Access revoked and late provider result erased |
| AT-42 | Try-on disabled or quota exhausted | No new provider request is sent |
| AT-43 | WhatsApp fails | In-app event visible and channel failure retriable |
| AT-44 | Database restore | Booking, deposits, pending financial commands and audit restore consistently |
| AT-45 | City or pincode disabled with future bookings | New booking stops, existing commitments enter an operational review |
| AT-46 | Refund equals full original capture after earlier partial refund | Only remaining unrefunded amount may be requested |
| AT-47 | Duplicate Admin approval clicks | One settlement version and one set of money movements |
| AT-48 | Boutique staff removes role or leaves | Subsequent access revoked, old actions remain attributable |

## Reconciliation examples

For illustrative rent of INR 1,000, deposit INR 2,000 and owner share 60%:

- Normal return generates owner payable INR 600, company rent INR 400 and deposit refund INR 2,000.
- Customer cancellation with INR 200 rental charge generates owner share INR 120, company share INR 80 and customer refund INR 2,800.
- Approved non-return generates owner compensation INR 2,000 plus rent share INR 600 and company rental share INR 400.
- Damage/late approval of INR 2,500 is capped at INR 2,000 total deposit deduction. Admin assigns that INR 2,000 to permitted destinations.

These figures illustrate the agreed formulas and exclude unresolved tax/gateway-fee treatment.

## Release evidence

Capture per-channel completion of customer booking, supplier submission, Admin approval, staff OTP transfer, return inspection, refund and owner payout. Attach payment/provider references using redacted identifiers. Record failure-recovery outcomes, not only happy-path screenshots.
