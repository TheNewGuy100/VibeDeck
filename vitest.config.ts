import { defineConfig } from 'vitest/config';
import vue from '@vitejs/plugin-vue';

export default defineConfig({
  plugins: [vue()],
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts', 'scripts/release-version.test.mjs', 'scripts/update-channels.test.mjs', 'scripts/dev-config.test.mjs'],
  },
});
