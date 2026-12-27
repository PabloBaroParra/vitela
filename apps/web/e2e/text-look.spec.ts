// The size and the colour of text already on the page, changed from the
// tools panel in "Edit content": each change is one undo step, the text stays
// selected, and the saved file has it, read back by opening it again. A whole
// paragraph changes as one text; text that cannot change says why. On a
// 360 px screen a finger reaches the controls, in both languages.

import { expect, test, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { closeOtherTabs, goToMode, loadApp, openBytes, pageSlot, toolButton } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
const PAGE: PageSpec = { widthPt: 612, heightPt: 792, lines: ['First of two', 'and the second'], hiddenLine: 'Behind a scan' };
/** A point on each line as drawn, near its start and just over its baseline: still on it at any size. */
const lineAt = (row: number) => [80, 792 - lineBaseline(PAGE, row) - 4] as const;
const HIDDEN = lineAt(3);
const FIRST = 'Text “First of two” selected on page 1.';
const SECOND = 'Text “and the second” selected on page 1.';

const mode = (page: Page) => page.getByRole('group', { name: 'Edit content' });
const status = (page: Page) => mode(page).getByRole('status');
const layer = (page: Page) => pageSlot(page, 1).locator('.content-layer');
const selected = (page: Page) => layer(page).locator('.content-outline[data-state="selected"]');
const size = (page: Page) => page.getByRole('textbox', { name: 'Size of the selected text, in points' });
const colour = (page: Page, name: string) => page.getByRole('group', { name: `Colour of the selected text: ${name}` });
const whole = (page: Page) => page.getByRole('checkbox', { name: 'Whole paragraph' });
const undo = (page: Page) => page.getByRole('toolbar', { name: 'History', exact: true }).getByRole('button', { name: 'Undo', exact: true });
const ready = (page: Page) => expect(layer(page)).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });

async function enterMode(page: Page): Promise<void> {
  await goToMode(page, 'Edit');
  await expect(toolButton(page, 'Edit content')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
  await ready(page);
}

/** Clicks the drawn point until the status says `said`. */
async function select(page: Page, [x, y]: readonly [number, number], said: string | RegExp): Promise<void> {
  await expect(async () => {
    const slot = (await pageSlot(page, 1).boundingBox())!;
    await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
    await expect(status(page)).toHaveText(said, { timeout: 2_000 });
  }).toPass({ timeout: 30_000 });
}

/** The size and the colour the panel shows, once it may change them. */
async function shows(page: Page, points: string, hex: string): Promise<void> {
  await expect(size(page)).toHaveValue(points, { timeout: 30_000 });
  await expect(size(page)).toBeEditable({ timeout: 30_000 });
  await expect(colour(page, hex)).toBeVisible({ timeout: 30_000 });
}

async function reopen(page: Page): Promise<void> {
  const { bytes } = await saveAsDownload(page);
  await openBytes(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
  await enterMode(page);
}

test.describe('the look of text on the page', () => {
  test.beforeEach(async ({ page }) => {
    await loadApp(page);
    await openBytes(page, 'look.pdf', buildPdf([PAGE]));
    await enterMode(page);
  });

  test('a size and a colour are one step each, leave the text selected, and are in the saved file', async ({ page }) => {
    await select(page, lineAt(0), FIRST);
    await shows(page, '18', '#333333');
    const before = (await selected(page).boundingBox())!;
    await size(page).fill('27');
    await size(page).press('Enter');
    await shows(page, '27', '#333333');
    await expect(status(page)).toHaveText('Text changed.');
    await expect(size(page)).toBeFocused();
    await expect(selected(page)).toHaveCount(1);
    expect((await selected(page).boundingBox())!.width).toBeGreaterThan(before.width * 1.4);

    const red = colour(page, '#333333').getByRole('button', { name: 'Red', exact: true });
    await red.click();
    await shows(page, '27', '#DC2828');
    await expect(colour(page, '#DC2828').getByRole('button', { name: 'Red', exact: true })).toBeFocused();
    // Any colour, from the browser's own picker.
    await colour(page, '#DC2828').getByLabel('Other colour').fill('#304050');
    await shows(page, '27', '#304050');

    await undo(page).click();
    await ready(page);
    await select(page, lineAt(0), FIRST);
    await shows(page, '27', '#DC2828');
    await reopen(page);
    await select(page, lineAt(0), FIRST);
    await shows(page, '27', '#DC2828');
    await select(page, lineAt(1), SECOND);
    await shows(page, '18', '#333333');
  });

  test('one undo takes each change back', async ({ page }) => {
    await select(page, lineAt(0), FIRST);
    await shows(page, '18', '#333333');
    await page.getByRole('button', { name: 'Larger text' }).click();
    await shows(page, '19', '#333333');
    await colour(page, '#333333').getByRole('button', { name: 'Blue', exact: true }).click();
    await shows(page, '19', '#1E64E6');
    await undo(page).click();
    await ready(page);
    await select(page, lineAt(0), FIRST);
    await shows(page, '19', '#333333');
    await undo(page).click();
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
    await ready(page);
    await select(page, lineAt(0), FIRST);
    await shows(page, '18', '#333333');
  });

  test('a size still typed goes in before the text is dragged, which stays selected', async ({ page }) => {
    await select(page, lineAt(0), FIRST);
    await shows(page, '18', '#333333');
    const before = (await selected(page).boundingBox())!;
    await size(page).fill('24');
    const slot = (await pageSlot(page, 1).boundingBox())!;
    const [x, y] = [slot.x + lineAt(0)[0] * SCALE, slot.y + lineAt(0)[1] * SCALE];
    await page.mouse.move(x, y);
    await page.mouse.down();
    await page.mouse.move(x + 90, y + 200, { steps: 4 });
    await page.mouse.up();
    // Both landed: larger, and where it was dragged to.
    await expect.poll(async () => (await selected(page).boundingBox())?.x ?? 0, { timeout: 30_000 }).toBeGreaterThan(before.x + 80);
    await shows(page, '24', '#333333');
    await expect(selected(page)).toHaveCount(1);
    await expect(status(page)).toHaveText('Text changed.');
    // Two steps, no more.
    await undo(page).click();
    await ready(page);
    await undo(page).click();
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
  });

  test('a whole paragraph changes as one text, in one step', async ({ page }) => {
    await select(page, lineAt(0), FIRST);
    await whole(page).check();
    await shows(page, '18', '#333333');
    await size(page).fill('12,5');
    await size(page).press('Enter');
    await shows(page, '12.5', '#333333');
    await expect(whole(page)).toBeChecked();
    await colour(page, '#333333').getByRole('button', { name: 'Green', exact: true }).click();
    await shows(page, '12.5', '#14963C');

    await reopen(page);
    await select(page, lineAt(0), FIRST);
    await whole(page).check();
    // Both lines: what differed would read “Mixed”.
    await shows(page, '12.5', '#14963C');
  });

  test('Ctrl+Z in the picker takes back the colour just picked, and nothing else', async ({ page }) => {
    await select(page, lineAt(0), FIRST);
    await shows(page, '18', '#333333');
    const picker = page.getByLabel('Other colour');
    await picker.fill('#304050');
    await picker.press('ControlOrMeta+Z');
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
    await expect(page.getByText('The page changed before')).toHaveCount(0);
    await expect(page.getByRole('toolbar', { name: 'History', exact: true }).getByRole('button', { name: 'Redo', exact: true })).not.toHaveAttribute('aria-disabled', 'true');
    await ready(page);
    await select(page, lineAt(0), FIRST);
    await shows(page, '18', '#333333');
  });

  test('a size typed goes to its text when a Ctrl+click adds another, and both stay selected', async ({ page }) => {
    await select(page, lineAt(0), FIRST);
    await shows(page, '18', '#333333');
    await size(page).fill('21');
    const slot = (await pageSlot(page, 1).boundingBox())!;
    const [x, y] = lineAt(1);
    await page.keyboard.down('ControlOrMeta');
    await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
    await page.keyboard.up('ControlOrMeta');
    await expect(selected(page)).toHaveCount(2, { timeout: 30_000 });
    // 21 and 18.
    await expect(size(page)).toHaveAttribute('placeholder', 'Mixed', { timeout: 30_000 });
    await select(page, lineAt(0), FIRST);
    await shows(page, '21', '#333333');
    await select(page, lineAt(1), SECOND);
    await shows(page, '18', '#333333');
  });

  test('text that cannot change says why, and a wrong size is put back', async ({ page }) => {
    await select(page, HIDDEN, /^Text “Behind a scan” selected/);
    await expect(mode(page).getByText('This text is invisible, like the text behind a scanned page, so its look cannot be changed.')).toBeVisible({ timeout: 30_000 });
    await expect(size(page)).not.toBeEditable();
    await select(page, lineAt(0), FIRST);
    await shows(page, '18', '#333333');
    await size(page).fill('5000');
    await size(page).press('Enter');
    await expect(page.getByText('Text size is a number of points from 1 to 1000. The field was put back.')).toBeVisible();
    await shows(page, '18', '#333333');
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  });
});

for (const { locale, modes, edit, sizeName, up, whole: wholeName, red, colorName } of [
  { locale: 'en-US', modes: 'Modes', edit: 'Edit', sizeName: 'Size of the selected text, in points', up: 'Larger text', whole: 'Whole paragraph', red: 'Red', colorName: 'Colour of the selected text' },
  { locale: 'es-ES', modes: 'Modos', edit: 'Editar', sizeName: 'Tamaño del texto seleccionado, en puntos', up: 'Texto más grande', whole: 'Todo el párrafo', red: 'Rojo', colorName: 'Color del texto seleccionado' },
]) {
  test.describe(`with a finger, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('the controls fit a 360 px screen and work', async ({ page }) => {
      await loadApp(page);
      await page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'phone.pdf', mimeType: 'application/pdf', buffer: buildPdf([PAGE]) });
      await expect(pageSlot(page, 1)).toBeVisible({ timeout: 30_000 });
      await page.getByRole('navigation', { name: modes }).getByRole('link', { name: edit, exact: true }).click();
      await ready(page);
      const slot = (await pageSlot(page, 1).boundingBox())!;
      const scale = slot.width / PAGE.widthPt;
      await page.touchscreen.tap(slot.x + 95 * scale, slot.y + lineAt(0)[1] * scale);
      await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
      await page.locator('.viewer-toolbar__toggle[aria-controls]').last().tap();

      const card = page.locator('.text-look');
      const field = card.getByRole('textbox', { name: sizeName });
      await expect(field).toHaveValue('18', { timeout: 30_000 });
      await expect(card.getByRole('checkbox', { name: wholeName })).toBeVisible({ timeout: 30_000 });
      for (const control of await card.locator('button, input').all()) {
        await control.scrollIntoViewIfNeeded();
        const box = (await control.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(360);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
      await card.getByRole('button', { name: up }).tap();
      await expect(field).toHaveValue('19');
      await expect(field).toBeEditable({ timeout: 30_000 });
      await card.getByRole('button', { name: red, exact: true }).tap();
      await expect(card.getByRole('group', { name: `${colorName}: #DC2828` })).toBeVisible({ timeout: 30_000 });
    });
  });
}
