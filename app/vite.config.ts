import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 1440, strictPort: true, fs: { allow: ['..'] } },
  build: {
    target: 'es2022',
    outDir: 'dist',
    emptyOutDir: true,
    // page.css is for the windows of the scripts: src-tauri/src/page.rs looks for it by this name.
    rollupOptions: { input: { index: 'index.html', page: 'src/page.css' }, output: { assetFileNames: (a) => (a.names.includes('page.css') ? 'page.css' : 'assets/[name]-[hash][extname]') } },
  },
});
