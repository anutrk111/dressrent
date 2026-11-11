import test from 'node:test';
import assert from 'node:assert/strict';
import { istCalendarDate, rentalWindowFromSlots } from '../src/index.ts';

test('IST calendar conversion at year boundary', () => {
  assert.equal(istCalendarDate('2026-11-10T04:00:00Z'), '2026-11-10');
  assert.equal(istCalendarDate('2026-12-31T19:00:00Z'), '2027-01-01');
});
test('same-day rental uses actual selected slot times', () => {
  const range = rentalWindowFromSlots(
    { starts_at: '2026-11-10T09:00:00+05:30', ends_at: '2026-11-10T10:00:00+05:30' },
    { starts_at: '2026-11-10T18:00:00+05:30', ends_at: '2026-11-10T19:00:00+05:30' },
    '2026-11-10', '2026-11-10');
  assert.equal(range.rental_start, '2026-11-10T03:30:00.000Z');
  assert.equal(range.rental_end, '2026-11-10T13:30:00.000Z');
});
test('date mismatch and reversed periods are rejected', () => {
  const d = { starts_at: '2026-11-10T09:00:00+05:30', ends_at: '2026-11-10T10:00:00+05:30' };
  const p = { starts_at: '2026-11-10T18:00:00+05:30', ends_at: '2026-11-10T19:00:00+05:30' };
  assert.throws(() => rentalWindowFromSlots(d, p, '2026-11-11', '2026-11-10'), /SLOT_DATE_MISMATCH/);
  assert.throws(() => rentalWindowFromSlots(p, d, '2026-11-10', '2026-11-10'), /INVALID_RANGE/);
});
