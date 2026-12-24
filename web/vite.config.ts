/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';

/** KaTeX names each of its letters in three kinds of file. Every browser slate runs in takes the smallest. */
const onlyWoff2 = {
  name: 'only-woff2',
  enforce: 'pre' as const,
  transform: (css: string, id: string) => (/katex(?:\.min)?\.css/.test(id) ? css.replace(/,\s*url\([^)]*\.(?:woff|ttf)\)\s*format\([^)]*\)/g, '') : null),
};

// The built app ends up inside the slate binary (see src/web.rs), which
// serves it with a strict Content-Security-Policy: no inline scripts or
// styles, nothing from other origins. Keep the build inside those lines.
export default defineConfig(({ mode }) => ({
  plugins: [svelte(), onlyWoff2],
  // Tests run the browser build of Svelte, so runes and SvelteMap behave
  // the way they do in the app.
  resolve: mode === 'test' ? { conditions: ['browser'] } : undefined,
  test: {
    include: ['src/**/*.test.ts'],
    environment: 'node',
    setupFiles: ['src/lib/test/setup.ts'],
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
    target: 'es2022',
    // Vite's preload polyfill and inlined data: URLs would both break the CSP.
    modulePreload: { polyfill: false },
    assetsInlineLimit: 0,
  },
  server: {
    // `cargo run -- --dev me` in the repo root, then `npm run dev` here.
    proxy: { '/api': 'http://127.0.0.1:7878' },
  },
}));
