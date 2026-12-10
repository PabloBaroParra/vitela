// Document tabs (T-274): several PDFs open at once, one tab each, as in the
// native apps. Each tab keeps its own document, edit history and unsaved
// flag; only the one on screen draws its pages. Back closes the active tab;
// the last one goes home.

import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { fakeLaunchQueue, launchFiles } from './launch';
import { buildPdf } from './pdf';
import { documentInfo } from './pdfObjects';
import {
  activeWorkspace,
  documentTab,
  expectOpened,
  expectPagePainted,
  FIXTURES,
  goToMode,
  loadApp,
  modeLink,
  openBytes,
  openFixture,
  openTool,
} from './support';
import { resolve } from 'node:path';

const LETTER = { widthPt: 612, heightPt: 792 };
const FIRST = buildPdf([LETTER, LETTER]);
const SECOND = buildPdf([LETTER, LETTER, LETTER]);

const strip = (page: Page) => page.getByRole('tablist', { name: 'Open documents' });
const unsaved = (page: Page) => activeWorkspace(page).getByText('Unsaved changes.');
const undo = (page: Page) => page.getByRole('button', { name: 'Undo', exact: true });
const save = (page: Page) => page.locator('.workspace__bar').getByRole('button', { name: 'Save', exact: true });

/** Sets the open document's title: one undoable edit. */
async function setTitle(page: Page, title: string) {
  await openTool(page, 'Document properties');
  const dialog = page.getByRole('dialog', { name: 'Document properties' });
  await dialog.getByLabel('Title').fill(title);
  await dialog.getByRole('button', { name: 'Apply' }).click();
  await expect(unsaved(page)).toBeVisible();
}

/** Opens first.pdf and second.pdf, second.pdf on screen. */
async function openTwo(page: Page) {
  await loadApp(page);
  await openBytes(page, 'first.pdf', FIRST);
  await openBytes(page, 'second.pdf', SECOND);
  await expect(strip(page).getByRole('tab')).toHaveCount(2);
}

test('two PDFs open in two tabs; an edit and its undo stay with their tab across switches', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'first.pdf', FIRST);
  // One document: no strip, the editor keeps every row of height it had.
  await expect(strip(page)).toHaveCount(0);
  await setTitle(page, 'First title');

  await openBytes(page, 'second.pdf', SECOND);
  await expect(documentTab(page, 'first.pdf, unsaved changes')).toHaveAttribute('aria-selected', 'false');
  await expect(documentTab(page, 'second.pdf')).toHaveAttribute('aria-selected', 'true');
  // The new tab is its own document: clean, nothing to undo.
  await expect(page.getByText('second.pdf — 3 pages')).toBeVisible();
  await expect(unsaved(page)).toHaveCount(0);
  await expect(undo(page)).toBeDisabled();
  // A hidden tab keeps no page bitmaps.
  await expect(page.locator('.workspace[data-active="false"] .page-slot')).toHaveCount(0);

  await documentTab(page, 'first.pdf, unsaved changes').click();
  await expectOpened(page, 'first.pdf');
  await expect(unsaved(page)).toBeVisible();
  await expect(undo(page)).toBeEnabled();
  await undo(page).click();
  await expect(page.getByRole('button', { name: 'Redo', exact: true })).toBeEnabled();
  await expect(undo(page)).toBeDisabled();

  // second.pdf never had an edit of its own.
  await documentTab(page, 'second.pdf').click();
  await expectPagePainted(page, 1);
  await expect(undo(page)).toBeDisabled();
});

test('saves only the tab on screen; the other keeps its unsaved edits', async ({ page }) => {
  await openTwo(page);
  await setTitle(page, 'Second title');
  await documentTab(page, 'first.pdf').click();
  await setTitle(page, 'First title');
  await documentTab(page, 'second.pdf, unsaved changes').click();
  await expectOpened(page, 'second.pdf');

  const [download] = await Promise.all([page.waitForEvent('download'), save(page).click()]);
  expect(download.suggestedFilename()).toBe('second.pdf');
  expect(documentInfo(readFileSync(await download.path())).Title).toBe('Second title');
  // first.pdf was not saved: its edits are still pending.
  await expect(documentTab(page, 'first.pdf, unsaved changes')).toBeVisible();
});

test('closing a tab with unsaved edits asks first; Keep editing keeps it, Discard closes it', async ({ page }) => {
  await openTwo(page);
  await documentTab(page, 'first.pdf').click();
  await setTitle(page, 'Edited');
  await documentTab(page, 'second.pdf').click();

  await page.getByRole('button', { name: 'Close first.pdf', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Discard changes?' });
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText('Closing it will discard them.');
  // Asked on the tab itself.
  await expect(documentTab(page, 'first.pdf, unsaved changes')).toHaveAttribute('aria-selected', 'true');
  await dialog.getByRole('button', { name: 'Keep editing' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(unsaved(page)).toBeVisible();

  await page.getByRole('button', { name: 'Close first.pdf', exact: true }).click();
  await dialog.getByRole('button', { name: 'Discard' }).click();
  // One document left: no strip, second.pdf on screen.
  await expect(strip(page)).toHaveCount(0);
  await expectOpened(page, 'second.pdf');
});

test('a clean tab closes at once, by its close button or a middle click', async ({ page }) => {
  await openTwo(page);
  await openBytes(page, 'third.pdf', FIRST);
  await documentTab(page, 'first.pdf').click({ button: 'middle' });
  await expect(strip(page).getByRole('tab')).toHaveCount(2);
  await expect(documentTab(page, 'third.pdf')).toHaveAttribute('aria-selected', 'true');
  await page.getByRole('button', { name: 'Close third.pdf', exact: true }).click();
  await expect(strip(page)).toHaveCount(0);
  await expectOpened(page, 'second.pdf');
});

test('opening a file that is open already focuses its tab', async ({ page }) => {
  await loadApp(page);
  await openFixture(page, 'forms/reportlab_acroform.pdf');
  await openFixture(page, 'compress/vector_only.pdf');
  await page.getByLabel('Open PDF').setInputFiles(resolve(FIXTURES, 'forms/reportlab_acroform.pdf'));
  await expect(documentTab(page, 'reportlab_acroform.pdf')).toHaveAttribute('aria-selected', 'true');
  await expect(strip(page).getByRole('tab')).toHaveCount(2);
});

test('the keys step through the tabs: Alt+Page Down and Alt+Page Up, wrapping round', async ({ page }) => {
  await openTwo(page);
  await openBytes(page, 'third.pdf', FIRST);
  await page.keyboard.press('Alt+PageDown');
  await expect(documentTab(page, 'first.pdf')).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Alt+PageUp');
  await expect(documentTab(page, 'third.pdf')).toHaveAttribute('aria-selected', 'true');
  await page.keyboard.press('Alt+PageUp');
  await expect(documentTab(page, 'second.pdf')).toHaveAttribute('aria-selected', 'true');
  await expectPagePainted(page, 1);
  // Along the strip itself: the arrow keys.
  await documentTab(page, 'second.pdf').focus();
  await page.keyboard.press('ArrowRight');
  await expect(documentTab(page, 'third.pdf')).toHaveAttribute('aria-selected', 'true');
  await expect(documentTab(page, 'third.pdf')).toBeFocused();
});

test('"+" opens another PDF in a new tab', async ({ page, browserName }) => {
  test.skip(browserName === 'chromium', "Chromium's picker hands back a handle: the next test");
  await openTwo(page);
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Open another PDF' }).click();
  await (await chooser).setFiles({ name: 'plus.pdf', mimeType: 'application/pdf', buffer: FIRST });
  await expectOpened(page, 'plus.pdf');
  await expect(strip(page).getByRole('tab')).toHaveCount(3);
});

test('"+" opens a picked file in a new tab, and the same file picked again focuses it (isSameEntry)', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', "the browser's file picker with handles is Chromium's");
  // The picker hands back a handle the page wrote first: Playwright cannot drive the OS dialog.
  await page.addInitScript(() => {
    Object.defineProperty(window, 'showOpenFilePicker', {
      configurable: true,
      value: async () => [await (await navigator.storage.getDirectory()).getFileHandle('plus.pdf')],
    });
  });
  await openTwo(page);
  await page.evaluate(async (bytes) => {
    const handle = await (await navigator.storage.getDirectory()).getFileHandle('plus.pdf', { create: true });
    const writable = await handle.createWritable();
    await writable.write(new Uint8Array(bytes));
    await writable.close();
  }, [...FIRST]);
  await page.getByRole('button', { name: 'Open another PDF' }).click();
  await expectOpened(page, 'plus.pdf');
  await expect(strip(page).getByRole('tab')).toHaveCount(3);

  await documentTab(page, 'first.pdf').click();
  await page.getByRole('button', { name: 'Open another PDF' }).click();
  await expect(documentTab(page, 'plus.pdf')).toHaveAttribute('aria-selected', 'true');
  await expect(strip(page).getByRole('tab')).toHaveCount(3);
});

test('Back closes the tab on screen and stays in Vitela; the last one goes home', async ({ page }) => {
  await openTwo(page);
  await page.goBack();
  await expectOpened(page, 'first.pdf');
  await expect(strip(page)).toHaveCount(0);
  expect(new URL(page.url()).hash).toBe('#document');

  await page.goBack();
  await expect(page.getByRole('heading', { name: 'Work with PDFs, right in your browser' })).toBeVisible();
  await expect.poll(() => new URL(page.url()).hash).toBe('');
});

test('Back after a tab switch steps back a mode: both tabs stay open', async ({ page }) => {
  await openTwo(page);
  await documentTab(page, 'first.pdf').click();
  await goToMode(page, 'Sign');
  await documentTab(page, 'second.pdf').click();
  await expect(documentTab(page, 'second.pdf')).toHaveAttribute('aria-selected', 'true');

  await page.goBack();
  await expect(modeLink(page, 'Annotate')).toHaveAttribute('aria-current', 'page');
  await expect(strip(page).getByRole('tab')).toHaveCount(2);
  await expect(documentTab(page, 'second.pdf')).toHaveAttribute('aria-selected', 'true');
  await expect(page.getByRole('dialog', { name: 'Discard changes?' })).toHaveCount(0);
  expect(new URL(page.url()).hash).toBe('#document');
});

test('Back on a tab with unsaved edits asks; Discard closes only that tab', async ({ page }) => {
  await openTwo(page);
  await setTitle(page, 'Unsaved');
  // Back off Protect (where the title was set) first, then off the tab.
  await page.goBack();
  await expect.poll(() => new URL(page.url()).pathname).toBe('/annotate');
  await page.goBack();
  const dialog = page.getByRole('dialog', { name: 'Discard changes?' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Discard' }).click();
  await expectOpened(page, 'first.pdf');
  await expect.poll(() => new URL(page.url()).hash).toBe('#document');
});

test('several PDFs the OS launches together open one tab each', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'launchQueue is Chromium-only');
  await fakeLaunchQueue(page);
  await loadApp(page);
  await launchFiles(page, [
    { name: 'one.pdf', bytes: FIRST },
    { name: 'two.pdf', bytes: SECOND },
  ]);
  await expect(strip(page).getByRole('tab')).toHaveCount(2, { timeout: 30_000 });
  await expect(documentTab(page, 'one.pdf')).toBeVisible();
  await expect(documentTab(page, 'two.pdf')).toHaveAttribute('aria-selected', 'true');
  await expectOpened(page, 'two.pdf');
});

test.describe('in Spanish', () => {
  test.use({ locale: 'es-ES' });

  test('the strip speaks Spanish', async ({ page }) => {
    await loadApp(page);
    for (const name of ['uno.pdf', 'dos.pdf']) {
      await page.getByLabel('Abrir PDF').setInputFiles({ name, mimeType: 'application/pdf', buffer: FIRST });
      await expect(page.getByText(`${name} — 2 páginas`)).toBeVisible({ timeout: 30_000 });
    }
    await expect(page.getByRole('tablist', { name: 'Documentos abiertos' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Cerrar uno.pdf', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Abrir otro PDF' })).toBeVisible();
  });
});
