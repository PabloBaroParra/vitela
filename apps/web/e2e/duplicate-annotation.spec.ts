// Duplicating the selected annotation, with Ctrl+D and from its toolbar: the
// copy lands ten points right and down as drawn, is selected, is one undo
// step, and is in the saved file with everything the original had — also on
// a turned page whose box does not start at 0,0, where it stays on the page.
// On a 360 px screen a finger reaches the button without scrolling the
// toolbar, in both languages.

import { expect, test, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { annotationRects, subtypeDictionaries } from './pdfObjects';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { expectPagePainted, loadApp, markupButton, openBytes, pageSlot } from './support';

const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
/** CSS px per point at 100%. */
const SCALE = 96 / 72;

const marks = (page: Page, kind: string) => page.locator(`.annotation-layer [data-kind="${kind}"]`);
const targets = (page: Page) => page.locator('.annotation-target');
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const annotationBar = (page: Page) => page.getByRole('toolbar', { name: 'Annotation', exact: true });

/** Presses at the first point of page 1 (drawn points), moves to the second and lets go. */
async function drag(page: Page, from: readonly [number, number], to: readonly [number, number]) {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  const at = ([x, y]: readonly [number, number]) => [slot.x + x * SCALE, slot.y + y * SCALE] as const;
  await page.mouse.move(...at(from));
  await page.mouse.down();
  await page.mouse.move(...at(to), { steps: 6 });
  await page.mouse.up();
}

/** Draws a shape, goes back to `select` and selects it. */
async function selectedShape(page: Page, from: readonly [number, number], to: readonly [number, number], names = ['Shape', 'Select']) {
  await button(page, names[0]!).click();
  await drag(page, from, to);
  await expect(marks(page, 'shape')).toHaveCount(1);
  await button(page, names[1]!).click();
  await targets(page).click();
  await expect(targets(page)).toHaveAttribute('aria-pressed', 'true');
}

function expectRect(rect: readonly number[] | undefined, expected: readonly number[], tolerance = 1.5) {
  expect(rect).toHaveLength(4);
  rect!.forEach((value, index) => expect(Math.abs(value - expected[index]!)).toBeLessThan(tolerance));
}

test('Ctrl+D copies a shape with its line, again from the copy, and one undo takes one copy away', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'shape.pdf', buildPdf([LETTER]));
  await selectedShape(page, [100, 150], [200, 210]);
  await annotationBar(page).getByLabel('Line style').selectOption('dashed');
  await expect(marks(page, 'shape')).toHaveAttribute('stroke-dasharray', /\d/);

  // Asked from a dropdown of the toolbar, the focus stays on it.
  const dash = annotationBar(page).getByLabel('Line style');
  await dash.focus();
  await page.keyboard.press('ControlOrMeta+D');
  await expect(targets(page).last()).toHaveAttribute('aria-pressed', 'true');
  await expect(targets(page)).toHaveCount(2);
  await expect(dash).toBeFocused();
  await page.keyboard.press('ControlOrMeta+Z');
  await expect(marks(page, 'shape')).toHaveCount(1);
  await targets(page).click();

  await targets(page).focus();
  await page.keyboard.press('ControlOrMeta+D');
  await expect(marks(page, 'shape')).toHaveCount(2);
  await expect(targets(page).last()).toHaveAttribute('aria-pressed', 'true');
  await expect(targets(page).last()).toBeFocused();
  await expect(annotationBar(page).locator('[aria-live]')).toContainText('Annotation duplicated.');
  await page.keyboard.press('ControlOrMeta+D');
  await expect(marks(page, 'shape')).toHaveCount(3);
  await expect(targets(page).last()).toBeFocused();

  await page.keyboard.press('ControlOrMeta+Z');
  await expect(marks(page, 'shape')).toHaveCount(2);

  const { bytes } = await saveAsDownload(page);
  const rects = annotationRects(bytes, 'Square').sort((a, b) => a[0]! - b[0]!);
  expect(rects).toHaveLength(2);
  expectRect(rects[0], [100, 792 - 210, 200, 792 - 150]);
  expectRect(rects[1], rects[0]!.map((edge, index) => edge + (index % 2 === 0 ? 10 : -10)), 0.01);
  for (const square of subtypeDictionaries(bytes, 'Square')) expect(square).toMatch(/\/D\s*\[/);
});

test('the toolbar’s Duplicate copies a highlight over the file’s text, and one undo takes it back', async ({ page }) => {
  await loadApp(page);
  const spec: PageSpec = { ...LETTER, lines: ['some words to mark'] };
  await openBytes(page, 'text.pdf', buildPdf([spec]));
  const y = spec.heightPt - lineBaseline(spec, 0) - 6;
  await drag(page, [74, y], [180, y]);
  await expect(pageSlot(page, 1).locator('.text-selection')).toHaveCount(1);
  await markupButton(page, 'Highlight').click();
  await expect(marks(page, 'highlight')).toHaveCount(1);
  await targets(page).click();

  const duplicate = annotationBar(page).getByRole('button', { name: 'Duplicate', exact: true });
  await duplicate.click();
  await expect(marks(page, 'highlight')).toHaveCount(2);
  await expect(targets(page).last()).toHaveAttribute('aria-pressed', 'true');
  await expect(duplicate).toBeFocused();

  await button(page, 'Undo').click();
  await expect(marks(page, 'highlight')).toHaveCount(1);
  await button(page, 'Redo').click();
  await expect(marks(page, 'highlight')).toHaveCount(2);
  const { bytes } = await saveAsDownload(page);
  expect(annotationRects(bytes, 'Highlight')).toHaveLength(2);
});

test('on a turned page whose box starts at 9,9 the copy goes right and down as drawn, and stays on the page', async ({ page }) => {
  await loadApp(page);
  const source = buildPdf([{ ...LETTER, rotate: 90 }]).toString('latin1');
  const moved = source.replace(/\/MediaBox\s*\[0 0 /, (box) => box.replace('0 0 ', '9 9 '));
  expect(moved).not.toBe(source);
  // 783 × 603 as drawn; the shape ends 5 pt from its right edge.
  await openBytes(page, 'turned.pdf', Buffer.from(moved, 'latin1'));
  await selectedShape(page, [670, 100], [778, 150]);

  await targets(page).focus();
  await page.keyboard.press('ControlOrMeta+D');
  await expect(marks(page, 'shape')).toHaveCount(2);

  const { bytes } = await saveAsDownload(page);
  const rects = annotationRects(bytes, 'Square').sort((a, b) => a[0]! - b[0]!);
  // Drawn (x, y) is PDF (9 + y, 9 + x) on this page.
  expectRect(rects[0], [109, 679, 159, 787]);
  expectRect(rects[1], [119, 684, 169, 792]);
  expect(rects[1]![3]).toBeLessThanOrEqual(792.001);
});

for (const { locale, names, duplicate, bar } of [
  { locale: 'en-US', names: ['Shape', 'Select'], duplicate: 'Duplicate', bar: 'Annotation' },
  { locale: 'es-ES', names: ['Forma', 'Seleccionar'], duplicate: 'Duplicar', bar: 'Anotación' },
]) {
  test.describe(`with a finger, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 1280, height: 720 }, hasTouch: true });

    test('Duplicate is in reach on a 360 px screen, and the toolbar keeps to two rows on a wide one', async ({ page }) => {
      await loadApp(page);
      await page.locator('.file-picker input[type="file"]').first().setInputFiles({
        name: 'phone.pdf',
        mimeType: 'application/pdf',
        buffer: buildPdf([LETTER]),
      });
      await expectPagePainted(page, 1);
      await selectedShape(page, [60, 60], [140, 120], names);
      const toolbar = page.getByRole('toolbar', { name: bar, exact: true });
      // The room kept for it under the last page: two rows (ANNOTATION_TOOLBAR_ROOM).
      expect((await toolbar.boundingBox())!.height).toBeLessThanOrEqual(112);

      await page.setViewportSize({ width: 360, height: 740 });
      const control = toolbar.getByRole('button', { name: duplicate, exact: true });
      // Retried: the side columns fold away a moment after the window narrows.
      await expect(async () => {
        const outer = (await toolbar.boundingBox())!;
        const box = (await control.boundingBox())!;
        expect(outer.x).toBeGreaterThanOrEqual(0);
        expect(outer.x + outer.width).toBeLessThanOrEqual(360);
        expect(box.x).toBeGreaterThanOrEqual(outer.x);
        expect(box.x + box.width).toBeLessThanOrEqual(outer.x + outer.width);
      }).toPass({ timeout: 5_000 });
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);

      const box = (await control.boundingBox())!;
      await page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
      await expect(marks(page, 'shape')).toHaveCount(2);
    });
  });
}
