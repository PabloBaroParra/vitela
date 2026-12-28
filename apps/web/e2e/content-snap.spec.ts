// Snapping while something is dragged in "Edit content", and the straight drag
// with Shift: an image brought flush with a shape's edges, to the middle of
// the page and past both, read back from the saved file to a hundredth of a
// point; Alt lets go; a side dragged by its handle; a page turned 90°; one
// scrolled under the pointer; and by finger.

import { expect, test, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { buildPdf, type PageSpec } from './pdf';
import { paintedImages } from './pdfObjects';
import { goToMode, loadApp, openBytes, pageSlot, toolButton } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
/** What free drags are held to: Firefox and WebKit have the pointer in whole pixels. */
const FREE_PT = 2 / SCALE;
/** Left, top, width and height as drawn, in points. */
type Box = readonly [number, number, number, number];

const PHOTO: Box = [100, 142, 200, 100];
/** Clear of every other line, and never on a pixel. */
const BAR: Box = [371.37, 270.29, 120.2, 40.3];
const upright = ([left, top, width, height]: Box): Box => [left, 792 - top - height, width, height];
const PAGE: PageSpec = { widthPt: 612, heightPt: 792, images: [upright(PHOTO)], paths: [{ box: upright(BAR) }] };
/** The same as seen, on a page turned 90°: across is up in its own space, and down is right. */
const turned = ([left, top, width, height]: Box): Box => [top, left, height, width];
const TURNED: PageSpec = { widthPt: 612, heightPt: 792, rotate: 90, images: [turned(PHOTO)], paths: [{ box: turned(BAR) }] };

const layer = (page: Page) => pageSlot(page, 1).locator('.content-layer');
const selected = (page: Page) => layer(page).locator('.content-outline[data-state="selected"]');
const guides = (page: Page) => layer(page).locator('.snap-guide');
const undo = (page: Page) => page.getByRole('toolbar', { name: 'History', exact: true }).getByRole('button', { name: 'Undo', exact: true });
const x = (page: Page) => page.getByRole('group', { name: 'Position and size', exact: true }).getByRole('textbox', { name: 'X position' });

/** The selected image's box as drawn, in points; `null` while there is none. */
async function boxNow(page: Page): Promise<Box | null> {
  const [slot, box] = [await pageSlot(page, 1).boundingBox(), await selected(page).boundingBox({ timeout: 1_000 }).catch(() => null)];
  return slot && box ? [(box.x - slot.x) / SCALE, (box.y - slot.y) / SCALE, box.width / SCALE, box.height / SCALE] : null;
}

/** Waits until the step is over and the image selected again, at `box`. */
async function landed(page: Page, box: Box): Promise<void> {
  const off = async () => Math.max(...((await boxNow(page)) ?? [Infinity]).map((value, index) => Math.abs(value - box[index]!)));
  await expect.poll(off, { timeout: 30_000 }).toBeLessThan(FREE_PT);
  await expect(x(page)).toBeEditable({ timeout: 30_000 });
}

async function openWithPhoto(page: Page, spec: PageSpec = PAGE): Promise<void> {
  await loadApp(page);
  await openBytes(page, 'snap.pdf', buildPdf([spec]));
  await goToMode(page, 'Edit');
  await expect(toolButton(page, 'Edit content')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
  await selectPhoto(page);
}

async function selectPhoto(page: Page): Promise<void> {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.click(slot.x + 150 * SCALE, slot.y + 192 * SCALE);
  await landed(page, PHOTO);
}

/** Drags from `from`, or from the photo's own body, by `dx, dy` points, and holds it there. */
async function dragBy(page: Page, dx: number, dy: number, from?: { x: number; y: number }): Promise<void> {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  const start = from ?? { x: slot.x + 150 * SCALE, y: slot.y + 192 * SCALE };
  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  await page.mouse.move(start.x + dx * SCALE, start.y + dy * SCALE, { steps: 4 });
}

/** Where the saved file has the photo, in its own space. */
async function savedPhoto(page: Page): Promise<number[]> {
  const boxes = paintedImages((await saveAsDownload(page)).bytes);
  expect(boxes).toHaveLength(1);
  return boxes[0]!;
}

function expectClose(actual: readonly number[], expected: readonly number[]): void {
  for (const [index, value] of expected.entries()) expect(Math.abs(actual[index]! - value), `${actual.join(' ')} for ${expected.join(' ')}`).toBeLessThan(0.01);
}

test('an image let go near a shape lands flush with it, to the hundredth in the saved file, as one step', async ({ page }) => {
  await openWithPhoto(page);
  // Its right side to the bar's left, its top to the bar's: 3 pt short of one, 3 past the other.
  await dragBy(page, BAR[0] - 300 - 3, BAR[1] - 142 + 3);
  await expect(guides(page)).toHaveCount(2);
  await expect(guides(page).first()).toHaveAttribute('aria-hidden', 'true');
  const at = (await guides(page).first().boundingBox())!;
  const slot = (await pageSlot(page, 1).boundingBox())!;
  expect(Math.abs((at.x - slot.x) / SCALE - BAR[0])).toBeLessThan(1);
  expect(at.height).toBeCloseTo(slot.height, 0);
  await page.mouse.up();
  await expect(guides(page)).toHaveCount(0);
  const flush: Box = [BAR[0] - 200, BAR[1], 200, 100];
  await landed(page, flush);
  expectClose(await savedPhoto(page), upright(flush));
  await undo(page).click();
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
});

test('the middle of the page takes it, and Alt, or going on, lets it go', async ({ page }) => {
  await openWithPhoto(page);
  await dragBy(page, 106 - 4, 60);
  await expect(guides(page)).toHaveCount(1);
  await page.keyboard.down('Alt');
  await expect(guides(page)).toHaveCount(0);
  await page.mouse.up();
  await page.keyboard.up('Alt');
  await landed(page, [202, 202, 200, 100]);
  const free = (await boxNow(page))!;
  expect(Math.abs(free[0] - 206)).toBeGreaterThan(2);
  await undo(page).click();
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
  await selectPhoto(page);

  // Past it, 10 pt further, nothing holds it; back near it, it does.
  await dragBy(page, 116, 60);
  await expect(guides(page)).toHaveCount(0);
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.move(slot.x + (150 + 109) * SCALE, slot.y + 252 * SCALE);
  await expect(guides(page)).toHaveCount(1);
  await page.mouse.up();
  await landed(page, [206, 202, 200, 100]);
  expectClose([(await savedPhoto(page))[0]!], [206]);
});

test('Shift goes straight across or down, and pressed without a drag still takes the image out', async ({ page }) => {
  await openWithPhoto(page);
  await page.keyboard.down('Shift');
  await dragBy(page, 0, 0);
  await page.mouse.up();
  await expect(selected(page)).toHaveCount(0);
  await page.keyboard.up('Shift');
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  await selectPhoto(page);

  // Down first, then further across: across it is.
  await page.keyboard.down('Shift');
  await dragBy(page, 10, 40);
  await expect.poll(async () => Math.abs((await boxNow(page))![0]! - 100)).toBeLessThan(FREE_PT);
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.move(slot.x + (150 + 50) * SCALE, slot.y + (192 + 40) * SCALE);
  await page.mouse.up();
  await page.keyboard.up('Shift');
  await landed(page, [150, 142, 200, 100]);
  // Pressed only once the drag is under way.
  await dragBy(page, 20, 60, { x: slot.x + 250 * SCALE, y: slot.y + 192 * SCALE });
  await page.keyboard.down('Shift');
  await expect.poll(async () => Math.abs((await boxNow(page))![0]! - 150)).toBeLessThan(FREE_PT);
  await page.mouse.up();
  await page.keyboard.up('Shift');
  await landed(page, [150, 202, 200, 100]);
  const [left, bottom] = await savedPhoto(page);
  expect(Math.abs(left! - 150)).toBeLessThan(FREE_PT);
  expect(Math.abs(bottom! - 490)).toBeLessThan(FREE_PT);
});

test('a side dragged by its handle stops at the edge of the shape', async ({ page }) => {
  await openWithPhoto(page);
  const handle = (await page.getByRole('button', { name: 'Resize from the right side' }).boundingBox())!;
  await dragBy(page, BAR[0] - 300 + 4, 0, { x: handle.x + handle.width / 2, y: handle.y + handle.height / 2 });
  await expect(guides(page)).toHaveCount(1);
  await page.mouse.up();
  const wide: Box = [100, 142, BAR[0] - 100, 100];
  await landed(page, wide);
  expectClose(await savedPhoto(page), upright(wide));
});

test('with a place or a size typed and not entered, it still lands on the line shown', async ({ page }) => {
  await openWithPhoto(page);
  const field = (name: string) => page.getByRole('group', { name: 'Position and size', exact: true }).getByRole('textbox', { name });
  await field('X position').fill('40');
  await dragBy(page, BAR[0] - 300 - 3, BAR[1] - 142 + 3);
  await expect(guides(page)).toHaveCount(2);
  await page.mouse.up();
  const flush: Box = [BAR[0] - 200, BAR[1], 200, 100];
  await landed(page, flush);
  expectClose(await savedPhoto(page), upright(flush));

  // Half as large by then, its right side and its top still go to the lines they were shown on.
  await field('Width').fill('100');
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await dragBy(page, 2, -2, { x: slot.x + 250 * SCALE, y: slot.y + 300 * SCALE });
  await page.mouse.move(slot.x + 252 * SCALE, slot.y + 303 * SCALE);
  await expect(guides(page)).toHaveCount(2);
  await page.mouse.up();
  const narrow: Box = [BAR[0] - 100, BAR[1], 100, 50];
  await landed(page, narrow);
  expectClose(await savedPhoto(page), upright(narrow));

  await field('X position').fill('200');
  const handle = (await page.getByRole('button', { name: 'Resize from the right side' }).boundingBox())!;
  await dragBy(page, BAR[2] + 3, 0, { x: handle.x + handle.width / 2, y: handle.y + handle.height / 2 });
  await expect(guides(page)).toHaveCount(1);
  await page.mouse.up();
  const wide: Box = [BAR[0] - 100, BAR[1], 100 + BAR[2], 50];
  await landed(page, wide);
  expectClose(await savedPhoto(page), upright(wide));
});

test('dropped right on an image of its size, it is still the one selected', async ({ page }) => {
  // One red and blue, and over it, once dropped there, one with green and yellow under those.
  const other: Box = [330, 142, 200, 100];
  await openWithPhoto(page, { ...PAGE, paths: [], quartered: [upright(other)] });
  const under = () =>
    pageSlot(page, 1)
      .locator('canvas.page-canvas')
      .evaluate((node) => {
        const canvas = node as HTMLCanvasElement;
        const at = canvas.width / 612;
        return [...canvas.getContext('2d')!.getImageData(Math.round(110 * at), Math.round(232 * at), 1, 1).data].slice(0, 3).map((value) => value > 128);
      });
  const [red, green] = [[true, false, false], [false, true, false]];
  expect(await under()).toEqual(red);
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.click(slot.x + 400 * SCALE, slot.y + 170 * SCALE);
  await landed(page, other);
  await dragBy(page, -227, 2, { x: slot.x + 400 * SCALE, y: slot.y + 170 * SCALE });
  await expect(guides(page)).toHaveCount(2);
  await page.mouse.up();
  await expect.poll(under, { timeout: 30_000 }).toEqual(green);
  await landed(page, PHOTO);
  await page.keyboard.press('Delete');
  await expect.poll(under, { timeout: 30_000 }).toEqual(red);
  await expect(selected(page)).toHaveCount(0);
  expect(paintedImages((await saveAsDownload(page)).bytes)).toHaveLength(1);
});

test('on a page turned 90° it lands on the edge as seen', async ({ page }) => {
  await openWithPhoto(page, TURNED);
  await dragBy(page, BAR[0] - 300 - 3, BAR[1] - 142 + 3);
  await expect(guides(page)).toHaveCount(2);
  await page.mouse.up();
  const flush: Box = [BAR[0] - 200, BAR[1], 200, 100];
  await landed(page, flush);
  expectClose(await savedPhoto(page), turned(flush));
});

test('it follows the pointer over a page that scrolls under it', async ({ page }) => {
  await openWithPhoto(page);
  const before = (await pageSlot(page, 1).boundingBox())!;
  await dragBy(page, 40, 30);
  // Without Alt, with which Firefox's wheel does not scroll.
  await page.mouse.wheel(0, 60);
  await expect.poll(async () => before.y - (await pageSlot(page, 1).boundingBox())!.y).toBeGreaterThan(20);
  const gone = before.y - (await pageSlot(page, 1).boundingBox())!.y;
  await page.keyboard.down('Alt');
  await page.mouse.move(before.x + 191 * SCALE, before.y + 222 * SCALE);
  await page.mouse.up();
  await page.keyboard.up('Alt');
  await landed(page, [141, 172 + gone / SCALE, 200, 100]);
});

test.describe('by finger', () => {
  test.use({ hasTouch: true });

  test('a finger drags it flush, from a little further', async ({ page, browserName }) => {
    test.skip(browserName !== 'chromium', 'only Chromium can be asked for real touches');
    await openWithPhoto(page);
    const slot = (await pageSlot(page, 1).boundingBox())!;
    const cdp = await page.context().newCDPSession(page);
    const touch = (type: 'touchStart' | 'touchMove' | 'touchEnd', px = 0, py = 0) =>
      cdp.send('Input.dispatchTouchEvent', { type, touchPoints: type === 'touchEnd' ? [] : [{ x: px, y: py }] });
    const [fromX, fromY] = [slot.x + 150 * SCALE, slot.y + 192 * SCALE];
    // 10 px short of the bar: out of a mouse's reach.
    const [dx, dy] = [(BAR[0] - 300) * SCALE - 10, 40 * SCALE];
    await touch('touchStart', fromX, fromY);
    for (let step = 1; step <= 5; step++) await touch('touchMove', fromX + (dx * step) / 5, fromY + (dy * step) / 5);
    await expect(guides(page)).toHaveCount(1);
    await touch('touchEnd');
    await landed(page, [BAR[0] - 200, 182, 200, 100]);
    expectClose([(await savedPhoto(page))[0]!], [BAR[0] - 200]);
  });
});
