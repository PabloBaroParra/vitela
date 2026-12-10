// Organize: reorder (pointer drag and keyboard), rotate, delete, undo/redo —
// then save and reopen the saved bytes to check what the PDF now holds.
//
// Every page of the built document has its own width, so a page is known by
// its shape: the grid draws each thumbnail at its page's aspect ratio, and a
// turned page swaps it. Reopening the download and reading the shapes back
// checks the order, the turn and the count the core actually wrote.

import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';
import {
  cards,
  drag,
  expectThumbnailsRendered,
  grid,
  openOrganize,
  saveAsDownload,
  saveButton,
  shapes,
  SHAPE_HEIGHT,
  tool,
  toolbar,
} from './organize';
import { buildPdf } from './pdf';
import { fixtureBytes, goToMode, loadApp, openBytes, openFixture } from './support';

/** Four portrait pages told apart by their width, all SHAPE_HEIGHT pt tall. */
const WIDTHS = [300, 400, 500, 600] as const;
const HEIGHT = SHAPE_HEIGHT;
const SHAPES = buildPdf(WIDTHS.map((widthPt) => ({ widthPt, heightPt: HEIGHT })));

/** `/P` without bit 4 (modify) and bit 11 (assembly): the pages may not be reorganized. */
const ASSEMBLY_PROHIBITED = -4 & ~(1 << 3) & ~(1 << 10);
const SIGNED = 'signed/rsa2048_sha256.pdf';

test('drag, rotate and delete pages, then save: the PDF holds the new order, turn and count', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'shapes.pdf', SHAPES);
  await openOrganize(page);
  expect(await shapes(page)).toEqual(['300', '400', '500', '600']);

  // Page 1 dropped right of page 3's middle: in front of page 4.
  await drag(page, cards(page).nth(0), cards(page).nth(2), 20);
  await expect.poll(() => shapes(page)).toEqual(['400', '500', '300', '600']);
  await expect(page.getByText('Unsaved changes.')).toBeVisible();

  await cards(page).nth(3).click();
  await tool(page, 'Rotate right').click();
  await expect(cards(page).nth(3)).toHaveAttribute('data-rotation', '90');

  await cards(page).nth(0).click();
  await tool(page, 'Delete').click();
  await expect(cards(page)).toHaveCount(3);
  await expectThumbnailsRendered(page);
  expect(await shapes(page)).toEqual(['500', '300', '600 r']);
  await expect(page.getByText('shapes.pdf — 3 pages')).toBeVisible();

  const { download, bytes } = await saveAsDownload(page);
  expect(download.suggestedFilename()).toBe('shapes.pdf');

  await openBytes(page, 'reopened.pdf', bytes);
  await expect(page.getByText('reopened.pdf — 3 pages')).toBeVisible();
  await openOrganize(page);
  expect(await shapes(page)).toEqual(['500', '300', '600 r']);
});

test('reorder with the keyboard, undo and redo, then save', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'shapes.pdf', SHAPES);
  await openOrganize(page);

  await grid(page).focus();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Shift+ArrowRight');
  await expect(toolbar(page).getByText('Pages 2–3 of 4 selected')).toBeVisible();
  await page.keyboard.press('Control+Shift+ArrowLeft');
  await expect.poll(() => shapes(page)).toEqual(['400', '500', '300', '600']);
  // The selection moved with the pages, so the focus is still on them.
  await expect(toolbar(page).getByText('Pages 1–2 of 4 selected')).toBeVisible();
  await expect(grid(page)).toBeFocused();

  await page.keyboard.press('Delete');
  await expect(cards(page)).toHaveCount(2);
  await page.keyboard.press('Control+z');
  await expect(cards(page)).toHaveCount(4);
  await page.keyboard.press('Control+z');
  await expect.poll(() => shapes(page)).toEqual(['300', '400', '500', '600']);
  await page.keyboard.press('Control+Shift+z');
  await expect.poll(() => shapes(page)).toEqual(['400', '500', '300', '600']);
  await expect(tool(page, 'Redo')).toHaveAttribute('aria-disabled', 'false');

  // The viewer shows the edited document too.
  await goToMode(page, 'Annotate');
  await expect(page.locator('.page-slot[data-page="1"]')).toHaveAttribute('data-state', 'rendered', { timeout: 30_000 });

  const { bytes } = await saveAsDownload(page);
  await openBytes(page, 'reopened.pdf', bytes);
  await openOrganize(page);
  expect(await shapes(page)).toEqual(['400', '500', '300', '600']);
});

test('a PDF that withholds the assembly permission is blocked', async ({ page }) => {
  await loadApp(page);
  const locked = buildPdf(
    WIDTHS.map((widthPt) => ({ widthPt, heightPt: HEIGHT })),
    { encrypt: { permissions: ASSEMBLY_PROHIBITED, userPassword: 'user-pass' } },
  );
  await page.getByLabel('Open PDF').setInputFiles({ name: 'locked.pdf', mimeType: 'application/pdf', buffer: locked });
  const dialog = page.getByRole('dialog', { name: 'Password required' });
  await expect(dialog).toBeVisible({ timeout: 30_000 });
  await dialog.getByLabel('Password').fill('user-pass');
  await dialog.getByLabel('Password').press('Enter');
  await expect(page.getByText('locked.pdf — 4 pages')).toBeVisible({ timeout: 30_000 });

  await openOrganize(page);
  await expect(
    page.getByText('This PDF does not allow its pages to be added, moved, rotated or deleted.', { exact: false }),
  ).toBeVisible();
  for (const name of ['Add blank page', 'Rotate left', 'Rotate right', 'Delete', 'Move earlier', 'Move later']) {
    await expect(tool(page, name)).toHaveAttribute('aria-disabled', 'true');
  }
  // Add blank page stays shut: no menu, so no blank page.
  await tool(page, 'Add blank page').click({ force: true });
  await expect(page.getByRole('menu')).toHaveCount(0);
  await expect(cards(page)).toHaveCount(4);
  // Adding pages is an assembly edit too: the core's import refusal turns Add PDFs off.
  await expect(toolbar(page).getByText('Add PDFs')).toHaveAttribute('aria-disabled', 'true');
  await expect(page.getByLabel('Add PDFs')).toBeDisabled();

  // Neither a click, nor a key, nor a drag changes anything. (`force`: the
  // button is aria-disabled, which Playwright would otherwise wait out.)
  await tool(page, 'Delete').click({ force: true });
  await grid(page).focus();
  await page.keyboard.press('Delete');
  await page.keyboard.press('Control+Shift+ArrowRight');
  await drag(page, cards(page).nth(0), cards(page).nth(2), 20);
  expect(await shapes(page)).toEqual(['300', '400', '500', '600']);
  await expect(page.getByText('locked.pdf — 4 pages')).toBeVisible();
  await expect(page.getByText('Unsaved changes.')).toHaveCount(0);
});

test('a signed document: a turn saves without breaking the signature, a deletion asks, and Save a copy downloads it', async ({
  page,
}) => {
  await loadApp(page);
  await openFixture(page, SIGNED);
  await openOrganize(page);
  const original = fixtureBytes(SIGNED);

  // A quarter-turn stays on the incremental writer: the signed bytes are kept
  // as they were, so there is nothing to ask.
  await tool(page, 'Rotate right').click();
  await expect(cards(page).nth(0)).toHaveAttribute('data-rotation', '90');
  const turned = await saveAsDownload(page);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(turned.bytes.subarray(0, original.length).equals(original)).toBe(true);
  expect(turned.bytes.length).toBeGreaterThan(original.length);

  // Removing a page rewrites the file, which breaks the signature: the core asks.
  await tool(page, 'Delete').click();
  await expect(cards(page)).toHaveCount(0);
  await saveButton(page).click();
  const dialog = page.getByRole('dialog', { name: "Saving will break this document's signature" });
  await expect(dialog).toBeVisible({ timeout: 30_000 });
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    dialog.getByRole('button', { name: 'Save a copy' }).click(),
  ]);
  // The app names it "rsa2048_sha256 (copy).pdf"; WebKit on Linux reports the
  // suggested name with the space turned into "_", so accept either.
  expect(download.suggestedFilename()).toMatch(/^rsa2048_sha256[ _]\(copy\)\.pdf$/);
  await expect(
    page.getByText(
      'Downloaded a copy as rsa2048_sha256 (copy).pdf. The opened file was not changed and still has unsaved changes.',
    ),
  ).toBeVisible();
  const copy = readFileSync(await download.path());
  expect(copy.subarray(0, 5).toString('latin1')).toBe('%PDF-');
  // A rewrite, not an increment on the signed bytes.
  expect(copy.subarray(0, original.length).equals(original)).toBe(false);

  await openBytes(page, 'turned.pdf', turned.bytes);
  await openOrganize(page);
  await expect(cards(page).nth(0)).toHaveAttribute('data-rotation', '90');
});

// The editor's page rail draws with Organize's thumbnail renders, and only
// those scrolled into it (plus a screen of overscan): a long document must
// not ask the engine for every page on open.
test('the page rail of a long document draws only the thumbnails near the ones in view', async ({ page }) => {
  const pages = 120;
  await loadApp(page);
  await openBytes(page, 'long.pdf', buildPdf(Array.from({ length: pages }, () => ({ widthPt: 612, heightPt: 792 }))));
  const rail = page.locator('.page-rail');
  await expect(rail.locator('.page-rail__item')).toHaveCount(pages);
  await expect(rail.locator('[data-rail-page="1"] .page-rail__placeholder')).toHaveCount(0);
  await expect(rail.locator(`[data-rail-page="${pages}"] .page-rail__placeholder`)).toHaveCount(1);
  const drawn = await rail.locator('.page-rail__item:not(:has(.page-rail__placeholder))').count();
  expect(drawn).toBeLessThan(pages / 2);

  // Scrolling the rail to its end draws the last page.
  await rail.locator(`[data-rail-page="${pages}"]`).scrollIntoViewIfNeeded();
  await expect(rail.locator(`[data-rail-page="${pages}"] .page-rail__placeholder`)).toHaveCount(0);
});
