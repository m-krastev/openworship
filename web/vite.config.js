import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

export default defineConfig({
  plugins: [svelte()],
  server: {
    port: 5173,
    proxy: {
      // changeOrigin stays false: the server checks Host against Origin and refuses a rewritten Host.
      '/api': { target: 'http://127.0.0.1:4317', changeOrigin: false },
      '/ws': {
        target: 'ws://127.0.0.1:4317',
        ws: true
      }
    }
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true
  }
});
