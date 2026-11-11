const { light } = require('@dressrent/design-tokens');
const flat = (o, p = '') => Object.fromEntries(Object.entries(o).map(([k, v]) => [p + k.replace(/[A-Z]/g, (c) => '-' + c.toLowerCase()), v]));
/** @type {import('tailwindcss').Config} */
module.exports = {
  content: ['./app/**/*.{ts,tsx}', './components/**/*.{ts,tsx}'],
  presets: [require('nativewind/preset')],
  theme: {
    extend: {
      colors: flat(light.colors),
      borderRadius: { sm: '0.375rem', md: '0.5rem', lg: '0.75rem', xl: '1rem' },
    },
  },
  darkMode: 'class',
  plugins: [],
};
