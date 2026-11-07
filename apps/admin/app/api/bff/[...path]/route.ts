import { cookies } from 'next/headers';

// Backend proxy: injects the httpOnly session cookie as a Bearer token so
// browser code never touches it. Mutations require an `x-csrf: 1` header —
// cross-site simple requests cannot set it, and the cookie is SameSite=Lax.
const API = process.env.API_URL ?? 'http://127.0.0.1:8787';

async function handler(req: Request, ctx: { params: Promise<{ path: string[] }> }) {
  if (req.method !== 'GET' && req.method !== 'HEAD' && req.headers.get('x-csrf') !== '1') {
    return Response.json({ code: 'CSRF' }, { status: 403 });
  }
  const { path } = await ctx.params;
  const token = (await cookies()).get('dr_session')?.value;
  const headers: Record<string, string> = { 'content-type': 'application/json' };
  if (token) headers.authorization = `Bearer ${token}`;
  const body = req.method === 'GET' || req.method === 'HEAD' ? undefined : await req.text();
  const upstream = await fetch(`${API}/${path.join('/')}`, { method: req.method, headers, body });
  return new Response(upstream.body, {
    status: upstream.status,
    headers: { 'content-type': upstream.headers.get('content-type') ?? 'application/json' },
  });
}

export { handler as GET, handler as POST, handler as PUT, handler as PATCH, handler as DELETE };
