// The space between the letters of text already on the page, changed from the
// tools panel in "Edit content": of a line and of a whole paragraph, wider and
// closer than the font has them. Each change is one undo step, and the saved
// file has it, read back by opening it again. On a 360 px screen a finger
// reaches the controls, in both languages.

import { expect, test, type Page } from '@playwright/test';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { loadApp, openBytes, pageSlot } from './support';
import { enterMode, letters, ready, reopen, SCALE, select, selected, status, undo, whole } from './textLook';

const PAGE: PageSpec = { widthPt: 612, heightPt: 792, lines: ['A first line of it all', 'and then a second line of it', 'the end'] };
/** A point on a line as drawn, near its start: still on it however its letters are spaced. */
const lineAt = (row: number) => [80, 792 - lineBaseline(PAGE, row) - 4] as const;
/** How much wider the first line is drawn for each point between its letters. */
const SPACED = 'A first line of it all'.length * SCALE;
const FIRST = 'Text “A first line of it all” selected on page 1.';
const SECOND = 'Text “and then a second line of it” selected on page 1.';
const WHY = 'Letter spacing is a number of points from -0.2 to 1 times the text size. The field was put back.';

const aligned = (page: Page, name: 'left' | 'Justify') => page.getByRole('group', { name: 'Alignment', exact: true }).getByRole('button', { name });

/** Waits until the selected line is as wide as `holds` wants, and answers how wide: the page is read again after its look is shown. */
async function width(page: Page, holds: (width: number) => boolean): Promise<number> {
  let now = 0;
  const read = async () => holds((now = (await selected(page).boundingBox())?.width ?? 0));
  await expect.poll(read, { timeout: 30_000 }).toBe(true);
  return now;
}

/** Waits until the letters are `points` apart, ready to change. */
async function lettered(page: Page, points: string): Promise<void> {
  await expect(letters(page)).toHaveValue(points, { timeout: 30_000 });
  await expect(letters(page)).toBeEditable({ timeout: 30_000 });
}

async function space(page: Page, typed: string, shown: string): Promise<void> {
  await letters(page).fill(typed);
  await letters(page).press('Enter');
  await lettered(page, shown);
}

/** Takes one step back and picks the first line again. */
async function undoOnce(page: Page): Promise<void> {
  await undo(page).click();
  await ready(page);
  await select(page, lineAt(0), FIRST);
}

test.describe('the letters of text on the page', () => {
  test.beforeEach(async ({ page }) => {
    await loadApp(page);
    await openBytes(page, 'letters.pdf', buildPdf([PAGE]));
    await enterMode(page);
    await select(page, lineAt(0), FIRST);
    await lettered(page, '0');
  });

  test('of a line go apart and closer than the font has them, one undo step each, and are so in the saved file', async ({ page }) => {
    const before = await width(page, (now) => now > 0);
    const by = (points: number) => (now: number) => Math.abs(now - before - points * SPACED) < 3;
    await space(page, '1,5', '1.5');
    await expect(status(page)).toHaveText('Text changed.');
    await expect(letters(page)).toBeFocused();
    await expect(selected(page)).toHaveCount(1);
    await width(page, by(1.5));
    await space(page, '-0.5', '-0.5');
    await width(page, by(-0.5));

    await reopen(page);
    await select(page, lineAt(0), FIRST);
    await lettered(page, '-0.5');
    await select(page, lineAt(1), SECOND);
    await lettered(page, '0');
  });

  test('take each change back with one undo, the steps of a tenth going over zero', async ({ page }) => {
    const before = await width(page, (now) => now > 0);
    // Presses made while a step runs go as one: each waits until the line is drawn as the last one left it.
    const drawn = (points: number) => width(page, (now) => Math.abs(now - before - points * SPACED) < 1);
    await space(page, '0.1', '0.1');
    await drawn(0.1);
    for (const shown of ['0', '-0.1']) {
      await page.getByRole('button', { name: 'Letters closer together' }).click();
      await lettered(page, shown);
      await drawn(Number(shown));
    }
    for (const shown of ['0', '0.1', '0']) {
      await undoOnce(page);
      await lettered(page, shown);
    }
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  });

  test('of a justified paragraph change as one, which stays justified until one line is spaced alone', async ({ page }) => {
    const before = await width(page, (now) => now > 0);
    await whole(page).check();
    await aligned(page, 'Justify').click();
    await expect(aligned(page, 'Justify')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
    await lettered(page, '0');
    const filled = await width(page, (now) => now > before + 20);
    await space(page, '0.5', '0.5');
    await width(page, (now) => now > filled + 5);
    await expect(aligned(page, 'Justify')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });

    // One undo takes the letters back and leaves it justified.
    await undoOnce(page);
    await whole(page).check();
    await lettered(page, '0');
    await expect(aligned(page, 'Justify')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
    await space(page, '0.5', '0.5');

    await reopen(page);
    await select(page, lineAt(0), FIRST);
    await whole(page).check();
    // All its lines: what differed would read “Mixed”.
    await lettered(page, '0.5');
    await expect(aligned(page, 'Justify')).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });

    await whole(page).uncheck();
    await lettered(page, '0.5');
    await space(page, '1', '1');
    await whole(page).check();
    await expect(letters(page)).toHaveAttribute('placeholder', 'Mixed', { timeout: 30_000 });
    await expect(aligned(page, 'Justify')).toHaveAttribute('aria-pressed', 'false');
  });

  test('stay as they were when asked too far, and it says why', async ({ page }) => {
    for (const typed of ['19', '-4']) {
      await space(page, typed, '0');
      await expect(page.getByText(WHY)).toBeVisible({ timeout: 30_000 });
      await expect(selected(page)).toHaveCount(1);
    }
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  });
});

for (const { locale, modes, edit, name, closer, apart } of [
  { locale: 'en-US', modes: 'Modes', edit: 'Edit', name: 'Letter spacing of the selected text, in points', closer: 'Letters closer together', apart: 'Letters further apart' },
  { locale: 'es-ES', modes: 'Modos', edit: 'Editar', name: 'Espacio entre letras del texto seleccionado, en puntos', closer: 'Juntar las letras', apart: 'Separar las letras' },
]) {
  test.describe(`with a finger, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('the letter spacing fits a 360 px screen and works', async ({ page }) => {
      await loadApp(page);
      await page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'phone.pdf', mimeType: 'application/pdf', buffer: buildPdf([PAGE]) });
      await expect(pageSlot(page, 1)).toBeVisible({ timeout: 30_000 });
      await page.getByRole('navigation', { name: modes }).getByRole('link', { name: edit, exact: true }).click();
      await ready(page);
      const slot = (await pageSlot(page, 1).boundingBox())!;
      const scale = slot.width / PAGE.widthPt;
      await page.touchscreen.tap(slot.x + 95 * scale, slot.y + lineAt(0)[1] * scale);
      await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
      const before = await width(page, (now) => now > 0);
      // The line drawn as the steps so far leave it: they are in, and read again.
      const drawn = async (points: number) => {
        await width(page, (now) => Math.abs(now - before - points * PAGE.lines![0]!.length * scale) < 1);
        await expect(field).toHaveValue(String(points));
        await expect(field).toBeEditable({ timeout: 30_000 });
      };
      await page.locator('.viewer-toolbar__toggle[aria-controls]').last().tap();

      const row = page.locator('.text-look__letters');
      const field = row.getByRole('textbox', { name });
      await expect(field).toHaveValue('0', { timeout: 30_000 });
      await expect(field).toBeEditable({ timeout: 30_000 });
      // Its value in sight whole, and − and + in one row with it.
      await field.fill('-0.25');
      expect(await field.evaluate((input) => input.scrollWidth <= input.clientWidth)).toBe(true);
      const tops = await row.locator('button, input').evaluateAll((all) => all.map((control) => control.getBoundingClientRect()).map(({ top, height }) => Math.round(top + height / 2)));
      expect(Math.max(...tops) - Math.min(...tops)).toBeLessThanOrEqual(1);
      for (const control of await row.locator('button, input').all()) {
        await control.scrollIntoViewIfNeeded();
        const box = (await control.boundingBox())!;
        expect(box.x).toBeGreaterThanOrEqual(0);
        expect(box.x + box.width).toBeLessThanOrEqual(360);
      }
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
      await field.press('Enter');
      await drawn(-0.25);
      await row.getByRole('button', { name: closer }).tap();
      await drawn(-0.35);
      await row.getByRole('button', { name: apart }).tap();
      await drawn(-0.25);
      // No press is lost, whenever it lands: two at once, right after another value was entered.
      // Nor do the buttons, or the order's under them, ever move in the block, not even for one frame,
      // which is how a finger misses them.
      const places = await page.locator('.content-status').evaluateHandle((block) => {
        const seen = new Set<string>();
        const look = () =>
          seen.add(
            ['.text-look__letters button', '.content-order__button']
              .map((button) => Math.round(block.querySelector(button)!.getBoundingClientRect().top - block.getBoundingClientRect().top))
              .join(),
          );
        look();
        new MutationObserver(look).observe(block, { subtree: true, childList: true, attributes: true, characterData: true });
        return seen;
      });
      await field.fill('0.5');
      await field.press('Enter');
      await row.getByRole('button', { name: apart }).tap();
      await row.getByRole('button', { name: apart }).tap();
      await drawn(0.7);
      const order = page.locator('.content-order__button');
      await expect(order.first()).not.toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
      await order.first().tap();
      // At the front once the only ways left are back.
      await expect(order.last()).not.toHaveAttribute('aria-disabled', 'true', { timeout: 30_000 });
      await expect(order.first()).toHaveAttribute('aria-disabled', 'true');
      await expect(field).toBeEditable({ timeout: 30_000 });
      expect(await places.evaluate((seen) => [...seen])).toHaveLength(1);
    });
  });
}
