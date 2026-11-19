// BFF session + proxy core (CR-2-07). Server-side only call sites — safe to
// import in client bundles (no Node-only APIs), but designed to run inside
// Next.js route handlers where secrets never reach the browser.

export const SESSION_COOKIE = 'dr_session';
export const REFRESH_COOKIE = 'dr_refresh';
export const MAX_BODY_BYTES = 1_048_576;
// Mirror dr-persistence::media::MAX_UPLOAD_BYTES.
export const MAX_MEDIA_BODY_BYTES = 10 * 1_048_576;
export const isSignedMediaPut = (method: string, path: string[]) =>
  method === 'PUT' && path.length === 5 && path[0] === 'api' && path[1] === 'v1' && path[2] === 'media' && path[4] === 'content';

/** Bounded incremental reader: untrusted bytes are rejected before the body is fully buffered. */
export async function readBffBody(req: Request, path: string[]): Promise<{ ok: true; body?: Uint8Array } | { ok: false; code: string; status: number }> {
  if (req.method === 'GET' || req.method === 'HEAD') return { ok: true };
  const cap = isSignedMediaPut(req.method, path) ? MAX_MEDIA_BODY_BYTES : MAX_BODY_BYTES;
  const header = req.headers.get('content-length');
  if (header && (!/^\d+$/.test(header) || Number(header) > cap)) return { ok: false, code: 'TOO_LARGE', status: 413 };
  if (!req.body) return { ok: true, body: new Uint8Array() };
  const reader = req.body.getReader();
  const chunks: Uint8Array[] = [];
  let size = 0;
  try {
    while (true) {
      const part = await reader.read();
      if (part.done) break;
      size += part.value.byteLength;
      if (size > cap) {
        await reader.cancel().catch(() => {});
        return { ok: false, code: 'TOO_LARGE', status: 413 };
      }
      chunks.push(part.value);
    }
  } catch {
    return { ok: false, code: 'BAD_BODY', status: 400 };
  } finally {
    reader.releaseLock();
  }
  const body = new Uint8Array(size);
  let offset = 0;
  for (const chunk of chunks) { body.set(chunk, offset); offset += chunk.byteLength; }
  return { ok: true, body };
}

const UPSTREAM_TIMEOUT_MS = 10_000;
const REFRESH_COOKIE_AGE = 60 * 60 * 24 * 30; // 30d — server session TTL wins

export interface CookieOp { name: string; value: string; maxAge: number }
export interface BffDeps { apiUrl: string; fetchImpl?: typeof fetch }

// Pure-JS base64url decode (no Buffer/atob — shared with the mobile core's
// approach; exp claim only).
function b64urlDecode(input: string): string | null {
  const chars = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  let out = '';
  let buf = 0;
  let bits = 0;
  for (const c of input.replace(/-/g, '+').replace(/_/g, '/')) {
    if (c === '=') break;
    const v = chars.indexOf(c);
    if (v < 0) return null;
    buf = (buf << 6) | v;
    bits += 6;
    if (bits >= 8) {
      bits -= 8;
      out += String.fromCharCode((buf >> bits) & 0xff);
    }
  }
  return out;
}

export function decodeExp(token: string): number | null {
  try {
    const parts = token.split('.');
    // Backend access tokens are `payload.signature` (two segments, HMAC) —
    // see services/dr-api/src/token.rs. Parsing here is an expiry pre-check
    // only; the backend verifies the signature on every request.
    if (parts.length !== 2 || parts[0].length === 0 || parts[1].length === 0) return null;
    const raw = b64urlDecode(parts[0]);
    if (raw === null) return null;
    const json: unknown = JSON.parse(raw);
    if (typeof json !== 'object' || json === null) return null;
    const exp = (json as { exp?: unknown }).exp;
    return typeof exp === 'number' && Number.isFinite(exp) ? exp : null;
  } catch {
    return null;
  }
}

export interface SessionOutcome {
  status: number;
  body: Record<string, unknown>;
  cookies: CookieOp[];
}

async function call(deps: BffDeps, path: string, init: RequestInit): Promise<Response> {
  const f = deps.fetchImpl ?? fetch;
  return f(`${deps.apiUrl}${path}`, { ...init, signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS) });
}

// Server-side credential exchange: the backend token pair is read only by the
// route handler and stored in httpOnly cookies — it is never serialized into
// the response the browser receives.
export async function sessionLogin(
  deps: BffDeps,
  credentials:
    | { challenge_id: string; code: string }
    | { challenge_id: string; code: string; name: string; email: string; id_token?: string }
    | { login_id: string; password: string }
    | { change_token: string; new_password: string }
    | { id_token: string },
): Promise<SessionOutcome> {
  const [path, payload] =
    'name' in credentials
      ? ['/api/v1/auth/owner-register', { challenge_id: credentials.challenge_id, code: credentials.code, name: credentials.name, email: credentials.email, id_token: credentials.id_token ?? null }]
      : 'challenge_id' in credentials
        ? ['/api/v1/auth/otp/verify', { challenge_id: credentials.challenge_id, code: credentials.code }]
        : 'login_id' in credentials
          ? ['/api/v1/auth/password-login', { login_id: credentials.login_id, password: credentials.password }]
          : 'id_token' in credentials
            ? ['/api/v1/auth/google', { id_token: credentials.id_token }]
            : ['/api/v1/auth/password-change', { change_token: credentials.change_token, new_password: credentials.new_password }];
  const upstream = await call(deps, path, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(payload),
  }).catch(() => null);
  if (!upstream) return { status: 502, body: { code: 'UPSTREAM' }, cookies: [] };
  const value: unknown = await upstream.json().catch(() => ({}));
  if (!upstream.ok) {
    return { status: upstream.status, body: value as Record<string, unknown>, cookies: [] };
  }
  const tokens = value as {
    access_token?: string;
    refresh_token?: string;
    password_change_required?: boolean;
    change_token?: string;
  };
  // Forced first-login change: relay the one-shot change token, set no cookies.
  if (tokens.password_change_required === true && typeof tokens.change_token === 'string') {
    return {
      status: 200,
      body: { ok: true, password_change_required: true, change_token: tokens.change_token },
      cookies: [],
    };
  }
  if (
    typeof tokens.access_token !== 'string' ||
    tokens.access_token.length === 0 ||
    typeof tokens.refresh_token !== 'string' ||
    tokens.refresh_token.length === 0
  ) {
    return { status: 502, body: { code: 'UPSTREAM' }, cookies: [] };
  }
  // Validate the access token against the backend before trusting it.
  const me = await call(deps, '/api/v1/me', {
    headers: { authorization: `Bearer ${tokens.access_token}` },
  }).catch(() => null);
  if (!me || !me.ok) {
    return { status: 401, body: { code: 'UNAUTHORIZED' }, cookies: [] };
  }
  const exp = decodeExp(tokens.access_token);
  const now = Math.floor(Date.now() / 1000);
  if (exp === null || exp <= now) {
    return { status: 401, body: { code: 'TOKEN_EXPIRED' }, cookies: [] };
  }
  const profile = (await me.json().catch(() => ({}))) as { is_admin?: boolean };
  return {
    status: 200,
    body: { ok: true, is_admin: profile.is_admin === true },
    cookies: [
      // Cookie never outlives the token.
      { name: SESSION_COOKIE, value: tokens.access_token, maxAge: exp - now },
      { name: REFRESH_COOKIE, value: tokens.refresh_token, maxAge: REFRESH_COOKIE_AGE },
    ],
  };
}

export async function sessionLogout(
  deps: BffDeps,
  refreshToken: string | null,
): Promise<SessionOutcome> {
  let revoked = false;
  if (refreshToken) {
    const r = await call(deps, '/api/v1/auth/logout', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ refresh_token: refreshToken }),
    }).catch(() => null);
    revoked = r?.ok === true;
  }
  // Access tokens are stateless: any already-issued JWT stays valid until its
  // own exp — revocation stops refresh rotation, not in-flight tokens.
  return {
    status: 200,
    body: { ok: true, session_revoked: revoked },
    cookies: [
      { name: SESSION_COOKIE, value: '', maxAge: 0 },
      { name: REFRESH_COOKIE, value: '', maxAge: 0 },
    ],
  };
}

export interface ProxyArgs {
  method: string;
  path: string[];
  search: string;
  token?: string;
  origin: string | null;
  host: string | null;
  requestOrigin?: string;
  csrf: string | null;
  idempotencyKey?: string | null;
  contentLength: number;
  contentType: string;
  body?: Uint8Array;
}

export interface ProxyResult {
  status: number;
  contentType: string;
  body: Uint8Array;
}

function loopbackName(hostname: string) {
  return hostname === 'localhost' || hostname === '127.0.0.1' || hostname === '::1';
}

function sameOrigin(origin: string | null, host: string | null, requestOrigin?: string): boolean {
  if (!origin || !host) return origin === null; // no Origin header → non-browser; allow with x-csrf
  try {
    const u = new URL(origin);
    if (u.host !== host || (u.protocol !== 'https:' && u.protocol !== 'http:')) return false;
    // Next can report the request URL as localhost while the browser is on
    // 127.0.0.1. Those names are the same machine; the Host header already
    // matched the browser Origin above.
    if (!requestOrigin) return true;
    const requested = new URL(requestOrigin);
    if (u.origin === requested.origin) return true;
    return u.protocol === requested.protocol
      && u.port === requested.port
      && loopbackName(u.hostname)
      && loopbackName(requested.hostname);
  } catch {
    return false;
  }
}

export async function bffProxy(deps: BffDeps, args: ProxyArgs): Promise<ProxyResult> {
  const safe = args.method === 'GET' || args.method === 'HEAD';
  if (!safe) {
    // Layered CSRF: SameSite=Lax cookie + same-origin Origin header + marker.
    const isMediaPut = isSignedMediaPut(args.method, args.path);
    if (!sameOrigin(args.origin, args.host, args.requestOrigin) || args.csrf !== '1') {
      return { status: 403, contentType: 'application/json', body: new TextEncoder().encode(JSON.stringify({ code: 'CSRF' })) };
    }
    // Enforce against the REAL received byte count, not just Content-Length —
    // a deceptive/missing header must not defeat the cap.
    const actualBytes = args.body?.byteLength ?? 0;
    const cap = isMediaPut ? MAX_MEDIA_BODY_BYTES : MAX_BODY_BYTES;
    if (args.contentLength > cap || actualBytes > cap) {
      return { status: 413, contentType: 'application/json', body: new TextEncoder().encode(JSON.stringify({ code: 'TOO_LARGE' })) };
    }
  }
  const headers: Record<string, string> = {};
  if (args.contentType) headers['content-type'] = args.contentType;
  if (args.token) headers.authorization = `Bearer ${args.token}`;
  // C-2: forward client idempotency keys on mutations so retries replay
  // safely end-to-end. Allowlisted — arbitrary headers are still stripped.
  if (!safe && args.idempotencyKey) headers['idempotency-key'] = args.idempotencyKey;
  const upstream = await call(deps, `/${args.path.join('/')}${args.search}`, {
    method: args.method,
    headers,
    body: safe ? undefined : (args.body as unknown as BodyInit),
  }).catch(() => null);
  if (!upstream) {
    return { status: 502, contentType: 'application/json', body: new TextEncoder().encode(JSON.stringify({ code: 'UPSTREAM' })) };
  }
  return {
    status: upstream.status,
    contentType: upstream.headers.get('content-type') ?? 'application/json',
    body: new Uint8Array(await upstream.arrayBuffer()),
  };
}
