/// <reference types="vitest/config" />
import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';
import { hostHeaders } from './scripts/hostHeaders.ts';
import { hostRoutes } from './scripts/hostRoutes.ts';
import { pwa } from './scripts/pwaPlugin.ts';
import { seo } from './scripts/seoPlugin.ts';

// The engine runs in a module worker (`new Worker(url, { type: 'module' })`),
// so workers are bundled as ES modules in production too.
export default defineConfig({
  // pwa(): manifest, icons and dist/sw.js, in production builds only.
  // seo(): a static page per route (head and text) and sitemap.xml, in builds.
  // hostHeaders(): `vite preview` answers with public/_headers (the CSP).
  // hostRoutes(): and routes as the deployed site (clean URLs, 404.html).
  plugins: [react(), pwa(), seo(), hostHeaders(), hostRoutes()],
  worker: { format: 'es' },
  // Home's version footer: the release tag a release build is given (src/features/version).
  define: { __VITELA_VERSION__: JSON.stringify(process.env.VITELA_VERSION ?? '') },
  build: {
    target: 'es2022',
    // pdfium.wasm is ~5 MB; never inline WASM or the pdfium glue as data: URIs.
    assetsInlineLimit: 0,
  },
  preview: { port: 4173, host: '127.0.0.1' },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.{ts,tsx}', 'scripts/**/*.test.ts'],
    setupFiles: ['src/test/setup.ts'],
    restoreMocks: true,
    unstubGlobals: true,
  },
});
