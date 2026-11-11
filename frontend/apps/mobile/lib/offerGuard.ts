// CR-2-07: offer acceptance eligibility + default resubmission target.
// The screens call these verbatim — tests exercise the same code paths.

/// Default resubmission target: the chosen id's application, else the first
/// NEEDS_INFORMATION application — none exists → undefined.
export function defaultTarget<T extends { id: string }>(
  apps: T[] | undefined,
  targetId: string,
): T | undefined {
  const open = (apps ?? []).filter((a) => (a as { state?: string }).state === 'NEEDS_INFORMATION');
  return open.find((a) => a.id === targetId) ?? open[0];
}

export interface Ack { agreementId: string; version: string; hash: string }
export interface Loaded { key: string; hash: string }
export interface OfferLike { id: string; agreement_id: string; agreement_version: string }

/// Acceptance is eligible only when the stored acknowledgment matches the
/// currently displayed agreement's exact identity — id + version + hash.
export function canAcceptOffer(
  ack: Ack | undefined,
  loaded: Loaded | null | undefined,
  o: OfferLike,
): boolean {
  const key = `${o.id}:${o.agreement_id}:${o.agreement_version}`;
  return (
    !!ack &&
    !!loaded &&
    loaded.key === key &&
    !!loaded.hash &&
    ack.agreementId === o.agreement_id &&
    ack.version === o.agreement_version &&
    ack.hash === loaded.hash
  );
}
