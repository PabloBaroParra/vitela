// Show annotations: the view toggle takes the file's own annotations (in
// pdfium's bitmap) and the session's (the layer over it) off the page, says
// so in the status bar, and brings both back; the form fields stay. A press
// then selects text, arming a tool shows them again, and what is saved while
// they are hidden still has them. The toggle is Annotate's; the notice, in
// every mode, has a button that shows them. Both fit at 360 px, in Spanish too.

import { expect, test, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { annotationRects } from './pdfObjects';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { expectPagePainted, goToMode, loadApp, openBytes, pageSlot } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
const PAGE: PageSpec = {
  widthPt: 612,
  heightPt: 792,
  lines: ['some text to read'],
  highlights: [[100, 200, 300, 240]],
  fields: [{ name: 'who', rect: [100, 100, 300, 130], value: 'Ada Lovelace' }],
};

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const toggle = (page: Page) => button(page, 'Show annotations');
const notice = (page: Page) => page.getByText('Annotations hidden', { exact: true });
const shapes = (page: Page) => page.locator('.annotation-layer [data-kind="shape"]');

async function onPage(page: Page, x: number, y: number) {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  return { x: slot.x + x * SCALE, y: slot.y + y * SCALE };
}

async function drag(page: Page, from: readonly [number, number], to: readonly [number, number]) {
  const start = await onPage(page, ...from);
  const end = await onPage(page, ...to);
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(end.x, end.y, { steps: 6 });
  await page.mouse.up();
}

/** What page 1's bitmap shows: its highlight's yellow, and the dark pixels where the form field is. */
async function painted(page: Page): Promise<{ yellow: number; field: number }> {
  await expectPagePainted(page, 1);
  return pageSlot(page, 1)
    .locator('canvas.page-canvas')
    .evaluate((node) => {
      const canvas = node as HTMLCanvasElement;
      const { data } = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height);
      const perPoint = canvas.width / 612;
      let [yellow, field] = [0, 0];
      for (let i = 0; i < data.length; i += 4) {
        const [r, g, b] = [data[i]!, data[i + 1]!, data[i + 2]!];
        const y = 792 - Math.floor(i / 4 / canvas.width) / perPoint;
        if (r > 200 && g > 170 && b < 120) yellow++;
        if (y > 100 && y < 130 && r < 128 && g < 128 && b < 128) field++;
      }
      return { yellow, field };
    });
}

test('hides the annotations of the file and of the session, and shows them again; a save keeps both', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'marked.pdf', buildPdf([PAGE]));
  const before = await painted(page);
  expect(before.yellow).toBeGreaterThan(1_000);
  expect(before.field).toBeGreaterThan(20);

  // The session's own, over the line of text.
  const textY = 792 - lineBaseline(PAGE, 0) - 6;
  await button(page, 'Shape').click();
  await drag(page, [60, textY - 20], [320, textY + 20]);
  await expect(shapes(page)).toHaveCount(1);
  await button(page, 'Select').click();
  await expect(toggle(page)).toHaveAttribute('aria-pressed', 'true');
  await expect(notice(page)).toHaveCount(0);

  // From the keyboard, with the shape selected: both go, the field stays.
  await button(page, 'Shape on page 1').click();
  await expect(page.getByRole('toolbar', { name: 'Annotation', exact: true })).toBeVisible();
  await toggle(page).focus();
  await page.keyboard.press('Space');
  await expect(toggle(page)).toHaveAttribute('aria-pressed', 'false');
  await expect(toggle(page)).toBeFocused();
  await expect(notice(page)).toBeVisible();
  await expect(shapes(page)).toHaveCount(0);
  await expect(page.getByRole('toolbar', { name: 'Annotation', exact: true })).toHaveCount(0);
  await expect.poll(async () => (await painted(page)).yellow).toBe(0);
  expect((await painted(page)).field).toBe(before.field);

  // A press where the shape is selects the text under it.
  await expect(button(page, 'Shape on page 1')).toHaveCount(0);
  await drag(page, [74, textY], [170, textY]);
  await expect(page.locator('.text-selection')).toHaveCount(1);
  await expect(button(page, 'Undo')).toHaveAttribute('aria-disabled', 'false');

  // Saved while hidden: the file has both.
  const { bytes } = await saveAsDownload(page);
  expect(annotationRects(bytes, 'Highlight')).toHaveLength(1);
  expect(annotationRects(bytes, 'Square')).toHaveLength(1);
  await expect(toggle(page)).toHaveAttribute('aria-pressed', 'false');

  // A trip to Organize keeps the setting; the toggle brings both back.
  await goToMode(page, 'Organize');
  await goToMode(page, 'Annotate');
  await expect(toggle(page)).toHaveAttribute('aria-pressed', 'false');
  await expect.poll(async () => (await painted(page)).yellow).toBe(0);
  await toggle(page).click();
  await expect(notice(page)).toHaveCount(0);
  await expect(shapes(page)).toHaveCount(1);
  await expect.poll(async () => (await painted(page)).yellow).toBe(before.yellow);

  // Hidden again, arming a tool shows them: what it makes has to be seen.
  await toggle(page).click();
  await expect(shapes(page)).toHaveCount(0);
  await expect.poll(async () => (await painted(page)).yellow).toBe(0);
  await button(page, 'Ink').click();
  await expect(toggle(page)).toHaveAttribute('aria-pressed', 'true');
  await expect(button(page, 'Ink')).toHaveAttribute('aria-pressed', 'true');
  await expect(shapes(page)).toHaveCount(1);
  await expect.poll(async () => (await painted(page)).yellow).toBe(before.yellow);
});

test('in Edit and in Sign, the status bar says they are hidden and shows them again', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'marked.pdf', buildPdf([PAGE]));
  const before = await painted(page);
  await toggle(page).click();
  const show = page.locator('.workspace__status').getByRole('button', { name: 'Show hidden annotations', exact: true });
  for (const mode of ['Edit', 'Sign']) {
    await goToMode(page, mode);
    await expect(toggle(page)).toHaveCount(0);
    await expect(notice(page)).toBeVisible();
    await expect.poll(async () => (await painted(page)).yellow).toBe(0);
    await show.focus();
    await page.keyboard.press('Enter');
    await expect(notice(page)).toHaveCount(0);
    await expect(page.getByLabel('Pages', { exact: true })).toBeFocused();
    await expect.poll(async () => (await painted(page)).yellow).toBe(before.yellow);
    await goToMode(page, 'Annotate');
    await toggle(page).click();
  }
});

const WORDS = {
  'en-US': { toggle: 'Show annotations', hidden: 'Annotations hidden', show: 'Show hidden annotations', panel: 'Tools panel' },
  'es-ES': { toggle: 'Mostrar anotaciones', hidden: 'Anotaciones ocultas', show: 'Mostrar las anotaciones ocultas', panel: 'Panel de herramientas' },
} as const;

/** The toggle's box and those of the buttons before it are one row. */
async function expectOneRow(page: Page) {
  const boxes = await page
    .locator('.annotation-nav button')
    .evaluateAll((nodes) => nodes.map((node) => node.getBoundingClientRect()).map(({ top, bottom, right }) => ({ top, bottom, right })));
  expect(boxes).toHaveLength(4);
  expect(Math.max(...boxes.map(({ top }) => top))).toBeLessThan(Math.min(...boxes.map(({ bottom }) => bottom)));
  return Math.max(...boxes.map(({ right }) => right));
}

for (const locale of ['en-US', 'es-ES'] as const) {
  const words = WORDS[locale];

  async function openMarked(page: Page) {
    await loadApp(page);
    await page.locator('.file-picker input[type="file"]').first().setInputFiles({
      name: 'a long document name.pdf',
      mimeType: 'application/pdf',
      buffer: buildPdf([PAGE]),
    });
    await expectPagePainted(page, 1);
  }

  test.describe(`in ${locale}`, () => {
    test.use({ locale });

    test('at 1280 px the toggle is in one row with Comments', async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 720 });
      await openMarked(page);
      expect(await expectOneRow(page)).toBeLessThanOrEqual(1280);
    });
  });

  test.describe(`on a phone, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 640 }, hasTouch: true });

    test('the toggle is in the tools sheet, and the notice and its button fit the status bar', async ({ page }) => {
      await openMarked(page);
      const status = page.locator('.workspace__status');
      const height = (await status.boundingBox())!.height;
      await page.getByRole('button', { name: words.panel, exact: true }).click();
      expect(await expectOneRow(page)).toBeLessThanOrEqual(360);
      await page.getByRole('button', { name: words.toggle, exact: true }).click();
      await expect.poll(async () => (await painted(page)).yellow).toBe(0);
      await page.keyboard.press('Escape');

      const show = status.getByRole('button', { name: words.show, exact: true });
      const said = status.getByText(words.hidden, { exact: true });
      for (const shown of [said, show]) {
        const box = (await shown.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(360);
      }
      expect((await status.boundingBox())!.height).toBe(height);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);

      // The finger's target is taller than the button: a tap well above it counts.
      const box = (await show.boundingBox())!;
      await page.touchscreen.tap(box.x + box.width / 2, box.y - 12);
      await expect(said).toHaveCount(0);
      await expect.poll(async () => (await painted(page)).yellow).toBeGreaterThan(0);
    });
  });
}
