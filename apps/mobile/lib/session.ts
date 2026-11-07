// Shared in-memory session token (Expo): written by the OTP login tab, read
// by the role workspaces. For device persistence use expo-secure-store in a
// later phase — token TTL is 15 minutes either way.
let token = '';
const subs = new Set<() => void>();
export function getToken() { return token; }
export function setToken(t: string) { token = t; subs.forEach((f) => f()); }
export function subscribe(f: () => void) { subs.add(f); return () => { subs.delete(f); }; }
