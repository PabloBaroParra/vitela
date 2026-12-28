// The font, the size and the colour of a text box: chosen in the Draw toolbar
// for the next one, which the dialog shows as it will be, and changed in the
// selected one's toolbar, each one undo step, the box growing with its text.
// A size typed and not entered counts for the box placed, and for Save. Then
// the download: the font, the size and the colour in the file, its lines the
// ones on the screen, and nothing to change once it is the file's own.

import { expect, test, type Locator, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { annotationRects, occurrences, subtypeDictionaries } from './pdfObjects';
import { buildPdf, type PageSpec } from './pdf';
import { activeWorkspace, expectPagePainted, inkedPixelCount, loadApp, openBytes, pageSlot } from './support';

/** How far a side may be from where it was dragged: Firefox and WebKit round the pointer and the box otherwise than Chromium. */
const NEAR_PX = 1;
const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
/** CSS px per point at 100%. */
const SCALE = 96 / 72;
/** Every permission bit but "annotate" (bit 6). */
const ANNOTATE_PROHIBITED = -4 & ~(1 << 5);

const boxes = (page: Page) => pageSlot(page, 1).locator('.annotation-layer [data-kind="freeText"]');
const button = (page: Page, name: string) => activeWorkspace(page).getByRole('button', { name, exact: true });
const drawBar = (page: Page, name = 'Draw') => activeWorkspace(page).getByRole('toolbar', { name });
const boxBar = (page: Page, name = 'Annotation') => activeWorkspace(page).getByRole('toolbar', { name, exact: true });
const sizeOf = (bar: Locator, name = 'Text size, in points') => bar.getByRole('textbox', { name });
const fontOf = (bar: Locator, name = 'Font') => bar.getByRole('combobox', { name });
const announced = (page: Page) => activeWorkspace(page).locator('.viewer__pages > [aria-live="polite"]');

/** Clicks page 1 at (`x`, `y`) points as drawn, on a whole pixel. */
async function clickPage(page: Page, x: number, y: number) {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.click(Math.round(slot.x + x * SCALE), Math.round(slot.y + y * SCALE));
}

/** Answers the open dialog of a new text box, once it shows how `text` will be. */
async function typeText(page: Page, text: string) {
  const dialog = page.getByRole('dialog', { name: 'Add a text box' });
  await dialog.getByRole('textbox').fill(text);
  await expect(dialog.locator('.free-text-preview text').first()).toBeVisible();
  const lines = await dialog.locator('.free-text-preview text').allTextContents();
  await dialog.getByRole('button', { name: 'Add text box' }).click();
  await expect(dialog).toHaveCount(0);
  return lines;
}

/** Places a text box with a click at (`x`, `y`) in the look there is, and selects it. */
async function placeAndSelect(page: Page, x: number, y: number, text: string) {
  await button(page, 'Free text').click();
  await expect(pageSlot(page, 1).locator('.drawing-layer')).toBeVisible();
  await clickPage(page, x, y);
  await typeText(page, text);
  await expect(boxes(page)).toHaveCount(1);
  await button(page, 'Select').click();
  await expect(pageSlot(page, 1).locator('.drawing-layer')).toHaveCount(0);
  await page.locator('.annotation-target').click();
  await expect(boxBar(page)).toBeVisible();
}

const drawn = (page: Page) => boxes(page).locator('text').first();

test('a new text box is placed, shown and saved in the look chosen for it, which the next one keeps', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'text.pdf', buildPdf([LETTER]));
  await expect(fontOf(drawBar(page))).toHaveCount(0);
  await button(page, 'Free text').click();
  const bar = drawBar(page);
  await expect(bar.getByRole('button', { name: 'Black' })).toHaveAttribute('aria-pressed', 'true');
  await fontOf(bar).selectOption('Courier');
  await expect(fontOf(bar)).toHaveValue('courier');
  await bar.getByRole('button', { name: 'Red', exact: true }).click();
  await expect(bar.getByRole('button', { name: 'Red', exact: true })).toHaveAttribute('aria-pressed', 'true');
  // Typed and not entered: the press on the page takes it.
  await sizeOf(bar).fill('24');
  await clickPage(page, 100, 100);
  const preview = page.locator('.free-text-preview text').first();
  const text = 'A sentence long enough to break into two lines';
  const field = page.getByRole('dialog', { name: 'Add a text box' }).getByRole('textbox');
  await field.fill(text);
  await expect(preview).toHaveCSS('fill', 'rgb(220, 40, 40)');
  await expect(preview).toHaveCSS('font-family', /Courier/);
  await expect(preview).toHaveAttribute('font-size', '24');
  const lines = await typeText(page, text);
  expect(lines.length).toBeGreaterThan(1);
  await expect(boxes(page).locator('text')).toHaveText(lines);
  await expect(drawn(page)).toHaveCSS('fill', 'rgb(220, 40, 40)');
  await expect(drawn(page)).toHaveCSS('font-family', /Courier/);

  await button(page, 'Undo').click();
  await expect(boxes(page)).toHaveCount(0);
  await button(page, 'Redo').click();
  await expect(boxes(page)).toHaveCount(1);
  await expect(drawn(page)).toHaveAttribute('font-size', '24');

  // Ink keeps its own colour; the next text box begins as the last.
  await button(page, 'Ink').click();
  await expect(bar.getByRole('button', { name: 'Yellow' })).toHaveAttribute('aria-pressed', 'true');
  await expect(fontOf(bar)).toHaveCount(0);
  await button(page, 'Free text').click();
  await expect(sizeOf(bar)).toHaveValue('24');
  await expect(fontOf(bar)).toHaveValue('courier');

  const { bytes } = await saveAsDownload(page);
  const [dictionary] = subtypeDictionaries(bytes, 'FreeText');
  expect(dictionary).toMatch(/\/Cour 24 Tf/);
  // The box a click gives, twice as large as for 12 points.
  const [rect] = annotationRects(bytes, 'FreeText');
  expect(rect![2]! - rect![0]!).toBeCloseTo(400, 0);
  for (const line of lines) expect(occurrences(bytes, `(${line}) Tj`), line).toBeGreaterThan(0);

  // The file's own now: painted by the pages, and not to be selected, as on Linux.
  await openBytes(page, 'again.pdf', bytes);
  await expectPagePainted(page, 1);
  await expect.poll(async () => (await activePixels(page)).inked).toBeGreaterThan(100);
  await expect(activeWorkspace(page).locator('.annotation-target')).toHaveCount(0);
});

const activePixels = (page: Page) => inkedPixelCount(page, 1);

test('the selected text box changes its font, size and colour, one step each, and grows with its text', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'text.pdf', buildPdf([LETTER]));
  await placeAndSelect(page, 100, 100, 'Words that fill the box they were given to the end of its second line');
  const bar = boxBar(page);
  const height = async () => (await page.locator('.annotation-target').boundingBox())!.height;
  const before = await height();

  await fontOf(bar).selectOption('Times Roman');
  await expect(drawn(page)).toHaveCSS('font-family', /Times/);
  await expect(announced(page)).toHaveText('Text: Times Roman, 12 pt, #000000.');
  await bar.getByRole('button', { name: 'Blue', exact: true }).click();
  await expect(drawn(page)).toHaveCSS('fill', 'rgb(30, 100, 230)');
  await sizeOf(bar).fill('20,5');
  await sizeOf(bar).press('Enter');
  await expect(drawn(page)).toHaveAttribute('font-size', '20.5');
  await expect(sizeOf(bar)).toBeFocused();
  await expect(sizeOf(bar)).toHaveValue('20.5');
  await expect(announced(page)).toHaveText('Text: Times Roman, 20.5 pt, #1E64E6.');
  await expect.poll(height).toBeGreaterThan(before + 10);

  // One step each, the box back with its text.
  await button(page, 'Undo').click();
  await expect(drawn(page)).toHaveAttribute('font-size', '12');
  await expect(sizeOf(bar)).toHaveValue('12');
  await expect.poll(height).toBeCloseTo(before, 0);
  await button(page, 'Undo').click();
  await expect(drawn(page)).toHaveCSS('fill', 'rgb(0, 0, 0)');
  await button(page, 'Undo').click();
  await expect(drawn(page)).toHaveCSS('font-family', /Helvetica/);
  await expect(fontOf(bar)).toHaveValue('helvetica');
  await button(page, 'Redo').click();
  await expect(drawn(page)).toHaveCSS('font-family', /Times/);

  // Two quick presses both land.
  await bar.getByRole('button', { name: 'Larger text' }).dblclick();
  await expect(drawn(page)).toHaveAttribute('font-size', '14');
  await expect(sizeOf(bar)).toHaveValue('14');

  // What is no size, or has no room: the field is put back, and why is said.
  await sizeOf(bar).fill('3');
  await sizeOf(bar).press('Enter');
  await expect(page.getByRole('alert')).toContainText('from 4 to 400');
  await expect(sizeOf(bar)).toHaveValue('14');
  await sizeOf(bar).fill('400');
  await sizeOf(bar).press('Enter');
  await expect(page.getByRole('alert')).toContainText('wider than the box');
  await expect(sizeOf(bar)).toHaveValue('14');
  await sizeOf(bar).fill('150');
  await sizeOf(bar).press('Enter');
  await expect(page.getByRole('alert')).toContainText('no room on the page');
  await expect(sizeOf(bar)).toHaveValue('14');

  // Typed and not entered, it is part of the save.
  await sizeOf(bar).fill('16');
  const { bytes } = await saveAsDownload(page);
  expect(subtypeDictionaries(bytes, 'FreeText')[0]).toMatch(/\/TiRo 16 Tf/);
  await expect(drawn(page)).toHaveAttribute('font-size', '16');
});

const WORDY = 'Words that fill the box they were given to the end of its second line';

/** Drags with a mouse, or with a finger where the browser can be asked to (Chromium). */
async function dragWith(page: Page, finger: boolean, from: readonly [number, number], to: readonly [number, number]) {
  const [[x, y], [toX, toY]] = [from.map(Math.round), to.map(Math.round)] as [[number, number], [number, number]];
  const middle = [Math.round((x + toX) / 2), Math.round((y + toY) / 2)] as const;
  if (!finger) {
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(...middle);
    await page.mouse.move(toX, toY);
    return () => page.mouse.up();
  }
  const cdp = await page.context().newCDPSession(page);
  const send = (type: 'touchStart' | 'touchMove' | 'touchEnd', points: { x: number; y: number }[]) =>
    cdp.send('Input.dispatchTouchEvent', { type, touchPoints: points });
  await send('touchStart', [{ x, y }]);
  await send('touchMove', [{ x: middle[0], y: middle[1] }]);
  await send('touchMove', [{ x: toX, y: toY }]);
  return () => send('touchEnd', []);
}

for (const finger of [false, true]) {
  test.describe(finger ? 'by finger' : 'by mouse', () => {
    test.use({ hasTouch: finger });
    test.skip(({ browserName }) => finger && browserName !== 'chromium', 'only Chromium can be sent a touch drag');

    test('a size typed and not entered goes in with the drag of its box, or of a corner, which lands where it was shown', async ({ page }) => {
      await loadApp(page);
      await openBytes(page, 'text.pdf', buildPdf([LETTER]));
      await placeAndSelect(page, 100, 200, WORDY);
      const target = page.locator('.annotation-target');
      const place = async () => (await target.boundingBox())!;
      const start = await place();

      await sizeOf(boxBar(page)).fill('24');
      const middle = [start.x + start.width / 2, start.y + start.height / 2] as const;
      let release = await dragWith(page, finger, middle, [middle[0] + 60, middle[1] + 40]);
      await expect(drawn(page)).toHaveAttribute('font-size', '24');
      const shown = await place();
      expect(shown.height).toBeGreaterThan(start.height + 10);
      await release();
      await expect.poll(async () => Math.abs((await place()).x - (start.x + 60))).toBeLessThan(NEAR_PX);
      expect(Math.abs((await place()).y - (start.y + 40))).toBeLessThan(NEAR_PX);
      expect(Math.abs((await place()).height - shown.height)).toBeLessThan(NEAR_PX);

      // Two steps: the drag, then the size.
      await button(page, 'Undo').click();
      await expect.poll(async () => Math.abs((await place()).x - start.x)).toBeLessThan(NEAR_PX);
      await expect(drawn(page)).toHaveAttribute('font-size', '24');
      await button(page, 'Undo').click();
      await expect(drawn(page)).toHaveAttribute('font-size', '12');

      await sizeOf(boxBar(page)).fill('20');
      const corner = (await page.locator('.annotation-handle[data-corner="se"]').boundingBox())!;
      const grip = [corner.x + corner.width / 2, corner.y + corner.height / 2] as const;
      release = await dragWith(page, finger, grip, [grip[0] + 80, grip[1] + 40]);
      await expect(drawn(page)).toHaveAttribute('font-size', '20');
      // Retried: a finger's moves reach the page a frame later.
      await expect.poll(async () => Math.abs((await place()).width - (start.width + 80))).toBeLessThan(NEAR_PX);
      const pulled = await place();
      await release();
      await expect(page.locator('.annotation-toolbar__place')).toContainText(`${Math.round(pulled.width / SCALE)}`);
      await expect.poll(async () => Math.abs((await place()).height - pulled.height)).toBeLessThan(NEAR_PX);
      expect(Math.abs((await place()).width - pulled.width)).toBeLessThan(NEAR_PX);
      await expect(page.getByRole('alert')).toHaveCount(0);

      // One with no room is not taken: the drag lands all the same, and why is still said.
      const last = await place();
      await sizeOf(boxBar(page)).fill('400');
      const centre = [last.x + last.width / 2, last.y + last.height / 2] as const;
      release = await dragWith(page, finger, centre, [centre[0] + 40, centre[1] + 40]);
      await expect(page.getByRole('alert')).toContainText('wider than the box');
      await release();
      await expect.poll(async () => Math.abs((await place()).x - (last.x + 40))).toBeLessThan(NEAR_PX);
      await expect(page.getByRole('alert')).toContainText('wider than the box');
      await expect(drawn(page)).toHaveAttribute('font-size', '20');
    });
  });
}

test('Resize asked for with a size still typed has the box as the text left it, and cuts nothing', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'text.pdf', buildPdf([LETTER]));
  await placeAndSelect(page, 100, 100, WORDY);
  await sizeOf(boxBar(page)).fill('24');
  await boxBar(page).getByRole('button', { name: 'Resize…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Resize' });
  await expect(dialog).toBeVisible();
  await expect(drawn(page)).toHaveAttribute('font-size', '24');
  const height = Number(await dialog.getByLabel('Height (pt)').inputValue());
  expect(height).toBeGreaterThan(60);
  await dialog.getByLabel('Width (pt)').fill('300');
  await dialog.getByRole('button', { name: 'Resize' }).click();
  await expect(dialog).toHaveCount(0);
  await expect.poll(async () => Math.abs((await page.locator('.annotation-target').boundingBox())!.width - (300 * SCALE))).toBeLessThan(NEAR_PX);
  expect(Math.abs((await page.locator('.annotation-target').boundingBox())!.height - (height * SCALE))).toBeLessThan(NEAR_PX);
});

test('a new box the page cannot hold is refused with its text kept, and the preview says so first', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'a6.pdf', buildPdf([{ widthPt: 298, heightPt: 420 }]));
  await button(page, 'Free text').click();
  await expect(pageSlot(page, 1).locator('.drawing-layer')).toBeVisible();
  const dialog = page.getByRole('dialog', { name: 'Add a text box' });
  for (const [size, words] of [['400', 'wider than the box'], ['60', 'no room on the page']] as const) {
    await sizeOf(drawBar(page)).fill(size);
    await clickPage(page, 20, 20);
    await dialog.getByRole('textbox').fill(WORDY);
    await expect(dialog.locator('figcaption')).toContainText(words);
    await dialog.getByRole('button', { name: 'Add text box' }).click();
    await expect(dialog.getByRole('alert')).toContainText(words);
    await expect(dialog.getByRole('textbox')).toHaveValue(WORDY);
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    await expect(dialog).toHaveCount(0);
  }
  await expect(boxes(page)).toHaveCount(0);
  await expect(button(page, 'Undo')).toHaveAttribute('aria-disabled', 'true');
});

test('a PDF that does not allow annotations offers no look to choose', async ({ page }) => {
  await loadApp(page);
  const bytes = buildPdf([LETTER], { encrypt: { permissions: ANNOTATE_PROHIBITED, userPassword: 'reader' } });
  await page.getByLabel('Open PDF').setInputFiles({ name: 'no-annotate.pdf', mimeType: 'application/pdf', buffer: bytes });
  const dialog = page.getByRole('dialog', { name: 'Password required' });
  await dialog.getByLabel('Password').fill('reader');
  await dialog.getByLabel('Password').press('Enter');
  await expectPagePainted(page, 1);
  await expect(button(page, 'Free text')).toHaveAttribute('aria-disabled', 'true');
  await button(page, 'Free text').click({ force: true });
  await expect(button(page, 'Select')).toHaveAttribute('aria-pressed', 'true');
  await expect(fontOf(drawBar(page))).toHaveCount(0);
});

const WORDS = {
  'en-US': { panel: 'Tools panel', close: 'Close panel', freeText: 'Free text', select: 'Select', draw: 'Draw', bar: 'Annotation', font: 'Font', size: 'Text size, in points', larger: 'Larger text', add: 'Add text box', said: 'Text: Courier, 13 pt, #000000.' },
  'es-ES': { panel: 'Panel de herramientas', close: 'Cerrar el panel', freeText: 'Texto libre', select: 'Seleccionar', draw: 'Dibujar', bar: 'Anotación', font: 'Fuente', size: 'Tamaño del texto, en puntos', larger: 'Texto más grande', add: 'Añadir cuadro de texto', said: 'Texto: Courier, 13 pt, #000000.' },
} as const;

for (const locale of ['en-US', 'es-ES'] as const) {
  const words = WORDS[locale];
  const open = (page: Page) =>
    page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'phone.pdf', mimeType: 'application/pdf', buffer: buildPdf([LETTER]) });

  test.describe(`with a finger on a 360 px screen, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('the look of a text box is in reach, before it is placed and once selected', async ({ page }) => {
      await loadApp(page);
      await open(page);
      await expectPagePainted(page, 1);
      const workspace = activeWorkspace(page);
      const tap = async (target: Locator) => {
        await target.scrollIntoViewIfNeeded();
        await target.tap();
      };
      /** The font, −, the size and +: 44 px each way and, scrolled to, all on the screen. */
      const inReach = async (bar: Locator) => {
        const controls = await bar.locator('.text-box-look').locator('select, button, input').all();
        expect(controls).toHaveLength(4);
        for (const control of controls) {
          await control.scrollIntoViewIfNeeded();
          const box = (await control.boundingBox())!;
          expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(43.9);
          expect(box.x).toBeGreaterThanOrEqual(0);
          expect(box.x + box.width).toBeLessThanOrEqual(360);
        }
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
      };

      await workspace.getByRole('button', { name: words.panel, exact: true }).tap();
      const draw = drawBar(page, words.draw);
      await tap(draw.getByRole('button', { name: words.freeText, exact: true }));
      await expect(fontOf(draw, words.font)).toBeVisible();
      await inReach(draw);
      await fontOf(draw, words.font).selectOption('Courier');
      await expect(fontOf(draw, words.font)).toHaveValue('courier');
      await workspace.getByRole('button', { name: words.close, exact: true }).tap();
      await expect(draw).toBeHidden();
      const slot = (await pageSlot(page, 1).boundingBox())!;
      await page.touchscreen.tap(Math.round(slot.x + 30), Math.round(slot.y + slot.height / 3));
      const dialog = page.getByRole('dialog');
      await dialog.getByRole('textbox').fill('Total');
      await dialog.getByRole('button', { name: words.add }).tap();
      await expect(boxes(page)).toHaveCount(1);

      await workspace.getByRole('button', { name: words.panel, exact: true }).tap();
      await tap(draw.getByRole('button', { name: words.select, exact: true }));
      await expect(pageSlot(page, 1).locator('.drawing-layer')).toHaveCount(0);
      await workspace.getByRole('button', { name: words.close, exact: true }).tap();
      await expect(draw).toBeHidden();
      await page.locator('.annotation-target').tap();
      const bar = boxBar(page, words.bar);
      await expect(bar).toBeVisible();
      await inReach(bar);
      // One row, as for any other annotation.
      expect((await bar.boundingBox())!.height).toBeLessThanOrEqual(60);
      await tap(bar.getByRole('button', { name: words.larger }));
      await expect(drawn(page)).toHaveAttribute('font-size', '13');
      await expect(sizeOf(bar, words.size)).toHaveValue('13');
      await expect(announced(page)).toHaveText(words.said);
    });
  });

  for (const hasTouch of [true, false]) {
    test.describe(`${hasTouch ? 'with a finger' : 'with a mouse'}, in ${locale}, on wider screens`, () => {
      test.use({ locale, hasTouch });

      test('the toolbar of a text box keeps to its room', async ({ page }) => {
        await page.setViewportSize({ width: 1280, height: 720 });
        const kept = ['#fffff0', '#12ab34', '#c04080', '#7030a0', '#008080', '#ff8800'];
        await page.addInitScript((colours) => localStorage.setItem('vitela.recentColours.v1', colours), JSON.stringify(kept));
        await loadApp(page);
        await open(page);
        await expectPagePainted(page, 1);
        await button(page, words.freeText).click();
        await expect(pageSlot(page, 1).locator('.drawing-layer')).toBeVisible();
        await clickPage(page, 60, 100);
        const dialog = page.getByRole('dialog');
        await dialog.getByRole('textbox').fill('Total');
        await dialog.getByRole('button', { name: words.add }).click();
        await expect(boxes(page)).toHaveCount(1);
        await button(page, words.select).click();
        await expect(pageSlot(page, 1).locator('.drawing-layer')).toHaveCount(0);
        await page.locator('.annotation-target').click();
        const bar = boxBar(page, words.bar);
        await expect(bar).toBeVisible();
        for (const width of [1600, 1280, 1180, 1100, 1024, 900, 861, 768]) {
          await page.setViewportSize({ width, height: 768 });
          // Retried: the side columns take their places a moment after. The room kept is ANNOTATION_TOOLBAR_ROOM.
          await expect.poll(async () => (await bar.boundingBox())!.height, { message: `${width} px` }).toBeLessThanOrEqual(112);
        }
      });
    });
  }
}
