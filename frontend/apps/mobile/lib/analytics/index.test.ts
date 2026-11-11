import test from 'node:test';
import assert from 'node:assert/strict';
import { buildEvent, disabledAnalytics, fakeCollector } from './index.ts';
import { clientAdapter, consentAdapter, createClientAnalytics, dispatchEvent } from './dispatch.ts';
import { EVENTS } from './events.ts';
import { EVENT_SCHEMAS } from './schema.ts';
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

test('direct capture() validates — unsafe constructed events rejected', () => {
  const fake = fakeCollector();
  // Bypassing buildEvent: an event with a sensitive property value or bad actor_id.
  assert.throws(() =>
    fake.capture({
      name: 'page_viewed',
      category: 'acquisition',
      schema_version: 1,
      event_id: 'ok-1',
      occurred_at: new Date().toISOString(),
      platform: 'web',
      actor_id: '+919900000000', // not a UUID
    } as never),
  );
  assert.throws(() =>
    fake.capture({
      name: 'page_viewed',
      category: 'acquisition',
      schema_version: 1,
      event_id: 'ok-2',
      occurred_at: new Date().toISOString(),
      platform: 'web',
      properties: { query_len: 'https://x?sig=secret' },
    } as never),
  );
  assert.equal(fake.captured.length, 0, 'unsafe events must not reach the transport');
});

test('authoritative events cannot be built client-side', () => {
  assert.throws(() => buildEvent('booking_confirmed' as never, 'web'));
});

test('consent gate: disabled analytics captures nothing', () => {
  const fake = fakeCollector();
  // Simulated consent layer: capture only when enabled+consented.
  const gate = (enabled: boolean, consented: boolean, e: Parameters<typeof fake.capture>[0]) => {
    if (!enabled || !consented) return;
    fake.capture(e);
  };
  gate(false, false, buildEvent('page_viewed', 'web'));
  gate(true, false, buildEvent('page_viewed', 'web'));
  assert.equal(fake.captured.length, 0, 'no capture without enablement + consent');
  gate(true, true, buildEvent('page_viewed', 'web'));
  assert.equal(fake.captured.length, 1);
});

test('dispatchEvent: unknown name, mismatched category, unsafe props rejected', () => {
assert.throws(() => dispatchEvent({ name: 'not_a_real_event', category: 'checkout', schema_version: 1, event_id: 'x-1', occurred_at: new Date().toISOString(), platform: 'web' }));
  assert.throws(() => dispatchEvent({ name: 'outfit_viewed', category: 'checkout', schema_version: 1, event_id: 'x-2', occurred_at: new Date().toISOString(), platform: 'web' })); // outfit_viewed is discovery
  // Property smuggling: an allowlisted category but a non-approved key is dropped.
  const e = dispatchEvent({ name: 'search_performed', category: 'discovery', schema_version: 1, event_id: 'x-3', occurred_at: new Date().toISOString(), platform: 'web', properties: { result_count: 5, phone: '+9199' } });
  assert.equal((e as { properties?: { phone?: string } }).properties?.phone, undefined);
});

test('clientAdapter rejects authoritative events at runtime', () => {
const captured: unknown[] = [];
  const c = clientAdapter({ capture: (e: unknown) => captured.push(e), identify: () => {}, reset: () => {} });
  assert.throws(() => c.capture({ name: 'booking_confirmed', category: 'authoritative', schema_version: 1, event_id: 'x-4', occurred_at: new Date().toISOString(), platform: 'backend' }));
});

test('consentAdapter: no capture without enablement+consent, reset on withdrawal', () => {
const captured: unknown[] = [];
  const a = consentAdapter({ capture: (e: unknown) => captured.push(e), identify: () => {}, reset: () => captured.splice(0) });
  a.capture(buildEvent('page_viewed', 'web')); // disabled
  assert.equal(captured.length, 0);
  a.configure(true);
  a.capture(buildEvent('page_viewed', 'web')); // enabled but no consent
  assert.equal(captured.length, 0);
  a.setConsent(true);
  a.capture(buildEvent('page_viewed', 'web')); // enabled + consent
  assert.equal(captured.length, 1);
  a.setConsent(false); // withdrawal clears queue
  assert.equal(captured.length, 0);
});

test('identify accepts only valid UUIDs and never throws into workflows', () => {
const ids: string[] = [];
  const a = consentAdapter({ capture: () => {}, identify: (id: string) => ids.push(id), reset: () => {} });
  a.configure(true); a.setConsent(true);
  a.identify('+919900000000');       // not a UUID → dropped
  a.identify('user@example.com');    // not a UUID → dropped
  a.identify('a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'); // valid → accepted
  assert.deepEqual(ids, ['a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11']);
});

test('createClientAnalytics composes consent+client-only+validation in order', () => {
const captured: unknown[] = [];
  const a = createClientAnalytics({ capture: (e: unknown) => captured.push(e), identify: () => {}, reset: () => {} });
  a.configure(true); a.setConsent(true);
  // Authoritative event via the client factory → dropped (doesn't throw).
  a.capture({ name: 'booking_confirmed', category: 'authoritative', schema_version: 1, event_id: 'x-1', occurred_at: new Date().toISOString(), platform: 'backend' });
  // Forged platform can't sneak an authoritative event through.
  a.capture({ name: 'order_settled', category: 'authoritative', schema_version: 1, event_id: 'x-2', occurred_at: new Date().toISOString(), platform: 'backend' });
  assert.equal(captured.length, 0);
  a.capture(buildEvent('outfit_viewed', 'web'));
  assert.equal(captured.length, 1);
});

test('createClientAnalytics: real transport receives identify/reset through the chain', () => {
  // Stateful fake transport — tracks identity + queue like a real adapter.
  const transport = {
    identity: undefined as string | undefined,
    captured: [] as unknown[],
    capture(e: unknown) { this.captured.push(e); },
    identify(id: string) { this.identity = id; },
    reset() { this.identity = undefined; this.captured.splice(0); },
  };
  const a = createClientAnalytics(transport);
  a.configure(true);
  a.setConsent(true);
  a.identify('a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11');
  assert.equal(transport.identity, 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11', 'identify reaches transport');
  a.identify('+91phone');
  assert.equal(transport.identity, 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11', 'invalid id dropped');
  a.capture(buildEvent('outfit_viewed', 'web'));
  assert.equal(transport.captured.length, 1);
  // Consent withdrawal clears identity + queue on the REAL transport.
  a.setConsent(false);
  assert.equal(transport.identity, undefined);
  assert.equal(transport.captured.length, 0);
  // Re-enabling without renewed consent doesn't transmit.
  a.configure(false);
  a.configure(true);
  a.capture(buildEvent('outfit_viewed', 'web'));
  assert.equal(transport.captured.length, 0, 'consent revoked on disable');
});

test('per-event schemas reject out-of-bounds values and unknown keys', () => {
// item_count out of range → dropped; unknown key → dropped.
  const e = dispatchEvent({
    name: 'quote_created', category: 'checkout', schema_version: 1,
    event_id: 'x-1', occurred_at: new Date().toISOString(), platform: 'web',
    properties: { item_count: 999, secret: 'x' },
  });
  assert.equal(e.properties?.item_count, undefined);
  assert.equal(e.properties?.secret, undefined);
  // NaN/Infinity rejected.
  const e2 = dispatchEvent({
    name: 'tryon_completed', category: 'tryon', schema_version: 1,
    event_id: 'x-2', occurred_at: new Date().toISOString(), platform: 'web',
    properties: { session_id: 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11', latency_ms: Number.NaN },
  });
  assert.equal(e2.properties?.latency_ms, undefined);
});

test('dispatchEvent does not mutate caller input and strips unknown top-level fields', () => {
const unsafe = Object.freeze({
    name: 'outfit_viewed', category: 'discovery', schema_version: 1,
    event_id: 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11',
    occurred_at: new Date().toISOString(), platform: 'web',
    phone: '+919900000000',           // unknown sensitive top-level field
    internal_note: 'leak',            // unknown top-level field
    properties: Object.freeze({ category_id: 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11', phone: 'x' }),
  });
  const out = dispatchEvent(unsafe); // must not throw on frozen input
  assert.ok(!Object.hasOwn(out, 'phone'), 'top-level leak stripped');
  assert.ok(!Object.hasOwn(out, 'internal_note'));
  assert.equal(out.properties?.category_id, 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11');
  assert.equal(out.properties?.phone, undefined);
});

test('clientAdapter rejects forged platform: backend even for behavioral events', () => {
  const captured: unknown[] = [];
  const c = clientAdapter({ capture: (e: unknown) => captured.push(e), identify: () => {}, reset: () => {} });
  // A behavioral event forged as 'backend' platform must not reach the client adapter.
  assert.throws(() => c.capture({ name: 'outfit_viewed', category: 'discovery', schema_version: 1, event_id: 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11', occurred_at: new Date().toISOString(), platform: 'backend' }));
});

test('EVENT_SCHEMAS and EVENTS stay in sync — no orphans, no missing', () => {
  for (const name of Object.keys(EVENTS)) {
    assert.ok(name in EVENT_SCHEMAS, `event ${name} missing a schema`);
  }
  for (const name of Object.keys(EVENT_SCHEMAS)) {
    assert.ok(name in EVENTS, `schema for unknown event ${name}`);
  }
});
