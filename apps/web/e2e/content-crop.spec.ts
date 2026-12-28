// Cropping an image in "Edit content": by its sides and corners over the page
// and by the fields of the tools panel, read back from the pixels; a wider crop
// brings the hidden part back, and so does Remove crop, in the saved file too.
// On a turned page, of a turned image and of one that leans, the sides are as
// they are seen. What else is done to a cropped image keeps its crop. On a
// 360 px screen a finger does it all, in both languages.

import { expect, test, type Locator, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { buildPdf, type PageSpec } from './pdf';
import { buildPng } from './png';
import { closeOtherTabs, goToMode, loadApp, openBytes, pageSlot, toolButton } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
type Point = readonly [number, number];
/** An image 200 by 100 whose middle is at 400, 242 as drawn, red and blue over green and yellow. */
const PAGE: PageSpec = { widthPt: 612, heightPt: 792, lines: ['Beside it'], quartered: [[300, 500, 200, 100]] };
const MIDDLE: Point = [400, 792 - 550];
const IMAGE = 'Image selected on page 1.';

const mode = (page: Page) => page.getByRole('group', { name: 'Edit content' });
const status = (page: Page) => mode(page).getByRole('status');
const layer = (page: Page) => pageSlot(page, 1).locator('.content-layer');
const selected = (page: Page) => layer(page).locator('.content-outline[data-state="selected"]');
const card = (page: Page) => page.getByRole('group', { name: 'Crop the image', exact: true });
const button = (page: Page, name: string) => card(page).getByRole('button', { name, exact: true });
const side = (page: Page, name: 'left' | 'top' | 'right' | 'bottom') => card(page).getByRole('textbox', { name: new RegExp(`Hidden (on|at) the ${name} of`) });
/** Waits until a field says about `points`: Firefox and WebKit give the pointer in whole pixels, so a drag is up to one short at each end. */
const hides = (field: Locator, points: number) => expect.poll(async () => Math.abs(Number(await field.inputValue()) - points), { timeout: 30_000 }).toBeLessThan(2);
const shade = (page: Page) => layer(page).locator('.crop-shade');
const undo = (page: Page) => page.getByRole('toolbar', { name: 'History', exact: true }).getByRole('button', { name: 'Undo', exact: true });
const turning = (page: Page) => page.getByRole('group', { name: 'Mirror and rotate', exact: true });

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

/** Waits until what is selected can be cropped: what the page says of it is known. */
const ready = (page: Page) => expect(button(page, 'Crop')).not.toHaveAttribute('aria-disabled', { timeout: 30_000 });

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
  await openBytes(page, 'crop.pdf', buildPdf([spec]));
  await enterMode(page);
}

async function reopenSaved(page: Page): Promise<void> {
  const { bytes } = await saveAsDownload(page);
  await openBytes(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
  await enterMode(page);
}

/** Begins a crop of what is selected. */
async function crop(page: Page): Promise<void> {
  await ready(page);
  await button(page, 'Crop').click();
  await expect(shade(page)).toHaveCount(1);
}

/** Drags a handle by `dx, dy` points over the page. */
async function pull(page: Page, name: string, dx: number, dy: number): Promise<void> {
  const box = (await page.getByRole('button', { name, exact: true }).boundingBox())!;
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx * SCALE, y + dy * SCALE, { steps: 5 });
  await page.mouse.up();
}

/** Four points over the image's width and four under them, 8, 80, 120 and 192 points along. */
const ACROSS: Point[] = [215, 270].flatMap((y) => [308, 380, 420, 492].map((x): Point => [x, y]));
const FULL = 'red red blue blue green green yellow yellow';

/** What is drawn over the page while cropping at `point`: the hidden part too, once it is there. */
const wholeAt = (page: Page, [x, y]: Point) =>
  layer(page)
    .locator('canvas.crop-whole')
    .evaluate((node, [x, y, width]) => {
      const canvas = node as HTMLCanvasElement;
      const scale = canvas.width / width!;
      return [...canvas.getContext('2d')!.getImageData(Math.round(x! * scale), Math.round(y! * scale), 1, 1).data.slice(0, 3)].map((value) => (value > 200 ? 1 : 0)).join('');
    }, [x, y, PAGE.widthPt]);

test('an image is cropped by dragging, wider again and whole again, a step each', async ({ page }) => {
  await openPage(page, PAGE);
  await seen(page, ACROSS, FULL);
  await select(page, MIDDLE, IMAGE);
  await crop(page);
  await pull(page, 'Crop the left side', 110, 20);
  await hides(side(page, 'left'), 110);
  await expect(side(page, 'top')).toHaveValue('0');
  // Nothing is written until it is applied.
  await seen(page, ACROSS, FULL);
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  await button(page, 'Apply crop').click();
  await seen(page, ACROSS, 'white white blue blue white white yellow yellow');
  await expect(status(page)).toHaveText('Image cropped.', { timeout: 30_000 });
  await expect(button(page, 'Crop')).toBeFocused();
  await outlined(page, 90, 100);

  await crop(page);
  await hides(side(page, 'left'), 110);
  await expect(layer(page).locator('canvas.crop-whole')).toHaveAttribute('data-painted', 'true', { timeout: 30_000 });
  // The hidden red, seen again though the page has none.
  expect(await wholeAt(page, [308, 215])).toBe('100');
  await pull(page, 'Crop the top left corner', -60, 60);
  await hides(side(page, 'left'), 50);
  await hides(side(page, 'top'), 60);
  await page.keyboard.press('Escape');
  await expect(shade(page)).toHaveCount(0);
  await crop(page);
  await pull(page, 'Crop the top left corner', -60, 60);
  await button(page, 'Apply crop').click();
  await seen(page, ACROSS, 'white white white white white green yellow yellow');
  await outlined(page, 150, 40);
  await ready(page);

  await button(page, 'Remove crop').click();
  await seen(page, ACROSS, FULL);
  await expect(status(page)).toHaveText('The whole image is visible again.', { timeout: 30_000 });
  await outlined(page, 200, 100);
  await undo(page).click();
  await seen(page, ACROSS, 'white white white white white green yellow yellow');
  await undo(page).click();
  await seen(page, ACROSS, 'white white blue blue white white yellow yellow');
  await undo(page).click();
  await seen(page, ACROSS, FULL);
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
});

test('the keyboard does it all, and the saved file keeps the hidden part', async ({ page }) => {
  await openPage(page, PAGE);
  await select(page, MIDDLE, IMAGE);
  await ready(page);
  await button(page, 'Crop').focus();
  await page.keyboard.press('Enter');
  await expect(button(page, 'Apply crop')).toBeFocused();
  await side(page, 'right').focus();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type('110,0');
  await side(page, 'bottom').focus();
  await expect(side(page, 'right')).toHaveValue('110');
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type('200');
  await page.keyboard.press('Enter');
  await expect(status(page)).toHaveText('That would hide the whole image, or almost all of it. The field was put back.');
  await expect(side(page, 'bottom')).toHaveValue('0');
  await expect(side(page, 'bottom')).toBeFocused();
  await page.keyboard.press('Enter');
  await seen(page, ACROSS, 'red red white white green green white white');
  await expect(button(page, 'Crop')).toBeFocused();
  await outlined(page, 90, 100);

  await reopenSaved(page);
  await seen(page, ACROSS, 'red red white white green green white white');
  await select(page, [345, 242], IMAGE);
  await ready(page);
  await button(page, 'Remove crop').click();
  await seen(page, ACROSS, FULL);
  await outlined(page, 200, 100);
  await undo(page).click();
  await seen(page, ACROSS, 'red red white white green green white white');
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
});

test('a crop left unfinished goes with its image, and is not in the saved file', async ({ page }) => {
  await openPage(page, { ...PAGE, quartered: [...PAGE.quartered!, [300, 350, 200, 100]] });
  await select(page, MIDDLE, IMAGE);
  await crop(page);
  await side(page, 'left').fill('110');
  // A press on the image itself neither moves it nor lets it go.
  await clickAt(page, [450, 220]);
  await expect(shade(page)).toHaveCount(1);
  await clickAt(page, [400, 792 - 400]);
  await expect(shade(page)).toHaveCount(0);
  await crop(page);
  await expect(side(page, 'left')).toHaveValue('0');
  await button(page, 'Cancel').click();
  await expect(button(page, 'Crop')).toBeFocused();
  await clickAt(page, MIDDLE);
  await ready(page);
  await expect(shade(page)).toHaveCount(0);
  await seen(page, ACROSS, FULL);
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
});

test('on a page turned 90° the sides are as it is drawn', async ({ page }) => {
  const spec: PageSpec = { ...PAGE, rotate: 90 };
  const width = spec.heightPt;
  await openPage(page, spec);
  const middle: Point = [550, 400];
  const tall = cornersOf(middle, 100, 200);
  await seen(page, tall, 'green red yellow blue', width);
  await select(page, middle, IMAGE);
  await crop(page);
  await pull(page, 'Crop the left side', 60, 0);
  await hides(side(page, 'left'), 60);
  await side(page, 'bottom').fill('110');
  await button(page, 'Apply crop').click();
  await seen(page, tall, 'white red white white', width);
  await outlined(page, 40, 90);
  await undo(page).click();
  await seen(page, tall, 'green red yellow blue', width);
});

test('a turned image, and one that leans, are cropped by their own sides', async ({ page }) => {
  await openPage(page, PAGE);
  await select(page, MIDDLE, IMAGE);
  await ready(page);
  await turning(page).getByRole('button', { name: 'Rotate 90° right', exact: true }).click();
  await seen(page, TALL, 'green red yellow blue');
  await outlined(page, 100, 200);
  await crop(page);
  await pull(page, 'Crop the top side', 0, 110);
  await hides(side(page, 'top'), 110);
  await button(page, 'Apply crop').click();
  await seen(page, TALL, 'white white yellow blue');
  await outlined(page, 100, 90);
  await undo(page).click();
  await seen(page, TALL, 'green red yellow blue');
  await undo(page).click();
  await seen(page, WIDE, 'red blue green yellow');

  // An undo lets go of what was selected.
  await select(page, MIDDLE, IMAGE);
  await ready(page);
  const angle = turning(page).getByRole('textbox');
  await expect(angle).toBeEditable({ timeout: 30_000 });
  await angle.fill('30');
  await angle.press('Enter');
  const [sin, cos] = [0.5, Math.sqrt(3) / 2];
  const leaning = WIDE.map(([x, y]): Point => {
    const [dx, dy] = [x - MIDDLE[0], y - MIDDLE[1]];
    return [MIDDLE[0] + dx * cos - dy * sin, MIDDLE[1] + dx * sin + dy * cos];
  });
  await seen(page, leaning, 'red blue green yellow');
  await outlined(page, 200 * cos + 100 * sin, 200 * sin + 100 * cos);
  await crop(page);
  // Down its own right side, which leans with it.
  await pull(page, 'Crop the right side', -110 * cos, -110 * sin);
  await hides(side(page, 'right'), 110);
  await button(page, 'Apply crop').click();
  await seen(page, leaning, 'red white green white');
  await ready(page);
  await button(page, 'Remove crop').click();
  await seen(page, leaning, 'red blue green yellow');
});

test('a cropped image is moved, resized, mirrored, turned, copied and replaced with its crop', async ({ page }) => {
  await openPage(page, PAGE);
  await select(page, MIDDLE, IMAGE);
  await crop(page);
  await side(page, 'left').fill('100');
  await button(page, 'Apply crop').click();
  await seen(page, ACROSS, 'white white blue blue white white yellow yellow');
  await outlined(page, 100, 100);
  await ready(page);

  // 200 points to the left: what is in sight goes, what is hidden stays hidden.
  const slot = (await pageSlot(page, 1).boundingBox())!;
  const at = ([x, y]: Point): [number, number] => [slot.x + x * SCALE, slot.y + y * SCALE];
  await page.mouse.move(...at([450, 242]));
  await page.mouse.down();
  await page.mouse.move(...at([250, 242]), { steps: 5 });
  await page.mouse.up();
  const box = (left: number, top: number, across: number, down: number) => cornersOf([left + across / 2, top + down / 2], across, down);
  await seen(page, [...box(200, 192, 100, 100), [190, 242]], 'blue blue yellow yellow white');
  await outlined(page, 100, 100);
  await ready(page);

  const corner = (await page.getByRole('button', { name: 'Resize from the bottom-right corner' }).boundingBox())!;
  const [x, y] = [corner.x + corner.width / 2, corner.y + corner.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 50 * SCALE, y + 50 * SCALE, { steps: 5 });
  await page.mouse.up();
  await outlined(page, 150, 150);
  await seen(page, [...box(200, 192, 150, 150), [190, 242]], 'blue blue yellow yellow white');
  await ready(page);

  await turning(page).getByRole('button', { name: 'Mirror vertically', exact: true }).click();
  await seen(page, box(200, 192, 150, 150), 'yellow yellow blue blue');
  await outlined(page, 150, 150);
  await ready(page);
  await turning(page).getByRole('button', { name: 'Rotate 90° right', exact: true }).click();
  await seen(page, box(200, 192, 150, 150), 'blue yellow blue yellow');
  await outlined(page, 150, 150);
  await ready(page);
  // Its hidden left is up now, and as large as it was drawn.
  await button(page, 'Crop').click();
  await hides(side(page, 'top'), 150);
  await expect(side(page, 'left')).toHaveValue('0');
  await button(page, 'Cancel').click();

  await mode(page).getByRole('button', { name: 'Duplicate', exact: true }).click();
  await expect(status(page)).toContainText('uplicated', { timeout: 30_000 });
  await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
  await ready(page);
  await button(page, 'Crop').click();
  await hides(side(page, 'top'), 150);
  await button(page, 'Cancel').click();

  const [chooser] = await Promise.all([page.waitForEvent('filechooser'), page.getByRole('button', { name: 'Replace image', exact: true }).click()]);
  await chooser.setFiles({ name: 'green.png', mimeType: 'image/png', buffer: buildPng(2, 2, [0, 255, 0]) });
  await expect.poll(async () => (await colours(page, [[330, 330]], PAGE.widthPt)), { timeout: 30_000 }).toBe('green');
  // The new picture hides as much as the one it took the place of.
  await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
  await ready(page);
  await button(page, 'Crop').click();
  await hides(side(page, 'top'), 150);
  await expect(side(page, 'left')).toHaveValue('0');
});

for (const { locale, modes, edit, name, names, left, prompt, done } of [
  { locale: 'en-US', modes: 'Modes', edit: 'Edit', name: 'Crop the image', names: ['Crop', 'Apply crop', 'Cancel', 'Remove crop'], left: 'Crop the left side', prompt: 'Drag', done: 'Image cropped.' },
  { locale: 'es-ES', modes: 'Modos', edit: 'Editar', name: 'Recortar la imagen', names: ['Recortar', 'Aplicar recorte', 'Cancelar', 'Quitar el recorte'], left: 'Recortar el lado izquierdo', prompt: 'Arrastra', done: 'Imagen recortada.' },
] as const) {
  test.describe(`with a finger, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('the controls fit a 360 px screen and work', async ({ page }) => {
      const [start, apply, cancel, remove] = names;
      await loadApp(page);
      await page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'phone.pdf', mimeType: 'application/pdf', buffer: buildPdf([PAGE]) });
      await expect(pageSlot(page, 1)).toBeVisible({ timeout: 30_000 });
      await page.getByRole('navigation', { name: modes }).getByRole('link', { name: edit, exact: true }).click();
      await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
      const slot = (await pageSlot(page, 1).boundingBox())!;
      const scale = slot.width / PAGE.widthPt;
      await page.touchscreen.tap(slot.x + MIDDLE[0] * scale, slot.y + MIDDLE[1] * scale);
      await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });

      // Beside the image: no panel has to be opened.
      const begin = layer(page).getByRole('button', { name: start, exact: true });
      await expect(begin).not.toHaveAttribute('aria-disabled', { timeout: 30_000 });
      await begin.tap();
      await expect(shade(page)).toHaveCount(1);
      const beside = layer(page).getByRole('toolbar', { name, exact: true });
      const handles = layer(page).locator('.crop-handle');
      const boxes = await Promise.all((await handles.all()).map(async (handle) => (await handle.boundingBox())!));
      expect(boxes.length).toBeGreaterThanOrEqual(6);
      for (const box of boxes) expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(43.9);
      for (const control of await beside.getByRole('button').all()) {
        const box = (await control.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(360);
        // Out of the way of every handle.
        expect(boxes.some((handle) => box.x < handle.x + handle.width && handle.x < box.x + box.width && box.y < handle.y + handle.height - 1 && handle.y < box.y + box.height - 1)).toBe(false);
      }

      // A finger on a corner drags it, and the page stays where it is.
      const corner = boxes[0]!;
      const [x, y] = [corner.x + corner.width / 2, corner.y + corner.height / 2];
      const session = await touchSession(page);
      if (session) {
        await session('touchStart', x, y);
        for (let step = 1; step <= 5; step++) await session('touchMove', x + (110 * scale * step) / 5, y);
        // Lifted while it still moves it is a fling, and Chromium makes no click of a tap right after one.
        await page.waitForTimeout(300);
        await session('touchEnd', x, y);
        await beside.getByRole('button', { name: apply, exact: true }).tap();
        await seen(page, ACROSS, 'white white blue blue white white yellow yellow');
        await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
      } else await beside.getByRole('button', { name: cancel, exact: true }).tap();
      await expect(begin).not.toHaveAttribute('aria-disabled', { timeout: 30_000 });

      await page.locator('.viewer-toolbar__toggle[aria-controls]').last().tap();
      const controls = page.getByRole('group', { name, exact: true });
      await controls.getByRole('button', { name: start, exact: true }).tap();
      const status = page.locator('.content-status').getByRole('status');
      await expect(status).toContainText(prompt);
      const fields = controls.getByRole('textbox');
      await expect(fields).toHaveCount(4);
      for (const control of [...(await controls.getByRole('button').all()), ...(await fields.all())]) {
        await control.scrollIntoViewIfNeeded();
        const box = (await control.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(360);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
      await fields.nth(0).fill('0');
      await fields.nth(2).fill('110,0');
      await controls.getByRole('button', { name: apply, exact: true }).tap();
      await seen(page, ACROSS, 'red red white white green green white white');
      await expect(status).toHaveText(done, { timeout: 30_000 });
      await expect(controls.getByRole('button', { name: remove, exact: true })).not.toHaveAttribute('aria-disabled', { timeout: 30_000 });
      await controls.getByRole('button', { name: remove, exact: true }).tap();
      await seen(page, ACROSS, FULL);
    });
  });
}

/** Sends real touches one by one: only Chromium can be asked to. */
async function touchSession(page: Page) {
  if (page.context().browser()?.browserType().name() !== 'chromium') return null;
  const cdp = await page.context().newCDPSession(page);
  return (type: 'touchStart' | 'touchMove' | 'touchEnd', x: number, y: number) =>
    cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x, y }] });
}
