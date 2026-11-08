// Non-blocking analytics adapter interface + no-op/fake implementations.
import type { AnalyticsEvent, AnalyticsPlatform } from './events.ts';
import { EVENTS } from './events.ts';
import { allowlistProperties, isAllowedActorId } from './privacy.ts';

export interface AnalyticsAdapter {
  capture(event: AnalyticsEvent): void;
  identify(actorId: string): void;
  reset(): void;
}

/// No-op — analytics disabled (default until configured).
export const disabledAnalytics: AnalyticsAdapter = {
  capture: () => {},
  identify: () => {},
  reset: () => {},
};

/// Fake collector for tests — records events without any network call.
export function fakeCollector(): AnalyticsAdapter & { captured: AnalyticsEvent[] } {
  const captured: AnalyticsEvent[] = [];
  return {
    captured,
    capture: (e) => captured.push(e),
    identify: () => {},
    reset: () => captured.splice(0),
  };
}

/// Build a validated event — scrubs privacy-prohibited properties, validates
/// actor_id is an internal UUID (never phone/email/OTP).
export function buildEvent(
  name: keyof typeof import('./events').EVENTS,
  platform: AnalyticsPlatform,
  actorId?: string,
  properties?: Record<string, string | number | boolean>,
  correlationId?: string,
): AnalyticsEvent {
  return {
    name,
    category: EVENTS[name].category,
    schema_version: 1,
    event_id: typeof crypto !== 'undefined' && crypto.randomUUID ? crypto.randomUUID() : `evt-${Math.random().toString(36).slice(2)}`,
    occurred_at: new Date().toISOString(),
    actor_id: actorId && isAllowedActorId(actorId) ? actorId : undefined,
    platform,
    properties: properties ? allowlistProperties(EVENTS[name].category, properties) : undefined,
    correlation_id: correlationId,
  };
}
