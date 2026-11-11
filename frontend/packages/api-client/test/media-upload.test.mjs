import test from 'node:test';
import assert from 'node:assert/strict';
import { uploadMedia } from '../src/index.ts';

test('oversized or empty images rejected before creating upload intent', async () => {
  await assert.rejects(uploadMedia('/api/bff', '', 'IDENTITY_DOCUMENT', new Uint8Array(0), 'image/png'), /IMAGE_SIZE_INVALID/);
  await assert.rejects(uploadMedia('/api/bff', '', 'TRYON_INPUT', new Uint8Array(10 * 1024 * 1024 + 1), 'image/jpeg'), /IMAGE_SIZE_INVALID/);
});
test('unsupported MIME is rejected before network calls', async () => {
  await assert.rejects(uploadMedia('/api/bff', '', 'IDENTITY_DOCUMENT', new Uint8Array([1]), 'text/html'), /IMAGE_TYPE_INVALID/);
});
