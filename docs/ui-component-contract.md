# Component contract — web (`packages/ui`) ↔ mobile (`apps/mobile/components/ui`)

Same semantic contract, platform-specific implementations. Web CSS vars must not leak into RN runtime; mobile reads `lib/theme.ts` (generated from design-tokens).

| Prop | Web | Mobile | Contract |
| --- | --- | --- | --- |
| variant | `primary|secondary|ghost|outline|destructive|link` | `primary|secondary|ghost|destructive` | identical names |
| size | `sm|md|lg|icon` | `sm|md|lg` | identical names |
| loading | spinner + disable | ActivityIndicator + disable | same |
| disabled | `disabled:opacity-50` | opacity-50 | same |
| state→badge | `StatusBadge` variant map | same map (regex) | identical outcomes |
| onPress/onClick | `onClick` | `onPress` | platform event |

Parity test: token key sets light=dark (`gen-mobile-theme.mjs`); variant lists must match this table — new variants added to both platforms together.
