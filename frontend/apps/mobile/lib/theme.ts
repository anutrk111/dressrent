// Generated contract: mirrors packages/design-tokens/src/tokens.ts.
// Regenerate with `node scripts/gen-mobile-theme.mjs` after token changes.
import { dark, light } from '@dressrent/design-tokens';

export const theme = { light: light.colors, dark: dark.colors } as const;
export type ThemeColors = typeof light.colors;
export const useThemeColors = (scheme: 'light' | 'dark' | null | undefined) =>
  theme[scheme === 'dark' ? 'dark' : 'light'];
