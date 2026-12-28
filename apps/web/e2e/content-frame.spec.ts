// Typing where what is selected in "Edit content" is and how large, and
// centring it on the page: an image with a colour in each corner, a shape and
// a line of text, a step each, the pixels and the outline read after it, on an
// upright page and on a turned one, and in the saved file opened again. On a
// 360 px screen a finger does it, in both languages.

import { expect, test, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { closeOtherTabs, goToMode, loadApp, openBytes, pageSlot, toolButton } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
type Point = readonly [number, number];
/** Left, top, width and height as drawn, in points. */
type Box = readonly [number, number, number, number];
/** An image 200 by 100, red and blue over green and yellow, and a blue bar 120 by 40. */
const PAGE: PageSpec = { widthPt: 612, heightPt: 792, lines: ['Beside them'], quartered: [[300, 500, 200, 100]], paths: [{ box: [420, 400, 120, 40] }] };
const PICTURE: Box = [300, 192, 200, 100];
const BAR: Box = [420, 352, 120, 40];
const LINE: Point = [82, 792 - lineBaseline(PAGE, 0) - 6];
const COLOURS = 'red blue green yellow';
const FIELDS = ['X position', 'Y position', 'Width', 'Height'] as const;
type Field = (typeof FIELDS)[number];

const mode = (page: Page) => page.getByRole('group', { name: 'Edit content' });
const status = (page: Page) => mode(page).getByRole('status');
const layer = (page: Page) => pageSlot(page, 1).locator('.content-layer');
const selected = (page: Page) => layer(page).locator('.content-outline[data-state="selected"]');
const card = (page: Page) => page.getByRole('group', { name: 'Position and size', exact: true });
const field = (page: Page, name: Field) => card(page).getByRole('textbox', { name });
const center = (page: Page, way: 'horizontally' | 'vertically') => card(page).getByRole('button', { name: `Center ${way} on the page` });
const undo = (page: Page) => page.getByRole('toolbar', { name: 'History', exact: true }).getByRole('button', { name: 'Undo', exact: true });
const middleOf = ([left, top, width, height]: Box): Point => [left + width / 2, top + height / 2];

/** The colours just inside the corners of `box`: over left, over right, under left, under right. */
async function corners(page: Page, [left, top, width, height]: Box, across: number): Promise<string> {
  const inset = 6;
  const [right, foot] = [left + width - inset, top + height - inset];
  const points: Point[] = [[left + inset, top + inset], [right, top + inset], [left + inset, foot], [right, foot]];
  const names = await pageSlot(page, 1)
    .locator('canvas.page-canvas')
    .evaluate(
      (node, { points, across }) => {
        const canvas = node as HTMLCanvasElement;
        const scale = canvas.width / across;
        return points.map(([x, y]) => {
          const [r, g, b] = canvas.getContext('2d')!.getImageData(Math.round(x * scale), Math.round(y * scale), 1, 1).data;
          const bits = [r!, g!, b!].map((value) => (value > 200 ? '1' : value < 60 ? '0' : '?')).join('');
          return ({ '100': 'red', '001': 'blue', '010': 'green', '110': 'yellow', '111': 'white' } as Record<string, string>)[bits] ?? `${r},${g},${b}`;
        });
      },
      { points, across },
    );
  return names.join(' ');
}

/** Waits until `box` has these colours in its corners: only then is the step over for certain. */
const drawn = (page: Page, box: Box, colours = COLOURS, across = PAGE.widthPt) =>
  expect.poll(() => corners(page, box, across), { timeout: 30_000 }).toBe(colours);

/** Waits until the outline of what is selected, one item, is `box`, and the fields can be used again. */
async function outlined(page: Page, box: Box): Promise<void> {
  const off = async () => {
    const [slot, outline] = [await pageSlot(page, 1).boundingBox(), (await selected(page).count()) === 1 && (await selected(page).boundingBox())];
    if (!slot || !outline) return Infinity;
    const now = [outline.x - slot.x, outline.y - slot.y, outline.width, outline.height];
    return Math.max(...now.map((value, index) => Math.abs(value / SCALE - box[index]!)));
  };
  await expect.poll(off, { timeout: 30_000 }).toBeLessThan(1.5);
  await ready(page);
}

const ready = (page: Page) => expect(field(page, 'X position')).toBeEditable({ timeout: 30_000 });

/** Waits until the fields say these, within what reading a box again drifts. */
async function reads(page: Page, box: Box): Promise<void> {
  const off = async () => {
    const values = await Promise.all(FIELDS.map((name) => field(page, name).inputValue()));
    return Math.max(...values.map((value, index) => Math.abs(Number(value) - box[index]!)));
  };
  await expect.poll(off, { timeout: 30_000 }).toBeLessThan(0.15);
}

async function enter(page: Page, name: Field, text: string): Promise<void> {
  await expect(field(page, name)).toBeEditable({ timeout: 30_000 });
  await field(page, name).fill(text);
  await field(page, name).press('Enter');
}

async function enterMode(page: Page): Promise<void> {
  await goToMode(page, 'Edit');
  await expect(toolButton(page, 'Edit content')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
}

/** Clicks the drawn point until the status says `said`. */
async function select(page: Page, [x, y]: Point, said: string): Promise<void> {
  await expect(async () => {
    const slot = (await pageSlot(page, 1).boundingBox())!;
    await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
    await expect(status(page)).toHaveText(said, { timeout: 2_000 });
  }).toPass({ timeout: 30_000 });
  await ready(page);
}
const selectPicture = (page: Page, box = PICTURE) => select(page, middleOf(box), 'Image selected on page 1.');

async function openPage(page: Page, spec: PageSpec = PAGE): Promise<void> {
  await loadApp(page);
  await openBytes(page, 'frame.pdf', buildPdf([spec]));
  await enterMode(page);
}

async function reopenSaved(page: Page): Promise<void> {
  const { bytes } = await saveAsDownload(page);
  await openBytes(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
  await enterMode(page);
}

/** Undoes until nothing is left to undo, seeing each of `boxes` drawn on the way. */
async function undoTo(page: Page, boxes: readonly Box[]): Promise<void> {
  for (const box of boxes) {
    await undo(page).click();
    await drawn(page, box);
  }
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
}

test('each field moves or resizes an image, a step each, and the saved file has it', async ({ page }) => {
  await openPage(page);
  await drawn(page, PICTURE);
  await selectPicture(page);
  await reads(page, PICTURE);
  await expect(field(page, 'X position')).toHaveAccessibleName('X position from the left edge of the page, in points');

  const steps: readonly (readonly [Field, string, Box])[] = [
    ['X position', '40.5', [40.5, 192, 200, 100]],
    ['Y position', '400,5', [40.5, 400.5, 200, 100]],
    ['Width', '300', [40.5, 400.5, 300, 150]],
  ];
  for (const [name, text, box] of steps) {
    await enter(page, name, text);
    await drawn(page, box);
    await outlined(page, box);
    await reads(page, box);
    await expect(field(page, name)).toBeFocused();
  }
  await expect(status(page)).toHaveText('Size changed.', { timeout: 30_000 });
  await card(page).getByRole('checkbox', { name: 'Keep proportions' }).uncheck();
  // Leaving the field takes it too.
  await field(page, 'Height').fill('60');
  await field(page, 'Height').press('Tab');
  const last: Box = [40.5, 400.5, 300, 60];
  await drawn(page, last);
  await outlined(page, last);

  await undoTo(page, [[40.5, 400.5, 300, 150], [40.5, 400.5, 200, 100], [40.5, 192, 200, 100], PICTURE]);
  await selectPicture(page);
  await enter(page, 'X position', '20');
  await drawn(page, [20, 192, 200, 100]);
  await outlined(page, [20, 192, 200, 100]);
  // Still typed when Save is pressed, it is saved.
  await field(page, 'Y position').fill('300');
  await reopenSaved(page);
  await drawn(page, [20, 300, 200, 100]);
  await selectPicture(page, [20, 300, 200, 100]);
  await reads(page, [20, 300, 200, 100]);
});

test('an image and a shape are centred, alone and together', async ({ page }) => {
  await openPage(page);
  await selectPicture(page);
  await center(page, 'horizontally').click();
  await drawn(page, [206, 192, 200, 100]);
  await outlined(page, [206, 192, 200, 100]);
  await expect(center(page, 'horizontally')).toBeFocused();
  await expect(status(page)).toHaveText('Centered horizontally on the page.', { timeout: 30_000 });
  await center(page, 'horizontally').click();
  await expect(status(page)).toHaveText('It is already centered that way.');
  await center(page, 'vertically').click();
  await drawn(page, [206, 346, 200, 100]);
  await outlined(page, [206, 346, 200, 100]);
  await undoTo(page, [[206, 192, 200, 100], PICTURE]);

  await select(page, middleOf(BAR), 'Shape selected on page 1.');
  await expect(card(page).getByRole('checkbox')).not.toBeChecked();
  const slot = (await pageSlot(page, 1).boundingBox())!;
  const [x, y] = middleOf(PICTURE);
  await page.keyboard.down('Shift');
  await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
  await page.keyboard.up('Shift');
  await expect(selected(page)).toHaveCount(2, { timeout: 30_000 });
  // Together they are 240 by 200.
  await reads(page, [300, 192, 240, 200]);
  await expect(field(page, 'Width')).not.toBeEditable();
  await center(page, 'horizontally').click();
  await drawn(page, [186, 192, 200, 100]);
  await drawn(page, [306, 352, 120, 40], 'blue blue blue blue');
  await reads(page, [186, 192, 240, 200]);
  await ready(page);
  await enter(page, 'Y position', '100');
  await drawn(page, [186, 100, 200, 100]);
  await drawn(page, [306, 260, 120, 40], 'blue blue blue blue');
  await expect(selected(page)).toHaveCount(2, { timeout: 30_000 });
  await ready(page);
  // Moves in a row of the same several items are one step of the core's, as when they are dragged.
  await undoTo(page, [PICTURE]);
});

test('a line of text is moved and centred, not resized', async ({ page }) => {
  await openPage(page);
  await select(page, LINE, 'Text “Beside them” selected on page 1.');
  const was = (await selected(page).boundingBox())!;
  await expect(field(page, 'Width')).not.toBeEditable();
  await expect(card(page).getByRole('checkbox')).toHaveCount(0);
  const [top, width, height] = [Number(await field(page, 'Y position').inputValue()), was.width / SCALE, was.height / SCALE];
  await enter(page, 'X position', '300');
  await outlined(page, [300, top, width, height]);
  await center(page, 'horizontally').click();
  await outlined(page, [306 - width / 2, top, width, height]);
  await enter(page, 'Y position', '320');
  await outlined(page, [306 - width / 2, 320, width, height]);
  await reopenSaved(page);
  await select(page, [306, 320 + height / 2], 'Text “Beside them” selected on page 1.');
  await outlined(page, [306 - width / 2, 320, width, height]);
});

test('what cannot be is said, and the field put back', async ({ page }) => {
  await openPage(page);
  await selectPicture(page);
  for (const [name, text, said] of [
    ['X position', 'ten', 'Type a number of points. The field was put back.'],
    ['X position', '613', 'That value would leave the selection off the page. The field was put back.'],
    ['Y position', '-101', 'That value would leave the selection off the page. The field was put back.'],
    ['Width', '0', 'The width and the height must be between 4 and 14400 points. The field was put back.'],
  ] as const) {
    await enter(page, name, text);
    await expect(page.getByText(said)).toBeVisible();
    await reads(page, PICTURE);
  }
  await field(page, 'X position').fill('10');
  await field(page, 'X position').press('Escape');
  await reads(page, PICTURE);
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  await drawn(page, PICTURE);
});

test('on a turned page, and of an image turned or leaning, it is as seen', async ({ page }) => {
  const across = PAGE.heightPt;
  await openPage(page, { ...PAGE, rotate: 90 });
  // The page's left is on top: 300, 500 from the lower left corner is 500 across, 300 down.
  const turned: Box = [500, 300, 100, 200];
  const colours = 'green red yellow blue';
  await drawn(page, turned, colours, across);
  await selectPicture(page, turned);
  await reads(page, turned);
  await enter(page, 'X position', '30');
  await drawn(page, [30, 300, 100, 200], colours, across);
  await outlined(page, [30, 300, 100, 200]);
  await enter(page, 'Height', '100');
  await drawn(page, [30, 300, 50, 100], colours, across);
  await outlined(page, [30, 300, 50, 100]);
  await center(page, 'horizontally').click();
  await drawn(page, [371, 300, 50, 100], colours, across);
  await outlined(page, [371, 300, 50, 100]);
  await center(page, 'vertically').click();
  await drawn(page, [371, 256, 50, 100], colours, across);
  await outlined(page, [371, 256, 50, 100]);

  const turn = page.getByRole('group', { name: 'Mirror and rotate', exact: true });
  await turn.getByRole('button', { name: 'Rotate 90° left' }).click();
  await drawn(page, [346, 281, 100, 50], COLOURS, across);
  await outlined(page, [346, 281, 100, 50]);
  await enter(page, 'Width', '200');
  await drawn(page, [346, 281, 200, 100], COLOURS, across);
  await outlined(page, [346, 281, 200, 100]);
  // At 30° its box is 223.2 by 186.6, and it can only grow in proportion.
  await expect(turn.getByRole('textbox')).toBeEditable({ timeout: 30_000 });
  await turn.getByRole('textbox').fill('30');
  await turn.getByRole('textbox').press('Enter');
  const [wide, tall] = [200 * Math.cos(Math.PI / 6) + 50, 100 + 100 * Math.cos(Math.PI / 6)];
  await outlined(page, [446 - wide / 2, 331 - tall / 2, wide, tall]);
  await expect(card(page).getByRole('checkbox')).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
  await enter(page, 'Width', String(wide / 2));
  await outlined(page, [446 - wide / 2, 331 - tall / 2, wide / 2, tall / 2]);
  await expect(turn.getByRole('textbox')).toHaveValue('30');
});

test('a button over the image, or in the panel, pressed with a value still typed takes it first and then does its own', async ({ page }) => {
  const over = page.getByRole('toolbar', { name: 'Image', exact: true });
  const moved: Box = [40, 192, 200, 100];
  await openPage(page);
  /** The image, back where it was, with a place typed and its field still open. */
  const typed = async () => {
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
    await drawn(page, PICTURE);
    await selectPicture(page);
    await expect(over.getByRole('button', { name: 'Crop' })).not.toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
    await field(page, 'X position').fill('40');
  };
  await typed();
  await over.getByRole('button', { name: 'Delete image' }).click();
  await drawn(page, moved, 'white white white white');
  await drawn(page, PICTURE, 'white white white white');
  await undoTo(page, [moved, PICTURE]);

  for (const button of [over.getByRole('button', { name: 'Duplicate' }), mode(page).getByRole('button', { name: 'Duplicate' })]) {
    await typed();
    await button.click();
    await drawn(page, [50, 202, 200, 100]);
    await undoTo(page, [moved, PICTURE]);
  }
  await typed();
  await mode(page).getByRole('button', { name: 'Cut', exact: true }).click();
  await drawn(page, moved, 'white white white white');
  await undoTo(page, [moved, PICTURE]);

  await typed();
  const [chooser] = await Promise.all([page.waitForEvent('filechooser', { timeout: 10_000 }), over.getByRole('button', { name: 'Replace image' }).click()]);
  expect(chooser.isMultiple()).toBe(false);
  await drawn(page, moved);
  await undoTo(page, [PICTURE]);

  await typed();
  await over.getByRole('button', { name: 'Crop' }).click();
  await expect(page.getByRole('button', { name: 'Apply crop' }).first()).toBeVisible({ timeout: 10_000 });
  await drawn(page, moved);
  await expect(page.getByRole('button', { name: 'Apply crop' }).first()).toBeVisible();
  await page.keyboard.press('Escape');
  await undoTo(page, [PICTURE]);

  await typed();
  const corner = (await layer(page).getByRole('button', { name: /the right side/ }).boundingBox())!;
  await page.mouse.move(corner.x + corner.width / 2, corner.y + corner.height / 2);
  await page.mouse.down();
  await page.mouse.move(corner.x + corner.width / 2 - 50 * SCALE, corner.y + corner.height / 2, { steps: 5 });
  await page.mouse.up();
  await outlined(page, [300, 192, 150, 100]);
  await drawn(page, [300, 192, 150, 100]);
  await undoTo(page, [moved, PICTURE]);
});

test('a size typed for text goes in before its colour, and before it is deleted', async ({ page }) => {
  await openPage(page);
  const size = page.getByRole('textbox', { name: 'Size of the selected text, in points' });
  await select(page, LINE, 'Text “Beside them” selected on page 1.');
  const wide = (await selected(page).boundingBox())!.width;
  await field(page, 'X position').fill('100');
  await page.locator('.text-look').getByRole('button', { name: 'Red', exact: true }).click();
  await expect(page.locator('.text-look__value')).toHaveText('#DC2828', { timeout: 10_000 });
  await expect(field(page, 'X position')).toHaveValue('100');
  await expect(size).toBeEditable({ timeout: 30_000 });
  await size.fill('36');
  await page.getByRole('toolbar', { name: 'Text run' }).getByRole('button', { name: 'Delete' }).click();
  await expect(selected(page)).toHaveCount(0, { timeout: 30_000 });
  await undo(page).click();
  await select(page, [120, LINE[1]], 'Text “Beside them” selected on page 1.');
  await expect(size).toHaveValue('36', { timeout: 30_000 });
  expect((await selected(page).boundingBox())!.width).toBeGreaterThan(wide * 1.5);
});

test('with a whole paragraph ticked, what is pressed with a place still typed is of all of it, or of nothing once its line has left', async ({ page }) => {
  const spec: PageSpec = { widthPt: 612, heightPt: 792, lines: ['A first line of it all', 'and then a second line of it', 'the end'] };
  const lineOf = (row: number): Point => [110, 792 - lineBaseline(spec, row) - 4];
  const look = page.locator('.text-look');
  const whole = page.getByRole('checkbox', { name: 'Whole paragraph' });
  const size = page.getByRole('textbox', { name: 'Size of the selected text, in points' });
  const pick = async () => {
    await select(page, lineOf(0), 'Text “A first line of it all” selected on page 1.');
    await whole.check();
    await expect(look.getByRole('button', { name: 'Red', exact: true })).not.toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
  };
  await openPage(page, spec);
  await pick();
  const left = Number(await field(page, 'X position').inputValue());
  await field(page, 'X position').fill(String(left + 2));
  await look.getByRole('button', { name: 'Red', exact: true }).click();
  await expect(look.locator('.text-look__value')).toHaveText('#DC2828', { timeout: 30_000 });
  await expect(whole).toBeChecked();
  await expect(field(page, 'X position')).toHaveValue(String(left + 2));
  await select(page, lineOf(1), 'Text “and then a second line of it” selected on page 1.');
  await expect(look.locator('.text-look__value')).toHaveText('#DC2828', { timeout: 30_000 });

  await pick();
  await field(page, 'X position').fill('400');
  await look.getByRole('button', { name: 'Blue', exact: true }).click();
  await expect(status(page)).toHaveText('The line is no longer part of that paragraph, so only its position changed.', { timeout: 30_000 });
  await expect(field(page, 'X position')).toHaveValue('400');
  await expect(look.locator('.text-look__value')).toHaveText('#DC2828');

  // Alone now, a step of its size pressed twice is two.
  const points = Number(await size.inputValue());
  await field(page, 'X position').fill('380');
  await look.getByRole('button', { name: 'Larger text' }).dblclick();
  await expect(size).toHaveValue(String(points + 2), { timeout: 30_000 });
});

for (const { locale, modes, edit, name, way, typed, invalid } of [
  { locale: 'en-US', modes: 'Modes', edit: 'Edit', name: 'Position and size', way: 'Center vertically on the page', typed: '50.5', invalid: 'Type a number of points. The field was put back.' },
  { locale: 'es-ES', modes: 'Modos', edit: 'Editar', name: 'Posición y tamaño', way: 'Centrar verticalmente en la página', typed: '50,5', invalid: 'Escribe un número de puntos. Se ha restaurado el campo.' },
]) {
  test.describe(`with a finger, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('the controls fit a 360 px screen and work', async ({ page }) => {
      await loadApp(page);
      await page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'phone.pdf', mimeType: 'application/pdf', buffer: buildPdf([PAGE]) });
      await expect(pageSlot(page, 1)).toBeVisible({ timeout: 30_000 });
      await page.getByRole('navigation', { name: modes }).getByRole('link', { name: edit, exact: true }).click();
      await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
      const slot = (await pageSlot(page, 1).boundingBox())!;
      const scale = slot.width / PAGE.widthPt;
      const [x, y] = middleOf(PICTURE);
      await page.touchscreen.tap(slot.x + x * scale, slot.y + y * scale);
      await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
      await page.locator('.viewer-toolbar__toggle[aria-controls]').last().tap();

      const controls = page.getByRole('group', { name, exact: true });
      const fields = controls.getByRole('textbox');
      await expect(fields).toHaveCount(4, { timeout: 30_000 });
      const targets = [...(await fields.all()), ...(await controls.getByRole('button').all()), controls.locator('label:has(input)')];
      expect(targets).toHaveLength(7);
      for (const target of targets) {
        await target.scrollIntoViewIfNeeded();
        const box = (await target.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(360);
        expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(43.9);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);

      await expect(fields.first()).toBeEditable({ timeout: 30_000 });
      await fields.first().tap();
      await fields.first().fill(typed);
      await fields.first().press('Enter');
      await drawn(page, [50.5, 192, 200, 100]);
      await expect(fields.first()).toHaveValue(typed);
      await expect(fields.first()).toBeEditable({ timeout: 30_000 });
      await controls.getByRole('button', { name: way, exact: true }).tap();
      await drawn(page, [50.5, 346, 200, 100]);
      await expect(fields.first()).toBeEditable({ timeout: 30_000 });
      await fields.first().fill('x');
      await fields.first().press('Enter');
      await expect(page.getByText(invalid)).toBeVisible();
    });
  });
}
