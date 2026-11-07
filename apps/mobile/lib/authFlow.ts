// Complete sign-in: persist the token, then fetch the profile — but never
// apply a response that went stale while in flight (logout or a newer
// sign-in during the fetch). Pure + injectable so the race is testable.

export interface SessionLike {
  signIn(token: string): Promise<boolean>;
  getToken(): string | null;
}

export async function completeSignIn<T>(
  session: SessionLike,
  token: string,
  fetchMe: (token: string) => Promise<T>,
): Promise<T | null> {
  if (!(await session.signIn(token))) return null; // superseded — don't even fetch
  const me = await fetchMe(token);
  if (session.getToken() !== token) return null; // stale response — discard
  return me;
}
