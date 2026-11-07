import * as SecureStore from 'expo-secure-store';

// Session token lives in the OS secure store (Keychain/Keystore) — never in
// AsyncStorage or module state alone. A synchronous in-memory mirror keeps
// reads cheap; it is hydrated from the store on first subscribe.
const KEY = 'dr_access_token';
let token = '';
const subs = new Set<() => void>();
let hydrated = false;

function hydrate() {
  if (hydrated) return;
  hydrated = true;
  void SecureStore.getItemAsync(KEY).then((v) => {
    if (v) {
      token = v;
      subs.forEach((f) => f());
    }
  }).catch(() => {});
}

export function getToken() { return token; }
export function setToken(t: string) {
  token = t;
  if (t) void SecureStore.setItemAsync(KEY, t).catch(() => {});
  else void SecureStore.deleteItemAsync(KEY).catch(() => {});
  subs.forEach((f) => f());
}
export function subscribe(f: () => void) {
  hydrate();
  subs.add(f);
  return () => { subs.delete(f); };
}
