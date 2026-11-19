import test from 'node:test';
import assert from 'node:assert/strict';
import {
  bffProxy,
  readBffBody,
  MAX_BODY_BYTES,
  MAX_MEDIA_BODY_BYTES,
  decodeExp,
  sessionLogin,
  sessionLogout,
} from '../src/bff.ts';

const API = 'http://api.test';
const NOW = Math.floor(Date.now() / 1000);
const tok = (exp) =>
  `${Buffer.from(JSON.stringify({ exp })).toString('base64url')}.s`;

// Fetch stub: handlers keyed on "METHOD /path".
const stubFetch = (handlers, log = []) => async (url, init = {}) => {
  const u = new URL(url);
  const key = `${init.method ?? 'GET'} ${u.pathname}`;
  log.push({ key, search: u.search, headers: init.headers, body: init.body instanceof Uint8Array ? new TextDecoder().decode(init.body) : init.body });
  const h = handlers[key];
  if (!h) return new Response('{}', { status: 404 });
  return typeof h === 'function' ? h(init) : new Response(JSON.stringify(h.body ?? {}), { status: h.status ?? 200, headers: { 'content-type': 'application/json' } });
};

test('decodeExp: valid/expired/invalid', () => {
  assert.equal(decodeExp(tok(NOW + 100)), NOW + 100);
  assert.equal(decodeExp('garbage'), null);
  assert.equal(decodeExp(`${Buffer.from('{"exp":"x"}').toString('base64url')}.s`), null);
});

test('login: server-side OTP exchange sets cookies, never returns tokens', async () => {
  const log = [];
  const deps = { apiUrl: API, fetchImpl: stubFetch({
    'POST /api/v1/auth/otp/verify': { body: { access_token: tok(NOW + 900), refresh_token: 'rt' } },
    'GET /api/v1/me': { body: { is_admin: false } },
  }, log) };
  const r = await sessionLogin(deps, { challenge_id: 'c1', code: '123456' });
  assert.equal(r.status, 200);
  assert.equal(r.cookies.length, 2);
  const session = r.cookies.find((c) => c.name === 'dr_session');
  assert.equal(session.value.split('.').length, 2, 'real backend token shape');
  assert.ok(session.maxAge > 0 && session.maxAge <= 900); // cookie never outlives token
  assert.equal(JSON.stringify(r.body).includes(session.value), false); // no token in body
  assert.equal(log[0].key, 'POST /api/v1/auth/otp/verify');   // exchange ran server-side
});

test('login: staff OTP verify rejection propagates 403, no cookies', async () => {
  const deps = { apiUrl: API, fetchImpl: stubFetch({
    'POST /api/v1/auth/otp/verify': { status: 403, body: { code: 'PASSWORD_LOGIN_REQUIRED' } },
  }) };
  const r = await sessionLogin(deps, { challenge_id: 'c1', code: '123456' });
  assert.equal(r.status, 403);
  assert.equal(r.body.code, 'PASSWORD_LOGIN_REQUIRED');
  assert.equal(r.cookies.length, 0);
});

test('login: bad OTP propagates 401 with no cookies', async () => {
  const deps = { apiUrl: API, fetchImpl: stubFetch({
    'POST /api/v1/auth/otp/verify': { status: 401, body: { code: 'OTP_INVALID' } },
  }) };
  const r = await sessionLogin(deps, { challenge_id: 'c', code: 'bad' });
  assert.equal(r.status, 401);
  assert.equal(r.cookies.length, 0);
});

test('login: expired access token from backend rejected (token validation)', async () => {
  const deps = { apiUrl: API, fetchImpl: stubFetch({
    'POST /api/v1/auth/otp/verify': { body: { access_token: tok(NOW - 5), refresh_token: 'rt' } },
    'GET /api/v1/me': { body: { is_admin: true } },
  }) };
  const r = await sessionLogin(deps, { challenge_id: 'c', code: '1' });
  assert.equal(r.status, 401);
  assert.equal(r.body.code, 'TOKEN_EXPIRED');
  assert.equal(r.cookies.length, 0);
});

test('login: backend-issued token that /me rejects gets no cookie', async () => {
  const deps = { apiUrl: API, fetchImpl: stubFetch({
    'POST /api/v1/auth/otp/verify': { body: { access_token: tok(NOW + 900), refresh_token: 'rt' } },
    'GET /api/v1/me': { status: 401, body: { code: 'UNAUTHORIZED' } },
  }) };
  const r = await sessionLogin(deps, { challenge_id: 'c', code: '1' });
  assert.equal(r.status, 401);
  assert.equal(r.cookies.length, 0);
});

test('logout: revokes refresh session and clears both cookies', async () => {
  const log = [];
  const deps = { apiUrl: API, fetchImpl: stubFetch({ 'POST /api/v1/auth/logout': { body: { revoked: true } } }, log) };
  const r = await sessionLogout(deps, 'rt-value');
  assert.equal(r.body.session_revoked, true);
  assert.equal(log[0].body, JSON.stringify({ refresh_token: 'rt-value' }));
  assert.ok(r.cookies.every((c) => c.maxAge === 0));
});

test('proxy: GET forwards query params and Bearer token', async () => {
  const log = [];
  const deps = { apiUrl: API, fetchImpl: stubFetch({ 'GET /api/v1/slots': { body: { slots: [] } } }, log) };
  const r = await bffProxy(deps, {
    method: 'GET', path: ['api', 'v1', 'slots'], search: '?kind=DELIVERY&days=7',
    token: 'abc', origin: null, host: 'app.test', csrf: null, contentLength: 0, contentType: '',
  });
  assert.equal(r.status, 200);
  assert.equal(log[0].search, '?kind=DELIVERY&days=7');
  assert.equal(log[0].headers.authorization, 'Bearer abc');
});

test('proxy: mutation without x-csrf → 403, never forwarded', async () => {
  const log = [];
  const deps = { apiUrl: API, fetchImpl: stubFetch({}, log) };
  const r = await bffProxy(deps, {
    method: 'POST', path: ['api', 'v1', 'quotes'], search: '', token: 'abc',
    origin: 'http://app.test', host: 'app.test', csrf: null, contentLength: 5, contentType: 'application/json', body: '{}',
  });
  assert.equal(r.status, 403);
  assert.equal(log.length, 0);
});

test('proxy: cross-origin mutation → 403 even with x-csrf', async () => {
  const deps = { apiUrl: API, fetchImpl: stubFetch({}) };
  const r = await bffProxy(deps, {
    method: 'POST', path: ['api'], search: '', token: 'abc',
    origin: 'https://evil.test', host: 'app.test', csrf: '1', contentLength: 5, contentType: 'application/json', body: '{}',
  });
  assert.equal(r.status, 403);
});

test('proxy: same-origin mutation with marker forwards', async () => {
  const log = [];
  const deps = { apiUrl: API, fetchImpl: stubFetch({ 'POST /api/v1/quotes': { body: { quote_id: 'q' } } }, log) };
  const r = await bffProxy(deps, {
    method: 'POST', path: ['api', 'v1', 'quotes'], search: '', token: 'abc',
    origin: 'http://app.test', host: 'app.test', csrf: '1', contentLength: 5, contentType: 'application/json', body: new TextEncoder().encode('{"x":1}'),
  });
  assert.equal(r.status, 200);
  assert.equal(log[0].body, '{"x":1}');
});

test('proxy: oversized body → 413', async () => {
  const deps = { apiUrl: API, fetchImpl: stubFetch({}) };
  const r = await bffProxy(deps, {
    method: 'POST', path: ['api'], search: '', token: 'abc',
    origin: 'http://app.test', host: 'app.test', csrf: '1', contentLength: 2_000_000, contentType: 'application/json', body: new TextEncoder().encode('x'),
  });
  assert.equal(r.status, 413);
});

test('proxy: upstream failure → 502', async () => {
  const deps = { apiUrl: API, fetchImpl: async () => { throw new Error('ECONNREFUSED'); } };
  const r = await bffProxy(deps, {
    method: 'GET', path: ['healthz'], search: '', token: undefined,
    origin: null, host: 'app.test', csrf: null, contentLength: 0, contentType: '',
  });
  assert.equal(r.status, 502);
});


test('proxy: binary media body preserved byte-for-byte', async () => {
  const bytes = new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, 0x4a, 0x46, 0x49, 0x46]); // JPEG SOI
  const deps = { apiUrl: 'http://x', fetchImpl: async (u, init) => { globalThis.__bin = new Uint8Array(init.body); return new Response(bytes); } };
  const r = await bffProxy(deps, { method: 'PUT', path: ['api','v1','media','m1','content'], search: '', origin: 'https://a', host: 'a', csrf: '1', contentLength: bytes.length, contentType: 'image/jpeg', body: bytes });
  assert.equal(r.status, 200);
  assert.deepEqual(globalThis.__bin, bytes);
  assert.deepEqual(r.body, bytes);
});
test('proxy: deceptive contentLength > actual body still capped', async () => {
  const deps = { apiUrl: 'http://x', fetchImpl: async () => new Response('{}') };
  const r = await bffProxy(deps, { method: 'POST', path: ['api','v1','x'], search: '', origin: 'https://a', host: 'a', csrf: '1', contentLength: 2_000_000, contentType: 'application/json', body: new Uint8Array(3) });
  assert.equal(r.status, 413);
});
test('proxy: actual body > cap even with small contentLength → 413', async () => {
  const deps = { apiUrl: 'http://x', fetchImpl: async () => new Response('{}') };
  const r = await bffProxy(deps, { method: 'PUT', path: ['api','v1','media','m','content'], search: '', origin: 'https://a', host: 'a', csrf: '1', contentLength: 5, contentType: 'image/jpeg', body: new Uint8Array(17_000_000) });
  assert.equal(r.status, 413);
});
test('proxy: POST to media path gets 1MB cap, not 16MB', async () => {
  const deps = { apiUrl: 'http://x', fetchImpl: async () => new Response('{}') };
  const r = await bffProxy(deps, { method: 'POST', path: ['api','v1','media','m'], search: '', origin: 'https://a', host: 'a', csrf: '1', contentLength: 2_000_000, contentType: 'application/json', body: new Uint8Array(2_000_000) });
  assert.equal(r.status, 413);
});
test('proxy: non-http scheme origin rejected', async () => {
  const deps = { apiUrl: 'http://x', fetchImpl: async () => new Response('{}') };
  const r = await bffProxy(deps, { method: 'POST', path: ['api'], search: '', origin: 'javascript:alert(1)', host: 'a', csrf: '1', contentLength: 0, contentType: 'application/json', body: new Uint8Array(0) });
  assert.equal(r.status, 403);
});


test('bounded body rejects unknown-length oversized JSON without reading the full stream', async () => {
  let pulls = 0;
  const stream = new ReadableStream({
    pull(controller) {
      pulls += 1;
      controller.enqueue(new Uint8Array(700_000));
      if (pulls > 8) controller.close();
    },
  });
  const req = new Request('https://app.test/api/bff/api/v1/quotes', { method: 'POST', body: stream, duplex: 'half' });
  const result = await readBffBody(req, ['api','v1','quotes']);
  assert.equal(result.ok, false);
  assert.equal(result.status, 413);
  assert.ok(pulls < 8);
});

test('waha qr proxy preserves PNG bytes', async () => {
  const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  const deps = { apiUrl: API, fetchImpl: stubFetch({
    'GET /api/v1/admin/waha/qr': () => new Response(png, { status: 200, headers: { 'content-type': 'image/png', 'cache-control': 'private, no-store' } }),
  }) };
  const r = await bffProxy(deps, {
    method: 'GET',
    path: ['api', 'v1', 'admin', 'waha', 'qr'],
    search: '',
    token: 'tok',
    origin: 'https://a',
    host: 'a',
    contentLength: 0,
    contentType: 'application/json',
  });
  assert.equal(r.status, 200);
  assert.equal(r.contentType, 'image/png');
  assert.deepEqual(r.body, png);
});

test('binary media preserves bytes and enforces exactly 10 MiB', async () => {
  const payload = new Uint8Array([0xff, 0xd8, 0xff, 0, 1, 2, 3]);
  const req = new Request('https://app.test/api/bff/api/v1/media/id/content', { method: 'PUT', body: payload });
  const success = await readBffBody(req, ['api','v1','media','id','content']);
  assert.equal(success.ok, true);
  assert.deepEqual(success.body, payload);
  assert.equal(MAX_MEDIA_BODY_BYTES, 10 * 1024 * 1024);
  assert.equal(MAX_BODY_BYTES, 1024 * 1024);
  const large = new Request('https://app.test/api/bff/api/v1/media/id/content', { method: 'PUT', body: new Uint8Array(MAX_MEDIA_BODY_BYTES + 1) });
  const failed = await readBffBody(large, ['api','v1','media','id','content']);
  assert.equal(failed.ok, false);
  assert.equal(failed.status, 413);
});

test('login: password_change_required relays change_token, no cookies', async () => {
  const deps = { apiUrl: API, fetchImpl: stubFetch({
    'POST /api/v1/auth/password-login': { body: { access_token: '', refresh_token: '', password_change_required: true, change_token: 'ct-1' } },
  }) };
  const r = await sessionLogin(deps, { login_id: 'staff.one', password: 'pw' });
  assert.equal(r.status, 200);
  assert.equal(r.body.password_change_required, true);
  assert.equal(r.body.change_token, 'ct-1');
  assert.equal(r.cookies.length, 0);
});

test('login: change_token branch exchanges and sets cookies', async () => {
  const log = [];
  const deps = { apiUrl: API, fetchImpl: stubFetch({
    'POST /api/v1/auth/password-change': { body: { access_token: tok(NOW + 900), refresh_token: 'rt' } },
    'GET /api/v1/me': { body: { is_admin: true } },
  }, log) };
  const r = await sessionLogin(deps, { change_token: 'ct-1', new_password: 'New-Staple-42' });
  assert.equal(r.status, 200);
  assert.equal(r.cookies.length, 2);
  assert.equal(log[0].key, 'POST /api/v1/auth/password-change');
  assert.equal(log[0].body, JSON.stringify({ change_token: 'ct-1', new_password: 'New-Staple-42' }));
});

test('analyticsQs: builds the analytics querystring', async () => {
  const { analyticsQs } = await import('../src/index.ts');
  assert.equal(analyticsQs({ from: '2026-11-01', to: '2026-11-10' }), '?from=2026-11-01&to=2026-11-10');
  const q = analyticsQs({ from: '2026-11-01', to: '2026-11-10', city: 'unassigned', compare: true, partner_type: 'COMPANY' });
  const p = new URLSearchParams(q.slice(1));
  assert.equal(p.get('city'), 'unassigned');
  assert.equal(p.get('compare'), 'true');
  assert.equal(p.get('partner_type'), 'COMPANY');
  assert.equal(analyticsQs({ from: 'a', to: 'b', city: 'all' }).includes('city'), false);
});
