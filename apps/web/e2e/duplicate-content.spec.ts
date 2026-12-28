// Duplicating what is selected in "Edit content", with Ctrl+D and from its
// buttons: the copy lands ten points right and down as drawn, is selected,
// is one undo step and is in the saved file, read back by opening it again —
// also on a turned page whose box does not start at 0,0, where it stays on
// the page. What was copied to the clipboard before still pastes. On a 360 px
// screen a finger reaches the buttons, in both languages.

import { expect, test, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { closeOtherTabs, goToMode, loadApp, openBytes, pageSlot, toolButton } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
const PAGE: PageSpec = {
  widthPt: 612,
  heightPt: 792,
  lines: ['Copy me'],
  images: [[300, 560, 100, 50]],
  paths: [{ box: [420, 400, 60, 40] }],
};
/** A point on the line, the image and the shape as drawn. */
const LINE = [82, 792 - lineBaseline(PAGE, 0) - 6] as const;
const IMAGE = [350, 792 - 585] as const;
const SHAPE = [450, 792 - 420] as const;

const mode = (page: Page) => page.getByRole('group', { name: 'Edit content' });
const status = (page: Page) => mode(page).getByRole('status');
const layer = (page: Page) => pageSlot(page, 1).locator('.content-layer');
const selected = (page: Page) => layer(page).locator('.content-outline[data-state="selected"]');
const toolbar = (page: Page, name: string) => page.getByRole('toolbar', { name, exact: true });
const duplicateIn = (page: Page, name: string) => toolbar(page, name).getByRole('button', { name: 'Duplicate', exact: true });
const history = (page: Page, name: 'Undo' | 'Redo') => toolbar(page, 'History').getByRole('button', { name, exact: true });
const undoDisabled = (page: Page) => expect(history(page, 'Undo')).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
const DONE = 'Duplicated 1 item.';

async function enterMode(page: Page): Promise<void> {
  await goToMode(page, 'Edit');
  await expect(toolButton(page, 'Edit content')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
}

async function start(page: Page, bytes: Buffer): Promise<void> {
  await loadApp(page);
  await openBytes(page, 'duplicate.pdf', bytes);
  await enterMode(page);
}

/** Clicks the drawn point until the status says `said`. */
async function select(page: Page, [x, y]: readonly [number, number], said: string): Promise<void> {
  await expect(async () => {
    const slot = (await pageSlot(page, 1).boundingBox())!;
    await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
    await expect(status(page)).toHaveText(said, { timeout: 2_000 });
  }).toPass({ timeout: 30_000 });
}

/** The one selected item's kind and drawn box, in points, once the page is read. */
async function selectedBox(page: Page) {
  await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
  const [slot, box] = [(await pageSlot(page, 1).boundingBox())!, (await selected(page).boundingBox())!];
  return {
    kind: await selected(page).getAttribute('data-kind'),
    left: (box.x - slot.x) / SCALE,
    top: (box.y - slot.y) / SCALE,
    right: (box.x + box.width - slot.x) / SCALE,
    bottom: (box.y + box.height - slot.y) / SCALE,
  };
}

type Box = Awaited<ReturnType<typeof selectedBox>>;
function expectStep(before: Box, after: Box, dx: number, dy: number) {
  expect(after.kind).toBe(before.kind);
  expect(Math.abs(after.left - before.left - dx)).toBeLessThan(0.6);
  expect(Math.abs(after.top - before.top - dy)).toBeLessThan(0.6);
}

/** How many items of each kind a marquee round the line and the image gathers, their copies included. */
async function countKinds(page: Page): Promise<Record<string, number>> {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.move(slot.x + 50 * SCALE, slot.y + 125 * SCALE);
  await page.mouse.down();
  await page.mouse.move(slot.x + 300 * SCALE, slot.y + 200 * SCALE, { steps: 3 });
  await page.mouse.move(slot.x + 560 * SCALE, slot.y + 270 * SCALE, { steps: 3 });
  await page.mouse.up();
  await expect(status(page)).toContainText('selected on page 1.', { timeout: 30_000 });
  const kinds = await selected(page).evaluateAll((nodes) => nodes.map((node) => node.getAttribute('data-kind')!));
  return Object.fromEntries([...new Set(kinds)].sort().map((kind) => [kind, kinds.filter((other) => other === kind).length]));
}

test('Ctrl+D copies a line, the image’s button copies the image; each is one step, and the saved file has both copies', async ({ page }) => {
  await start(page, buildPdf([PAGE]));
  await select(page, LINE, 'Text “Copy me” selected on page 1.');
  const line = await selectedBox(page);
  await page.keyboard.press('ControlOrMeta+D');
  await expect(status(page)).toHaveText(DONE, { timeout: 30_000 });
  expectStep(line, await selectedBox(page), 10, 10);
  // One undo takes the copy away, and nothing else was recorded.
  await history(page, 'Undo').click();
  await undoDisabled(page);
  await history(page, 'Redo').click();
  await expect(history(page, 'Undo')).not.toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });

  await select(page, IMAGE, 'Image selected on page 1.');
  const image = await selectedBox(page);
  await duplicateIn(page, 'Image').click();
  await expect(status(page)).toHaveText(DONE, { timeout: 30_000 });
  // One image alone is selected as a click selects it: its toolbar is back.
  await expect(duplicateIn(page, 'Image')).toBeEnabled({ timeout: 30_000 });
  expectStep(image, await selectedBox(page), 10, 10);
  // Again, with the keys: on from the copy.
  await page.keyboard.press('ControlOrMeta+D');
  await expect(async () => expectStep(image, await selectedBox(page), 20, 20)).toPass({ timeout: 30_000 });
  await history(page, 'Undo').click();
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
  expect(await countKinds(page)).toEqual({ image: 2, run: 2 });

  const { bytes } = await saveAsDownload(page);
  await openBytes(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
  await enterMode(page);
  expect(await countKinds(page)).toEqual({ image: 2, run: 2 });
});

test('the line’s and the shape’s buttons, and the status row’s for a group, copy them too', async ({ page }) => {
  await start(page, buildPdf([PAGE]));
  await select(page, SHAPE, 'Shape selected on page 1.');
  const shape = await selectedBox(page);
  await duplicateIn(page, 'Shape').click();
  await expect(status(page)).toHaveText(DONE, { timeout: 30_000 });
  expectStep(shape, await selectedBox(page), 10, 10);

  await select(page, LINE, 'Text “Copy me” selected on page 1.');
  const line = await selectedBox(page);
  await duplicateIn(page, 'Text run').click();
  await expect(status(page)).toHaveText(DONE, { timeout: 30_000 });
  expectStep(line, await selectedBox(page), 10, 10);

  // The line, its copy and the image, all at once.
  expect(await countKinds(page)).toEqual({ image: 1, run: 2 });
  const row = mode(page).getByRole('button', { name: 'Duplicate', exact: true });
  await row.click();
  await expect(status(page)).toHaveText('Duplicated 3 items.', { timeout: 30_000 });
  await expect(selected(page)).toHaveCount(3, { timeout: 30_000 });
  await expect(row).toBeFocused();
  await history(page, 'Undo').click();
  await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
  expect(await countKinds(page)).toEqual({ image: 1, run: 2 });
});

test('the clipboard still pastes what was copied before', async ({ page }) => {
  await start(page, buildPdf([PAGE]));
  await select(page, LINE, 'Text “Copy me” selected on page 1.');
  await page.keyboard.press('ControlOrMeta+C');
  await expect(status(page)).toHaveText(/^Copied 1 item\./, { timeout: 30_000 });
  await select(page, IMAGE, 'Image selected on page 1.');
  await page.keyboard.press('ControlOrMeta+D');
  await expect(status(page)).toHaveText(DONE, { timeout: 30_000 });
  await expect(duplicateIn(page, 'Image')).toBeEnabled({ timeout: 30_000 });

  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.move(slot.x + 100 * SCALE, slot.y + 300 * SCALE);
  await page.keyboard.press('ControlOrMeta+V');
  await expect(status(page)).toHaveText('Pasted on page 1. Drag it into place.', { timeout: 30_000 });
  const pasted = await selectedBox(page);
  expect(pasted.kind).toBe('run');
  expect(Math.abs(pasted.left - 100)).toBeLessThan(1);
});

test('on a turned page whose box starts at 9,9 the copy goes right and down as drawn, and stays on the page', async ({ page }) => {
  // 783 × 603 as drawn; drawn (x, y) is PDF (9 + y, 9 + x). The image ends 5 pt from its right edge.
  const source = buildPdf([{ widthPt: 612, heightPt: 792, rotate: 90, images: [[109, 687, 50, 100]] }]).toString('latin1');
  const moved = source.replace(/\/MediaBox\s*\[0 0 /, (box) => box.replace('0 0 ', '9 9 '));
  expect(moved).not.toBe(source);
  await start(page, Buffer.from(moved, 'latin1'));
  await select(page, [728, 125], 'Image selected on page 1.');
  const image = await selectedBox(page);
  expect(Math.abs(image.right - 778)).toBeLessThan(1);

  await page.keyboard.press('ControlOrMeta+D');
  await expect(status(page)).toHaveText(DONE, { timeout: 30_000 });
  await expect(duplicateIn(page, 'Image')).toBeEnabled({ timeout: 30_000 });
  const copy = await selectedBox(page);
  expectStep(image, copy, 5, 10);
  expect(copy.right).toBeLessThanOrEqual(783.6);

  const { bytes } = await saveAsDownload(page);
  await openBytes(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
  await enterMode(page);
  // Under the original's foot, where only the copy is.
  await select(page, [728, 157], 'Image selected on page 1.');
  expectStep(image, await selectedBox(page), 5, 10);
});

for (const { locale, modes, edit, names, run } of [
  { locale: 'en-US', modes: 'Modes', edit: 'Edit', names: { duplicate: 'Duplicate', mode: 'Edit content', paragraph: 'Edit paragraph' }, run: 'Text run' },
  { locale: 'es-ES', modes: 'Modos', edit: 'Editar', names: { duplicate: 'Duplicar', mode: 'Editar contenido', paragraph: 'Editar párrafo' }, run: 'Fragmento de texto' },
]) {
  test.describe(`with a finger, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('the toolbar over a paragraph’s line fits a 360 px screen, Duplicate in reach, and so does the status row’s', async ({ page }) => {
      await loadApp(page);
      const spec: PageSpec = { widthPt: 612, heightPt: 792, lines: ['A line of a paragraph', 'and the one under it'] };
      await page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'phone.pdf', mimeType: 'application/pdf', buffer: buildPdf([spec]) });
      await expect(pageSlot(page, 1)).toBeVisible({ timeout: 30_000 });
      await page.getByRole('navigation', { name: modes }).getByRole('link', { name: edit, exact: true }).click();
      await expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
      const slot = (await pageSlot(page, 1).boundingBox())!;
      const scale = slot.width / spec.widthPt;
      await page.touchscreen.tap(slot.x + 95 * scale, slot.y + (792 - lineBaseline(spec, 0) - 6) * scale);

      const bar = toolbar(page, run);
      await expect(bar).toBeVisible();
      const control = bar.getByRole('button', { name: names.duplicate, exact: true });
      const line = (await selected(page).boundingBox())!;
      // Edit paragraph joins it once the paragraph is read, and may take it to a second row.
      await expect(bar.getByRole('button', { name: names.paragraph, exact: true })).toBeVisible({ timeout: 30_000 });
      await expect(async () => {
        const outer = (await bar.boundingBox())!;
        const reach = (await control.boundingBox())!;
        expect(outer.x).toBeGreaterThanOrEqual(0);
        expect(outer.x + outer.width).toBeLessThanOrEqual(360);
        expect(reach.x).toBeGreaterThanOrEqual(outer.x);
        expect(reach.x + reach.width).toBeLessThanOrEqual(outer.x + outer.width);
        // It covers nothing of the line it belongs to.
        expect(outer.y + outer.height <= line.y || outer.y >= line.y + line.height).toBe(true);
      }).toPass({ timeout: 5_000 });
      const box = (await control.boundingBox())!;
      await page.touchscreen.tap(box.x + box.width / 2, box.y + box.height / 2);
      await expect.poll(async () => (await selected(page).boundingBox({ timeout: 1_000 }).catch(() => null))?.x ?? 0, { timeout: 30_000 }).toBeGreaterThan(line.x + 1);

      // The copy is held as a paste, with no toolbar until it is pressed: the panel's row has the button.
      await page.locator('.viewer-toolbar__toggle[aria-controls]').last().tap();
      const row = page.getByRole('group', { name: names.mode, exact: true }).getByRole('button', { name: names.duplicate, exact: true });
      await row.scrollIntoViewIfNeeded();
      const reach = (await row.boundingBox())!;
      expect(reach.x).toBeGreaterThanOrEqual(0);
      expect(reach.x + reach.width).toBeLessThanOrEqual(360);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
    });
  });
}
