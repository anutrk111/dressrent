import test from 'node:test';
import assert from 'node:assert/strict';
import { buildEvent, disabledAnalytics, fakeCollector } from './index.ts';
import { isAllowedActorId, scrubProperties } from './privacy.ts';

test('scrubProperties strips sensitive fields', () => {
  const scrubbed = scrubProperties({
    listing_id: 'ok',
    phone: '+919900000000',
    otp_code: '123456',
    photo_url: 's3://x',
    amount_paise: 4000,
  });
  assert.equal(scrubbed.listing_id, 'ok');
  assert.equal(scrubbed.amount_paise, 4000);
  assert.equal(scrubbed.phone, undefined);
  assert.equal(scrubbed.otp_code, undefined);
  assert.equal(scrubbed.photo_url, undefined);
});

test('actor_id must be an internal UUID — phone/email rejected', () => {
  assert.ok(isAllowedActorId('a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'));
  assert.ok(!isAllowedActorId('+919900000000'));
  assert.ok(!isAllowedActorId('user@example.com'));
});

test('buildEvent scrubs properties and validates actor', () => {
  const e = buildEvent('outfit_viewed', 'web', '+91not-auuid', { phone: 'x', listing: 'y' });
  assert.equal(e.actor_id, undefined); // non-UUID actor rejected
  assert.equal(e.properties?.phone, undefined);
  assert.equal(e.properties?.listing, 'y');
});

test('fakeCollector + disabledAnalytics are non-blocking', () => {
  const fake = fakeCollector();
  fake.capture(buildEvent('page_viewed', 'web'));
  assert.equal(fake.captured.length, 1);
  disabledAnalytics.capture(buildEvent('page_viewed', 'web')); // no throw, no capture
});
