// What is painted over what, changed from the tools panel in "Edit content":
// of two images that overlap, the one sent back is seen under the other, it
// stays selected, one undo takes it back, and the saved file has it, read back
// by opening it again. A group goes together, with the keys. At the ends the
// buttons are off and say why. On a 360 px screen a finger reaches them, in
// both languages.

import { expect, test, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { closeOtherTabs, goToMode, loadApp, openBytes, pageSlot, toolButton } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
/** Two images, red on their left and blue on their right: the second, up and to the right, is over the first. */
const PAGE: PageSpec = { widthPt: 612, heightPt: 792, lines: ['Beside them'], images: [[300, 500, 200, 100], [350, 550, 200, 100]] };
/** Where they overlap, as drawn: blue in the first, red in the second. */
const OVERLAP = [425, 792 - 575] as const;
/** Points on one of them only, and on the line. */
const UNDER = [320, 792 - 520] as const;
const OVER = [530, 792 - 630] as const;
const LINE = [82, 792 - lineBaseline(PAGE, 0) - 6] as const;
const IMAGE = 'Image selected on page 1.';

type Way = 'Bring to front' | 'Bring forward' | 'Send backward' | 'Send to back';
const mode = (page: Page) => page.getByRole('group', { name: 'Edit content' });
const status = (page: Page) => mode(page).getByRole('status');
const layer = (page: Page) => pageSlot(page, 1).locator('.content-layer');
const selected = (page: Page) => layer(page).locator('.content-outline[data-state="selected"]');
const way = (page: Page, name: Way) => page.getByRole('group', { name: 'Order', exact: true }).getByRole('button', { name, exact: true });
const history = (page: Page, name: 'Undo' | 'Redo') => page.getByRole('toolbar', { name: 'History', exact: true }).getByRole('button', { name, exact: true });

/** Waits until exactly `on` of the four are on. */
async function offers(page: Page, on: readonly Way[]): Promise<void> {
  for (const name of ['Bring to front', 'Bring forward', 'Send backward', 'Send to back'] as const) {
    const off = expect(way(page, name));
    await (on.includes(name) ? off.not : off).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
  }
}

/** Waits until the page is painted red or blue where the images overlap. */
async function seen(page: Page, colour: 'red' | 'blue'): Promise<void> {
  const read = () =>
    pageSlot(page, 1)
      .locator('canvas.page-canvas')
      .evaluate((node, [x, y, width]) => {
        const canvas = node as HTMLCanvasElement;
        const scale = canvas.width / width;
        const [r, , b] = canvas.getContext('2d')!.getImageData(Math.round(x * scale), Math.round(y * scale), 1, 1).data;
        return r! > 200 && b! < 60 ? 'red' : b! > 200 && r! < 60 ? 'blue' : `${r}, ${b}`;
      }, [...OVERLAP, PAGE.widthPt] as const);
  await expect.poll(read, { timeout: 30_000 }).toBe(colour);
}

async function enterMode(page: Page): Promise<void> {
  await goToMode(page, 'Edit');
  await expect(toolButton(page, 'Edit content')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
}

async function clickAt(page: Page, [x, y]: readonly [number, number]): Promise<void> {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
}

/** Clicks the drawn point until the status says `said`. */
async function select(page: Page, point: readonly [number, number], said: string): Promise<void> {
  await expect(async () => {
    await clickAt(page, point);
    await expect(status(page)).toHaveText(said, { timeout: 2_000 });
  }).toPass({ timeout: 30_000 });
}

test.describe('the order of what is on the page', () => {
  test.beforeEach(async ({ page }) => {
    await loadApp(page);
    await openBytes(page, 'order.pdf', buildPdf([PAGE]));
    await enterMode(page);
  });

  test('the image sent back is under the other: one step, still selected, and in the saved file', async ({ page }) => {
    await seen(page, 'red');
    await select(page, OVER, IMAGE);
    // In front of everything already.
    await offers(page, ['Send backward', 'Send to back']);
    const before = (await selected(page).boundingBox())!;
    await way(page, 'Send to back').click();
    await expect(status(page)).toHaveText('Sent to back.', { timeout: 30_000 });
    await seen(page, 'blue');
    await offers(page, ['Bring to front', 'Bring forward']);
    await expect(way(page, 'Send to back')).toBeFocused();
    await expect(selected(page)).toHaveCount(1);
    const after = (await selected(page).boundingBox())!;
    expect(Math.abs(after.x - before.x)).toBeLessThan(1);
    expect(Math.abs(after.y - before.y)).toBeLessThan(1);

    await history(page, 'Undo').click();
    await seen(page, 'red');
    await expect(history(page, 'Undo')).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
    await history(page, 'Redo').click();
    await seen(page, 'blue');

    const { bytes } = await saveAsDownload(page);
    await openBytes(page, 'saved.pdf', bytes);
    await closeOtherTabs(page, 'saved.pdf');
    await enterMode(page);
    await seen(page, 'blue');
    await select(page, OVER, IMAGE);
    await offers(page, ['Bring to front', 'Bring forward']);
  });

  test('at an end the button is off, says why, and changes nothing', async ({ page }) => {
    await select(page, UNDER, IMAGE);
    // The text and the rest of the page are painted before it, and do not touch it.
    await offers(page, ['Bring to front', 'Bring forward', 'Send to back']);
    await expect(way(page, 'Send backward')).toHaveAttribute('title', 'Send backward: Nothing below it overlaps it.');
    // Off, but still there to press.
    await way(page, 'Send backward').click({ force: true });
    await expect(status(page)).toHaveText('Nothing below it overlaps it.');
    await expect(history(page, 'Undo')).toHaveAttribute('aria-disabled', 'true');
    await way(page, 'Bring forward').click();
    await expect(status(page)).toHaveText('Brought forward.', { timeout: 30_000 });
    await seen(page, 'blue');
    await offers(page, ['Send backward', 'Send to back']);
  });

  test('several items go together with the keys, and stay selected', async ({ page }) => {
    await select(page, OVER, IMAGE);
    await page.keyboard.down('Shift');
    await clickAt(page, LINE);
    await page.keyboard.up('Shift');
    await expect(selected(page)).toHaveCount(2, { timeout: 30_000 });
    // The other image is painted between the two: neither over nor under both.
    await offers(page, ['Bring to front', 'Send to back']);
    await page.keyboard.press('Control+Shift+BracketLeft');
    await expect(status(page)).toHaveText('Sent to back.', { timeout: 30_000 });
    await seen(page, 'blue');
    await offers(page, ['Bring to front', 'Bring forward']);
    await expect(selected(page)).toHaveCount(2);
    await page.keyboard.press('Control+BracketRight');
    await expect(status(page)).toHaveText('Brought forward.', { timeout: 30_000 });
    await seen(page, 'red');
    await expect(selected(page)).toHaveCount(2, { timeout: 30_000 });
    // A step each.
    await history(page, 'Undo').click();
    await seen(page, 'blue');
    await history(page, 'Undo').click();
    await seen(page, 'red');
    await expect(history(page, 'Undo')).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
  });
});

for (const { locale, modes, edit, order, back, done } of [
  { locale: 'en-US', modes: 'Modes', edit: 'Edit', order: 'Order', back: 'Send to back', done: 'Sent to back.' },
  { locale: 'es-ES', modes: 'Modos', edit: 'Editar', order: 'Orden', back: 'Enviar al fondo', done: 'Se envió al fondo.' },
]) {
  test.describe(`with a finger, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('the order’s buttons fit a 360 px screen and work', async ({ page }) => {
      await loadApp(page);
      await page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'phone.pdf', mimeType: 'application/pdf', buffer: buildPdf([PAGE]) });
      await expect(pageSlot(page, 1)).toBeVisible({ timeout: 30_000 });
      await page.getByRole('navigation', { name: modes }).getByRole('link', { name: edit, exact: true }).click();
      await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
      const slot = (await pageSlot(page, 1).boundingBox())!;
      const scale = slot.width / PAGE.widthPt;
      await page.touchscreen.tap(slot.x + OVER[0] * scale, slot.y + OVER[1] * scale);
      await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
      await page.locator('.viewer-toolbar__toggle[aria-controls]').last().tap();

      const card = page.getByRole('group', { name: order, exact: true });
      const buttons = card.getByRole('button');
      await expect(buttons).toHaveCount(4, { timeout: 30_000 });
      for (const button of await buttons.all()) {
        await button.scrollIntoViewIfNeeded();
        const box = (await button.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(360);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
      const button = card.getByRole('button', { name: back, exact: true });
      await expect(button).not.toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
      await button.tap();
      await expect(page.locator('.content-status').getByRole('status')).toHaveText(done, { timeout: 30_000 });
      await seen(page, 'blue');
    });
  });
}
