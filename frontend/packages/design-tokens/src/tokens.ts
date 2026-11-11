/**
 * DressRent semantic design tokens — single source of truth for web
 * (Tailwind/@theme mapping), mobile (NativeWind theme generation) and docs.
 *
 * Rules:
 * - Components reference semantic names only, never raw palette values.
 * - `BRAND.*` slots hold the default stand-in palette until brand assets land;
 *   swapping values here restyles every surface without code changes.
 * - All light/dark pairs must meet WCAG AA for their paired foreground.
 */

export interface ThemeColors {
  background: string;
  foreground: string;
  surface: string;
  surfaceForeground: string;
  raised: string;
  raisedForeground: string;
  primary: string;
  primaryForeground: string;
  secondary: string;
  secondaryForeground: string;
  muted: string;
  mutedForeground: string;
  accent: string;
  accentForeground: string;
  destructive: string;
  destructiveForeground: string;
  success: string;
  successForeground: string;
  warning: string;
  warningForeground: string;
  info: string;
  infoForeground: string;
  border: string;
  input: string;
  ring: string;
  sidebar: string;
  sidebarForeground: string;
  sidebarMuted: string;
  sidebarAccent: string;
  chart1: string;
  chart2: string;
  chart3: string;
  chart4: string;
  chart5: string;
}

export interface Theme {
  colors: ThemeColors;
}

/** Brand slots — replace with approved brand values when assets land. */
export const BRAND = {
  accentLight: '#4f46e5',
  accentDark: '#818cf8',
  accentForeground: '#ffffff',
  name: 'DressRent',
} as const;

export const light: Theme = {
  colors: {
    background: '#ffffff',
    foreground: '#18181b',
    surface: '#fafafa',
    surfaceForeground: '#18181b',
    raised: '#ffffff',
    raisedForeground: '#18181b',
    primary: BRAND.accentLight,
    primaryForeground: BRAND.accentForeground,
    secondary: '#f4f4f5',
    secondaryForeground: '#18181b',
    muted: '#f4f4f5',
    mutedForeground: '#71717a',
    accent: '#eef2ff',
    accentForeground: '#3730a3',
    destructive: '#dc2626',
    destructiveForeground: '#ffffff',
    success: '#059669',
    successForeground: '#ffffff',
    warning: '#d97706',
    warningForeground: '#ffffff',
    info: '#2563eb',
    infoForeground: '#ffffff',
    border: '#e4e4e7',
    input: '#d4d4d8',
    ring: BRAND.accentLight,
    sidebar: '#fafafa',
    sidebarForeground: '#3f3f46',
    sidebarMuted: '#a1a1aa',
    sidebarAccent: '#f4f4f5',
    chart1: '#4f46e5',
    chart2: '#059669',
    chart3: '#d97706',
    chart4: '#dc2626',
    chart5: '#0e7490',
  },
};

export const dark: Theme = {
  colors: {
    background: '#09090b',
    foreground: '#fafafa',
    surface: '#111113',
    surfaceForeground: '#fafafa',
    raised: '#18181b',
    raisedForeground: '#fafafa',
    primary: BRAND.accentDark,
    primaryForeground: '#111827',
    secondary: '#27272a',
    secondaryForeground: '#fafafa',
    muted: '#27272a',
    mutedForeground: '#a1a1aa',
    accent: '#312e81',
    accentForeground: '#c7d2fe',
    destructive: '#ef4444',
    destructiveForeground: '#fafafa',
    success: '#10b981',
    successForeground: '#052e1b',
    warning: '#f59e0b',
    warningForeground: '#422006',
    info: '#3b82f6',
    infoForeground: '#eff6ff',
    border: '#27272a',
    input: '#3f3f46',
    ring: BRAND.accentDark,
    sidebar: '#0c0c0e',
    sidebarForeground: '#d4d4d8',
    sidebarMuted: '#71717a',
    sidebarAccent: '#1c1c1f',
    chart1: '#818cf8',
    chart2: '#34d399',
    chart3: '#fbbf24',
    chart4: '#f87171',
    chart5: '#22d3ee',
  },
};

export const spacing = {
  /** 8pt grid — all layout spacing derives from 0.5rem steps. */
  unit: 8,
} as const;

export const radius = {
  sm: '0.375rem',
  md: '0.5rem',
  lg: '0.75rem',
  xl: '1rem',
} as const;

export const fontFamily = {
  sans: 'var(--font-inter), Inter, system-ui, -apple-system, "Segoe UI", sans-serif',
  mono: 'ui-monospace, "SF Mono", Menlo, Consolas, monospace',
} as const;

export const fontSize = {
  caption: ['0.75rem', '1rem'],
  body: ['0.875rem', '1.25rem'],
  title: ['1.25rem', '1.75rem'],
  display: ['1.75rem', '2.25rem'],
} as const;

export const duration = {
  fast: '150ms',
  normal: '200ms',
  slow: '250ms',
} as const;

export const zIndex = {
  dropdown: 50,
  overlay: 60,
  toast: 70,
} as const;
