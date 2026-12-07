// The browser's Back and Forward around an open document (T-273). Opening a
// document, picked or dropped, swaps the page for the editor in place; Back
// used to leave Vitela altogether. Now the document has a history entry of
// its own (`#document` on the same page): Back closes it and the page it was
// opened from shows again, asking first when it has unsaved edits.

import { expect, test, type Page } from '@playwright/test';
import { fakeLaunchQueue, launchFiles } from './launch';
import { cards, openOrganize, tool } from './organize';
import { buildPdf } from './pdf';
import { dropFile, expectOpened, loadApp, openBytes } from './support';

const TWO_PAGES = buildPdf([
  { widthPt: 612, heightPt: 792 },
  { widthPt: 612, heightPt: 792 },
]);

const hero = (page: Page) => page.getByRole('heading', { name: 'Work with PDFs, right in your browser' });

/** The home page shows, no document open, at `/` of the app's own origin. */
async function expectHome(page: Page) {
  await expect(hero(page)).toBeVisible();
  await expect(page.locator('.workspace__bar')).toHaveCount(0);
  const url = new URL(page.url());
  expect(url.origin).toBe(new URL(test.info().project.use.baseURL!).origin);
  expect(url.pathname).toBe('/');
  await expect.poll(() => new URL(page.url()).hash).toBe('');
}

/** Deletes page 1 in Organize: one edit, unsaved. */
async function makeAnEdit(page: Page) {
  await openOrganize(page);
  await cards(page).nth(0).click();
  await tool(page, 'Delete').click();
  await expect(page.getByText('Unsaved changes.')).toBeVisible();
}

test('Back from a picked document returns to the home page, still in Vitela', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'picked.pdf', TWO_PAGES);
  expect(new URL(page.url()).hash).toBe('#document');

  await page.goBack();

  await expectHome(page);
  await expect(page.getByLabel('Open PDF')).toBeAttached();
});

test('Back from a dropped document returns to the home page', async ({ page }) => {
  await loadApp(page);
  await dropFile(page, 'dropped.pdf', TWO_PAGES);
  await expectOpened(page, 'dropped.pdf');

  await page.goBack();

  await expectHome(page);
});

test('Back returns to the tool page the document was opened from', async ({ page }) => {
  await page.goto('/organize');
  await expect(page.locator('main.app')).toHaveAttribute('data-engine', 'ready', { timeout: 30_000 });
  // The Organize tool opens documents in Organize: no page view to wait for.
  await page.getByLabel('Open PDF').setInputFiles({ name: 'organized.pdf', mimeType: 'application/pdf', buffer: TWO_PAGES });
  await expect(page.getByText('organized.pdf —')).toBeVisible({ timeout: 30_000 });
  await expect(cards(page)).toHaveCount(2, { timeout: 30_000 });

  await page.goBack();

  await expect(page.getByRole('heading', { name: 'Organize pages' })).toBeVisible();
  await expect(page.locator('.workspace__bar')).toHaveCount(0);
  expect(new URL(page.url()).pathname).toBe('/organize');
});

test('unsaved edits: Back asks; Keep editing keeps them, Discard goes home', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'edited.pdf', TWO_PAGES);
  await makeAnEdit(page);

  await page.goBack();
  const dialog = page.getByRole('dialog', { name: 'Discard changes?' });
  await expect(dialog).toBeVisible();
  // The safe answer has the focus.
  await expect(dialog.getByRole('button', { name: 'Keep editing' })).toBeFocused();
  await dialog.getByRole('button', { name: 'Keep editing' }).click();

  await expect(dialog).toBeHidden();
  await expect(page.getByText('Unsaved changes.')).toBeVisible();
  await expect(cards(page)).toHaveCount(1);
  expect(new URL(page.url()).hash).toBe('#document');

  await page.goBack();
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Discard' }).click();

  await expectHome(page);
  await expect(page.getByText('Unsaved changes.')).toHaveCount(0);
});

test('unsaved edits: Escape keeps editing', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'escaped.pdf', TWO_PAGES);
  await makeAnEdit(page);

  await page.goBack();
  const dialog = page.getByRole('dialog', { name: 'Discard changes?' });
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');

  await expect(dialog).toBeHidden();
  await expect(page.getByText('Unsaved changes.')).toBeVisible();
});

test('Forward after Back does not bring the closed document back', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'gone.pdf', TWO_PAGES);
  await page.goBack();
  await expectHome(page);

  await page.goForward();

  await expectHome(page);
  await expect(page.getByText('gone.pdf —')).toHaveCount(0);
});

test('a reload of the document URL shows the home page: the document is not kept', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'reloaded.pdf', TWO_PAGES);
  expect(new URL(page.url()).hash).toBe('#document');

  await page.reload();
  await expect(page.locator('main.app')).toHaveAttribute('data-engine', 'ready', { timeout: 30_000 });

  await expectHome(page);
  // And the next document opens and goes Back as usual.
  await openBytes(page, 'next.pdf', TWO_PAGES);
  await page.goBack();
  await expectHome(page);
});

test("the header's Vitela link leaves the document as Back does, asking first", async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'linked.pdf', TWO_PAGES);
  await makeAnEdit(page);

  await page.getByRole('link', { name: 'Vitela' }).click();
  const dialog = page.getByRole('dialog', { name: 'Discard changes?' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Discard' }).click();

  await expectHome(page);
});

test('Back from a document reopened from Recent returns to the home page and its list', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'only Chromium hands out file handles to open a file again');
  await fakeLaunchQueue(page);
  await loadApp(page);
  await launchFiles(page, [{ name: 'recent.pdf', bytes: TWO_PAGES }]);
  await expectOpened(page, 'recent.pdf');
  await loadApp(page);

  await page.getByRole('list', { name: 'Recent' }).getByRole('button', { name: 'Open recent.pdf' }).click();
  await expectOpened(page, 'recent.pdf');
  expect(new URL(page.url()).hash).toBe('#document');

  await page.goBack();

  await expectHome(page);
  await expect(page.getByRole('list', { name: 'Recent' }).getByRole('button', { name: 'Open recent.pdf' })).toBeVisible();
});

test.describe('in Spanish', () => {
  test.use({ locale: 'es-ES' });

  test('Back asks in Spanish', async ({ page }) => {
    await loadApp(page);
    await page.getByLabel('Abrir PDF').setInputFiles({ name: 'informe.pdf', mimeType: 'application/pdf', buffer: TWO_PAGES });
    await expect(page.getByText('informe.pdf —')).toBeVisible({ timeout: 30_000 });
    await page.getByRole('button', { name: 'Organizar', exact: true }).click();
    await expect(cards(page).first()).toBeVisible({ timeout: 30_000 });
    await cards(page).nth(0).click();
    await page.getByRole('toolbar', { name: 'Organizar' }).getByRole('button', { name: 'Eliminar', exact: true }).click();
    await expect(page.getByText('Cambios sin guardar.')).toBeVisible();

    await page.goBack();

    const dialog = page.getByRole('dialog', { name: '¿Descartar los cambios?' });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole('button', { name: 'Seguir editando' })).toBeVisible();
    await dialog.getByRole('button', { name: 'Descartar' }).click();
    await expect(page.getByRole('heading', { name: 'Trabaja con PDF directamente en tu navegador' })).toBeVisible();
  });
});
