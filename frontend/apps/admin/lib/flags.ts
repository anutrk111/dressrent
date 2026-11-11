/** UI rollout flags (docs/17 C-4: env-driven until feature_flags wiring lands). */
export const flags = {
  /** New Rev-3 shell + pages. Legacy tabs stay reachable at /legacy regardless. */
  uiRev3: process.env.NEXT_PUBLIC_UI_REV3 !== 'false',
} as const;
