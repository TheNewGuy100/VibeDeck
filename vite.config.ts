import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';

// `tauri android dev` sets TAURI_DEV_HOST to the machine's address on the network so a physical
// device can reach this server; on the desktop it stays unset and the server is local only.
const devHost = process.env.TAURI_DEV_HOST;

export default defineConfig({
  plugins: [vue()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: devHost || false,
    hmr: devHost ? { protocol: 'ws', host: devHost, port: 1421 } : undefined,
    watch: {
      // The whole Rust side (build output, Android Gradle intermediates) is not frontend source; watching
      // it makes Vite fail with EBUSY while a build holds a file.
      ignored: ['**/src-tauri/**'],
    },
  },
});
