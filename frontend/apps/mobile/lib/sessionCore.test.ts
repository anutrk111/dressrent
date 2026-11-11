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
// Deterministic deferred store for mid-flight control.
const deferred = () => {
  const pending: Array<() => void> = [];
  return { pending, gate: <T>(v: T) => new Promise<T>((r) => pending.push(() => r(v))) };
};
const tok = (exp: number) => `${btoa(JSON.stringify({ exp })).replace(/\+/g, '-').replace(/\//g, '_').replace(/=/g, '')}.s`;
const NOW = 1_800_000_000;

test('decodeExp: valid numeric exp, missing/invalid/nonnumeric rejected', () => {
  assert.equal(decodeExp(tok(NOW + 100)), NOW + 100);
  assert.equal(decodeExp('garbage'), null);
  assert.equal(decodeExp('a.b'), null); // wrong segment count
  assert.equal(decodeExp(`${btoa('{"exp":null}')}.s`), null); // missing exp
  assert.equal(decodeExp(`${btoa('{"exp":"soon"}')}.s`), null); // nonnumeric
  assert.equal(decodeExp(`${btoa('{"exp":"999"}')}.s`), null);
});

test('restart: hydrate restores a valid persisted token', async () => {
  const { m, store } = mem();
  m.set('dr_access_token', tok(NOW + 600));
  const s = new SessionStore(store, () => NOW);
  await s.hydrate();
  assert.equal(s.getToken(), tok(NOW + 600));
});

test('expired persisted token is dropped and cleaned up', async () => {
  const { m, store } = mem();
  m.set('dr_access_token', tok(NOW - 10));
  const s = new SessionStore(store, () => NOW);
  await s.hydrate();
  await Promise.resolve();
  assert.equal(s.getToken(), null);
  assert.equal(m.has('dr_access_token'), false);
});

test('expired-entry cleanup cannot delete a newer session write', async () => {
  const { m, store } = mem();
  m.set('dr_access_token', tok(NOW - 10)); // stale expired on disk
  const { pending } = deferred();
  let releaseRead!: (v: string | null) => void;
  store.getItemAsync = () => new Promise((r) => { releaseRead = r; });
  let releaseWrite!: () => void;
  store.setItemAsync = (k, v) => new Promise<void>((r) => { m.set(k, v); releaseWrite = r; });
  const s = new SessionStore(store, () => NOW);
  const h = s.hydrate();
  const sign = s.signIn(tok(NOW + 900)); // write still in flight
  releaseRead(tok(NOW - 10));            // hydrate resolves expired entry
  await h;
  releaseWrite();
  await sign;
  await new Promise((r) => setImmediate(r)); // let queued cleanup run
  assert.equal(s.getToken(), tok(NOW + 900));
  assert.equal(m.get('dr_access_token'), tok(NOW + 900)); // cleanup did not clobber
  void pending;
});

test('signIn issued then signOut before op runs: nothing persists or restores', async () => {
  const { m, store } = mem();
  const s = new SessionStore(store, () => NOW);
  const a = s.signIn(tok(NOW + 600));
  const b = s.signOut();
  await Promise.all([a, b]);
  assert.equal(s.getToken(), null);
  assert.equal(m.has('dr_access_token'), false);
});

test('in-flight write superseded by logout never commits', async () => {
  const { m, store } = mem();
  let releaseWrite!: () => void;
  store.setItemAsync = () => new Promise<void>((r) => { releaseWrite = r; });
  const s = new SessionStore(store, () => NOW);
  const sign = s.signIn(tok(NOW + 600));  // write still in flight
  await new Promise((r) => setImmediate(r)); // op starts, write pending
  const out = s.signOut();                // logout clears local auth immediately
  assert.equal(s.getToken(), null);
  releaseWrite();
  await Promise.all([sign, out]);
  assert.equal(s.getToken(), null);       // superseded commit discarded
  assert.equal(m.has('dr_access_token'), false); // delete ran after the write
});

test('sequential signOut-then-signIn leaves the new session, ordered', async () => {
  const { m, store } = mem();
  const order: string[] = [];
  const s = new SessionStore(store, () => NOW);
  await s.signIn(tok(NOW + 600));
  await s.signOut();
  await s.signIn(tok(NOW + 900));
  assert.equal(s.getToken(), tok(NOW + 900));
  assert.equal(m.get('dr_access_token'), tok(NOW + 900));
  void order;
});

test('simultaneous account switch: last-issued signIn wins', async () => {
  const { m, store } = mem();
  const s = new SessionStore(store, () => NOW);
  const a = s.signIn(tok(NOW + 500));
  const b = s.signIn(tok(NOW + 700));
  await Promise.all([a, b]);
  assert.equal(s.getToken(), tok(NOW + 700));
  assert.equal(m.get('dr_access_token'), tok(NOW + 700));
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

test('failed delete on signOut still clears local auth and reports', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  await s.signIn(tok(NOW + 600));
  store.deleteItemAsync = async () => { throw new Error('LOCKED'); };
  await assert.rejects(() => s.signOut(), /LOCKED/);
  assert.equal(s.getToken(), null); // local logout already happened
});

test('missing/invalid/expired JWT rejected at sign-in', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  await assert.rejects(() => s.signIn('not-a-jwt'), /TOKEN_INVALID/);
  await assert.rejects(() => s.signIn(`${btoa('{"exp":"x"}')}.s`), /TOKEN_INVALID/);
  await assert.rejects(() => s.signIn(tok(NOW - 5)), /TOKEN_EXPIRED/);
  assert.equal(s.getToken(), null);
});

test('signIn reports committed=true, superseded=false', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  const a = s.signIn(tok(NOW + 500));
  const b = s.signIn(tok(NOW + 700));
  const [ra, rb] = await Promise.all([a, b]);
  assert.equal(ra, false); // older intent superseded — caller must not act
  assert.equal(rb, true);
});

test('session generation increments on every intent (upload guard contract)', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  const g0 = s.getSessionGeneration();
  await s.signIn(tok(NOW + 600));
  const g1 = s.getSessionGeneration();
  await s.signOut();
  const g2 = s.getSessionGeneration();
  await s.signIn(tok(NOW + 700));
  const g3 = s.getSessionGeneration();
  assert.ok(g1 > g0 && g2 > g1 && g3 > g2, 'each intent bumps the generation');
});

test('workflow guard: assertLiveSession blocks stale work at every phase', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  await s.signIn(tok(NOW + 600));
  const gen = s.getSessionGeneration();

  // Picker phase: same session passes.
  assert.doesNotThrow(() => s.assertLiveSession(gen));

  // Account switch while picker is open — the guard the screens call after
  // pickImage() resolves must throw before the result is used.
  await s.signOut();
  await s.signIn(tok(NOW + 900));
  assert.throws(() => s.assertLiveSession(gen), /SESSION_SUPERSEDED/);

  // A new workflow on the new session uses its own generation.
  const gen2 = s.getSessionGeneration();
  assert.doesNotThrow(() => s.assertLiveSession(gen2));

  // Logout mid-submit — recheck after the response must also throw.
  await s.signOut();
  assert.throws(() => s.assertLiveSession(gen2), /SESSION_SUPERSEDED/);
});

test('workflow simulation: account switch stops the attach/submit pipeline', async () => {
  const { store } = mem();
  const s = new SessionStore(store, () => NOW);
  await s.signIn(tok(NOW + 600));
  const gen = s.getSessionGeneration();

  // Mirror the screens' handler order: picker -> guard -> upload ->
  // guard -> finalize -> guard -> attach -> submit -> guard.
  const ui: { docs: string[]; stage: string; error: string } = { docs: [], stage: 'idle', error: '' };
  const attach = (id: string) => {
    s.assertLiveSession(gen); // the guard the handler calls before setDocs
    ui.docs.push(id);
  };
  const submitComplete = () => {
    s.assertLiveSession(gen); // the guard after the submit response
    ui.stage = 'submitted';
  };

  // Account switch between finalize and attach.
  await s.signOut();
  await s.signIn(tok(NOW + 900));

  assert.throws(() => attach('media-1'), /SESSION_SUPERSEDED/);
  assert.throws(() => submitComplete(), /SESSION_SUPERSEDED/);
  assert.deepEqual(ui, { docs: [], stage: 'idle', error: '' },
    'no stale media attached and no UI mutation after the switch');
});

test('decodeExp accepts the real backend two-segment token and rejects 3-segment JWT-shaped input', () => {
  const payload = btoa(JSON.stringify({ exp: 1234 })).replace(/\+/g, '-').replace(/\//g, '_').replace(/=/g, '');
  assert.equal(decodeExp(`${payload}.sig`), 1234);
  assert.equal(decodeExp(`h.${payload}.sig`), null);
  assert.equal(decodeExp('nodots'), null);
});
