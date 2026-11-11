import test from 'node:test';
import assert from 'node:assert/strict';
import { safeInternalPath } from '../src/index.ts';

test('internal paths pass', () => {
  assert.equal(safeInternalPath('/checkout?listing=abc'), '/checkout?listing=abc');
  assert.equal(safeInternalPath('/orders/123'), '/orders/123');
});
test('open-redirect tricks rejected', () => {
  assert.equal(safeInternalPath('//evil.com'), null);
  assert.equal(safeInternalPath('/\\evil'), null);
  assert.equal(safeInternalPath('/evil\n'), null);
  assert.equal(safeInternalPath('https://evil.com'), null);
  assert.equal(safeInternalPath('%2F%2Fevil.com'), null);
  assert.equal(safeInternalPath('javascript:alert(1)'), null);
  assert.equal(safeInternalPath(''), null);
  assert.equal(safeInternalPath(null), null);
});
