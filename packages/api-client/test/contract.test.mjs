import { readFileSync } from 'node:fs';
import test from 'node:test';
import assert from 'node:assert/strict';
const schema = JSON.parse(readFileSync(new URL('../../../contracts/openapi.json', import.meta.url)));
test('foundation contract exposes health and readiness only', () => {
  assert.deepEqual(Object.keys(schema.paths).sort(), ['/healthz', '/readyz']);
  assert.ok(schema.components.schemas.Health);
  assert.ok(schema.components.schemas.ApiError);
});
