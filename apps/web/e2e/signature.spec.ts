// Drawn signature (T-269): Tools > Draw signature opens a pad; a stroke drawn there with
// the mouse becomes a transparent PNG cropped to the ink, and Use arms the
// image stamp with it, so a click on a page stamps it (the core keeps its
// proportions). "Use last signature" stamps the same one again without
// drawing, and is still offered in the next document opened this session.
// Saved, the download carries both `/Stamp` annotations and the signature's
// image with a soft mask (its transparency).

import { expect, test, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { annotationRects, subtypeDictionaries } from './pdfObjects';
import { buildPdf, type PageSpec } from './pdf';
import { expectPagePainted, loadApp, openBytes, openTool, pageSlot, toolsButton } from './support';

const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
/** CSS px per point at 100%. */
const SCALE = 96 / 72;

const stamps = (page: Page) => page.locator('.annotation-layer [data-kind="stamp"]');
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
// The armed drawing tool, read off the pages: Sign mode shows no drawing toolbar.
const armed = (page: Page) => page.locator('.viewer__scroller:visible');
const pad = (page: Page) => page.getByRole('dialog', { name: 'Draw your signature' });

/** Clicks page 1 at (`x`, `y`) points as drawn. */
async function clickPage(page: Page, x: number, y: number) {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
}

/** Draws a zig-zag on the pad with the mouse, from its left to its right. */
async function sign(page: Page) {
  const canvas = pad(page).getByRole('img', { name: 'Signature pad' });
  const box = (await canvas.boundingBox())!;
  const at = (fx: number, fy: number) => [box.x + box.width * fx, box.y + box.height * fy] as const;
  await page.mouse.move(...at(0.1, 0.6));
  await page.mouse.down();
  for (const [fx, fy] of [
    [0.25, 0.3],
    [0.4, 0.7],
    [0.55, 0.35],
    [0.7, 0.65],
    [0.9, 0.4],
  ] as const) {
    await page.mouse.move(...at(fx, fy), { steps: 4 });
  }
  await page.mouse.up();
}

test('draws a signature, stamps it and the last one again, and saves both as /Stamp with a transparent image', async ({
  page,
}) => {
  await loadApp(page);
  await openBytes(page, 'sign.pdf', buildPdf([LETTER]));
  await expectPagePainted(page, 1);

  // The pad: Use stays off until there is ink; nothing to reuse yet.
  await openTool(page, 'Draw signature');
  await expect(pad(page)).toBeVisible();
  await expect(button(page, 'Use')).toBeDisabled();
  await expect(button(page, 'Use last signature')).toHaveCount(0);
  // Escape cancels it, arming nothing, and the focus goes back to Tools.
  await page.keyboard.press('Escape');
  await expect(pad(page)).toHaveCount(0);
  await expect(toolsButton(page)).toBeFocused();
  await expect(armed(page)).toHaveAttribute('data-tool', 'select');

  await openTool(page, 'Draw signature');
  await sign(page);
  await expect(button(page, 'Use')).toBeEnabled();
  await button(page, 'Clear').click();
  await expect(button(page, 'Use')).toBeDisabled();
  await sign(page);
  await button(page, 'Use').click();
  await expect(pad(page)).toHaveCount(0);
  // It arms the image stamp: a click on the page stamps the signature there.
  await expect(armed(page)).toHaveAttribute('data-tool', 'stamp');
  await clickPage(page, 100, 150);
  await expect(stamps(page)).toHaveCount(1);
  await expect(stamps(page).locator('image')).toHaveAttribute('href', /^data:image\/png;base64,/);
  await page.keyboard.press('Escape');
  await expect(armed(page)).toHaveAttribute('data-tool', 'select');

  // The last signature, without drawing.
  await openTool(page, 'Draw signature');
  await button(page, 'Use last signature').click();
  await expect(pad(page)).toHaveCount(0);
  // Armed once its PNG reads, as a picked image is.
  await expect(armed(page)).toHaveAttribute('data-tool', 'stamp');
  await clickPage(page, 300, 250);
  await expect(stamps(page)).toHaveCount(2);

  const { bytes } = await saveAsDownload(page);
  const rects = annotationRects(bytes, 'Stamp').sort((a, b) => a[0]! - b[0]!);
  expect(rects).toHaveLength(2);
  // Same signature, same box: its long side two inches (the zig-zag is wider than tall).
  const sizes = rects.map(([x0, y0, x1, y1]) => [x1! - x0!, y1! - y0!]);
  for (const [width, height] of sizes) {
    expect(Math.abs(width! - 144)).toBeLessThan(1);
    expect(height!).toBeLessThan(144);
  }
  expect(Math.abs(sizes[0]![1]! - sizes[1]![1]!)).toBeLessThan(0.5);
  // Each top-left corner where the page was clicked (PDF space: y = 792 − drawn y).
  expect(Math.abs(rects[0]![0]! - 100)).toBeLessThan(1);
  expect(Math.abs(rects[0]![3]! - (792 - 150))).toBeLessThan(1);
  expect(Math.abs(rects[1]![0]! - 300)).toBeLessThan(1);
  expect(Math.abs(rects[1]![3]! - (792 - 250))).toBeLessThan(1);
  // The image is cropped to the ink (no wider than the pad's 1000 px), and transparent.
  const images = subtypeDictionaries(bytes, 'Image');
  const signature = images.find((image) => /\/SMask\s+\d+\s+\d+\s+R/.test(image));
  expect(signature).toBeTruthy();
  const width = Number(/\/Width\s+(\d+)/.exec(signature!)![1]);
  const height = Number(/\/Height\s+(\d+)/.exec(signature!)![1]);
  expect(width).toBeLessThan(1000);
  expect(height).toBeLessThan(400);
  // Its proportions are the stamp's.
  expect(Math.abs(width / height - sizes[0]![0]! / sizes[0]![1]!)).toBeLessThan(0.05);

  // Kept for the session: the next document opened still offers it.
  await openBytes(page, 'next.pdf', buildPdf([LETTER]));
  await expectPagePainted(page, 1);
  await openTool(page, 'Draw signature');
  await button(page, 'Use last signature').click();
  await expect(pad(page)).toHaveCount(0);
  await expect(armed(page)).toHaveAttribute('data-tool', 'stamp');
  await clickPage(page, 200, 200);
  await expect(stamps(page)).toHaveCount(1);
});
