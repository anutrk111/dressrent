# Agreed business requirements

Prepared by Helios Micro Systems. Baseline dated 6 November 2026, Asia/Kolkata.

The conversation decisions below are the requirements baseline. Engineering proposals and unresolved interpretations are in the decision register.

## Scope and identities

| ID | Agreed behavior |
| --- | --- |
| BR-01 | Launch in Raipur and support future city expansion. Launch target is 10 November 2026. |
| BR-02 | Mobile website, Android app and iPhone app are all required for launch. |
| BR-03 | Individual Owners, Boutique Partners and company-owned clothing all participate from launch. |
| BR-04 | One account can rent clothing and apply to offer its own clothing. |
| BR-05 | Boutique staff may submit clothing details and photos using limited permissions granted by the boutique owner. Marketplace publication remains an internal approval. |
| BR-06 | Customers create their own bookings through the website or app. |

## Onboarding and listing

| ID | Agreed behavior |
| --- | --- |
| BR-07 | Individuals submit clothing photos and details for in-house valuation. An offer follows, then owner acceptance and agreement, required compliance and public listing. |
| BR-08 | Individual mobile numbers are OTP-verified. Identity documents are manually reviewed by Admin or an authorized person. |
| BR-09 | Required boutique registration documents are configurable. Admin or an authorized person approves registration before listing submissions. |
| BR-10 | Boutique listings and company-owned listings each need Admin or authorized approval. |
| BR-11 | Listing photos establish clothing condition, size and measurements. Measurement photos show the tape and readable endpoints. Admin configures required evidence by category and may request clearer photos. |
| BR-12 | Admin or an authorized person approves the assessment report. The accepted evidence forms the baseline condition record. |
| BR-13 | Admin or an authorized person sets rental price and security deposit during listing. |
| BR-14 | Admin sets the owner/boutique rental percentage for each listing. |
| BR-15 | Owner agreement is accepted using a checkbox and submission. Preserve the agreement version and accepted offer. |
| BR-16 | The listing commitment lasts at least one month. During the commitment, owners cannot withdraw the clothing from rental availability. |
| BR-17 | Request renewal through app and WhatsApp seven days before expiry. Admin can configure timing and reminders. On expiry without confirmation, delist the clothing. |
| BR-18 | Physical custody and listing commitment are separate. Clothing can return to the owner between rental cycles while remaining committed for rental. |
| BR-19 | Boutique designs may group multiple sizes and physical pieces. Track each piece's availability and condition independently. |

## Availability and booking

| ID | Agreed behavior |
| --- | --- |
| BR-20 | Only Admin or a person granted rights may manage availability dates and blocks. |
| BR-21 | Customer selects size, dates and available team-provided delivery and pickup slots. Payment confirms the booking without owner acceptance for each rental. |
| BR-22 | Charge duration uses 24-hour periods. Admin determines rounding for a remaining partial day. |
| BR-23 | Admin controls preparation, cleaning and maintenance buffers. Block affected dates while allowing bookings for later available dates. Clothing must be clean and ready for actual dispatch. |
| BR-24 | Default booking horizon is 30 days, adjustable by Admin. Admin defines general and per-listing maximum rental periods. |
| BR-25 | Admin controls minimum lead time. Same-day delivery requires ready stock, slot capacity and enough identity-review time. |
| BR-26 | Team delivery and return pickup costs are included in rental. |
| BR-27 | Default checkout hold is 10 minutes, configurable by Admin. Reserve clothing and both slot capacities together. Failed/expired holds release resources. |
| BR-28 | After an expired hold receives a successful payment event, recheck clothing and slots. Confirm if available, otherwise initiate a full refund. |
| BR-29 | Customers may include different owners' clothing with different dates and slots in one order and one payment. Rental and deposit remain allocated per item. |
| BR-30 | Before payment, unavailable items or slots must be changed or removed by the customer, with a fresh accepted total. |
| BR-31 | Slot capacity starts as a shared Raipur-wide pool per slot. Admin or authorized staff manage capacity. |
| BR-32 | Admin enables serviceable pincodes. Check serviceability before payment. |
| BR-33 | Rental extensions require team approval and successful additional payment. Otherwise original dates remain effective. |
| BR-34 | Date/slot changes before delivery require team approval. Extra rent is payable before confirmation. Lower rent generates a difference refund and retains the same item's deposit. |
| BR-35 | Admin sets self-service change deadlines. Staff handle requests beyond the deadline or after dispatch. |

## Customer verification and fulfilment

| ID | Agreed behavior |
| --- | --- |
| BR-36 | Collect customer ID after successful booking payment. Admin or an authorized person reviews it. |
| BR-37 | Permit corrected-document submission after rejection. If ID is still unapproved by the delivery slot, cancel and fully refund rental and deposit. |
| BR-38 | An approved customer identity remains valid for future bookings. |
| BR-39 | Company team collects owner clothing, arranges cleaning and buffers, delivers, retrieves and assesses it, then returns it to the owner or boutique. |
| BR-40 | Customer delivery and pickup are OTP-confirmed. Group together items physically exchanged at the same handover under one OTP. Later exchanges get separate OTPs. |
| BR-41 | Owner/boutique collection and handback also require their OTP, photos and condition records. |
| BR-42 | Staff use the app. Admin or authorized staff assign tasks. Employees see assigned tasks and permitted data. |
| BR-43 | If the customer misses pickup, team agrees a new slot and late penalties apply. Team-caused delay has no customer late penalty. |
| BR-44 | If customer misses delivery, team offers a new slot. If infeasible, Admin cancels using the disclosed cancellation policy. |
| BR-45 | If clothing is unready for a confirmed booking, offer replacement. Customer refusal results in full rental/deposit refund. Admin or authorized staff may offer the same price or adjusted terms, subject to customer acceptance. |
| BR-46 | Customers can request size/clothing replacement. Team approval, availability, customer agreement and any extra payment are required. Admin sets the request window from delivery OTP time. |
| BR-47 | Where replacement is unavailable, wrong clothing or inaccurate listed measurements result in full rental/deposit refund after return assessment. For accurate measurements but poor fit, deposit is returned and rent refund follows Admin's fitting policy, subject to the damage handling decisions. |

## Money, deductions and payouts

| ID | Agreed behavior |
| --- | --- |
| BR-48 | Gateway collects rental and security deposit in a single payment. Refunds return to the original payment method. |
| BR-49 | Customer accepts care, damage and deposit-deduction terms through an agreement checkbox before booking confirmation. |
| BR-50 | Customer cancellation charges apply to rent only. Return the item's whole deposit and remaining rent. Admin defines timing bands and charges in a table. |
| BR-51 | Company cancellation returns full rent and deposit. A customer can cancel an individual order item without cancelling the other items. |
| BR-52 | Team submits return photos and assessment. Admin or an authorized person approves deductions. |
| BR-53 | Admin sets each listing's daily late-return charge, configurable grace hours and the point at which daily charges accrue. Deduct from deposit. |
| BR-54 | Combined approved damage and late charges are capped by that item's deposit. |
| BR-55 | Refund remaining deposit on assessment day. Multi-item orders settle per returned item independently. |
| BR-56 | Owner/boutique rental share is transferred by UPI on assessment day. Apply the accepted listing percentage to actual earned rent after rent refunds. Cleaning cost is borne by company. |
| BR-57 | Owner receives the agreed share of customer cancellation charges. |
| BR-58 | Admin configures non-return escalation time. Admin or authorized staff examine pickup attempts before approving forfeiture. |
| BR-59 | For approved non-return, owner receives the full security deposit plus rent less company commission. Prevent a repeated deposit allocation. |
| BR-60 | For returned damaged clothing, Admin decides allocation to owner compensation or repair. Admin also decides the destination of repair surplus per case. |
| BR-61 | No in-app objection submission workflow. Show deduction amount, reason and refund in app and WhatsApp. |
| BR-62 | Company compensates for loss/damage while held by its team or cleaner. Admin determines the amount using approved valuation and agreement. |
| BR-63 | Confirmed booking amounts and terms remain fixed. Policy changes apply to future bookings. |

## Virtual try-on

| ID | Agreed behavior |
| --- | --- |
| BR-64 | Photo-based AI virtual try-on is included. Admin can enable/disable and set usage limits. |
| BR-65 | Customer may download preview and immediately delete photo/preview. Admin controls automatic retention/deletion timing. |

## Operational interpretation

Same-day refund and payout are business processing targets. Provider settlement and customer-bank credit are separate observable events. Model initiated, pending, completed and failed explicitly. Financial exceptions remain visible until reconciled.

Requests that conflict with the already accepted deposit cap, cancellation refund or owner-payout rules must enter a recorded Admin decision before money is allocated.
