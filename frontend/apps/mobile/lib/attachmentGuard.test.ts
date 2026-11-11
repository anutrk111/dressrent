import test from 'node:test';
import assert from 'node:assert/strict';
import { attachmentIsCurrent } from './attachmentGuard.ts';

test('upload for A cannot attach to B after target switch', () => {
  const a = { gen: 1, targetId: 'app-A', opId: 5 };
  // Same capture attaches.
  assert.ok(attachmentIsCurrent(a, { gen: 1, targetId: 'app-A', opId: 5 }));
  // Target switched to B while upload was in flight — attach rejected.
  assert.ok(!attachmentIsCurrent(a, { gen: 1, targetId: 'app-B', opId: 6 }));
  // Account switch (generation bump) also rejects.
  assert.ok(!attachmentIsCurrent(a, { gen: 2, targetId: 'app-A', opId: 7 }));
  // A newer upload on the same app (op id advanced) rejects the old one.
  assert.ok(!attachmentIsCurrent(a, { gen: 1, targetId: 'app-A', opId: 6 }));
});

test('deferred upload for A never attaches after switching to B', async () => {
  // Simulates ResubmitBlock: capture at upload start, live refs at resolve.
  let live = { gen: 1, targetId: 'A', opId: 1 };
  const evidenceB: string[] = [];
  const captured = { gen: 1, targetId: 'A', opId: 1 };
  // Upload A still in flight; user switches to app B.
  live = { gen: 1, targetId: 'B', opId: 2 };
  // Upload A resolves — the guard must reject attaching it anywhere.
  const tryAttach = (id: string) => {
    if (!attachmentIsCurrent(captured, live)) return false;
    evidenceB.push(id);
    return true;
  };
  assert.equal(tryAttach('media-A'), false);
  assert.deepEqual(evidenceB, [], 'A media must never appear in B evidence');
});
