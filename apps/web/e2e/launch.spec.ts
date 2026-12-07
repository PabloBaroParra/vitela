// Opening PDFs from the OS with the installed app (T-266): the manifest
// declares Vitela a handler for PDFs, and Chromium hands the launched files
// to the page's `launchQueue`. The launch is simulated (e2e/launch.ts).
// Chromium only: Firefox and WebKit have no launchQueue and no file_handlers,
// and their file handles cannot be written back to.

import { expect, test, type Page } from '@playwright/test';
import { fakeLaunchQueue, launchFiles, launchFolder, launchedFileHead } from './launch';
import { buildPdf } from './pdf';
import { documentTab, expectOpened, loadApp, openTool } from './support';

const PDF = buildPdf([{ widthPt: 612, heightPt: 792, lines: ['launched from the OS'] }]);

test('the manifest offers the app for PDFs, each launch into the window already open', async ({ request }) => {
  const manifest = await (await request.get('/manifest.webmanifest')).json();
  expect(manifest.file_handlers).toEqual([{ action: '/', accept: { 'application/pdf': ['.pdf'] } }]);
  // T-276: `focus-existing` hands a launch to the open window's launchQueue.
  expect(manifest.launch_handler).toEqual({ client_mode: ['focus-existing', 'auto'] });
});

test('a launched PDF opens as a picked one, and Save writes back over the launched file', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'launchQueue and writable file handles are Chromium-only');
  await fakeLaunchQueue(page);
  await loadApp(page);

  // Two files launched together: the PDF opens, as with a drop of both.
  await launchFiles(page, [
    { name: 'notes.txt', bytes: new TextEncoder().encode('not a pdf') },
    { name: 'launched.pdf', bytes: PDF },
  ]);
  await expectOpened(page, 'launched.pdf');

  // The launched file's handle came along: Save goes over it, not to a download.
  const downloads: string[] = [];
  page.on('download', (download) => downloads.push(download.suggestedFilename()));
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('Saved over launched.pdf.')).toBeVisible({ timeout: 30_000 });
  expect(await launchedFileHead(page, 'launched.pdf', 5)).toBe('%PDF-');
  expect(downloads).toEqual([]);
});

test('a launch with nothing it can open says so, as a failed open does', async ({ page, browserName }) => {
  test.skip(browserName !== 'chromium', 'launchQueue is Chromium-only');
  await fakeLaunchQueue(page);
  await loadApp(page);
  await launchFolder(page, 'launched-folder');
  await expect(page.getByText('Could not open launched-folder: it is a folder, not a file')).toBeVisible({ timeout: 30_000 });
});

// T-276: with `focus-existing`, Chromium calls the open window's consumer
// again for every later launch.
test.describe('launches into the open window', () => {
  const strip = (page: Page) => page.getByRole('tablist', { name: 'Open documents' });

  test('two successive launches into one page open two tabs', async ({ page, browserName }) => {
    test.skip(browserName !== 'chromium', 'launchQueue and launch_handler are Chromium-only');
    await fakeLaunchQueue(page);
    await loadApp(page);
    await launchFiles(page, [{ name: 'first.pdf', bytes: PDF }]);
    await expectOpened(page, 'first.pdf');

    await launchFiles(page, [{ name: 'second.pdf', bytes: PDF }]);
    await expect(strip(page).getByRole('tab')).toHaveCount(2, { timeout: 30_000 });
    await expect(documentTab(page, 'second.pdf')).toHaveAttribute('aria-selected', 'true');
    await expectOpened(page, 'second.pdf');
  });

  test('a launch while a dialog is open waits for the dialog to close', async ({ page, browserName }) => {
    test.skip(browserName !== 'chromium', 'launchQueue and launch_handler are Chromium-only');
    await fakeLaunchQueue(page);
    await loadApp(page);
    await launchFiles(page, [{ name: 'first.pdf', bytes: PDF }]);
    await expectOpened(page, 'first.pdf');
    await openTool(page, 'Document properties');
    const dialog = page.getByRole('dialog', { name: 'Document properties' });
    await expect(dialog).toBeVisible();

    await launchFiles(page, [{ name: 'waiting.pdf', bytes: PDF }]);
    // Long enough for the launch to be read and offered: it stays queued.
    await page.waitForTimeout(500);
    await expect(strip(page)).toHaveCount(0);
    await expect(dialog).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(dialog).toHaveCount(0);
    await expect(strip(page).getByRole('tab')).toHaveCount(2, { timeout: 30_000 });
    await expectOpened(page, 'waiting.pdf');
  });
});
