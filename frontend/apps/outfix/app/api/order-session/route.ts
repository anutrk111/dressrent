import { NextRequest, NextResponse } from 'next/server';

const COOKIE = (id: string) => `outfix_ot_${id}`;
const MAX_AGE = 60 * 60 * 24 * 7; // 7 days

export async function POST(req: NextRequest) {
  const { order_id, token } = await req.json().catch(() => ({}));
  if (typeof order_id !== 'string' || typeof token !== 'string' || !token.startsWith('outfix_ot_')) {
    return NextResponse.json({ error: 'invalid session request' }, { status: 400 });
  }
  const res = NextResponse.json({ ok: true });
  res.cookies.set(COOKIE(order_id), token, {
    httpOnly: true, sameSite: 'strict', path: '/',
    maxAge: MAX_AGE, secure: process.env.NODE_ENV === 'production',
  });
  return res;
}

export async function DELETE(req: NextRequest) {
  const { order_id } = await req.json().catch(() => ({}));
  if (typeof order_id === 'string') {
    const res = NextResponse.json({ ok: true });
    res.cookies.set(COOKIE(order_id), '', { httpOnly: true, path: '/', maxAge: 0 });
    return res;
  }
  return NextResponse.json({ error: 'order_id required' }, { status: 400 });
}
