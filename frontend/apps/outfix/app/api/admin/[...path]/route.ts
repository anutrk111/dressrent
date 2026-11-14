import { NextRequest, NextResponse } from 'next/server';

const API_URL = process.env.OUTFIX_API_URL ?? 'http://127.0.0.1:8788';
const COOKIE = 'outfix_admin';
const UNSAFE = new Set(['POST', 'PUT', 'PATCH', 'DELETE']);

async function proxy(req: NextRequest, path: string[]) {
  const method = req.method;
  // path traversal guard: catch-all segments must be plain path
  // components — no dots, slashes, or encoded traversal
  if (path.length === 0 || path.some((seg) => !/^[A-Za-z0-9_-]+$/.test(seg))) {
    return NextResponse.json({ error: 'invalid path' }, { status: 400 });
  }
  // CSRF: unsafe methods must carry a custom header — cross-site forms
  // cannot set it, and SameSite=Strict already blocks cookie sending
  if (UNSAFE.has(method) && req.headers.get('x-admin-csrf') !== '1') {
    return NextResponse.json({ error: 'forbidden' }, { status: 403 });
  }
  const token = req.cookies.get(COOKIE)?.value;
  if (!token) {
    return NextResponse.json({ error: 'unauthorized' }, { status: 401 });
  }
  const url = `${API_URL}/api/v1/admin/${path.join('/')}${req.nextUrl.search}`;
  const body = UNSAFE.has(method) ? await req.text() : undefined;
  const res = await fetch(url, {
    method,
    headers: {
      'content-type': 'application/json',
      authorization: `Bearer ${token}`,
    },
    body,
    cache: 'no-store',
  });
  const text = await res.text();
  return new NextResponse(text, {
    status: res.status,
    headers: { 'content-type': res.headers.get('content-type') ?? 'application/json' },
  });
}

export async function GET(req: NextRequest, ctx: { params: Promise<{ path: string[] }> }) {
  return proxy(req, (await ctx.params).path);
}
export async function POST(req: NextRequest, ctx: { params: Promise<{ path: string[] }> }) {
  return proxy(req, (await ctx.params).path);
}
export async function PUT(req: NextRequest, ctx: { params: Promise<{ path: string[] }> }) {
  return proxy(req, (await ctx.params).path);
}
export async function PATCH(req: NextRequest, ctx: { params: Promise<{ path: string[] }> }) {
  return proxy(req, (await ctx.params).path);
}
export async function DELETE(req: NextRequest, ctx: { params: Promise<{ path: string[] }> }) {
  return proxy(req, (await ctx.params).path);
}
