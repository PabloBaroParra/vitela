// Recent documents on the home page (T-272). Chromium keeps a list of the
// PDFs opened with a file handle, in IndexedDB, and opens one again with a
// click; Firefox and WebKit hand out no handles and show no list. The
// handles are real ones from the origin private file system, handed over by
// a simulated OS launch (e2e/launch.ts) or a stand-in for the browser's
// file picker.

import { expect, test, type Page } from '@playwright/test';
import { fakeLaunchQueue, launchFiles } from './launch';
import { buildPdf } from './pdf';
import { expectOpened, loadApp, openBytes } from './support';

const PDF = buildPdf([{ widthPt: 612, heightPt: 792, lines: ['a recent document'] }]);
const TWO_PAGES = buildPdf([
  { widthPt: 612, heightPt: 792, lines: ['one'] },
  { widthPt: 612, heightPt: 792, lines: ['two'] },
]);

const recentList = (page: Page, name = 'Recent') => page.getByRole('list', { name });

/** Removes `name` from the origin private file system, as if the user deleted the file. */
async function deleteFile(page: Page, name: string): Promise<void> {
  await page.evaluate(async (file) => (await navigator.storage.getDirectory()).removeEntry(file), name);
}

test.describe('in Chromium', () => {
  test.beforeEach(async ({ browserName }) => {
    test.skip(browserName !== 'chromium', 'only Chromium hands out file handles to open a file again');
  });

  test('a launched PDF is listed on the home page, opens again from there, and can be removed and cleared', async ({ page }) => {
    await fakeLaunchQueue(page);
    await loadApp(page);
    // Nothing opened yet: no list.
    await expect(page.getByRole('heading', { name: 'Recent', exact: true })).toHaveCount(0);

    await launchFiles(page, [{ name: 'first.pdf', bytes: PDF }]);
    await expectOpened(page, 'first.pdf');
    await loadApp(page);
    await launchFiles(page, [{ name: 'second.pdf', bytes: TWO_PAGES }]);
    await expectOpened(page, 'second.pdf');

    // Back home (a new page load: the list was kept in IndexedDB), newest first.
    await loadApp(page);
    const list = recentList(page);
    await expect(list.getByRole('listitem')).toHaveCount(2);
    await expect(list.getByRole('button', { name: /^Open / })).toHaveText([/second\.pdf2 pages · Opened today/, /first\.pdf1 page · Opened today/]);

    // Opens as a picked file does, handle and all: Save writes over it.
    await list.getByRole('button', { name: 'Open first.pdf' }).click();
    await expectOpened(page, 'first.pdf');
    const downloads: string[] = [];
    page.on('download', (download) => downloads.push(download.suggestedFilename()));
    await page.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(page.getByText('Saved over first.pdf.')).toBeVisible({ timeout: 30_000 });
    expect(downloads).toEqual([]);

    // Reopened: back at the top. A file gone from disk says so and can be removed.
    await loadApp(page);
    await expect(list.getByRole('button', { name: /^Open / })).toHaveText([/^first\.pdf/, /^second\.pdf/]);
    await deleteFile(page, 'second.pdf');
    await list.getByRole('button', { name: 'Open second.pdf' }).click();
    await expect(list.getByText('second.pdf is no longer where it was', { exact: false })).toBeVisible();
    await list.getByRole('button', { name: 'Remove second.pdf from Recent' }).click();
    await expect(list.getByRole('listitem')).toHaveCount(1);

    // Removing never touched the file; clearing empties the list, for good.
    await page.getByRole('button', { name: 'Clear Recent' }).click();
    await expect(page.getByRole('heading', { name: 'Recent', exact: true })).toHaveCount(0);
    await loadApp(page);
    await expect(page.getByRole('heading', { name: 'Recent', exact: true })).toHaveCount(0);
    const stillThere = await page.evaluate(async () => (await (await navigator.storage.getDirectory()).getFileHandle('first.pdf')).name);
    expect(stillThere).toBe('first.pdf');
  });

  test("a PDF picked with the browser's file picker is listed too", async ({ page }) => {
    // The picker hands back a handle the page wrote first: Playwright cannot drive the OS dialog.
    await page.addInitScript(() => {
      Object.defineProperty(window, 'showOpenFilePicker', {
        configurable: true,
        value: async () => [await (await navigator.storage.getDirectory()).getFileHandle('picked.pdf')],
      });
    });
    await loadApp(page);
    await page.evaluate(async (bytes) => {
      const handle = await (await navigator.storage.getDirectory()).getFileHandle('picked.pdf', { create: true });
      const writable = await handle.createWritable();
      await writable.write(new Uint8Array(bytes));
      await writable.close();
    }, [...PDF]);
    await page.getByText('Open PDF', { exact: true }).click();
    await expectOpened(page, 'picked.pdf');
    await loadApp(page);
    await expect(recentList(page).getByRole('button', { name: 'Open picked.pdf' })).toBeVisible();
  });

  test.describe('in Spanish', () => {
    test.use({ locale: 'es-ES' });

    test('the list is titled Recientes', async ({ page }) => {
      await fakeLaunchQueue(page);
      await loadApp(page);
      await launchFiles(page, [{ name: 'reciente.pdf', bytes: PDF }]);
      await expectOpened(page, 'reciente.pdf');
      await loadApp(page);
      await expect(page.getByRole('heading', { level: 2, name: 'Recientes' })).toBeVisible();
      await expect(page.getByRole('button', { name: 'Quitar reciente.pdf de Recientes' })).toBeVisible();
      await expect(page.getByText(/^1 página · Abierto hoy, /)).toBeVisible();
    });
  });
});

test('Firefox and WebKit show no Recent list: they cannot open a file again without the user picking it', async ({ page, browserName }) => {
  test.skip(browserName === 'chromium', 'Chromium keeps a list');
  await loadApp(page);
  await openBytes(page, 'opened.pdf', Buffer.from(PDF));
  await loadApp(page);
  await expect(page.getByRole('heading', { name: 'Recent', exact: true })).toHaveCount(0);
  await expect(page.getByRole('list', { name: 'Recent' })).toHaveCount(0);
});
