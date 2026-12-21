import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { fileURLToPath } from 'node:url';

const r = (p: string) => fileURLToPath(new URL(p, import.meta.url));
const ui = r('./ui');

export default defineConfig({
  root: ui,
  plugins: [svelte()],
  clearScreen: false,
  server: { port: 5173, strictPort: true },
  build: {
    outDir: r('./dist'),
    emptyOutDir: true,
    target: 'safari16',
    rollupOptions: {
      input: {
        planner: r('./ui/planner.html'),
        overlay: r('./ui/overlay.html'),
        profile: r('./ui/profile.html'),
        routes: r('./ui/routes.html'),
      },
    },
  },
});
