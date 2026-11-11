import test from 'node:test';
import assert from 'node:assert/strict';
import { canAcceptOffer, defaultTarget } from './offerGuard.ts';

const APP = (id: string, state = 'NEEDS_INFORMATION') => ({ id, state });
const OFFER = { id: 'o1', agreement_id: 'ag1', agreement_version: '1.0' };

test('defaultTarget: no apps → undefined; first NEEDS_INFORMATION default', () => {
  assert.equal(defaultTarget([], ''), undefined);
  assert.equal(defaultTarget(undefined, ''), undefined);
  const [a, b, c] = [APP('a'), APP('b', 'VALUATION_PENDING'), APP('c')];
  const t = defaultTarget([a, b, c], '');
  assert.equal(t?.id, 'a', 'first NEEDS_INFORMATION selected without manual pick');
  assert.equal(defaultTarget([a, b, c], 'c')?.id, 'c', 'explicit selection wins');
});

test('canAcceptOffer: exact ack required — stale/mismatch rejected', () => {
  const ack = { agreementId: 'ag1', version: '1.0', hash: 'h1' };
  const loaded = { key: 'o1:ag1:1.0', hash: 'h1' };
  assert.ok(canAcceptOffer(ack, loaded, OFFER), 'exact match accepts');
  // No acknowledgment stored.
  assert.equal(canAcceptOffer(undefined, loaded, OFFER), false);
  // Agreement loaded but never acknowledged.
  assert.equal(canAcceptOffer({ agreementId: 'ag1', version: '1.0', hash: 'h1' }, null, OFFER), false);
  // Hash mismatch — stale acknowledgment vs fetched agreement.
  assert.equal(canAcceptOffer(ack, { key: 'o1:ag1:1.0', hash: 'h2' }, OFFER), false);
  // Different agreement fetched (different key) disables the ack.
  assert.equal(canAcceptOffer(ack, { key: 'o1:ag2:2.0', hash: 'h1' }, OFFER), false);
  // Different offer entirely.
  assert.equal(canAcceptOffer(ack, loaded, { ...OFFER, id: 'o2' }), false);
});
