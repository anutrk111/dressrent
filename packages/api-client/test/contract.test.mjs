import { readFileSync } from 'node:fs';
import test from 'node:test';
import assert from 'node:assert/strict';
const schema = JSON.parse(readFileSync(new URL('../../../contracts/openapi.json', import.meta.url)));
const paths = Object.keys(schema.paths).sort();
test('contract exposes the P2 surface only', () => {
  assert.deepEqual(paths, [
    '/api/v1/auth/admin-factor',
    '/api/v1/auth/otp/request',
    '/api/v1/auth/otp/verify',
    '/api/v1/auth/refresh',
    '/api/v1/boutiques/{id}/members',
    '/api/v1/catalog',
    '/api/v1/identity-submissions/{id}/decisions',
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
    '/api/v1/partner-applications',
    '/api/v1/partner-applications/{id}/decisions',
    '/healthz',
    '/readyz'
  ]);
  assert.ok(schema.components.schemas.Health);
  assert.ok(schema.components.schemas.ApiError);
});

test('no customer-facing checkout or order surface exists before P4', () => {
  // Customer identity documents are collected only after a captured payment
  // (BR-36, P5). Orders, quotes and checkout must not exist yet.
  assert.ok(!paths.some((path) => /orders|checkout|quotes|payments/.test(path)));
});
