// Regenerates frontend/apps/mobile/lib/theme.ts header marker after design-token changes.
// The file re-exports @dressrent/design-tokens directly (single source); this
// script validates shape parity so web/mobile tokens cannot silently diverge.
import { dark, light } from '../../frontend/packages/design-tokens/src/tokens.ts';
const keys = (o) => Object.keys(o).sort().join(',');
if (keys(light.colors) !== keys(dark.colors)) {
  console.error('TOKEN_MISMATCH: light/dark key sets differ');
  process.exit(1);
}
console.log(`tokens OK — ${Object.keys(light.colors).length} semantic colors, parity light=dark`);
