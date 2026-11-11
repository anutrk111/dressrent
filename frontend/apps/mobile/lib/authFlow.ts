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

export interface PasswordLoginLike {
  access_token: string;
  password_change_required?: boolean;
  change_token?: string | null;
}

export type StaffSignInResult<T> =
  | { kind: 'session'; me: T | null }
  | { kind: 'change_required'; change_token: string; finish: (newPassword: string) => Promise<T | null> };

/// Staff ID+password sign-in with the forced first-login change flow.
/// Either completes a session (same race-safety as completeSignIn) or
/// reports the one-shot change token plus a `finish` that completes the
/// change and then signs in.
export async function staffSignIn<T>(
  session: SessionLike,
  deps: {
    passwordLogin: () => Promise<PasswordLoginLike>;
    completePasswordChange: (changeToken: string, newPassword: string) => Promise<PasswordLoginLike>;
    fetchMe: (token: string) => Promise<T>;
  },
): Promise<StaffSignInResult<T>> {
  const r = await deps.passwordLogin();
  if (r.password_change_required === true && typeof r.change_token === 'string' && r.change_token.length > 0) {
    const changeToken = r.change_token;
    return {
      kind: 'change_required',
      change_token: changeToken,
      finish: async (newPassword: string) => {
        const t = await deps.completePasswordChange(changeToken, newPassword);
        return completeSignIn(session, t.access_token, deps.fetchMe);
      },
    };
  }
  const me = await completeSignIn(session, r.access_token, deps.fetchMe);
  return { kind: 'session', me };
}
