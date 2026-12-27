// Organize's Duplicate: a copy of the selected page right after it, as one
// undo step, with the annotation the file carries and one not saved yet —
// drawn on its thumbnail, saved, and read back; a page the core cannot copy
// (it carries a signature) is refused with the reason; and the button fits a
// 360 px screen in Spanish and works by touch and keyboard.

import { expect, test, type Locator, type Page } from '@playwright/test';
import { SIGNED } from './forms';
import { cards, expectThumbnailsRendered, openOrganize, saveAsDownload, shapes, SHAPE_HEIGHT, tool, toolbar } from './organize';
import { buildPdf } from './pdf';
import { annotationRects, occurrences, pageMediaBoxes } from './pdfObjects';
import { goToMode, loadApp, openBytes, openFixture, openTool } from './support';

const HIGHLIGHT = [40, 300, 260, 500] as const;
/** Three pages told apart by their width; the first carries a highlight. */
const THREE = buildPdf([
  { widthPt: 300, heightPt: SHAPE_HEIGHT, lines: ['one'], highlights: [HIGHLIGHT] },
  { widthPt: 400, heightPt: SHAPE_HEIGHT, lines: ['two'] },
  { widthPt: 500, heightPt: SHAPE_HEIGHT, lines: ['three'] },
]);

/** How many of the card's thumbnail pixels are the highlight's yellow. */
const yellow = (card: Locator) =>
  card.locator('canvas').evaluate((node) => {
    const canvas = node as HTMLCanvasElement;
    const { data } = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height);
    let count = 0;
    for (let i = 0; i < data.length; i += 4) if (data[i]! > 200 && data[i + 1]! > 200 && data[i + 2]! < 80) count++;
    return count;
  });

const duplicate = (page: Page) => tool(page, 'Duplicate');

test('duplicate a page the file highlights: the copy is after it and looks the same, one undo, saved and read back', async ({
  page,
}) => {
  await loadApp(page);
  await openBytes(page, 'three.pdf', THREE);
  await openOrganize(page);
  const original = await yellow(cards(page).nth(0));
  expect(original).toBeGreaterThan(100);

  await duplicate(page).click();
  await expect(cards(page)).toHaveCount(4);
  await expectThumbnailsRendered(page);
  expect(await shapes(page)).toEqual(['300', '300', '400', '500']);
  expect(await yellow(cards(page).nth(1))).toBe(original);
  expect(await yellow(cards(page).nth(2))).toBe(0);
  await expect(toolbar(page).getByText('Page 2 of 4 selected')).toBeVisible();
  await expect(duplicate(page)).toBeFocused();
  await expect(page.getByText('Unsaved changes.')).toBeVisible();

  await tool(page, 'Undo').click();
  await expect(cards(page)).toHaveCount(3);
  await expect.poll(() => shapes(page)).toEqual(['300', '400', '500']);
  await expect(tool(page, 'Undo')).toHaveAttribute('aria-disabled', 'true');
  await tool(page, 'Redo').click();
  await expect(cards(page)).toHaveCount(4);

  const { bytes } = await saveAsDownload(page);
  expect(pageMediaBoxes(bytes)).toHaveLength(4);
  expect(annotationRects(bytes, 'Highlight')).toEqual([[...HIGHLIGHT], [...HIGHLIGHT]]);
  await openBytes(page, 'reopened.pdf', bytes);
  await expect(page.getByText('reopened.pdf — 4 pages')).toBeVisible();
  await openOrganize(page);
  expect(await shapes(page)).toEqual(['300', '300', '400', '500']);
  expect(await yellow(cards(page).nth(1))).toBe(original);
});

test('an edit not saved yet is on the copy: a watermark, on its thumbnail and in the saved file', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'three.pdf', THREE);
  await openOrganize(page);
  const picture = (index: number) =>
    cards(page).nth(index).locator('canvas').evaluate((node) => (node as HTMLCanvasElement).toDataURL());
  const plain = await picture(0);

  await openTool(page, 'Watermark');
  const dialog = page.getByRole('dialog', { name: 'Add watermark' });
  await dialog.getByLabel('Watermark text').fill('VITELASTAMP');
  await dialog.getByRole('button', { name: 'Add', exact: true }).click();
  await expect(dialog).toHaveCount(0, { timeout: 30_000 });

  await goToMode(page, 'Organize');
  await expectThumbnailsRendered(page);
  await cards(page).nth(0).click();
  await duplicate(page).click();
  await expect(cards(page)).toHaveCount(4);
  await expectThumbnailsRendered(page);
  const marked = await picture(0);
  expect(marked).not.toBe(plain);
  expect(await picture(1)).toBe(marked);

  // Once on each of the three pages, and on the copy.
  const { bytes } = await saveAsDownload(page);
  expect(occurrences(bytes, '(VITELASTAMP) Tj')).toBe(4);
});

test('a page with a digital signature is not duplicated, and the reason is said', async ({ page }) => {
  await loadApp(page);
  await openFixture(page, SIGNED);
  await openOrganize(page);
  const before = await cards(page).count();
  await duplicate(page).click();
  await expect(page.getByRole('alert')).toHaveText(
    'Could not change the pages: page 1 carries a digital signature, which a copy of the page could not keep',
  );
  await expect(cards(page)).toHaveCount(before);
  await expect(tool(page, 'Undo')).toHaveAttribute('aria-disabled', 'true');
});

test.describe('on a 360 px touch screen in Spanish', () => {
  test.use({ locale: 'es-ES', viewport: { width: 360, height: 740 }, hasTouch: true });

  test('Duplicar fits the toolbar, and works by touch and by keyboard', async ({ page }) => {
    await loadApp(page);
    await page.getByLabel('Abrir PDF').setInputFiles({ name: 'tres.pdf', mimeType: 'application/pdf', buffer: THREE });
    await page.getByRole('navigation', { name: 'Modos' }).getByRole('link', { name: 'Organizar', exact: true }).click();
    await expectThumbnailsRendered(page);
    const button = page.getByRole('button', { name: 'Duplicar', exact: true });
    await button.scrollIntoViewIfNeeded();
    const box = (await button.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(360);
    const bar = page.getByRole('toolbar', { name: 'Organizar', exact: true });
    expect(await bar.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);

    await button.tap();
    // The toolbar's summary is not shown on a phone: the cards say it.
    await expect(cards(page)).toHaveCount(4);
    await expect(cards(page).nth(1)).toHaveAttribute('aria-selected', 'true');
    await button.focus();
    await page.keyboard.press('Enter');
    await expect(cards(page)).toHaveCount(5);
    await expect(cards(page).nth(2)).toHaveAttribute('aria-selected', 'true');
    await expect(button).toBeFocused();
  });
});
