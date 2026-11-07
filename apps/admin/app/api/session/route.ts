import { cookies } from 'next/headers';

// BFF session cookie: holds the access token where client JS cannot read it.
// SameSite=Lax blocks cross-site sends on the mutation methods we care about;
// proxy mutations additionally require an x-csrf header (see api/bff route).
const COOKIE = 'dr_session';
const MAX_AGE = 900; // match the 15-minute access-token TTL

export async function POST(req: Request) {
  let access: unknown;
  try {
    access = (await req.json()).access_token;
  } catch {
    return Response.json({ code: 'BAD_REQUEST' }, { status: 400 });
  }
  if (typeof access !== 'string' || access.length < 10) {
    return Response.json({ code: 'BAD_REQUEST' }, { status: 400 });
  }
  (await cookies()).set(COOKIE, access, {
    httpOnly: true,
    sameSite: 'lax',
    secure: process.env.NODE_ENV === 'production',
    path: '/',
    maxAge: MAX_AGE,
  });
  return Response.json({ ok: true });
}

export async function DELETE() {
  (await cookies()).delete(COOKIE);
  return Response.json({ ok: true });
}
