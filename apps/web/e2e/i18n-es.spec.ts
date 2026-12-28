// Spanish interface (T-271): a browser whose preferred language is Spanish
// gets the home page, the mode bar, the editor's toolbars, its tools panels
// and dialogs in Spanish, and a document still goes all the way through open, edit and
// save. Every other spec runs in English (playwright.config.ts `locale`).

import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { buildPdf } from './pdf';
import { documentInfo } from './pdfObjects';
import { expectPagePainted, loadApp } from './support';

const LETTER = { widthPt: 612, heightPt: 792 };
const bar = (page: Page) => page.locator('.workspace__bar');
const modes = (page: Page) => page.getByRole('navigation', { name: 'Modos' });
const save = (page: Page) => bar(page).getByRole('button', { name: 'Guardar', exact: true });

async function openSpanish(page: Page, name: string, buffer: Buffer): Promise<void> {
  await page.getByLabel('Abrir PDF').setInputFiles({ name, mimeType: 'application/pdf', buffer });
  await expect(page.getByText(`${name} —`)).toBeVisible({ timeout: 30_000 });
  await expectPagePainted(page, 1);
}

test.describe('in Spanish', () => {
  test.use({ locale: 'es-ES' });

  test('the landing page and <html lang> are Spanish', async ({ page }) => {
    await loadApp(page);
    await expect(page.locator('html')).toHaveAttribute('lang', 'es');
    await expect(page.getByRole('heading', { name: 'Trabaja con PDF directamente en tu navegador' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Herramientas', exact: true })).toBeVisible();
    await expect(modes(page).getByRole('link', { name: 'Inicio', exact: true })).toHaveAttribute('aria-current', 'page');
    await expect(page.getByLabel('Abrir PDF')).toBeAttached();
  });

  test('mode bar, tools panel and a dialog are Spanish, and open, edit, save still works', async ({ page }) => {
    await loadApp(page);
    await openSpanish(page, 'informe.pdf', buildPdf([LETTER, LETTER]));
    await expect(page.getByText('informe.pdf — 2 páginas')).toBeVisible();

    // The mode bar, the bar and the viewer's toolbar row.
    await expect(modes(page).getByRole('link', { name: 'Anotar', exact: true })).toHaveAttribute('aria-current', 'page');
    await expect(modes(page).getByRole('link', { name: 'Organizar', exact: true })).toBeVisible();
    await expect(save(page)).toBeVisible();
    await expect(page.getByRole('complementary', { name: 'Herramientas: Anotar' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Deshacer', exact: true })).toBeDisabled();

    // The Protect tools panel.
    await modes(page).getByRole('link', { name: 'Proteger', exact: true }).click();
    const panel = page.getByRole('complementary', { name: 'Herramientas: Proteger' });
    for (const item of ['Comprimir', 'Exportar imágenes', 'Imprimir', 'Proteger', 'Marca de agua', 'Propiedades del documento']) {
      await expect(panel.getByRole('button', { name: item, exact: true })).toBeVisible();
    }

    // A dialog: Document properties, edited and applied.
    await panel.getByRole('button', { name: 'Propiedades del documento', exact: true }).click();
    const dialog = page.getByRole('dialog', { name: 'Propiedades del documento' });
    await expect(dialog).toBeVisible({ timeout: 30_000 });
    await expect(dialog.getByRole('button', { name: 'Cancelar' })).toBeVisible();
    await dialog.getByLabel('Título').fill('Informe trimestral');
    await dialog.getByRole('button', { name: 'Aplicar' }).click();
    await expect(dialog).toHaveCount(0);
    await expect(
      page.getByText('Propiedades del documento actualizadas. Los cambios están pendientes de guardar.'),
    ).toBeVisible();
    await expect(page.getByText('Cambios sin guardar.')).toBeVisible();

    // Save: a download, with its status in Spanish, holding the edit.
    const [download] = await Promise.all([page.waitForEvent('download'), save(page).click()]);
    const bytes = readFileSync(await download.path());
    await expect(page.getByText('Se descargó informe.pdf.')).toBeVisible();
    expect(documentInfo(bytes).Title).toBe('Informe trimestral');
  });

  test('at 1280 px the longer Spanish labels keep the bar, toolbars included, to one row', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await loadApp(page);
    await openSpanish(page, 'informe.pdf', buildPdf([LETTER]));
    const boxes = await bar(page).evaluate((node) =>
      [...node.children].filter((child) => child.getBoundingClientRect().width > 0).map((child) => child.getBoundingClientRect()),
    );
    expect(Math.max(...boxes.map((box) => box.top))).toBeLessThan(Math.min(...boxes.map((box) => box.bottom)));
    // Zoom, search and Save as, each whole and on that row.
    const middles: number[] = [];
    for (const control of [
      bar(page).getByRole('button', { name: 'Más formas de guardar', exact: true }),
      bar(page).locator('.page-field__input'),
      bar(page).getByRole('searchbox'),
    ]) {
      await expect(control).toBeInViewport({ ratio: 1 });
      const box = (await control.boundingBox())!;
      middles.push(box.y + box.height / 2);
    }
    expect(Math.max(...middles) - Math.min(...middles)).toBeLessThan(4);
    // The viewer's own toolbars are in that row too, and the Annotate tools in their panel.
    await expect(bar(page).getByRole('button', { name: 'Deshacer', exact: true })).toBeVisible();
    await expect(page.getByRole('complementary', { name: 'Herramientas: Anotar' })).toBeVisible();
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(1280);
  });
});

test.describe('in a language Vitela does not have', () => {
  test.use({ locale: 'fr-FR' });

  test('the page is English', async ({ page }) => {
    await loadApp(page);
    await expect(page.locator('html')).toHaveAttribute('lang', 'en');
    await expect(page.getByLabel('Open PDF')).toBeAttached();
  });
});
