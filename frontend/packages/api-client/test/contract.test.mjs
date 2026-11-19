import { readFileSync } from 'node:fs';
import test from 'node:test';
import assert from 'node:assert/strict';
const schema = JSON.parse(readFileSync(new URL('../../../../contracts/openapi.json', import.meta.url)));
const paths = Object.keys(schema.paths).sort();
test('contract exposes the current surface only', () => {
  assert.deepEqual(paths, [
    '/api/v1/admin/agreements',
    '/api/v1/admin/analytics/bookings',
    '/api/v1/admin/analytics/funnel',
    '/api/v1/admin/analytics/inventory',
    '/api/v1/admin/analytics/overview',
    '/api/v1/admin/analytics/partners',
    '/api/v1/admin/analytics/revenue',
    '/api/v1/admin/audit-events',
    '/api/v1/admin/booking-policy',
    '/api/v1/admin/categories',
    '/api/v1/admin/cities',
    '/api/v1/admin/cleaning-jobs',
    '/api/v1/admin/designs',
    '/api/v1/admin/idempotency-records',
    '/api/v1/admin/identity-submissions',
    '/api/v1/admin/inspections',
    '/api/v1/admin/integrations',
    '/api/v1/admin/integrations/{category}',
    '/api/v1/admin/integrations/{category}/enablement',
    '/api/v1/admin/integrations/{category}/test',
    '/api/v1/admin/listing-applications',
    '/api/v1/admin/listings',
    '/api/v1/admin/metrics',
    '/api/v1/admin/notification-templates',
    '/api/v1/admin/notifications',
    '/api/v1/admin/offers',
    '/api/v1/admin/ops-overview',
    '/api/v1/admin/ops-reviews',
    '/api/v1/admin/ops-reviews/{id}/resolve',
    '/api/v1/admin/orders',
    '/api/v1/admin/partner-applications',
    '/api/v1/admin/payouts',
    '/api/v1/admin/pincodes',
    '/api/v1/admin/pincodes/{pincode}',
    '/api/v1/admin/policy-versions',
    '/api/v1/admin/refunds',
    '/api/v1/admin/renewals',
    '/api/v1/admin/role-bindings',
    '/api/v1/admin/role-bindings/{binding_id}',
    '/api/v1/admin/roles',
    '/api/v1/admin/settlements',
    '/api/v1/admin/slot-instances',
    '/api/v1/admin/slot-templates',
    '/api/v1/admin/slot-templates/{id}',
    '/api/v1/admin/slots/{id}',
    '/api/v1/admin/staff',
    '/api/v1/admin/staff-tasks',
    '/api/v1/admin/tryon-sessions',
    '/api/v1/admin/units',
    '/api/v1/admin/users',
    '/api/v1/admin/users/{id}',
    '/api/v1/admin/users/{id}/password-reset',
    '/api/v1/admin/users/{id}/reactivate',
    '/api/v1/admin/users/{id}/roles',
    '/api/v1/admin/users/{id}/suspend',
    '/api/v1/admin/variants',
    '/api/v1/admin/visits',
    '/api/v1/admin/waha/qr',
    '/api/v1/admin/waha/start',
    '/api/v1/admin/waha/status',
    '/api/v1/admin/waha/test',
    '/api/v1/agreements/{id}',
    '/api/v1/agreements/{kind}/current',
    '/api/v1/auth/logout',
    '/api/v1/auth/otp/request',
    '/api/v1/auth/otp/verify',
    '/api/v1/auth/password-change',
    '/api/v1/auth/password-login',
    '/api/v1/auth/refresh',
    '/api/v1/boutiques/{id}/members',
    '/api/v1/catalog',
    '/api/v1/checkout-sessions',
    '/api/v1/checkout-sessions/{id}',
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
    '/api/v1/me/password',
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
    '/readyz',
  ]);
  assert.ok(schema.components.schemas.Health);
  assert.ok(schema.components.schemas.ApiError);
});

// PR #30: real request-level tests — invoke the actual helpers through a
// stubbed global fetch and assert URL, method, body and auth headers.
test('partner client sends backend-exact requests', async () => {
  const calls = [];
  const real = globalThis.fetch;
  globalThis.fetch = async (url, init) => {
    calls.push({ url: String(url), init });
    return new Response('{"application_id":"a1"}', { status: 200, headers: { 'content-type': 'application/json' } });
  };
  try {
    const { createPartnerApplication, createListingApplication, submitEvidence, submitIdentity } = await import('../src/index.ts');
    const base = 'https://api.example.com';
    const tok = 'tok123';
    await createPartnerApplication(base, tok, { kind: 'INDIVIDUAL', documents: ['d1'] });
    await createListingApplication(base, tok, { partner_profile_id: 'p1', category_id: 'c1', evidence: ['e1'] });
    await submitEvidence(base, tok, 'app1', ['e1', 'e2']);
    await submitIdentity(base, tok, 'm1', 'SUPPLIER_APPLICATION');
    await submitIdentity(base, tok, 'm2', 'CUSTOMER_BOOKING', 'order9');
  } finally {
    globalThis.fetch = real;
  }
  const [reg, listing, evid, idsub, idsubOrder] = calls;
  assert.equal(reg.url, 'https://api.example.com/api/v1/partner-applications');
  assert.equal(reg.init.method, 'POST');
  assert.deepEqual(JSON.parse(reg.init.body), { kind: 'INDIVIDUAL', documents: ['d1'] });
  assert.equal(reg.init.headers.authorization, `Bearer tok123`);
  assert.equal(listing.url, 'https://api.example.com/api/v1/listing-applications');
  assert.deepEqual(JSON.parse(listing.init.body), { partner_profile_id: 'p1', category_id: 'c1', evidence: ['e1'] });
  assert.equal(evid.url, 'https://api.example.com/api/v1/listing-applications/app1/evidence');
  assert.deepEqual(JSON.parse(evid.init.body), { evidence: ['e1', 'e2'] });
  assert.equal(idsub.url, 'https://api.example.com/api/v1/me/identity-submissions');
  assert.deepEqual(JSON.parse(idsub.init.body), { purpose: 'SUPPLIER_APPLICATION', media_id: 'm1' });
  assert.deepEqual(JSON.parse(idsubOrder.init.body), { purpose: 'CUSTOMER_BOOKING', media_id: 'm2', order_id: 'order9' });
});
