import test from 'node:test';
import assert from 'node:assert/strict';
import { SessionStore, decodeExp, type SecureStoreLike } from './sessionCore.ts';

const mem = () => {
  const m = new Map<string, string>();
  const store: SecureStoreLike = {
    getItemAsync: async (k) => m.get(k) ?? null,
    setItemAsync: async (k, v) => { m.set(k, v); },
    deleteItemAsync: async (k) => { m.delete(k); },
  };
  return { m, store };
};
const tok = (exp: number) => `h.${Buffer.from(JSON.stringify({ exp })).toString('base64url')}.s`;
const NOW = 1_800_000_000;

test('decodeExp reads jwt payload', () => {
  assert.equal(decodeExp(tok(NOW + 100)), NOW + 100);
  assert.equal(decodeExp('garbage'), null);
});

test('restart: hydrate restores a valid persisted token', async () => {
  const { m, store } = mem();
  m.set('dr_access_token', tok(NOW + 600));
  const s = new SessionStore(store, () => NOW);
  await s.hydrate();
  assert.equal(s.getToken(), tok(NOW + 600));
});

test('expired persisted token is dropped, not restored', async () => {
  const { m, store } = mem();
  m.set('dr_access_token', tok(NOW - 10));
  const s = new SessionStore(store, () => NOW);
  await s.hydrate();
  assert.equal(s.getToken(), null);
  assert.equal(m.has('dr_access_token'), false);
});

test('hydrate cannot resurrect a token after login or account switch', async () => {
  const { m, store } = mem();
  m.set('dr_access_token', tok(NOW + 600)); // old token on disk
  let release!: (v: string | null) => void;
  store.getItemAsync = () => new Promise((r) => { release = r; });
  const s = new SessionStore(store, () => NOW);
  const h = s.hydrate();
  await s.signIn(tok(NOW + 900)); // login completes before hydrate resolves
  release(m.get('dr_access_token')!);
  await h;
  assert.equal(s.getToken(), tok(NOW + 900));
});

test('logout during hydration stays logged out', async () => {
  const { m, store } = mem();
  m.set('dr_access_token', tok(NOW + 600));
  let release!: (v: string | null) => void;
  store.getItemAsync = () => new Promise((r) => { release = r; });
  const s = new SessionStore(store, () => NOW);
  const h = s.hydrate();
  await s.signOut();
  release(tok(NOW + 600));
  await h;
  assert.equal(s.getToken(), null);
});

test('failed persistence leaves the session signed out and reports', async () => {
  const { store } = mem();
  store.setItemAsync = async () => { throw new Error('DISK_FULL'); };
  const s = new SessionStore(store, () => NOW);
  await assert.rejects(() => s.signIn(tok(NOW + 600)), /DISK_FULL/);
  assert.equal(s.getToken(), null);
});

test('signing in an expired token is rejected', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  await assert.rejects(() => s.signIn(tok(NOW - 5)), /TOKEN_EXPIRED/);
  assert.equal(s.getToken(), null);
});

test('logout clears persisted entry and notifies subscribers', async () => {
  const { m, store } = mem();
  const s = new SessionStore(store, () => NOW);
  await s.signIn(tok(NOW + 600));
  let notified = 0;
  s.subscribe(() => notified++);
  await s.signOut();
  assert.equal(s.getToken(), null);
  assert.equal(m.has('dr_access_token'), false);
  assert.ok(notified >= 1); // signOut notified
});
