// Race-safe auth session state machine (CR-2-07 stabilization of PR #27).
// Pure logic, no Expo imports — tests inject a fake store + clock.
//
// Rules:
// - Every mutation (signIn/signOut) bumps `generation`; an in-flight hydrate
//   applies its result only if generation is unchanged when it resolves, so
//   a stale store read can never resurrect a logged-out or switched token.
// - signIn persists BEFORE committing memory: a failed write leaves the app
//   signed out rather than showing a session nothing stored.
// - signOut clears memory FIRST (UI goes unauthenticated immediately), then
//   deletes persistence; a failed delete surfaces an error but local logout
//   already happened.
// - Expired access tokens (JWT exp) are rejected at hydrate and sign-in.

export interface SecureStoreLike {
  getItemAsync(key: string): Promise<string | null>;
  setItemAsync(key: string, value: string): Promise<void>;
  deleteItemAsync(key: string): Promise<void>;
}

export function decodeExp(token: string): number | null {
  try {
    const payload = token.split('.')[1];
    const json = JSON.parse(
      Buffer.from(payload.replace(/-/g, '+').replace(/_/g, '/'), 'base64').toString('utf8'),
    );
    return typeof json.exp === 'number' ? json.exp : null;
  } catch {
    return null;
  }
}

export class SessionStore {
  private token: string | null = null;
  private generation = 0;
  private hydrating: Promise<void> | null = null;
  private readonly subs = new Set<() => void>();
  private readonly key: string;
  private readonly store: SecureStoreLike;
  private readonly now: () => number;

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

  /** Restore persisted session once; a concurrent mutation wins. */
  hydrate(): Promise<void> {
    if (!this.hydrating) {
      const gen = this.generation;
      this.hydrating = this.store
        .getItemAsync(this.key)
        .then((stored) => {
          if (gen !== this.generation) return; // a mutation superseded this read
          const exp = stored ? decodeExp(stored) : null;
          if (stored && exp !== null && exp > this.now()) {
            this.token = stored;
            this.notify();
          } else if (stored) {
            // Expired/garbage entry: drop it from the store too.
            this.token = null;
            void this.store.deleteItemAsync(this.key).catch(() => {});
            this.notify();
          }
        })
        .finally(() => {
          this.hydrating = null;
        });
    }
    return this.hydrating;
  }

  /** Persist first, then commit. Throws on storage failure — caller must surface it. */
  async signIn(token: string): Promise<void> {
    const exp = decodeExp(token);
    if (exp !== null && exp <= this.now()) {
      throw new Error('TOKEN_EXPIRED');
    }
    await this.store.setItemAsync(this.key, token); // throws → no state change
    this.generation += 1;
    this.token = token;
    this.notify();
  }

  /** Clear local auth immediately, then best-effort persistence delete. */
  async signOut(): Promise<void> {
    this.generation += 1;
    this.token = null;
    this.notify();
    await this.store.deleteItemAsync(this.key); // failure reported to caller
  }
}
