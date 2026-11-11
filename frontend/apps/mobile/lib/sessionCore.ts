// Race-safe auth session state machine (CR-2-07 stabilization of PR #27).
// Pure logic, no Expo imports — tests inject a fake store + clock.
//
// Ordering rules:
// - A single FIFO queue serializes every SecureStore mutation (set/delete),
//   so writes and deletes can never interleave out of order.
// - Every logical mutation (signIn/signOut) also bumps `generation`; an
//   in-flight hydrate or the queued expired-entry cleanup applies only if
//   generation is unchanged, so nothing can resurrect or delete a newer
//   session's credentials.
// - signIn persists BEFORE committing memory: a failed write leaves the app
//   signed out rather than showing a session nothing stored.
// - signOut clears memory FIRST (UI goes unauthenticated immediately), then
//   enqueues the delete; a following signIn's write is ordered after it.
// - Client-side JWT parsing is an expiry pre-check ONLY — the backend
//   remains the authentication authority (signature is verified server-side).

export interface SecureStoreLike {
  getItemAsync(key: string): Promise<string | null>;
  setItemAsync(key: string, value: string): Promise<void>;
  deleteItemAsync(key: string): Promise<void>;
}

// Pure-JS base64url decode — no Buffer/atob (not guaranteed on Hermes).
// Used only to read the `exp` claim; mangling of non-ASCII string values is
// irrelevant to the numeric claim we parse.
function b64urlDecode(input: string): string | null {
  const chars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  let out = '';
  let buf = 0;
  let bits = 0;
  for (const c of input.replace(/-/g, '+').replace(/_/g, '/')) {
    if (c === '=') break;
    const v = chars.indexOf(c);
    if (v < 0) return null;
    buf = (buf << 6) | v;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      out += String.fromCharCode((buf >> bits) & 0xff);
    }
  }
  return out;
}

/** JWT expiry in seconds, or null when the payload/exp is missing or invalid. */
export function decodeExp(token: string): number | null {
  try {
    const parts = token.split('.');
    // Backend access tokens are `payload.signature` (two segments, HMAC) —
    // see services/dr-api/src/token.rs. Parsing here is an expiry pre-check
    // only; the backend verifies the signature on every request.
    if (parts.length !== 2 || parts[0].length === 0 || parts[1].length === 0) return null;
    const raw = b64urlDecode(parts[0]);
    if (raw === null) return null;
    const json: unknown = JSON.parse(raw);
    if (typeof json !== 'object' || json === null) return null;
    const exp = (json as { exp?: unknown }).exp;
    return typeof exp === 'number' && Number.isFinite(exp) ? exp : null;
  } catch {
    return null;
  }
}

export class SessionStore {
  private token: string | null = null;
  private generation = 0;
  /** Monotonic intent version — bumped by every signIn/signOut. */
  getSessionGeneration(): number {
    return this.generation;
  }

  /** Workflow guard: throw if work captured `captured` is now superseded. */
  assertLiveSession(captured: number): void {
    if (this.generation !== captured) throw new Error('SESSION_SUPERSEDED');
  }
  private hydrating: Promise<void> | null = null;
  private readonly subs = new Set<() => void>();
  private readonly key: string;
  private readonly store: SecureStoreLike;
  private readonly now: () => number;
  // FIFO queue serializing every persistent mutation (set/delete).
  private queue: Promise<unknown> = Promise.resolve();

  constructor(
    store: SecureStoreLike,
    now: () => number = () => Math.floor(Date.now() / 1000),
    key = 'dr_access_token',
  ) {
    this.store = store;
    this.now = now;
    this.key = key;
  }

  getToken(): string | null {
    return this.token;
  }

  subscribe(f: () => void): () => void {
    void this.hydrate();
    this.subs.add(f);
    return () => {
      this.subs.delete(f);
    };
  }

  private notify() {
    this.subs.forEach((f) => f());
  }

  private enqueue<T>(op: () => Promise<T>): Promise<T> {
    const p = this.queue.then(op);
    this.queue = p.then(
      () => undefined,
      () => undefined,
    );
    return p;
  }

  /** Restore persisted session once; a concurrent mutation always wins. */
  hydrate(): Promise<void> {
    if (!this.hydrating) {
      const gen = this.generation;
      this.hydrating = this.store
        .getItemAsync(this.key)
        .then((stored) => {
          if (gen !== this.generation) return; // superseded by a mutation
          const exp = stored ? decodeExp(stored) : null;
          if (stored && exp !== null && exp > this.now()) {
            this.token = stored;
            this.notify();
            return;
          }
          this.token = null;
          this.notify();
          if (stored) {
            // Expired/invalid entry: clean it up, but ONLY if no newer
            // session committed credentials since this read.
            void this.enqueue(async () => {
              if (gen === this.generation && this.token === null) {
                await this.store.deleteItemAsync(this.key).catch(() => {});
              }
            });
          }
        })
        .finally(() => {
          this.hydrating = null;
        });
    }
    return this.hydrating;
  }

  /** Persist first (queued), then commit — only if this intent is still the
   *  latest. The intent's version is captured at call time, so a logout or
   *  newer sign-in issued before the op runs (or mid-write) supersedes it:
   *  superseded intents never write, never commit, never restore.
   *  Resolves true when this intent committed the token, false when it was
   *  superseded — callers must not act on a false result. */
  signIn(token: string): Promise<boolean> {
    const exp = decodeExp(token);
    if (exp === null) return Promise.reject(new Error('TOKEN_INVALID'));
    if (exp <= this.now()) return Promise.reject(new Error('TOKEN_EXPIRED'));
    const version = ++this.generation;
    return this.enqueue(async () => {
      if (this.generation !== version) return false; // superseded before the write
      await this.store.setItemAsync(this.key, token); // throws → no state change
      if (this.generation !== version) return false; // superseded while writing
      this.token = token;
      this.notify();
      return true;
    });
  }

  /** Clear local auth immediately, then queue the persistence delete. */
  signOut(): Promise<void> {
    this.generation += 1; // invalidates every earlier intent
    this.token = null;
    this.notify();
    return this.enqueue(() => this.store.deleteItemAsync(this.key));
  }
}
