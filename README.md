# dressrent

Prepared by **Helios Micro Systems**.

Architecture and implementation blueprint for a hybrid clothing rental marketplace in Raipur, with future multi-city expansion. The business launch target is **10 November 2026**. Required channels are the mobile website, Android app and iPhone app.

This repository contains the agreed product requirements, engineering design and P0 foundation source. P1–P10 application workflows and production integrations remain future implementation work. The launch date is a business target, pending the delivery gates in the roadmap.

## Read in order

1. [Agreed business requirements](docs/01-business-requirements.md)
2. [System architecture](docs/02-system-architecture.md)
3. [Domain workflows](docs/03-domain-workflows.md)
4. [Database design](docs/04-database-design.md)
5. [API contract blueprint](docs/05-api-contracts.md)
6. [Screens and access control](docs/06-screens-and-permissions.md)
7. [Implementation phases](docs/07-implementation-roadmap.md)
8. [Acceptance and failure scenarios](docs/08-acceptance-plan.md)
9. [Decisions, assumptions and open items](docs/09-decision-register.md)
10. [Executable implementation plan](docs/10-implementation-plan.md)
11. [External dependency register](docs/11-dependency-register.md)
12. [P0 execution evidence](docs/12-p0-completion.md)
13. [Corrective implementation plan CR-1](docs/13-corrective-plan.md)
14. [CR-2 production readiness plan](docs/14-cr2-plan.md)

## Product boundaries

- Individual Owners, Boutique Partners and company-owned inventory are available at launch.
- A person can rent and apply to list clothing through the same account.
- Individual listing requires photo-based valuation, a listing offer, agreement checkbox acceptance, compliance and publication approval.
- Boutique registration and each boutique listing require approval.
- Company-owned listings require approval.
- Customers choose dates and team-provided time slots. Payment confirms inventory without per-booking owner approval.
- Customer ID review happens after payment and must pass before delivery.
- Staff perform collection, cleaning coordination, delivery, return assessment and owner handback.
- Admin-controlled rules are versioned. Confirmed bookings retain accepted terms.
- AI virtual try-on has administrative controls, usage limits and customer deletion.

## Engineering direction

Proposed modular Rust/Axum backend, PostgreSQL, Redis, S3-compatible storage, Next.js web/admin, and React Native with Expo for Android/iOS. One mobile application provides role-scoped customer, owner, boutique and staff experiences.

Provider selection and deployable versions must be pinned during foundation work. Razorpay is a candidate payment gateway. UPI payouts require a separately validated payout route.

## Delivery discipline

Build in dependency order. Every phase has an exit gate. Financial reconciliation, inventory concurrency, item-level refunds and authorization are release gates. Mobile store submission and approval are tracked independently from web deployment.
