# Phase 2 garment-intake gaps (main @ 7f5e11d, verified post PRs #71/#72)

## Verified state
- Listings: created ONLY via accepted partner offer (catalog.rs) — owner/boutique flow mandatory, no bypass.
- Variants/units: admin APIs exist (catalog.manage); UI has dropdown intake with measurements (PR #71, merged).
- Media: `media` table has `purpose` column (0104); upload/download-intents API exists.
- Units: `garment_units.condition_revision`, readiness/custody enums; inspections workflow exists separately.
- Blocks: `createUnitBlock` (unit-level date blocks) exists.

## Gap matrix
| Area | Status | Gap |
|---|---|---|
| Photos at intake | MISSING | Media upload-intents API exists but NO intake UI links photos to variant/unit/listing; `media.purpose` is free-text (0104) — taxonomy needs definition before wiring |
| Condition evidence | MISSING | `garment_units.condition_revision` is a counter only — no grade/notes field; inspection workflow is a separate post-rental flow; intake-time capture needs schema decision |
| Company-owned listing | BLOCKED (business decision) | Verified: listings INSERT only in catalog.rs from ACCEPTED offer; requires partner_profile_id. Company-owned stock needs new entity/ownership model — O-decision required, NOT proposed for implementation |
| Bulk intake | MISSING | No bulk endpoint exists; any implementation must be atomic or explicitly non-atomic — deferred until batch contract designed |
| Storage location | MISSING | Verified: garment_units has no location column (0301); needs forward-only migration + business rule for values |

## Smallest safe plan (proposed, not implemented)
1. **Media-at-intake**: reuse upload-intents; add `garment_evidence` purpose (if taxonomy allows) or reuse existing evidence purpose; wire photo upload into variant/unit dialogs; link media_id to unit via existing association if schema supports — verify first.
2. **Condition capture**: add optional condition note/grade field to unit intake IF schema has or can safely add a column (forward-only migration); do NOT conflate with inspection workflow.
3. **Company-owned**: DO NOT implement — requires business decision on ownership model (partner_profile vs company entity). Flag as O-decision.
4. **Bulk**: skip until atomic batch endpoint designed.
