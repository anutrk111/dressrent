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
const tok = (exp: number) => `h.${btoa(JSON.stringify({ exp })).replace(/\+/g, '-').replace(/\//g, '_').replace(/=/g, '')}.s`;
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
