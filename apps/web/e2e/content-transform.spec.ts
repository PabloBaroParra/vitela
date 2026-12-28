// Mirroring and turning what is on the page from the tools panel in "Edit
// content": an image with a colour in each corner and a shape, a step each,
// still selected, on an upright page and on a turned one, where left, right
// and clockwise are as the page is drawn; the saved file has it, read back by
// opening it again. An image that leans keeps its proportions. On a 360 px
// screen a finger reaches the controls, in both languages.

import { expect, test, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { closeOtherTabs, goToMode, loadApp, openBytes, pageSlot, toolButton } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
type Point = readonly [number, number];
/** An image 200 by 100 whose middle is at 400, 242 as drawn, red and blue over green and yellow, and a blue bar 120 by 40. */
const PAGE: PageSpec = { widthPt: 612, heightPt: 792, lines: ['Beside them'], quartered: [[300, 500, 200, 100]], paths: [{ box: [100, 500, 120, 40] }] };
const MIDDLE: Point = [400, 792 - 550];
const BAR: Point = [160, 792 - 520];
const LINE: Point = [82, 792 - lineBaseline(PAGE, 0) - 6];
const IMAGE = 'Image selected on page 1.';
const SHAPE = 'Shape selected on page 1.';

const mode = (page: Page) => page.getByRole('group', { name: 'Edit content' });
const status = (page: Page) => mode(page).getByRole('status');
const layer = (page: Page) => pageSlot(page, 1).locator('.content-layer');
const selected = (page: Page) => layer(page).locator('.content-outline[data-state="selected"]');
const card = (page: Page) => page.getByRole('group', { name: 'Mirror and rotate', exact: true });
const button = (page: Page, name: string) => card(page).getByRole('button', { name, exact: true });
const angle = (page: Page) => card(page).getByRole('textbox');
const undo = (page: Page) => page.getByRole('toolbar', { name: 'History', exact: true }).getByRole('button', { name: 'Undo', exact: true });

/** What is painted at each of `points`, in points of the page as drawn, `width` across. */
async function colours(page: Page, points: readonly Point[], width: number): Promise<string> {
  const names = await pageSlot(page, 1)
    .locator('canvas.page-canvas')
    .evaluate(
      (node, { points, width }) => {
        const canvas = node as HTMLCanvasElement;
        const scale = canvas.width / width;
        return points.map(([x, y]) => {
          const [r, g, b] = canvas.getContext('2d')!.getImageData(Math.round(x * scale), Math.round(y * scale), 1, 1).data;
          const bits = [r!, g!, b!].map((value) => (value > 200 ? '1' : value < 60 ? '0' : '?')).join('');
          return ({ '100': 'red', '001': 'blue', '010': 'green', '110': 'yellow', '111': 'white' } as Record<string, string>)[bits] ?? `${r},${g},${b}`;
        });
      },
      { points, width },
    );
  return names.join(' ');
}

/** The four corners of a box about `middle`, just inside it: over left, over right, under left, under right. */
const cornersOf = ([x, y]: Point, across: number, down: number): Point[] => {
  const [dx, dy] = [across / 2 - 8, down / 2 - 8];
  return [[x - dx, y - dy], [x + dx, y - dy], [x - dx, y + dy], [x + dx, y + dy]];
};
const WIDE = cornersOf(MIDDLE, 200, 100);
const TALL = cornersOf(MIDDLE, 100, 200);

/** Waits until `points` are painted as `drawn`: only then is the step over for certain. */
const seen = (page: Page, points: readonly Point[], drawn: string, width = PAGE.widthPt) =>
  expect.poll(() => colours(page, points, width), { timeout: 30_000 }).toBe(drawn);

/** Waits until the selected outline is `across` by `down` points. */
async function outlined(page: Page, across: number, down: number): Promise<void> {
  await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
  const size = async () => {
    const box = await selected(page).boundingBox();
    return box && Math.max(Math.abs(box.width / SCALE - across), Math.abs(box.height / SCALE - down)) < 3;
  };
  await expect.poll(size, { timeout: 30_000 }).toBe(true);
}

/** Waits until what is selected can be turned: what the page says of it is known. */
const ready = (page: Page) => expect(angle(page)).toBeEditable({ timeout: 30_000 });

async function enterMode(page: Page): Promise<void> {
  await goToMode(page, 'Edit');
  await expect(toolButton(page, 'Edit content')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
}

async function clickAt(page: Page, [x, y]: Point): Promise<void> {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
}

/** Clicks the drawn point until the status says `said`. */
async function select(page: Page, point: Point, said: string): Promise<void> {
  await expect(async () => {
    await clickAt(page, point);
    await expect(status(page)).toHaveText(said, { timeout: 2_000 });
  }).toPass({ timeout: 30_000 });
}

async function openPage(page: Page, spec: PageSpec): Promise<void> {
  await loadApp(page);
  await openBytes(page, 'turn.pdf', buildPdf([spec]));
  await enterMode(page);
}

async function reopenSaved(page: Page): Promise<void> {
  const { bytes } = await saveAsDownload(page);
  await openBytes(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
  await enterMode(page);
}

test('an image is mirrored and turned, a step each, still selected, and the saved file has it', async ({ page }) => {
  await openPage(page, PAGE);
  await seen(page, WIDE, 'red blue green yellow');
  await select(page, MIDDLE, IMAGE);
  await ready(page);

  await button(page, 'Mirror horizontally').click();
  await seen(page, WIDE, 'blue red yellow green');
  await expect(status(page)).toHaveText('Mirrored horizontally.', { timeout: 30_000 });
  await expect(button(page, 'Mirror horizontally')).toBeFocused();
  await outlined(page, 200, 100);
  await ready(page);

  await button(page, 'Mirror vertically').click();
  await seen(page, WIDE, 'yellow green blue red');
  await outlined(page, 200, 100);
  await ready(page);

  await button(page, 'Rotate 90° right').click();
  await seen(page, TALL, 'blue yellow red green');
  await outlined(page, 100, 200);
  await ready(page);

  await reopenSaved(page);
  await seen(page, TALL, 'blue yellow red green');
  await select(page, MIDDLE, IMAGE);
  await ready(page);
  await button(page, 'Rotate 90° left').click();
  await seen(page, WIDE, 'yellow green blue red');
  await undo(page).click();
  await seen(page, TALL, 'blue yellow red green');
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
});

test('each undo takes back one', async ({ page }) => {
  await openPage(page, PAGE);
  await select(page, MIDDLE, IMAGE);
  await ready(page);
  await button(page, 'Rotate 90° left').click();
  await seen(page, TALL, 'blue yellow red green');
  await outlined(page, 100, 200);
  await ready(page);
  await button(page, 'Mirror horizontally').click();
  await seen(page, TALL, 'yellow blue green red');
  await undo(page).click();
  await seen(page, TALL, 'blue yellow red green');
  await undo(page).click();
  await seen(page, WIDE, 'red blue green yellow');
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
});

test('an image goes to the angle typed, and leaning it keeps its proportions', async ({ page }) => {
  await openPage(page, PAGE);
  await select(page, MIDDLE, IMAGE);
  await ready(page);
  await expect(angle(page)).toHaveValue('0');
  // At 30° clockwise its corners are where these are.
  const [sin, cos] = [0.5, Math.sqrt(3) / 2];
  const leaning = WIDE.map(([x, y]): Point => {
    const [dx, dy] = [x - MIDDLE[0], y - MIDDLE[1]];
    return [MIDDLE[0] + dx * cos - dy * sin, MIDDLE[1] + dx * sin + dy * cos];
  });
  await angle(page).fill('30');
  await angle(page).press('Enter');
  await seen(page, leaning, 'red blue green yellow');
  const [across, down] = [200 * cos + 100 * sin, 200 * sin + 100 * cos];
  await outlined(page, across, down);
  await ready(page);
  await expect(angle(page)).toHaveValue('30');
  await expect(angle(page)).toBeFocused();

  // Only its corners resize it, in proportion though Shift is held.
  const handles = page.getByRole('button', { name: /^Resize from/ });
  await expect(handles).toHaveCount(4, { timeout: 30_000 });
  const corner = (await page.getByRole('button', { name: 'Resize from the bottom-right corner' }).boundingBox())!;
  const [x, y] = [corner.x + corner.width / 2, corner.y + corner.height / 2];
  await page.keyboard.down('Shift');
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x - (across / 2) * SCALE, y, { steps: 5 });
  await page.mouse.up();
  await page.keyboard.up('Shift');
  await outlined(page, across / 2, down / 2);
  await ready(page);
  await expect(angle(page)).toHaveValue('30');

  await angle(page).fill('0');
  await button(page, 'Apply the angle').click();
  await outlined(page, 100, 50);
  await ready(page);
  await expect(angle(page)).toHaveValue('0');
});

test('a shape is turned by what is typed; text says why it cannot be', async ({ page }) => {
  await openPage(page, PAGE);
  const ends = [[108, BAR[1]], [212, BAR[1]], [160, BAR[1] - 52], [160, BAR[1] + 52]] as const;
  await seen(page, ends, 'blue blue white white');
  await select(page, BAR, SHAPE);
  await ready(page);
  await expect(angle(page)).toHaveAccessibleName('Rotate by, in degrees clockwise');
  await button(page, 'Rotate 90° left').click();
  await seen(page, ends, 'white white blue blue');
  await outlined(page, 40, 120);
  await ready(page);
  await angle(page).fill('-45');
  await angle(page).press('Enter');
  // Leaning to the left: from over the left to under the right.
  await seen(page, [[125, BAR[1] - 35], [195, BAR[1] + 35], [195, BAR[1] - 35], [125, BAR[1] + 35]], 'blue blue white white');
  await ready(page);
  await expect(angle(page)).toHaveValue('0');
  await undo(page).click();
  await seen(page, ends, 'white white blue blue');
  await undo(page).click();
  await seen(page, ends, 'blue blue white white');

  await select(page, LINE, 'Text “Beside them” selected on page 1.');
  await expect(card(page)).toContainText('Text cannot be mirrored or rotated. Select only images and shapes.', { timeout: 30_000 });
  await expect(button(page, 'Rotate 90° left')).toHaveAttribute('aria-disabled', 'true');
});

for (const rotate of [90, 270] as const) {
  test(`on a page turned ${rotate}° left and right are as it is drawn`, async ({ page }) => {
    const spec: PageSpec = { ...PAGE, rotate };
    const width = spec.heightPt;
    await openPage(page, spec);
    // Where the image's middle is drawn: 400, 550 from the lower left corner.
    const middle: Point = rotate === 90 ? [550, 400] : [792 - 550, 612 - 400];
    const [wide, tall] = [cornersOf(middle, 200, 100), cornersOf(middle, 100, 200)];
    const [before, mirrored, right] =
      rotate === 90
        ? ['green red yellow blue', 'red green blue yellow', 'blue red yellow green']
        : ['blue yellow red green', 'yellow blue green red', 'green yellow red blue'];
    await seen(page, tall, before, width);
    await select(page, middle, IMAGE);
    await ready(page);
    await expect(angle(page)).toHaveValue(rotate === 90 ? '90' : '-90');
    await button(page, 'Mirror horizontally').click();
    await seen(page, tall, mirrored, width);
    await outlined(page, 100, 200);
    await ready(page);
    await button(page, 'Rotate 90° right').click();
    await seen(page, wide, right, width);
    await outlined(page, 200, 100);
    await undo(page).click();
    await seen(page, tall, mirrored, width);
    await undo(page).click();
    await seen(page, tall, before, width);
  });
}

for (const { locale, modes, edit, name, flip, apply, done, typed } of [
  { locale: 'en-US', modes: 'Modes', edit: 'Edit', name: 'Mirror and rotate', flip: 'Mirror horizontally', apply: 'Apply the angle', done: 'Mirrored horizontally.', typed: '-90.0' },
  { locale: 'es-ES', modes: 'Modos', edit: 'Editar', name: 'Reflejar y girar', flip: 'Reflejar horizontalmente', apply: 'Aplicar el ángulo', done: 'Se reflejó horizontalmente.', typed: '-90,0' },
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
      await page.touchscreen.tap(slot.x + MIDDLE[0] * scale, slot.y + MIDDLE[1] * scale);
      await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
      await page.locator('.viewer-toolbar__toggle[aria-controls]').last().tap();

      const controls = page.getByRole('group', { name, exact: true });
      const field = controls.getByRole('textbox');
      await expect(controls.getByRole('button')).toHaveCount(5, { timeout: 30_000 });
      for (const control of [...(await controls.getByRole('button').all()), field]) {
        await control.scrollIntoViewIfNeeded();
        const box = (await control.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(360);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
      await expect(field).toBeEditable({ timeout: 30_000 });
      await controls.getByRole('button', { name: flip, exact: true }).tap();
      await seen(page, WIDE, 'blue red yellow green');
      await expect(page.locator('.content-status').getByRole('status')).toHaveText(done, { timeout: 30_000 });
      await expect(field).toBeEditable({ timeout: 30_000 });
      await field.fill(typed);
      await controls.getByRole('button', { name: apply, exact: true }).tap();
      await seen(page, TALL, 'red green blue yellow');
    });
  });
}
