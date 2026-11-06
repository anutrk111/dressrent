import { readFileSync } from 'node:fs';
import test from 'node:test';
import assert from 'node:assert/strict';
const schema = JSON.parse(readFileSync(new URL('../../../contracts/openapi.json', import.meta.url)));
const paths = Object.keys(schema.paths).sort();
test('contract exposes the P4 surface only', () => {
  assert.deepEqual(paths, [
    '/api/v1/auth/admin-factor',
    '/api/v1/auth/otp/request',
    '/api/v1/auth/otp/verify',
    '/api/v1/auth/refresh',
    '/api/v1/boutiques/{id}/members',
    '/api/v1/catalog',
    '/api/v1/checkout-sessions',
    '/api/v1/checkout-sessions/{id}/payment-orders',
    '/api/v1/identity-submissions/{id}/decisions',
    '/api/v1/integrations/payments/webhook',
    '/api/v1/listing-applications',
    '/api/v1/listing-applications/{id}/evidence',
    '/api/v1/listing-applications/{id}/evidence-decisions',
    '/api/v1/listing-applications/{id}/offers',
    '/api/v1/listing-applications/{id}/publication-decisions',
    '/api/v1/listing-applications/{id}/valuations',
    '/api/v1/listings/{id}/renewal-acceptances',
    '/api/v1/me',
    '/api/v1/me/identity-submissions',
    '/api/v1/media/upload-intents',
    '/api/v1/media/{id}/download-intent',
    '/api/v1/media/{id}/finalize',
    '/api/v1/offers/{id}/acceptances',
    '/api/v1/orders/{id}',
    '/api/v1/partner-applications',
    '/api/v1/partner-applications/{id}/decisions',
    '/api/v1/payments/{id}/refunds',
    '/api/v1/quotes',
    '/api/v1/units/{id}/availability',
    '/api/v1/units/{id}/blocks',
    '/healthz',
    '/readyz'
  ]);
  assert.ok(schema.components.schemas.Health);
  assert.ok(schema.components.schemas.ApiError);
});

test('customer identity submissions stay supplier-purpose only', () => {
  // BR-36: customer ID is collected only after captured payment (P5 endpoint).
  assert.ok(!paths.some((p) => p.includes('customer-identity')));
});
