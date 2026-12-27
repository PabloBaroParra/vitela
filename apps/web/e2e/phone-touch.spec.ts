// The editor on a phone with a touch screen (Chromium's mobile emulation:
// `isMobile`, `hasTouch`, a 412 px portrait screen, as a mid-range Android).
//
// - In "Edit content", a finger dragged across the page scrolls it both ways,
//   wherever it lands — on an item too; a tap selects that item, and only a
//   finger on what is selected drags it instead of the page.
// - A double tap selects a word, and the toolbar by it fits a 360 px screen
//   and works to the finger; so does the menu a long press on it opens.
// - The document bar keeps Open and Save whole and cuts the save status short
//   on one line, rather than squeezing Save until its label spills over it.
// - Organize's "Add PDFs" is as tall as the buttons beside it, its label in
//   the middle.

import { expect, test, type Page } from '@playwright/test';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { buildPng } from './png';
import { goToMode, loadApp, openBytes, pageSlot, selectionMenu, selectionToolbar } from './support';

// Mobile emulation and raw touch input are Chromium's (CDP).
test.skip(({ browserName }) => browserName !== 'chromium', 'mobile emulation and raw touch input are Chromium-only');
test.use({ viewport: { width: 412, height: 800 }, hasTouch: true, isMobile: true });

/** A Letter page almost covered by one image: wherever a finger lands on it, it lands on the image. */
const PHOTO: PageSpec = { widthPt: 612, heightPt: 792, images: [[20, 20, 572, 752]] };

const layer = (page: Page) => pageSlot(page, 1).locator('.content-layer');
const selectedOutline = (page: Page) => layer(page).locator('.content-outline[data-state="selected"]');
const scroller = (page: Page) => page.locator('.workspace[data-active="true"] .viewer__scroller');

async function scrollOffset(page: Page): Promise<{ left: number; top: number }> {
  return scroller(page).evaluate((node) => ({ left: node.scrollLeft, top: node.scrollTop }));
}

/** The scroll once it is at rest: the browser goes on settling a swipe for a few frames after the finger lifts. */
async function restingOffset(page: Page): Promise<{ left: number; top: number }> {
  return scroller(page).evaluate(async (node) => {
    const frame = () => new Promise((done) => requestAnimationFrame(done));
    let last = { left: node.scrollLeft, top: node.scrollTop };
    for (let still = 0; still < 10; ) {
      await frame();
      const now = { left: node.scrollLeft, top: node.scrollTop };
      still = now.left === last.left && now.top === last.top ? still + 1 : 0;
      last = now;
    }
    return last;
  });
}

/**
 * A one-finger drag from (x, y) by (dx, dy) CSS px, sent as raw touch input: the browser decides,
 * as on a phone, whether it scrolls (by the touch-action where it lands) or goes to the page.
 */
async function swipe(page: Page, x: number, y: number, dx: number, dy: number): Promise<void> {
  const cdp = await page.context().newCDPSession(page);
  const steps = 12;
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
  for (let step = 1; step <= steps; step++) {
    await cdp.send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [{ x: x + (dx * step) / steps, y: y + (dy * step) / steps }],
    });
  }
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await cdp.detach();
}

test('in Edit content a finger scrolls the page both ways from an item, a tap selects it, and a finger on it then drags it', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'photo.pdf', buildPdf([PHOTO, PHOTO]));
  await goToMode(page, 'Edit');
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
  // Wider and taller than the screen, so there is room to scroll both ways.
  const zoomIn = page.getByRole('button', { name: 'Zoom in', exact: true });
  for (let i = 0; i < 3; i++) await zoomIn.click();
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
  const view = (await scroller(page).boundingBox())!;
  const middle = { x: view.x + view.width / 2, y: view.y + view.height / 2 };

  // A swipe up and to the left, starting on the (unselected) image: the page moves, nothing is selected.
  const before = await scrollOffset(page);
  await swipe(page, middle.x, middle.y, -120, -120);
  await expect.poll(async () => (await scrollOffset(page)).left).toBeGreaterThan(before.left + 50);
  expect((await scrollOffset(page)).top).toBeGreaterThan(before.top + 50);
  await expect(selectedOutline(page)).toHaveCount(0);

  // A tap selects the image under it.
  await page.touchscreen.tap(middle.x, middle.y);
  await expect(selectedOutline(page)).toHaveAttribute('data-kind', 'image');

  // Now a finger on it drags the image, not the page.
  const held = await restingOffset(page);
  const box = (await selectedOutline(page).boundingBox())!;
  await swipe(page, middle.x, middle.y, -60, -60);
  await expect.poll(async () => (await selectedOutline(page).boundingBox({ timeout: 1_000 }).catch(() => null))?.x ?? box.x, { timeout: 30_000 }).not.toBe(box.x);
  expect(await scrollOffset(page)).toEqual(held);
});

test('at 412 px the save status sits beside Save on one line, and Organize’s Add PDFs is as tall as its neighbours', async ({ page }) => {
  // Spanish: its "Cambios sin guardar." is the longer status, as reported.
  await page.goto('/es/images-to-pdf');
  await expect(page.locator('main.app')).toHaveAttribute('data-engine', 'ready', { timeout: 30_000 });
  await page.getByLabel('Elegir imágenes').setInputFiles([{ name: 'foto.png', mimeType: 'image/png', buffer: buildPng(300, 400, [20, 120, 200]) }]);
  await page.getByRole('button', { name: 'Crear PDF' }).click();
  await expect(page.locator('.page-card').first()).toBeVisible({ timeout: 30_000 });

  // Organize: Add PDFs against the Pages/Documents switch beside it.
  const add = page.locator('.organize__toolbar .file-picker');
  const views = page.locator('.organize__toolbar .view-switch');
  const addBox = (await add.boundingBox())!;
  const viewsBox = (await views.boundingBox())!;
  expect(Math.abs(addBox.height - viewsBox.height)).toBeLessThanOrEqual(1);
  expect(Math.abs(addBox.y - viewsBox.y)).toBeLessThanOrEqual(1);
  // Its label in the middle, top to bottom.
  const label = await add.evaluate((node) => {
    const range = document.createRange();
    range.selectNodeContents(node.firstChild!);
    const text = range.getBoundingClientRect();
    return text.top + text.height / 2;
  });
  expect(Math.abs(label - (addBox.y + addBox.height / 2))).toBeLessThanOrEqual(2);

  // Edit: the bar holds Open, Save, the status and the zoom; the status must not run into Save.
  await page.getByRole('navigation', { name: 'Modos' }).getByRole('link', { name: 'Editar', exact: true }).click();
  const bar = page.locator('.workspace[data-active="true"] .workspace__bar');
  const status = bar.locator('> .status-line');
  await expect(status).toHaveText('Cambios sin guardar.');
  await expect(bar.locator('.workspace__screen-tools')).toBeVisible();
  const save = bar.locator('> .save-button');
  const saveBox = (await save.boundingBox())!;
  const statusBox = (await status.boundingBox())!;
  expect(statusBox.x).toBeGreaterThanOrEqual(saveBox.x + saveBox.width);
  // Save's label fits inside it, and the status is one line.
  expect(await save.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
  const lineHeight = await status.evaluate((node) => parseFloat(getComputedStyle(node).lineHeight) || 1.5 * parseFloat(getComputedStyle(node).fontSize));
  expect(statusBox.height).toBeLessThan(lineHeight * 1.5);
  expect((await bar.boundingBox())!.height).toBeLessThanOrEqual(48);
});

test('at 360 px a double tap selects a word, and the toolbar by it fits the screen and marks it up', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await loadApp(page);
  const spec: PageSpec = { widthPt: 612, heightPt: 792, lines: ['Hello Vitela'] };
  await openBytes(page, 'words.pdf', buildPdf([spec]));
  const slot = (await pageSlot(page, 1).boundingBox())!;
  const scale = slot.width / spec.widthPt;
  const word = { x: slot.x + 95 * scale, y: slot.y + (spec.heightPt - lineBaseline(spec, 0) - 6) * scale };
  await page.touchscreen.tap(word.x, word.y);
  await page.touchscreen.tap(word.x, word.y);

  const toolbar = selectionToolbar(page);
  await expect(toolbar).toBeVisible();
  const box = (await toolbar.boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(360);
  for (const button of await toolbar.getByRole('button').all()) expect((await button.boundingBox())!.height).toBeGreaterThanOrEqual(40);
  await toolbar.getByRole('button', { name: 'Highlight' }).tap();
  await expect(page.locator('.annotation-layer [data-kind="highlight"]')).toHaveCount(1);
  await expect(toolbar).toHaveCount(0);
});

test('at 360 px a long press on the selected word opens its menu, whole on the screen, and lifting the finger changes nothing', async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await loadApp(page);
  const spec: PageSpec = { widthPt: 612, heightPt: 792, lines: ['Hello Vitela'] };
  await openBytes(page, 'press.pdf', buildPdf([spec]));
  const slot = (await pageSlot(page, 1).boundingBox())!;
  const scale = slot.width / spec.widthPt;
  const word = { x: slot.x + 95 * scale, y: slot.y + (spec.heightPt - lineBaseline(spec, 0) - 6) * scale };
  await page.touchscreen.tap(word.x, word.y);
  await page.touchscreen.tap(word.x, word.y);
  const toolbar = selectionToolbar(page);
  await expect(toolbar).toBeVisible();

  const cdp = await page.context().newCDPSession(page);
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [word] });
  // Held past a long press. The gesture itself is the system's, not the test browser's: its event is sent by hand.
  await page.waitForTimeout(700);
  await pageSlot(page, 1)
    .locator('.text-layer')
    .evaluate((layer, { x, y }) => {
      layer.dispatchEvent(new PointerEvent('contextmenu', { bubbles: true, cancelable: true, clientX: x, clientY: y, pointerType: 'touch' }));
    }, word);
  const menu = selectionMenu(page);
  await expect(menu).toBeVisible();
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await cdp.detach();
  await expect(page.locator('.text-selection')).toHaveCount(1);
  await expect(toolbar).toHaveCount(0);
  const box = (await menu.boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(360);

  await menu.getByRole('menuitem', { name: 'Highlight' }).tap();
  await expect(page.locator('.annotation-layer [data-kind="highlight"]')).toHaveCount(1);
  await expect(menu).toHaveCount(0);
});
