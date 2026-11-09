import tseslint from 'typescript-eslint';
import jsxA11y from 'eslint-plugin-jsx-a11y';
export default tseslint.config(
  { ignores: ['**/.next/**', '**/node_modules/**', '**/dist*/**', '**/.expo/**', '**/schema.d.ts', '**/next-env.d.ts', '**/metro.config.js', '**/babel.config.js', '**/tailwind.config.js', '**/global.css'] },
  ...tseslint.configs.recommended,
  { files: ['**/*.tsx'], plugins: { 'jsx-a11y': jsxA11y }, rules: { ...jsxA11y.flatConfigs.recommended.rules } },
  { rules: { '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_' }] } }
);
