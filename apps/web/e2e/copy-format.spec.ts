// The format of one text given to another in "Edit content": its size, its
// colour and its letter spacing, with Copy format and a press on the other
// text, on a paragraph, on another page, by the keys and by the arrows. Each
// is one undo step, and the saved file has it, read back by opening it again.
// On a 360 px screen a finger does it, in both languages.

import { expect, test, type Page } from '@playwright/test';
import { saveAsDownload } from './organize';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { loadApp, openBytes, pageSlot } from './support';
import { enterMode, letters, ready, reopen, SCALE, select, selected, shows, size, status, undo } from './textLook';

/** Two lines alone and a paragraph of two; the page is low, for the next one to be in view. */
const PAGE: PageSpec = { widthPt: 612, heightPt: 430, lines: ['Source text', '', 'Target text'] };
const PARAGRAPH: PageSpec = { widthPt: 612, heightPt: 430, lines: ['Source text', '', 'one line of it', 'and one more line'] };
const NEXT: PageSpec = { widthPt: 612, heightPt: 430, lines: ['Text of the next page'] };
type Point = readonly [number, number];
/** A point on a line as drawn, near its start: still on it whatever its size. */
const lineAt = (row: number, page = PAGE): Point => [80, page.heightPt - lineBaseline(page, row) - 4];
const SOURCE = 'Text “Source text” selected on page 1.';
const TARGET = 'Text “Target text” selected on page 1.';
const ARMED = /^Format copied: click a text/;
const RED = '#DC2828';

const painter = (page: Page, name = 'Copy format') => page.getByRole('button', { name, exact: true });

/** How many reddish pixels a page has from `top` to `bottom` points as drawn. */
function reds(page: Page, [top, bottom]: Point, number = 1): Promise<number> {
  return pageSlot(page, number)
    .locator('canvas.page-canvas')
    .evaluate(
      (node, { top, bottom, width }) => {
        const canvas = node as HTMLCanvasElement;
        const scale = canvas.width / width;
        const { data } = canvas.getContext('2d')!.getImageData(0, Math.round(top * scale), canvas.width, Math.round((bottom - top) * scale));
        let count = 0;
        for (let at = 0; at < data.length; at += 4) if (data[at]! > 150 && data[at + 1]! < 110 && data[at + 2]! < 110) count++;
        return count;
      },
      { top, bottom, width: PAGE.widthPt },
    );
}
/** Waits until line `row` is painted red, or is not. */
const painted = (page: Page, row: number, red: boolean, of = PAGE, number = 1) => {
  const base = of.heightPt - lineBaseline(of, row);
  return expect.poll(async () => (await reds(page, [base - 12, base], number)) > 20, { timeout: 30_000 }).toBe(red);
};
/** The drawn width of the selected line, in points. */
const wide = async (page: Page) => ((await selected(page).first().boundingBox())?.width ?? 0) / SCALE;

async function press(page: Page, [x, y]: Point, number = 1): Promise<void> {
  const slot = (await pageSlot(page, number).boundingBox())!;
  await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
}

/** Selects the first line and makes it 24 points, red and 2 points apart. */
async function dress(page: Page): Promise<void> {
  await select(page, lineAt(0), SOURCE);
  await shows(page, '18', '#333333');
  await size(page).fill('24');
  await size(page).press('Enter');
  await shows(page, '24', '#333333');
  await letters(page).fill('2');
  await letters(page).press('Enter');
  await expect(letters(page)).toHaveValue('2');
  await expect(letters(page)).toBeEditable({ timeout: 30_000 });
  await page.locator('.text-look').getByRole('button', { name: 'Red', exact: true }).click();
  await shows(page, '24', RED);
  await painted(page, 0, true);
}

async function arm(page: Page): Promise<void> {
  await painter(page).click();
  await expect(painter(page)).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
  await expect(status(page)).toHaveText(ARMED);
}

async function start(page: Page, pages: readonly PageSpec[]): Promise<void> {
  await loadApp(page);
  await openBytes(page, 'format.pdf', buildPdf(pages));
  await enterMode(page);
  await dress(page);
}

test('the size, the colour and the letter spacing of a text go to the next one pressed, once, in one step, and are in the saved file', async ({ page }) => {
  await start(page, [PAGE]);
  await arm(page);
  // Where no text is, it says so and waits on.
  await press(page, [500, 300]);
  await expect(status(page)).toHaveText('There is no text there to edit.');
  await expect(painter(page)).toHaveAttribute('aria-pressed', 'true');
  await expect(selected(page)).toHaveCount(1);

  await press(page, lineAt(2));
  await expect(status(page)).toHaveText('Format applied.', { timeout: 30_000 });
  await expect(painter(page)).toHaveAttribute('aria-pressed', 'false');
  await painted(page, 2, true);
  await shows(page, '24', RED);
  await expect(letters(page)).toHaveValue('2');
  await expect(selected(page)).toHaveCount(1);

  await undo(page).click();
  await painted(page, 2, false);
  await painted(page, 0, true);
  await ready(page);
  await select(page, lineAt(2), TARGET);
  await shows(page, '18', '#333333');
  await expect(letters(page)).toHaveValue('0');

  // From here by the keys: what was copied is kept.
  await page.keyboard.press('Control+Alt+KeyV');
  await expect(status(page)).toHaveText('Format applied.', { timeout: 30_000 });
  await painted(page, 2, true);
  await shows(page, '24', RED);
  await reopen(page);
  await select(page, lineAt(2), TARGET);
  await shows(page, '24', RED);
  await expect(letters(page)).toHaveValue('2');
});

test('a whole paragraph is given it by a press on one line, and one undo takes it back', async ({ page }) => {
  await start(page, [PARAGRAPH]);
  await arm(page);
  await press(page, lineAt(3, PARAGRAPH));
  await expect(status(page)).toHaveText('Format applied.', { timeout: 30_000 });
  await expect(selected(page)).toHaveCount(2, { timeout: 30_000 });
  await shows(page, '24', RED);
  await painted(page, 2, true, PARAGRAPH);
  await painted(page, 3, true, PARAGRAPH);
  await undo(page).click();
  await painted(page, 2, false, PARAGRAPH);
  await painted(page, 3, false, PARAGRAPH);
  await painted(page, 0, true, PARAGRAPH);
});

test('a text of another page is given it, also after a save made while it waits', async ({ page }) => {
  await start(page, [PAGE, NEXT]);
  await arm(page);
  await saveAsDownload(page);
  await expect(painter(page)).toHaveAttribute('aria-pressed', 'true');
  await pageSlot(page, 2).scrollIntoViewIfNeeded();
  await expect(pageSlot(page, 2).locator('.content-layer')).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
  await press(page, lineAt(0, NEXT), 2);
  await expect(status(page)).toHaveText('Format applied.', { timeout: 30_000 });
  await painted(page, 0, true, NEXT, 2);
  await expect(pageSlot(page, 2).locator('.content-outline[data-state="selected"]')).toHaveCount(1);
  await shows(page, '24', RED);
  await undo(page).click();
  await painted(page, 0, false, NEXT, 2);
});

test('it is done by the keyboard alone, and Escape lets go', async ({ page }) => {
  await start(page, [PAGE]);
  await painter(page).focus();
  await page.keyboard.press('Enter');
  await expect(status(page)).toHaveText(ARMED, { timeout: 30_000 });
  await page.keyboard.press('Escape');
  await expect(painter(page)).toHaveAttribute('aria-pressed', 'false');
  await expect(status(page)).toHaveText(SOURCE);
  await painter(page).focus();
  await page.keyboard.press('Space');
  await expect(status(page)).toHaveText(ARMED, { timeout: 30_000 });
  // The words of the page itself come first or after: on until the line is reached.
  await expect(async () => {
    if (!(await status(page).textContent())!.startsWith('Text “Target text”')) await page.keyboard.press('ArrowDown');
    await expect(status(page)).toHaveText(`${TARGET} Press Enter to give it the format.`, { timeout: 2_000 });
  }).toPass({ timeout: 30_000 });
  const before = await wide(page);
  await page.keyboard.press('Enter');
  await expect(status(page)).toHaveText('Format applied.', { timeout: 30_000 });
  await painted(page, 2, true);
  await expect.poll(() => wide(page), { timeout: 30_000 }).toBeGreaterThan(before + 30);
  await expect(painter(page)).toHaveAttribute('aria-pressed', 'false');
});

for (const { locale, modes, edit, colour, name, armed, done, panel } of [
  { locale: 'en-US', modes: 'Modes', edit: 'Edit', colour: 'Red', name: 'Copy format', armed: ARMED, done: 'Format applied.', panel: 'Edit content' },
  { locale: 'es-ES', modes: 'Modos', edit: 'Editar', colour: 'Rojo', name: 'Copiar formato', armed: /^Formato copiado: haz clic/, done: 'Formato aplicado.', panel: 'Editar contenido' },
]) {
  test.describe(`with a finger, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('the format is copied and given on a 360 px screen', async ({ page }) => {
      await loadApp(page);
      await page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'phone.pdf', mimeType: 'application/pdf', buffer: buildPdf([PAGE]) });
      await expect(pageSlot(page, 1)).toBeVisible({ timeout: 30_000 });
      await page.getByRole('navigation', { name: modes }).getByRole('link', { name: edit, exact: true }).click();
      await ready(page);
      const slot = (await pageSlot(page, 1).boundingBox())!;
      const scale = slot.width / PAGE.widthPt;
      const tap = (row: number) => page.touchscreen.tap(slot.x + 95 * scale, slot.y + lineAt(row)[1] * scale);
      const tools = page.locator('.viewer-toolbar__toggle[aria-controls]').last();
      await tap(0);
      await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
      await tools.tap();
      const red = page.locator('.text-look').getByRole('button', { name: colour, exact: true });
      await expect(red).toBeEnabled({ timeout: 30_000 });
      await red.tap();
      await painted(page, 0, true);

      const button = painter(page, name);
      await button.scrollIntoViewIfNeeded();
      const box = (await button.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(0);
      expect(box.x + box.width).toBeLessThanOrEqual(360);
      expect(await button.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
      // Where it is in the block, whatever is said or shown while the format is given.
      const places = await page.locator('.content-status').evaluateHandle((block) => {
        const seen = new Set<number>();
        const look = () => {
          const node = block.querySelector<HTMLElement>('.content-status__format');
          // In sight: the panel is put away for the press on the page.
          if (node?.offsetParent) seen.add(Math.round(node.getBoundingClientRect().top - block.getBoundingClientRect().top));
        };
        look();
        new MutationObserver(look).observe(block, { subtree: true, childList: true, attributes: true, characterData: true });
        return seen;
      });
      await button.tap();
      await expect(button).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
      const said = page.getByRole('group', { name: panel }).getByRole('status');
      await expect(said).toHaveText(armed);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
      expect(await places.evaluate((seen) => [...seen])).toHaveLength(1);

      // The panel lies over the page: put away, the format still waits.
      await page.locator('.tools-panel__close').tap();
      await tap(2);
      await painted(page, 2, true);
      await expect(selected(page)).toHaveCount(1);
      await tools.tap();
      await expect(said).toHaveText(done);
      await expect(button).toHaveAttribute('aria-pressed', 'false');
      expect(await places.evaluate((seen) => [...seen])).toHaveLength(1);
    });
  });
}
