import { defineConfig, loadEnv } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import tailwindcss from '@tailwindcss/vite';

export default defineConfig(({ mode }) => {
  const env = loadEnv(mode, '.', '');
  const host = env.OFFPRINT_HOST || '127.0.0.1';
  const port = env.OFFPRINT_PORT || '3000';
  const apiTarget = env.OFFPRINT_API_TARGET || `http://${host}:${port}`;

  return {
    plugins: [tailwindcss(), svelte()],
    optimizeDeps: {
      exclude: ['mupdf'],
    },
    worker: {
      format: 'es',
    },
    server: {
      port: 5173,
      proxy: {
        '/api': {
          target: apiTarget,
          changeOrigin: true,
        },
      },
    },
    build: {
      target: 'esnext',
      outDir: 'dist',
      emptyOutDir: true,
    },
  };
});
