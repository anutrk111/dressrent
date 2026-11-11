import test from 'node:test';
import assert from 'node:assert/strict';
import { completeSignIn, type SessionLike } from './authFlow.ts';
import { SessionStore, type SecureStoreLike } from './sessionCore.ts';

const mem = () => {
  const m = new Map<string, string>();
  const store: SecureStoreLike = {
    getItemAsync: async (k) => m.get(k) ?? null,
    setItemAsync: async (k, v) => { m.set(k, v); },
    deleteItemAsync: async (k) => { m.delete(k); },
  };
  return { m, store };
};
const tok = (exp: number) => `${btoa(JSON.stringify({ exp })).replace(/\+/g, '-').replace(/\//g, '_').replace(/=/g, '')}.s`;
const NOW = 1_800_000_000;
const asSession = (s: SessionStore): SessionLike => s;

test('committed sign-in returns the fetched profile', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  const me = await completeSignIn(asSession(s), tok(NOW + 600), async () => ({ id: 1 }));
  assert.deepEqual(me, { id: 1 });
});

test('superseded sign-in never calls fetchMe', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  let fetched = 0;
  const a = completeSignIn(asSession(s), tok(NOW + 500), async () => { fetched++; return { id: 1 }; });
  const b = completeSignIn(asSession(s), tok(NOW + 700), async () => { fetched++; return { id: 2 }; });
  const [ra, rb] = await Promise.all([a, b]);
  assert.equal(ra, null);  // stale account's response never returned
  assert.deepEqual(rb, { id: 2 });
  assert.equal(fetched, 1); // only the winning intent fetched
});

test('logout during profile fetch discards the stale response', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  let releaseMe!: (v: { id: number }) => void;
  const me = completeSignIn(asSession(s), tok(NOW + 600), () => new Promise((r) => { releaseMe = r; }));
  await new Promise((r) => setImmediate(r)); // sign-in commits, fetch starts
  await s.signOut();                        // logout while getMe in flight
  releaseMe({ id: 1 });                    // stale response arrives
  assert.equal(await me, null);            // discarded — UI never sees it
});

import { staffSignIn } from './authFlow.ts';

test('staff sign-in with good credentials completes a session', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  const r = await staffSignIn(asSession(s), {
    passwordLogin: async () => ({ access_token: tok(NOW + 600), password_change_required: false }),
    completePasswordChange: async () => { throw new Error('unreachable'); },
    fetchMe: async () => ({ id: 7 }),
  });
  assert.equal(r.kind, 'session');
  assert.deepEqual(r.kind === 'session' ? r.me : null, { id: 7 });
});

test('staff forced change: finish() completes change then signs in', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  let changed = '';
  const r = await staffSignIn(asSession(s), {
    passwordLogin: async () => ({ access_token: '', password_change_required: true, change_token: 'ct-1' }),
    completePasswordChange: async (ct: string, pw: string) => {
      changed = `${ct}:${pw}`;
      return { access_token: tok(NOW + 600) };
    },
    fetchMe: async () => ({ id: 8 }),
  });
  assert.equal(r.kind, 'change_required');
  if (r.kind !== 'change_required') return;
  assert.equal(r.change_token, 'ct-1');
  const me = await r.finish('New-Staple-42');
  assert.equal(changed, 'ct-1:New-Staple-42');
  assert.deepEqual(me, { id: 8 });
  assert.ok((s.getToken() ?? '').split('.').length === 2, 'real backend token shape stored');
});
