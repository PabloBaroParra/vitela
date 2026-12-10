import { defineConfig, devices } from '@playwright/test';
import { HOST_PORT } from './e2e/host/vite.config';

const PORT = 4173;

// E2E runs against the production build (`vite build` + `vite preview`), not
// the dev server: what ships is what is tested. Browser matrix (user
// decision 2026-11-11): Chromium, Firefox and WebKit, all three in CI.
// Wide enough that a turned Letter page (1056 px) still opens at 100% between
// the page rail and the tools panel: the specs measure pages at 100%. A spec
// about a narrower window sets its own size.
const DESKTOP = { width: 1600, height: 720 };

export default defineConfig({
  testDir: './e2e',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: 0,
  reporter: process.env.CI ? [['list'], ['html', { open: 'never' }]] : 'list',
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    // A service worker could answer requests the zero-network test must see.
    serviceWorkers: 'block',
    // The interface follows navigator.languages (T-271): the specs find
    // elements by their English names, so every browser runs in English
    // whatever the machine's locale. i18n-es.spec.ts opts into Spanish.
    locale: 'en-US',
    trace: 'retain-on-failure',
  },
  projects: [
    { name: 'chromium', use: { ...devices['Desktop Chrome'], viewport: DESKTOP } },
    { name: 'firefox', use: { ...devices['Desktop Firefox'], viewport: DESKTOP } },
    { name: 'webkit', use: { ...devices['Desktop Safari'], viewport: DESKTOP } },
  ],
  webServer: [
    {
      command: `npm run preview -- --port ${PORT}`,
      url: `http://127.0.0.1:${PORT}`,
      reuseExistingServer: !process.env.CI,
    },
    // The embed host fixture (e2e/host/): a page that is not ours with the
    // editor inside. Built here, from the packages' dist/, never into the
    // app's dist/.
    {
      command: 'npm run preview:host',
      url: `http://127.0.0.1:${HOST_PORT}`,
      reuseExistingServer: !process.env.CI,
    },
  ],
});
