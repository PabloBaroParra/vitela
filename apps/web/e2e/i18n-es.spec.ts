// Spanish interface (T-271): a browser whose preferred language is Spanish
// gets the landing page, the editor's toolbar, its Tools menu and dialogs in
// Spanish, and a document still goes all the way through open, edit and
// save. Every other spec runs in English (playwright.config.ts `locale`).

import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { buildPdf } from './pdf';
import { documentInfo } from './pdfObjects';
import { expectPagePainted, loadApp } from './support';

const LETTER = { widthPt: 612, heightPt: 792 };
const bar = (page: Page) => page.locator('.workspace__bar');
const tools = (page: Page) => bar(page).getByRole('button', { name: 'Herramientas', exact: true });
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
    await expect(page.getByRole('heading', { name: 'Herramientas PDF' })).toBeVisible();
    await expect(page.getByLabel('Abrir PDF')).toBeAttached();
  });

  test('toolbar, Tools menu and a dialog are Spanish, and open, edit, save still works', async ({ page }) => {
    await loadApp(page);
    await openSpanish(page, 'informe.pdf', buildPdf([LETTER, LETTER]));
    await expect(page.getByText('informe.pdf — 2 páginas')).toBeVisible();

    // The bar and the viewer's toolbars.
    await expect(bar(page).getByRole('button', { name: 'Ver', exact: true })).toBeVisible();
    await expect(bar(page).getByRole('button', { name: 'Organizar', exact: true })).toBeVisible();
    await expect(save(page)).toBeVisible();
    for (const name of ['Vista', 'Texto', 'Dibujar', 'Historial', 'Anotaciones']) {
      await expect(page.getByRole('toolbar', { name, exact: true })).toBeVisible();
    }
    await expect(page.getByRole('button', { name: 'Deshacer', exact: true })).toBeDisabled();

    // The Tools menu.
    await tools(page).click();
    const menu = page.getByRole('menu', { name: 'Herramientas' });
    for (const item of ['Comprimir', 'Exportar imágenes', 'Imprimir', 'Proteger', 'Marca de agua', 'Propiedades del documento']) {
      await expect(menu.getByRole('menuitem', { name: item, exact: true })).toBeVisible();
    }

    // A dialog: Document properties, edited and applied.
    await menu.getByRole('menuitem', { name: 'Propiedades del documento', exact: true }).click();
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

  test('at 1280 px the longer Spanish labels keep the bar to one row and the toolbars in theirs', async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 720 });
    await loadApp(page);
    await openSpanish(page, 'informe.pdf', buildPdf([LETTER]));
    const boxes = await bar(page).evaluate((node) =>
      [...node.children].filter((child) => child.getBoundingClientRect().width > 0).map((child) => child.getBoundingClientRect()),
    );
    expect(Math.max(...boxes.map((box) => box.top))).toBeLessThan(Math.min(...boxes.map((box) => box.bottom)));
    const top = async (name: string) => (await page.getByRole('toolbar', { name, exact: true }).boundingBox())!.y;
    // As in English (properties.spec.ts): View beside Text, Annotations beside Draw.
    expect(await top('Vista')).toBe(await top('Texto'));
    expect(await top('Anotaciones')).toBe(await top('Dibujar'));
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
