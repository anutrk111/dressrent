import { cookies } from 'next/headers';
import { NextResponse } from 'next/server';
import { REFRESH_COOKIE, SESSION_COOKIE, sessionLogin } from '@dressrent/api-client';

const API = process.env.API_URL ?? 'http://127.0.0.1:8787';
const SECURE = process.env.NODE_ENV === 'production';
const OPTS = { httpOnly: true, sameSite: 'lax' as const, secure: SECURE, path: '/' };
const GOOGLE_COOKIE = 'dr_google_id';

function registerUrl(req: Request, params: Record<string, string>) {
  const url = new URL('/partner/register', req.url);
  for (const [key, value] of Object.entries(params)) {
    if (value) url.searchParams.set(key, value);
  }
  return url;
}

/** Google Identity Services redirect target (form POST with credential). */
export async function POST(req: Request) {
  const form = await req.formData();
  const credential = form.get('credential');
  if (typeof credential !== 'string' || credential.length === 0) {
    return NextResponse.redirect(registerUrl(req, { google: 'failed' }));
  }
  const result = await sessionLogin({ apiUrl: API }, { id_token: credential });
  const jar = await cookies();
  const body = result.body as { code?: string; name?: string; email?: string };

  if (result.status === 200 && result.cookies.length > 0) {
    for (const c of result.cookies) {
      jar.set(c.name, c.value, { ...OPTS, maxAge: c.maxAge });
    }
    jar.delete(GOOGLE_COOKIE);
    return NextResponse.redirect(new URL('/partner', req.url));
  }

  if (result.status === 404 && body.code === 'NEED_PHONE') {
    jar.set(GOOGLE_COOKIE, credential, { ...OPTS, maxAge: 600 });
    return NextResponse.redirect(registerUrl(req, {
      google: 'phone',
      ...(typeof body.name === 'string' ? { name: body.name } : {}),
      ...(typeof body.email === 'string' ? { email: body.email } : {}),
    }));
  }

  jar.delete(GOOGLE_COOKIE);
  return NextResponse.redirect(registerUrl(req, { google: 'failed' }));
}

export async function GET(req: Request) {
  return NextResponse.redirect(registerUrl(req, {}));
}