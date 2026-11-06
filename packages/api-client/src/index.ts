import type { components } from './schema';
export type Health = components['schemas']['Health'];

export type TokenResponse = components['schemas']['TokenResponse'];
export type MeResponse = components['schemas']['MeResponse'];
export type MemberResponse = components['schemas']['MemberResponse'];

async function post<T>(baseUrl: string, path: string, body: unknown, token?: string): Promise<T> {
  const response = await fetch(`${baseUrl.replace(/\/$/, '')}${path}`, {
    method: 'POST',
    headers: { 'content-type': 'application/json', ...(token ? { authorization: `Bearer ${token}` } : {}) },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(5000)
  });
  const value: unknown = await response.json();
  if (!response.ok) {
    const code = value && typeof value === 'object' && 'code' in value ? String(value.code) : 'REQUEST_FAILED';
    throw new Error(code);
  }
  return value as T;
}

export function requestOtp(baseUrl: string, mobile: string) {
  return post<components['schemas']['ChallengeResponse']>(baseUrl, '/api/v1/auth/otp/request', { mobile });
}
export function verifyOtp(baseUrl: string, challengeId: string, code: string) {
  return post<TokenResponse>(baseUrl, '/api/v1/auth/otp/verify', { challenge_id: challengeId, code });
}
export function adminFactor(baseUrl: string, factorToken: string, pin: string) {
  return post<TokenResponse>(baseUrl, '/api/v1/auth/admin-factor', { factor_token: factorToken, pin });
}
export function refreshSession(baseUrl: string, refreshToken: string) {
  return post<TokenResponse>(baseUrl, '/api/v1/auth/refresh', { refresh_token: refreshToken });
}
export function getMe(baseUrl: string, accessToken: string): Promise<MeResponse> {
  return fetch(`${baseUrl.replace(/\/$/, '')}/api/v1/me`, {
    headers: { authorization: `Bearer ${accessToken}` },
    signal: AbortSignal.timeout(5000),
    cache: 'no-store'
  }).then(async (r) => {
    const value: unknown = await r.json();
    if (!r.ok) throw new Error('UNAUTHENTICATED');
    return value as MeResponse;
  });
}
export function grantBoutiqueMember(baseUrl: string, boutiqueId: string, userId: string, scopes: string[], accessToken: string) {
  return post<MemberResponse>(baseUrl, `/api/v1/boutiques/${boutiqueId}/members`, { user_id: userId, scopes }, accessToken);
}

export async function getHealth(baseUrl: string): Promise<Health> {
  const response = await fetch(`${baseUrl.replace(/\/$/, '')}/healthz`, {
    signal: AbortSignal.timeout(3000),
    cache: 'no-store'
  });
  if (!response.ok) throw new Error('API_UNAVAILABLE');
  const value: unknown = await response.json();
  if (!value || typeof value !== 'object' || !('status' in value) || typeof value.status !== 'string') {
    throw new Error('INVALID_HEALTH_RESPONSE');
  }
  return { status: value.status };
}
