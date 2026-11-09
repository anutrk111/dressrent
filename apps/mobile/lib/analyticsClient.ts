// Privacy-first client telemetry: every event flows through the shared
// validate→allowlist pipeline; authoritative events are backend-only.
// The adapter is disabled until a real provider (self-hosted PostHog) is
// configured — swapping implementations is a one-line change here.
import { buildEvent, disabledAnalytics } from './analytics/index.ts';
import { clientAdapter } from './analytics/dispatch.ts';
import type { ClientEventName } from './analytics/events.ts';

const adapter = clientAdapter(disabledAnalytics);
const PLATFORM = 'android' as const; // runtime-resolved by the bundler for ios builds

export function identify(userId: string) {
  adapter.identify(userId);
}

export function track(name: ClientEventName, properties?: Record<string, string | number | boolean>) {
  adapter.capture(buildEvent(name, PLATFORM, undefined, properties));
}
