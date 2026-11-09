# Design tokens

Single source: `packages/design-tokens/src/tokens.ts` (semantic names → hex).
Outputs: `src/tokens.css` (CSS vars, `:root`/`.dark`), Tailwind `@theme inline` mapping in `packages/ui/src/styles.css`, mobile `apps/mobile/lib/theme.ts` (re-export, parity checked by `scripts/gen-mobile-theme.mjs`).

## Rules
- Components consume semantic names only (`primary`, `muted-foreground`, `border`, `ring`…) — never raw hex.
- `BRAND.*` slots = stand-ins until brand assets land; swap in `tokens.ts` + `tokens.css` + regen mobile theme.
- Every fg/bg pair must hold WCAG AA contrast in both themes.
- 8pt spacing grid; radii sm/md/lg/xl; durations 150/200/250ms; `prefers-reduced-motion` respected globally.

## Surface mapping
`background` page, `surface` app background, `raised`→`card`/`popover`, `sidebar*` nav, `chart-1..5` dataviz, semantic statuses `success|warning|destructive|info`.
