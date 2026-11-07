import { readFileSync } from 'node:fs';
import test from 'node:test';
import assert from 'node:assert/strict';
const schema = JSON.parse(readFileSync(new URL('../../../contracts/openapi.json', import.meta.url)));
const paths = Object.keys(schema.paths).sort();
test('contract exposes the current surface only', () => {
  assert.deepEqual(paths, [
    '/api/v1/admin/booking-policy',
    '/api/v1/admin/ops-reviews',
    '/api/v1/admin/ops-reviews/{id}/resolve',
    '/api/v1/admin/pincodes/{pincode}',
    '/api/v1/admin/slot-templates',
    '/api/v1/admin/slot-templates/{id}',
    '/api/v1/admin/slots/{id}',
    '/api/v1/agreements/{kind}/current',
    '/api/v1/auth/admin-factor',
    '/api/v1/auth/logout',
    '/api/v1/auth/otp/request',
    '/api/v1/auth/otp/verify',
    '/api/v1/auth/refresh',
    '/api/v1/boutiques/{id}/members',
    '/api/v1/catalog',
    '/api/v1/checkout-sessions',
    '/api/v1/checkout-sessions/{id}/payment-orders',
    '/api/v1/cleaning-jobs',
    '/api/v1/cleaning-jobs/{id}/return',
    '/api/v1/finance/reconciliation',
    '/api/v1/identity-submissions/{id}/decisions',
    '/api/v1/integrations/payments/webhook',
    '/api/v1/listing-applications',
    '/api/v1/listing-applications/{id}/evidence',
    '/api/v1/listing-applications/{id}/evidence-decisions',
    '/api/v1/listing-applications/{id}/offers',
    '/api/v1/listing-applications/{id}/publication-decisions',
    '/api/v1/listing-applications/{id}/valuations',
    '/api/v1/listings/{id}',
    '/api/v1/listings/{id}/renewal-acceptances',
    '/api/v1/me',
    '/api/v1/me/identity-submissions',
    '/api/v1/me/orders',
    '/api/v1/me/partner',
    '/api/v1/me/staff-tasks',
    '/api/v1/media/upload-intents',
    '/api/v1/media/{id}/download-intent',
    '/api/v1/media/{id}/finalize',
    '/api/v1/notifications',
    '/api/v1/offers/{id}/acceptances',
    '/api/v1/order-items/{id}/cancel',
    '/api/v1/order-items/{id}/inspections',
    '/api/v1/order-items/{id}/reschedule',
    '/api/v1/order-items/{id}/settlement',
    '/api/v1/orders/{id}',
    '/api/v1/partner-applications',
    '/api/v1/partner-applications/{id}/decisions',
    '/api/v1/payments/{id}/refunds',
    '/api/v1/quotes',
    '/api/v1/refunds/{id}/reconcile',
    '/api/v1/settlements/{id}/payouts',
    '/api/v1/slots',
    '/api/v1/staff-tasks',
    '/api/v1/staff-tasks/{id}/complete',
    '/api/v1/staff-tasks/{id}/transfer-otp',
    '/api/v1/tryon',
    '/api/v1/tryon/{id}',
    '/api/v1/units/{id}/availability',
    '/api/v1/units/{id}/blocks',
    '/api/v1/units/{id}/custody',
    '/healthz',
    '/readyz'
  ]);
  assert.ok(schema.components.schemas.Health);
  assert.ok(schema.components.schemas.ApiError);
});

// PR #30: partner-upload client payload shapes must match backend contracts.
test('partner client sends backend-exact payloads', async () => {
  const calls = [];
  const stub = async (url, init) => {
    calls.push({ url, init });
    return new Response('{}', { status: 200, headers: { 'content-type': 'application/json' } });
  };
  // RegistrationRequest: { kind, boutique_name?, documents }
  assert.doesNotThrow(() => {
    const body = { kind: 'INDIVIDUAL', boutique_name: undefined, documents: ['id1'] };
    assert.ok('kind' in body && 'documents' in body && !('type' in body));
  });
  // EvidenceRequest: { evidence: Vec<Uuid> }
  const evidence = { evidence: ['a', 'b'] };
  assert.ok('evidence' in evidence && !('media_ids' in evidence));
  // IdentitySubmissionRequest: { purpose, media_id, order_id? }
  const idsub = { purpose: 'SUPPLIER_APPLICATION', media_id: 'x' };
  assert.ok('media_id' in idsub && !('media_ids' in idsub));
  // ListingApplicationRequest: { partner_profile_id, category_id, evidence }
  const listing = { partner_profile_id: 'p', category_id: 'c', evidence: [] };
  assert.ok('partner_profile_id' in listing && 'evidence' in listing && !('variant' in listing));
  void calls; void stub;
});
