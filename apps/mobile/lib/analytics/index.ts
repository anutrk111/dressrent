// Non-blocking analytics adapter interface + no-op/fake implementations.
import type { AnalyticsEvent, AnalyticsPlatform } from './events.ts';
import { AUTHORITATIVE_EVENTS, EVENTS } from './events.ts';
import type { ClientEventName } from './events.ts';
import { allowlistProperties, isAllowedActorId } from './privacy.ts';
import { validateEvent } from './validate.ts';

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
    capture: (e) => captured.push(validateEvent(e)),
    identify: () => {},
    reset: () => captured.splice(0),
  };
}

/// Build a validated event — scrubs privacy-prohibited properties, validates
/// actor_id is an internal UUID (never phone/email/OTP).
export function buildEvent(
  name: ClientEventName,
  platform: AnalyticsPlatform,
  actorId?: string,
  properties?: Record<string, string | number | boolean>,
  correlationId?: string,
): AnalyticsEvent {
  if (AUTHORITATIVE_EVENTS.has(name)) throw new Error('authoritative events are backend-only');
  return {
    name,
    category: EVENTS[name].category,
    schema_version: 1,
    event_id: crypto.randomUUID(),
    occurred_at: new Date().toISOString(),
    actor_id: actorId && isAllowedActorId(actorId) ? actorId : undefined,
    platform,
    properties: properties ? allowlistProperties(EVENTS[name].category, properties) : undefined,
    correlation_id: correlationId,
  };
}
