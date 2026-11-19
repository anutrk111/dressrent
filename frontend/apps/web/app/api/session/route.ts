import { cookies } from 'next/headers';
import {
  REFRESH_COOKIE,
  SESSION_COOKIE,
  sessionLogin,
  sessionLogout,
} from '@dressrent/api-client';

const API = process.env.API_URL ?? 'http://127.0.0.1:8787';
const SECURE = process.env.NODE_ENV === 'production';
const OPTS = { httpOnly: true, sameSite: 'lax' as const, secure: SECURE, path: '/' };
const GOOGLE_COOKIE = 'dr_google_id';

// POST /api/session — server-side credential exchange: accepts the OTP
// challenge+code or login ID + password, exchanges them with the backend,
// validates the resulting token, and stores it in httpOnly cookies. The
// access token never reaches browser JavaScript.
export async function POST(req: Request) {
  let body: unknown;
  try {
    body = await req.json();
  } catch {
    return Response.json({ code: 'BAD_REQUEST' }, { status: 400 });
  }
  const b = body as Record<string, unknown>;
  const creds =
    typeof b.challenge_id === 'string' && typeof b.code === 'string' && typeof b.name === 'string' && typeof b.email === 'string'
      ? { challenge_id: b.challenge_id, code: b.code, name: b.name, email: b.email, ...(typeof b.id_token === 'string' ? { id_token: b.id_token } : {}) }
      : typeof b.challenge_id === 'string' && typeof b.code === 'string'
        ? { challenge_id: b.challenge_id, code: b.code }
        : typeof b.id_token === 'string'
          ? { id_token: b.id_token }
          : typeof b.login_id === 'string' && typeof b.password === 'string'
            ? { login_id: b.login_id, password: b.password }
            : typeof b.change_token === 'string' && typeof b.new_password === 'string'
              ? { change_token: b.change_token, new_password: b.new_password }
              : null;
  if (!creds) return Response.json({ code: 'BAD_REQUEST' }, { status: 400 });
  const jar = await cookies();
  let loginCreds = creds;
  if (
    'name' in creds
    && !('id_token' in creds)
    && !(typeof b.id_token === 'string')
  ) {
    const pending = jar.get(GOOGLE_COOKIE)?.value;
    if (pending) loginCreds = { ...creds, id_token: pending };
  }
  const result = await sessionLogin({ apiUrl: API }, loginCreds);
  if (result.status === 200 && 'name' in loginCreds) jar.delete(GOOGLE_COOKIE);
  for (const c of result.cookies) {
    jar.set(c.name, c.value, { ...OPTS, maxAge: c.maxAge });
  }
  return Response.json(result.body, { status: result.status });
}

// DELETE /api/session — revoke the refresh session server-side, then clear
// both cookies. Stateless access JWTs stay valid until their own expiry.
export async function DELETE() {
  const jar = await cookies();
  const refresh = jar.get(REFRESH_COOKIE)?.value ?? null;
  const result = await sessionLogout({ apiUrl: API }, refresh);
  jar.delete(SESSION_COOKIE);
  jar.delete(REFRESH_COOKIE);
  return Response.json(result.body, { status: result.status });
}
