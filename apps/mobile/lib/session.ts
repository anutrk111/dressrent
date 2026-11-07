import * as SecureStore from 'expo-secure-store';
import { SessionStore } from './sessionCore';

// OS-backed (Keychain/Keystore) race-safe session — see sessionCore.ts.
const store = new SessionStore(SecureStore);

export function getToken() { return store.getToken(); }
/** Persist-then-commit; resolves false when superseded — never act on it. */
export function setToken(t: string) { return store.signIn(t); }
/** Clears local auth immediately; persistence delete is awaited + reported. */
export function clearToken() { return store.signOut(); }
export function subscribe(f: () => void) { return store.subscribe(f); }
export const assertLiveSession = (captured: number) => store.assertLiveSession(captured);
export const getSessionGeneration = () => store.getSessionGeneration();
export { store as session };
