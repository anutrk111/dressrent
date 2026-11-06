import { readFileSync } from 'node:fs';
import test from 'node:test';
import assert from 'node:assert/strict';
const schema = JSON.parse(readFileSync(new URL('../../../contracts/openapi.json', import.meta.url)));
test('contract exposes P1 surface only', () => {
  assert.deepEqual(Object.keys(schema.paths).sort(), [
    '/api/v1/auth/admin-factor',
    '/api/v1/auth/otp/request',
    '/api/v1/auth/otp/verify',
    '/api/v1/auth/refresh',
    '/api/v1/boutiques/{id}/members',
    '/api/v1/me',
    '/api/v1/media/upload-intents',
    '/api/v1/media/{id}/download-intent',
    '/api/v1/media/{id}/finalize',
    '/healthz',
    '/readyz'
  ]);
  assert.ok(schema.components.schemas.Health);
  assert.ok(schema.components.schemas.ApiError);
});

test('customer identity submission is not exposed before P5', () => {
  assert.ok(!Object.keys(schema.paths).some((path) => path.includes('identity-submissions')));
});
