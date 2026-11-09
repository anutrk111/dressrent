import { cookies } from 'next/headers';
import { bffProxy } from '@dressrent/api-client';

const API = process.env.API_URL ?? 'http://127.0.0.1:8787';

async function handler(req: Request, ctx: { params: Promise<{ path: string[] }> }) {
  const url = new URL(req.url);
  const { path } = await ctx.params;
  const result = await bffProxy(
    { apiUrl: API },
    {
      method: req.method,
      path,
      search: url.search,
      token: (await cookies()).get('dr_session')?.value,
      origin: req.headers.get('origin'),
      host: req.headers.get('host'),
      csrf: req.headers.get('x-csrf'),
      idempotencyKey: req.headers.get('idempotency-key'),
      contentLength: Number(req.headers.get('content-length') ?? 0),
      contentType: req.headers.get('content-type') ?? 'application/json',
      body: req.method === 'GET' || req.method === 'HEAD' ? undefined : new Uint8Array(await req.arrayBuffer()),
    },
  );
  const isMedia = path[0] === 'api' && path[1] === 'v1' && path[2] === 'media';
  return new Response(result.body as unknown as BodyInit, {
    status: result.status,
    headers: {
      'content-type': result.contentType,
      'x-content-type-options': 'nosniff',
      ...(isMedia ? { 'cache-control': 'private, no-store' } : {}),
    },
  });
}

export { handler as GET, handler as POST, handler as PUT, handler as PATCH, handler as DELETE };
