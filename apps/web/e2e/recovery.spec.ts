// Recovering unsaved work after the app closed unexpectedly (T-275).
//
// While a tab has unsaved edits, autosave keeps a copy of what Save would
// write in the origin's IndexedDB (database `vitela-recovery`), a couple of
// seconds after the last edit. A page closed without saving (Playwright's
// `close({ runBeforeUnload: false })`, as a crash or a closed browser would)
// leaves it there, and the next page of the app offers it on the home page.
// Each window holds a Web Lock for as long as it lives, so a copy another
// window still keeps is never offered. A document holding encrypted content
// is never copied.

import { expect, test, type Page } from '@playwright/test';
import { fakeLaunchQueue, launchFiles } from './launch';
import { cards, openOrganize, tool } from './organize';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { expectOpened, loadApp, openBytes, pageSlot } from './support';

const TWO_PAGES = buildPdf([
  { widthPt: 612, heightPt: 792, lines: ['first page'] },
  { widthPt: 612, heightPt: 792, lines: ['second page'] },
]);

interface StoredCopy {
  readonly name: string;
  readonly owner: string;
  readonly pageCount: number;
}

/** The copies kept in the origin's IndexedDB, as the app wrote them. */
function copies(page: Page): Promise<StoredCopy[]> {
  return page.evaluate(
    () =>
      new Promise<StoredCopy[]>((resolve, reject) => {
        const opening = indexedDB.open('vitela-recovery', 1);
        // Made as the app makes it, should the test get there first.
        opening.onupgradeneeded = () => {
          opening.result.createObjectStore('copies');
          opening.result.createObjectStore('bytes');
        };
        opening.onerror = () => reject(opening.error);
        opening.onsuccess = () => {
          const db = opening.result;
          const listing = db.transaction('copies', 'readonly').objectStore('copies').getAll();
          listing.onerror = () => reject(listing.error);
          listing.onsuccess = () => {
            db.close();
            resolve((listing.result as StoredCopy[]).map(({ name, owner, pageCount }) => ({ name, owner, pageCount })));
          };
        };
      }),
  );
}

/** Waits until the copies kept are named `names` (in any order). */
async function expectCopies(page: Page, names: string[]): Promise<void> {
  await expect.poll(async () => (await copies(page)).map((copy) => copy.name).sort(), { timeout: 20_000 }).toEqual([...names].sort());
}

/** Deletes page 1 in Organize: one edit, unsaved. */
async function deleteFirstPage(page: Page): Promise<void> {
  await openOrganize(page);
  await cards(page).nth(0).click();
  await tool(page, 'Delete').click();
  await expect(page.getByText('Unsaved changes.', { exact: true })).toBeVisible();
}

/** Closes the page the way a crash would: no "leave site?" question, nothing saved. */
async function closeWithoutSaving(page: Page): Promise<void> {
  await page.close({ runBeforeUnload: false });
}

const recoverSection = (page: Page, title = 'Recover unsaved work') => page.getByRole('list', { name: title });

/**
 * Loads the app until it offers `button`. The browser releases a closed
 * page's Web Lock when it has torn the page down, which a loaded machine
 * can take a moment to do; the home page reads the copies once per load.
 */
async function loadUntilOffered(page: Page, button: string, title?: string): Promise<void> {
  await expect(async () => {
    await loadApp(page);
    await expect(recoverSection(page, title).getByRole('button', { name: button })).toBeVisible({ timeout: 2000 });
  }).toPass({ timeout: 30_000 });
}

test('an unsaved edit is kept, offered after the page closes, and recovered with its changes unsaved', async ({ page, context }) => {
  await loadApp(page);
  await openBytes(page, 'report.pdf', TWO_PAGES);
  await deleteFirstPage(page);
  await expectCopies(page, ['report.pdf']);
  expect((await copies(page))[0]!.pageCount).toBe(1);
  await closeWithoutSaving(page);

  const next = await context.newPage();
  await loadUntilOffered(next, 'Recover report.pdf');
  const offered = recoverSection(next);
  await expect(offered.getByRole('listitem')).toHaveCount(1);
  await expect(offered.getByRole('listitem')).toContainText(/report\.pdf1 page · Copy saved today, /);
  // Nothing opens without the click.
  await expect(next.getByText('Unsaved changes.', { exact: true })).toHaveCount(0);

  await offered.getByRole('button', { name: 'Recover report.pdf' }).click();
  await expectOpened(next, 'report.pdf');
  // The edit is there (one page left), and still unsaved.
  await expect(next.getByText('report.pdf — 1 page')).toBeVisible();
  await expect(next.getByText('Unsaved changes.', { exact: true })).toBeVisible();

  // Discarding the recovered document deletes its copy.
  await next.goBack();
  await next.getByRole('dialog', { name: 'Discard changes?' }).getByRole('button', { name: 'Discard' }).click();
  await expectCopies(next, []);
  await expect(next.getByRole('heading', { name: 'Recover unsaved work' })).toHaveCount(0);
});

test('a document holding encrypted content is never kept', async ({ page }) => {
  // An encrypted document keeps its encryption only through an incremental
  // save, so the edit is an annotation: an underline on a double-clicked word.
  const spec: PageSpec = { widthPt: 612, heightPt: 792, lines: ['secret words'] };
  const locked = buildPdf([spec], { encrypt: { permissions: -4, userPassword: 'open sesame' } });
  await loadApp(page);
  await page.getByLabel('Open PDF').setInputFiles({ name: 'locked.pdf', mimeType: 'application/pdf', buffer: locked });
  const prompt = page.getByRole('dialog', { name: 'Password required' });
  await prompt.getByLabel('Password').fill('open sesame');
  await prompt.getByLabel('Password').press('Enter');
  await expectOpened(page, 'locked.pdf');
  const slot = (await pageSlot(page, 1).boundingBox())!;
  const scale = 96 / 72;
  await page.mouse.dblclick(slot.x + 90 * scale, slot.y + (spec.heightPt - lineBaseline(spec, 0) - 6) * scale);
  await expect(pageSlot(page, 1).locator('.text-selection')).toHaveCount(1);
  await page.getByRole('button', { name: 'Underline', exact: true }).click();
  await expect(page.getByText('Unsaved changes.', { exact: true })).toBeVisible();
  // Well past the autosave delay, and the page hidden (a flush): still nothing.
  await page.waitForTimeout(4000);
  await page.evaluate(() => window.dispatchEvent(new Event('pagehide')));
  await page.waitForTimeout(1000);
  expect(await copies(page)).toEqual([]);
});

test("another window's copy is not offered while that window is open, and is once it closes", async ({ page, context }) => {
  await loadApp(page);
  await openBytes(page, 'busy.pdf', TWO_PAGES);
  await deleteFirstPage(page);
  await expectCopies(page, ['busy.pdf']);

  const other = await context.newPage();
  await loadApp(other);
  // The copy is there, its window alive: not offered.
  expect((await copies(other)).map((copy) => copy.name)).toEqual(['busy.pdf']);
  await expect(other.getByRole('heading', { name: 'Recover unsaved work' })).toHaveCount(0);

  await closeWithoutSaving(page);
  await loadUntilOffered(other, 'Recover busy.pdf');
});

test('the section speaks Spanish on a Spanish page', async ({ browser }) => {
  const context = await browser.newContext({ locale: 'es-ES' });
  const page = await context.newPage();
  await loadApp(page);
  await page.getByLabel('Abrir PDF').setInputFiles({ name: 'informe.pdf', mimeType: 'application/pdf', buffer: TWO_PAGES });
  await expect(page.getByText('informe.pdf —')).toBeVisible({ timeout: 30_000 });
  await page.getByRole('navigation', { name: 'Modos' }).getByRole('link', { name: 'Organizar', exact: true }).click();
  await cards(page).nth(0).click();
  await page.getByRole('toolbar', { name: 'Organizar' }).getByRole('button', { name: 'Eliminar', exact: true }).click();
  await expectCopies(page, ['informe.pdf']);
  await closeWithoutSaving(page);

  const next = await context.newPage();
  await loadUntilOffered(next, 'Recuperar informe.pdf', 'Recuperar el trabajo sin guardar');
  const offered = recoverSection(next, 'Recuperar el trabajo sin guardar');
  await expect(offered.getByRole('listitem')).toContainText(/informe\.pdf1 página · Copia guardada hoy, /);
  await expect(offered.getByRole('button', { name: 'Recuperar informe.pdf' })).toBeVisible();
  await expect(offered.getByRole('button', { name: 'Descartar la copia recuperada de informe.pdf' })).toBeVisible();
  await context.close();
});

test.describe('in Chromium', () => {
  test.beforeEach(async ({ browserName }) => {
    test.skip(browserName !== 'chromium', 'only Chromium hands out a file handle Save can write over');
  });

  test('a recovered copy keeps the file it came from: Save writes over it, and the copy goes', async ({ page, context }) => {
    await fakeLaunchQueue(page);
    await loadApp(page);
    await launchFiles(page, [{ name: 'launched.pdf', bytes: TWO_PAGES }]);
    await expectOpened(page, 'launched.pdf');
    await deleteFirstPage(page);
    await expectCopies(page, ['launched.pdf']);
    await closeWithoutSaving(page);

    const next = await context.newPage();
    await loadUntilOffered(next, 'Recover launched.pdf');
    await recoverSection(next).getByRole('button', { name: 'Recover launched.pdf' }).click();
    await expect(next.getByText('launched.pdf — 1 page')).toBeVisible({ timeout: 30_000 });
    await expect(next.getByText('Unsaved changes.', { exact: true })).toBeVisible();

    const downloads: string[] = [];
    next.on('download', (download) => downloads.push(download.suggestedFilename()));
    await next.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(next.getByText('Saved over launched.pdf.')).toBeVisible({ timeout: 30_000 });
    expect(downloads).toEqual([]);
    await expectCopies(next, []);
  });
});
