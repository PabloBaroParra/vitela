// Flatten annotations into a copy, through the real core: the copy's marks
// are page content (they show with the annotations hidden), its link is still
// one, and the open document keeps its annotations, its undo step and its
// unsaved mark. A document whose permissions withhold the change is refused
// in the dialog.

import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { annotationRects } from './pdfObjects';
import { buildPdf, MODIFY_PROHIBITED, type PageSpec } from './pdf';
import { closeOtherTabs, expectOpened, expectPagePainted, goToMode, loadApp, openBytes, openTool, pageSlot, toolsButton } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
/** Where the session's shape is dragged: left, top, right, bottom in points from the page's top-left corner. */
const SHAPE = [330, 130, 500, 200] as const;
const PAGE: PageSpec = {
  widthPt: 612,
  heightPt: 792,
  highlights: [[100, 200, 300, 240]],
  links: [[100, 300, 300, 330]],
};

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const flattenDialog = (page: Page) => page.getByRole('dialog', { name: 'Flatten annotations into a copy' });
const shapes = (page: Page) => page.locator('.annotation-layer [data-kind="shape"]');

async function drawShape(page: Page): Promise<void> {
  await button(page, 'Shape').click();
  const slot = (await pageSlot(page, 1).boundingBox())!;
  const [left, top, right, bottom] = SHAPE;
  await page.mouse.move(slot.x + left * SCALE, slot.y + top * SCALE);
  await page.mouse.down();
  await page.mouse.move(slot.x + right * SCALE, slot.y + bottom * SCALE, { steps: 6 });
  await page.mouse.up();
  await expect(shapes(page)).toHaveCount(1);
}

/** The pixels of page 1's bitmap that are not paper: where the file's highlight is, and where the shape is. */
async function marks(page: Page): Promise<{ highlight: number; shape: number }> {
  await expectPagePainted(page, 1);
  return pageSlot(page, 1)
    .locator('canvas.page-canvas')
    .evaluate((node, shape) => {
      const canvas = node as HTMLCanvasElement;
      const perPoint = canvas.width / 612;
      const inked = (left: number, top: number, right: number, bottom: number) => {
        const [x, y, w, h] = [left, top, right - left, bottom - top].map((points) => Math.round(points * perPoint)) as [number, number, number, number];
        const { data } = canvas.getContext('2d')!.getImageData(x, y, w, h);
        let count = 0;
        for (let i = 0; i < data.length; i += 4) if (Math.min(data[i]!, data[i + 1]!, data[i + 2]!) < 200) count++;
        return count;
      };
      const [left, top, right, bottom] = shape;
      return { highlight: inked(100, 792 - 240, 300, 792 - 200), shape: inked(left - 3, top - 3, right + 3, bottom + 3) };
    }, SHAPE);
}

test('the copy has the marks in its pages and keeps the link; the open document keeps its edit', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'Report.pdf', buildPdf([PAGE]));
  await drawShape(page);
  await expect(page.getByText('Unsaved changes.')).toBeVisible();
  // Hidden on the pages, they are flattened all the same.
  await button(page, 'Show annotations').click();
  await expect.poll(() => marks(page)).toEqual({ highlight: 0, shape: 0 });

  await openTool(page, 'Flatten annotations');
  await expect(flattenDialog(page)).toContainText('Not flattened: links, form fields,');
  const accept = flattenDialog(page).getByRole('button', { name: 'Save copy', exact: true });
  await expect(accept).toBeFocused();
  const [download] = await Promise.all([page.waitForEvent('download'), page.keyboard.press('Enter')]);
  expect(download.suggestedFilename()).toBe('Report-flattened.pdf');
  await expect(page.getByText('Downloaded Report-flattened.pdf: 2 annotations flattened.')).toBeVisible();
  await expect(flattenDialog(page)).toHaveCount(0);
  await expect(toolsButton(page)).toBeFocused();
  const bytes = readFileSync(await download.path());
  expect(annotationRects(bytes, 'Highlight')).toEqual([]);
  expect(annotationRects(bytes, 'Square')).toEqual([]);
  expect(annotationRects(bytes, 'Link')).toHaveLength(1);

  // The open document: still unsaved, its annotations still annotations, its one step still there.
  await expect(page.getByText('Unsaved changes.')).toBeVisible();
  await goToMode(page, 'Annotate');
  await button(page, 'Show annotations').click();
  await expect(shapes(page)).toHaveCount(1);
  await expect(button(page, 'Undo')).toHaveAttribute('aria-disabled', 'false');
  await button(page, 'Undo').click();
  await expect(shapes(page)).toHaveCount(0);
  await expect(button(page, 'Undo')).toHaveAttribute('aria-disabled', 'true');

  // The copy, with its annotations hidden, shows both marks.
  await button(page, 'Show annotations').click();
  await openBytes(page, 'copy.pdf', bytes);
  await closeOtherTabs(page, 'copy.pdf');
  await expect(page.getByText('Annotations hidden', { exact: true })).toBeVisible();
  const shown = await marks(page);
  expect(shown.highlight).toBeGreaterThan(5_000);
  expect(shown.shape).toBeGreaterThan(400);
});

test('a document whose permissions withhold it is refused in the dialog, and nothing downloads', async ({ page }) => {
  await loadApp(page);
  const locked = buildPdf([PAGE], { encrypt: { permissions: MODIFY_PROHIBITED, userPassword: 'user-e2e' } });
  await page.getByLabel('Open PDF').setInputFiles({ name: 'locked.pdf', mimeType: 'application/pdf', buffer: locked });
  const prompt = page.getByRole('dialog', { name: 'Password required' });
  await prompt.getByLabel('Password').fill('user-e2e');
  await prompt.getByLabel('Password').press('Enter');
  await expectOpened(page, 'locked.pdf');
  let downloads = 0;
  page.on('download', () => downloads++);

  await openTool(page, 'Flatten annotations');
  const dialog = flattenDialog(page);
  await expect(dialog.getByRole('alert')).toHaveText('This document does not permit changing its pages or annotations.');
  await expect(dialog.getByRole('button', { name: 'Save copy', exact: true })).toBeDisabled();
  await expect(dialog.getByRole('button', { name: 'Cancel', exact: true })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(dialog).toHaveCount(0);
  await expect(toolsButton(page)).toBeFocused();
  expect(downloads).toBe(0);
});

test.describe('in Spanish, on a phone', () => {
  test.use({ locale: 'es-ES', viewport: { width: 360, height: 640 } });

  test('the tool, its dialog and its status fit at 360 px', async ({ page }) => {
    await loadApp(page);
    await page.getByLabel('Abrir PDF').setInputFiles({ name: 'informe.pdf', mimeType: 'application/pdf', buffer: buildPdf([PAGE]) });
    await expectPagePainted(page, 1);
    await page.getByRole('link', { name: 'Proteger', exact: true }).click();
    const bar = page.locator('.workspace__bar');
    const height = (await bar.boundingBox())!.height;
    await button(page, 'Panel de herramientas').click();
    const tool = button(page, 'Aplanar anotaciones');
    await tool.scrollIntoViewIfNeeded();
    expect(await tool.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
    await tool.click();

    const dialog = page.getByRole('dialog', { name: 'Aplanar anotaciones en una copia' });
    const box = (await dialog.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(360);
    expect(await dialog.evaluate((node) => node.scrollWidth <= node.clientWidth && node.scrollHeight <= node.clientHeight)).toBe(true);
    const [download] = await Promise.all([
      page.waitForEvent('download'),
      dialog.getByRole('button', { name: 'Guardar copia', exact: true }).click(),
    ]);
    expect(download.suggestedFilename()).toBe('informe-aplanado.pdf');
    await expect(page.getByText('Se descargó informe-aplanado.pdf: 1 anotación aplanada.')).toBeAttached();
    expect((await bar.boundingBox())!.height).toBe(height);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
  });
});
