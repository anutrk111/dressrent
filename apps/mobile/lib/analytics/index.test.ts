import test from 'node:test';
import assert from 'node:assert/strict';
import { buildEvent, disabledAnalytics, fakeCollector } from './index.ts';
import { allowlistProperties, isAllowedActorId } from './privacy.ts';

test('allowlistProperties keeps only approved keys and scrubs sensitive values', () => {
  const scrubbed = allowlistProperties('discovery', {
    result_count: 10,
    phone: '+919900000000',      // not allowlisted → dropped
    otp_code: '123456',         // not allowlisted → dropped
    query_len: 'https://x?sig=y', // allowlisted key but sensitive value → dropped
    nested: { deep: 1 },           // non-primitive → dropped
  });
  assert.equal(scrubbed.result_count, 10);
  assert.equal(scrubbed.phone, undefined);
  assert.equal(scrubbed.otp_code, undefined);
  assert.equal(scrubbed.query_len, undefined);
  assert.equal(scrubbed.nested, undefined);
});

test('actor_id must be an internal UUID — phone/email rejected', () => {
  assert.ok(isAllowedActorId('a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'));
  assert.ok(!isAllowedActorId('+919900000000'));
  assert.ok(!isAllowedActorId('user@example.com'));
});

test('buildEvent scrubs properties and validates actor', () => {
  const e = buildEvent('outfit_viewed', 'web', '+91not-auuid', { phone: 'x', result_count: 5 });
  assert.equal(e.actor_id, undefined); // non-UUID actor rejected
  assert.equal(e.properties?.phone, undefined);
  assert.equal(e.properties?.result_count, 5);
});

test('fakeCollector + disabledAnalytics are non-blocking', () => {
  const fake = fakeCollector();
  fake.capture(buildEvent('page_viewed', 'web'));
  assert.equal(fake.captured.length, 1);
  disabledAnalytics.capture(buildEvent('page_viewed', 'web')); // no throw, no capture
});
