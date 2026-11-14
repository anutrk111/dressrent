import { NextRequest, NextResponse } from 'next/server';

const COOKIE = 'outfix_admin';
const MAX_AGE = 60 * 60 * 12; // matches backend 12h token lifetime

export async function POST(req: NextRequest) {
  const { token } = await req.json().catch(() => ({}));
  if (typeof token !== 'string' || token.length < 20 || token.length > 4096) {
    return NextResponse.json({ error: 'invalid session request' }, { status: 400 });
  }
  const res = NextResponse.json({ ok: true });
  res.cookies.set(COOKIE, token, {
    httpOnly: true, sameSite: 'strict', path: '/',
    maxAge: MAX_AGE, secure: process.env.NODE_ENV === 'production',
  });
  return res;
}

export async function GET() {
  return NextResponse.json({ authenticated: false });
}

export async function DELETE() {
  const res = NextResponse.json({ ok: true });
  res.cookies.set(COOKIE, '', { httpOnly: true, path: '/', maxAge: 0 });
  return res;
}
