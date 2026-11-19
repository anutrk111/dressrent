export default {
  output: 'standalone',
  transpilePackages: ['@dressrent/api-client', '@dressrent/ui', '@dressrent/design-tokens'],
  experimental: { cpus: 1 },
  async headers() {
    return [
      {
        source: '/og.jpg',
        headers: [{ key: 'Cache-Control', value: 'public, max-age=604800' }],
      },
      {
        source: '/share-square.jpg',
        headers: [{ key: 'Cache-Control', value: 'public, max-age=604800' }],
      },
    ];
  },
};
