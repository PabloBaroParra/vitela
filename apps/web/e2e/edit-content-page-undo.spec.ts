// "Edit content" after an undo that moves, takes away or brings back a page
// under it: the step was made in Organize, the undo is pressed over the
// pages. Both pages hold a line and an image at the same places, so an edit
// that reached the wrong one would show there. What each page is left with is
// read back from the saved file.

import { expect, test, type Page } from '@playwright/test';
import { cards, expectThumbnailsRendered, openOrganize, saveAsDownload, tool } from './organize';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { activeWorkspace, closeOtherTabs, goToMode, loadApp, openBytes, pageSlot, toolButton } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
/** Low pages: two are in view at once. */
const pageOf = (line: string): PageSpec => ({ widthPt: 612, heightPt: 220, lines: [line], images: [[300, 60, 100, 50]] });
const ALPHA = pageOf('Alpha');
const BRAVO = pageOf('Bravo');
const LINE = [80, 220 - lineBaseline(ALPHA, 0) - 4] as const;
const IMAGE = [350, 135] as const;
const HINT = 'Point at text, an image or a shape on a page, and click to select it.';

const status = (page: Page) => page.getByRole('group', { name: 'Edit content' }).getByRole('status');
const layer = (page: Page, number: number) => pageSlot(page, number).locator('.content-layer');
const selected = (page: Page) => page.locator('.content-outline[data-state="selected"]');
const undo = (page: Page) => page.getByRole('toolbar', { name: 'History', exact: true }).getByRole('button', { name: 'Undo', exact: true });
const canUndo = (page: Page) => expect(undo(page)).not.toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
const cannotUndo = (page: Page) => expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
const pagesRead = async (page: Page, count: number) => {
  for (let number = 1; number <= count; number++) await expect(layer(page, number)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
};

async function enterMode(page: Page, count: number): Promise<void> {
  await goToMode(page, 'Edit');
  await expect(toolButton(page, 'Edit content')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
  await expect(activeWorkspace(page).locator('.page-slot')).toHaveCount(count);
  await pagesRead(page, count);
}

async function clickAt(page: Page, number: number, [x, y]: readonly [number, number], modifiers: 'Shift'[] = []): Promise<void> {
  const box = (await pageSlot(page, number).boundingBox())!;
  for (const key of modifiers) await page.keyboard.down(key);
  await page.mouse.click(box.x + x * SCALE, box.y + y * SCALE);
  for (const key of modifiers) await page.keyboard.up(key);
}

async function select(page: Page, number: number, at: readonly [number, number], said: string): Promise<void> {
  await expect(async () => {
    await clickAt(page, number, at);
    await expect(status(page)).toHaveText(said, { timeout: 2_000 });
  }).toPass({ timeout: 30_000 });
}

/** Undoes the one step made in Organize with the key, over pages already read. */
async function undoPages(page: Page, count: number): Promise<void> {
  await page.keyboard.press('Control+z');
  await cannotUndo(page);
  await expect(activeWorkspace(page).locator('.page-slot')).toHaveCount(count);
  await pagesRead(page, count);
}

async function reopen(page: Page, count: number): Promise<void> {
  const { bytes } = await saveAsDownload(page);
  await openBytes(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
  await enterMode(page, count);
}

/** Opens `pages`, makes one step in Organize with `step`, and enters the mode on the `count` pages it leaves. */
async function start(page: Page, pages: PageSpec[], count: number, step: () => Promise<void>): Promise<void> {
  await loadApp(page);
  await openBytes(page, 'pages.pdf', buildPdf(pages));
  await openOrganize(page);
  await cards(page).first().click();
  await step();
  await expect(cards(page)).toHaveCount(count);
  await expectThumbnailsRendered(page);
  await enterMode(page, count);
}

const reorder = (page: Page) => start(page, [ALPHA, BRAVO], 2, () => tool(page, 'Move later').click());

test('a reorder undone: what was selected is let go, and a text and an image are edited on their own page', async ({ page }) => {
  await reorder(page);
  await select(page, 1, LINE, 'Text “Bravo” selected on page 1.');
  await undoPages(page, 2);
  await expect(selected(page)).toHaveCount(0);
  await expect(status(page)).toHaveText(HINT);
  await page.keyboard.press('Delete');
  await cannotUndo(page);

  // One item: retyped.
  await select(page, 1, LINE, 'Text “Alpha” selected on page 1.');
  await page.keyboard.press('Enter');
  await page.locator('.text-run-editor').fill('Alpine');
  await page.keyboard.press('Enter');
  await canUndo(page);
  await expect(status(page)).toHaveText('Text “Alpine” selected on page 1.', { timeout: 30_000 });
  // The image of the other page: deleted.
  await select(page, 2, IMAGE, 'Image selected on page 2.');
  await page.keyboard.press('Delete');
  await expect(selected(page)).toHaveCount(0);
  await pagesRead(page, 2);

  await reopen(page, 2);
  await select(page, 1, LINE, 'Text “Alpine” selected on page 1.');
  await select(page, 1, IMAGE, 'Image selected on page 1.');
  await select(page, 2, LINE, 'Text “Bravo” selected on page 2.');
  await clickAt(page, 2, IMAGE);
  await expect(status(page)).toHaveText(HINT);
});

test('a reorder undone: a group is deleted on its own page', async ({ page }) => {
  await reorder(page);
  await undoPages(page, 2);
  await select(page, 1, LINE, 'Text “Alpha” selected on page 1.');
  await clickAt(page, 1, IMAGE, ['Shift']);
  await expect(selected(page)).toHaveCount(2);
  await page.keyboard.press('Delete');
  await canUndo(page);
  await pagesRead(page, 2);
  await reopen(page, 2);
  await select(page, 2, LINE, 'Text “Bravo” selected on page 2.');
  await select(page, 2, IMAGE, 'Image selected on page 2.');
  await clickAt(page, 1, LINE);
  await expect(status(page)).toHaveText(HINT);
});

test('a move and the reorder before it, undone in a row, leave nothing selected on the page now there', async ({ page }) => {
  await reorder(page);
  await select(page, 1, IMAGE, 'Image selected on page 1.');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('Control+z');
  await page.keyboard.press('Control+z');
  await cannotUndo(page);
  await pagesRead(page, 2);
  await expect(status(page)).toHaveText(HINT);
  await expect(selected(page)).toHaveCount(0);
  await page.keyboard.press('Delete');
  await cannotUndo(page);
});

test('an inserted page undone: the page after it is edited where it is now', async ({ page }) => {
  await start(page, [ALPHA, BRAVO], 3, async () => {
    await tool(page, 'Add blank page').click();
    await page.getByRole('menuitem', { name: 'Landscape A4' }).click();
  });
  // Bravo is read as page 3 before it is page 2 again.
  await undoPages(page, 2);
  await select(page, 2, IMAGE, 'Image selected on page 2.');
  await page.keyboard.press('Delete');
  await canUndo(page);
  await pagesRead(page, 2);
  await reopen(page, 2);
  await select(page, 1, IMAGE, 'Image selected on page 1.');
  await clickAt(page, 2, IMAGE);
  await expect(status(page)).toHaveText(HINT);
});

test('a deleted page undone: the page after it is edited where it is now', async ({ page }) => {
  await start(page, [ALPHA, BRAVO], 1, () => tool(page, 'Delete').click());
  await select(page, 1, LINE, 'Text “Bravo” selected on page 1.');
  await undoPages(page, 2);
  await expect(selected(page)).toHaveCount(0);
  await select(page, 2, LINE, 'Text “Bravo” selected on page 2.');
  await page.keyboard.press('Delete');
  await canUndo(page);
  await pagesRead(page, 2);
  await reopen(page, 2);
  await select(page, 1, LINE, 'Text “Alpha” selected on page 1.');
  await clickAt(page, 2, LINE);
  await expect(status(page)).toHaveText(HINT);
});
