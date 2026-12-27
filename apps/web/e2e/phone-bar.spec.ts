// The editor on a phone (≤ 600 px): the mode bar is one row of icons (the
// current mode keeps its label) that scrolls rather than wraps, the document
// bar is one row with the tab order equal to the order on screen (WCAG
// 2.4.3), the page rail and the tools panel are closed drawers, and the tools
// panel opens as a bottom sheet whose tools work from the keyboard and give
// the focus back after their dialog.

import { expect, test, type Page } from '@playwright/test';
import { buildPdf } from './pdf';
import { goToMode, loadApp, modeLink, openBytes, toolButton, toolsPanel } from './support';

const LETTER = { widthPt: 612, heightPt: 792 };
const bar = (page: Page) => page.locator('.workspace__bar');
const toggle = (page: Page) => page.getByRole('button', { name: 'Tools panel', exact: true });

async function openOnPhone(page: Page): Promise<void> {
  await page.setViewportSize({ width: 390, height: 600 });
  await loadApp(page);
  await openBytes(page, 'plain.pdf', buildPdf([LETTER, LETTER]));
}

/** Opens the Protect tools as the bottom sheet. */
async function openProtectSheet(page: Page): Promise<void> {
  await goToMode(page, 'Protect');
  if ((await toggle(page).getAttribute('aria-pressed')) !== 'true') await toggle(page).click();
  await expect(toolsPanel(page)).toBeVisible();
}

test('at 390 px the mode bar and the document bar are one row each, nothing spills, and Tab follows the screen', async ({ page }) => {
  await openOnPhone(page);
  // The modes: icons, the current one labelled.
  await expect(modeLink(page, 'Annotate').locator('.mode-pill__label')).toBeVisible();
  await expect(modeLink(page, 'Sign').locator('.mode-pill__label')).toBeHidden();
  await expect(modeLink(page, 'Sign')).toHaveAccessibleName('Sign');

  // The tools have no buttons in the bar, at any width.
  for (const name of ['Compress', 'Flatten annotations', 'Export images', 'Protect', 'Watermark', 'Document properties']) {
    await expect(bar(page).getByRole('button', { name, exact: true })).toHaveCount(0);
  }
  await expect(bar(page).getByRole('button', { name: 'Save', exact: true })).toBeVisible();

  // Every visible child of the bar, in DOM order: one row, in that order on screen.
  const boxes = await bar(page).evaluate((node) =>
    [...node.children]
      .map((child) => child.getBoundingClientRect())
      .filter((box) => box.width > 0 && box.height > 0)
      .map((box) => ({ left: box.left, right: box.right, top: box.top, bottom: box.bottom })),
  );
  expect(boxes.length).toBeGreaterThanOrEqual(2);
  expect(Math.max(...boxes.map((box) => box.top))).toBeLessThan(Math.min(...boxes.map((box) => box.bottom)));
  for (let i = 1; i < boxes.length; i++) expect(boxes[i]!.left).toBeGreaterThanOrEqual(boxes[i - 1]!.right - 1);
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);

  // The side columns start closed: the pages have the width.
  await expect(page.getByRole('navigation', { name: 'Page thumbnails' })).toHaveCount(0);
  await expect(toolsPanel(page)).toBeHidden();
});

test('the tools panel is a bottom sheet: its tools work from the keyboard, and the focus comes back after the dialog', async ({ page }) => {
  await openOnPhone(page);
  await openProtectSheet(page);
  const sheet = (await toolsPanel(page).boundingBox())!;
  const status = (await page.locator('.workspace:not(.workspace--inactive) .workspace__status').boundingBox())!;
  // Docked to the bottom, on the status line, the width of the screen.
  expect(sheet.y + sheet.height).toBeGreaterThanOrEqual(status.y - 1);
  expect(sheet.width).toBeGreaterThanOrEqual(388);

  const exportImages = toolButton(page, 'Export images');
  await exportImages.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Export pages as images' });
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(exportImages).toBeFocused();

  // Escape on the sheet closes it.
  await page.keyboard.press('Escape');
  await expect(toolsPanel(page)).toBeHidden();
});

test('Protect from the sheet: its dialog fits the phone, and the focus comes back to its button', async ({ page }) => {
  await openOnPhone(page);
  await openProtectSheet(page);
  await toolButton(page, 'Protect').click();
  const dialog = page.getByRole('dialog', { name: 'Protect with a password' });
  await expect(dialog).toBeVisible({ timeout: 30_000 });
  const box = (await dialog.boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(390);
  await expect(dialog.getByLabel('Password to open the document')).toBeFocused();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toHaveCount(0);
  await expect(toolButton(page, 'Protect')).toBeFocused();
});
