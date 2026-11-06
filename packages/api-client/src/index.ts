import type { components } from './schema';
export type Health = components['schemas']['Health'];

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
