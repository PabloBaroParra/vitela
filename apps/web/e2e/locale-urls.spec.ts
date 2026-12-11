// Fixed-language URLs (src/features/locale): /es/… is Spanish and /en/… is
// English whatever the browser prefers, and the app's links keep the prefix.
// Each is the static page the build wrote (src/features/seo), served at its
// clean URL as Cloudflare Pages serves it (scripts/hostRoutes.ts).

import { expect, test } from '@playwright/test';

test.describe('fixed-language URLs', () => {
  // The config's browser is English: the Spanish has to come from the URL.
  test('/es/edit is Spanish in an English browser, served as its own page, and its links stay under /es/', async ({ page }) => {
    const response = await page.goto('/es/edit');
    expect(response?.status()).toBe(200);
    expect(response?.url()).toMatch(/\/es\/edit$/);
    expect(await response?.text()).toContain('<link rel="canonical" href="https://vitelapdf.es/es/edit" />');
    await expect(page.locator('main.app')).toHaveAttribute('data-engine', 'ready', { timeout: 30_000 });
    await expect(page.locator('html')).toHaveAttribute('lang', 'es');
    await expect(page.getByRole('heading', { name: 'Editar PDF' })).toBeVisible();

    await page.getByRole('link', { name: 'Ver todas las herramientas' }).click();
    await expect(page).toHaveURL(/\/es\/$/);
    await expect(page.getByRole('link', { name: /Unir PDF/ })).toHaveAttribute('href', '/es/merge');
  });

  test.describe('in a Spanish browser', () => {
    test.use({ locale: 'es-ES' });

    test('/en/ is English', async ({ page }) => {
      await page.goto('/en/');
      await expect(page.locator('html')).toHaveAttribute('lang', 'en');
      await expect(page.getByRole('heading', { name: 'Work with PDFs, right in your browser' })).toBeVisible();
    });
  });

  test('/es redirects to /es/, and the crawler files are served', async ({ page, request }) => {
    await page.goto('/es');
    await expect(page).toHaveURL(/\/es\/$/);
    const sitemap = await request.get('/sitemap.xml');
    expect(sitemap.status()).toBe(200);
    expect(await sitemap.text()).toContain('<loc>https://vitelapdf.es/es/edit</loc>');
    expect((await request.get('/robots.txt')).status()).toBe(200);
  });
});
