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
