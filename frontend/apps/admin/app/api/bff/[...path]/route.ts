import { cookies } from 'next/headers';
import { bffProxy, readBffBody } from '@dressrent/api-client';

const API = process.env.API_URL ?? 'http://127.0.0.1:8787';

async function handler(req: Request, ctx: { params: Promise<{ path: string[] }> }) {
  const url = new URL(req.url);
  const { path } = await ctx.params;
  const bounded = await readBffBody(req, path);
  if (!bounded.ok) return Response.json({ code: bounded.code }, { status: bounded.status });
  const result = await bffProxy(
    { apiUrl: API },
    {
      method: req.method,
      path,
      search: url.search,
      token: (await cookies()).get('dr_session')?.value,
      origin: req.headers.get('origin'),
      host: req.headers.get('host'),
      requestOrigin: url.origin,
      csrf: req.headers.get('x-csrf'),
      idempotencyKey: req.headers.get('idempotency-key'),
      contentLength: Number(req.headers.get('content-length') ?? 0),
      contentType: req.headers.get('content-type') ?? 'application/json',
      body: bounded.body,
    },
  );
  const isMedia = path[0] === 'api' && path[1] === 'v1' && path[2] === 'media';
  const isWahaQr =
    path[0] === 'api' &&
    path[1] === 'v1' &&
    path[2] === 'admin' &&
    path[3] === 'waha' &&
    path[4] === 'qr';
  return new Response(result.body as unknown as BodyInit, {
    status: result.status,
    headers: {
      'content-type': result.contentType,
      'x-content-type-options': 'nosniff',
      ...(isMedia || isWahaQr ? { 'cache-control': 'private, no-store' } : {}),
    },
  });
}

export { handler as GET, handler as POST, handler as PUT, handler as PATCH, handler as DELETE };
