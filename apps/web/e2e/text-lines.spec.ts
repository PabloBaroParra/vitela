// How the lines of a paragraph already on the page are arranged, changed from
// the tools panel in "Edit content": left, centred, right or justified, and
// how far apart they are. Each change is one undo step, the paragraph stays
// the one being changed, and the saved file has it, read back by opening it
// again. What cannot be moved says why. On a 360 px screen a finger reaches
// the controls, in both languages.

import { expect, test, type Page } from '@playwright/test';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { loadApp, openBytes, pageSlot } from './support';
import { enterMode, mode, ready, reopen, select, selected, shows, status, undo, whole } from './textLook';

/** The second line is the widest, and the last by far the shortest. */
const PAGE: PageSpec = { widthPt: 612, heightPt: 792, lines: ['A first line of it all', 'and then a second line of it', 'the end'] };
/** A point on a line as drawn, over it at 12 points as at 18, and wherever in the paragraph it is aligned. */
const lineOf = (page: PageSpec, row: number) => [160, page.heightPt - lineBaseline(page, row) - 4] as const;
const FIRST = 'Text “A first line of it all” selected on page 1.';
const WHY_CLIPPED = 'The lines of this text might not stay inside the page, or inside the area of it where they are shown, so they cannot be moved.';
const WHY_SPACING = 'Line spacing is a number of points from 0.9 to 2.4 times the text size. The field was put back.';
const WHY_TURNED = 'This text is not level on the page as it is shown, so its lines cannot be moved.';

const lines = (page: Page) => page.getByRole('group', { name: 'Alignment', exact: true });
const to = (page: Page, name: 'left' | 'Centre' | 'right' | 'Justify') => lines(page).getByRole('button', { name });
const spacing = (page: Page) => page.getByRole('textbox', { name: 'Line spacing of the selected paragraph, in points' });

/** Waits until the lines are at `name` alone and `points` apart, ready to change. */
async function arranged(page: Page, name: 'left' | 'Centre' | 'right' | 'Justify', points: string): Promise<void> {
  await expect(spacing(page)).toHaveValue(points, { timeout: 30_000 });
  await expect(spacing(page)).toBeEditable({ timeout: 30_000 });
  await expect(to(page, name)).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
  await expect(lines(page).locator('[aria-pressed="true"]')).toHaveCount(1);
}

async function pickParagraph(page: Page, spec = PAGE): Promise<void> {
  await select(page, lineOf(spec, 0), FIRST);
  await whole(page).check();
}

/** Takes one step back and picks the paragraph again. */
async function undoOnce(page: Page): Promise<void> {
  await undo(page).click();
  await ready(page);
  await pickParagraph(page);
}

type Box = { readonly x: number; readonly width: number };

/** Waits until the selected line is where `holds` wants it, and answers where: the page is read again after its look is shown. */
async function box(page: Page, holds: (at: Box) => boolean = () => true): Promise<Box> {
  let at: Box | null = null;
  const read = async () => (at = await selected(page).boundingBox()) !== null && holds(at);
  await expect.poll(read, { timeout: 30_000 }).toBe(true);
  return at!;
}

test.describe('the lines of a paragraph on the page', () => {
  test.beforeEach(async ({ page }) => {
    await loadApp(page);
    await openBytes(page, 'lines.pdf', buildPdf([PAGE]));
    await enterMode(page);
  });

  test('are centred, justified and spaced, one undo step each, and are so in the saved file', async ({ page }) => {
    await select(page, lineOf(PAGE, 0), FIRST);
    // One line is not the paragraph: they wait for the whole of it.
    await expect(mode(page).getByText('Tick “Whole paragraph” to align its lines or change their spacing.')).toBeVisible({ timeout: 30_000 });
    await expect(to(page, 'Centre')).toHaveAttribute('aria-disabled', 'true');
    await whole(page).check();
    await arranged(page, 'left', '30');
    const before = await box(page);

    await to(page, 'Centre').click();
    await arranged(page, 'Centre', '30');
    await expect(status(page)).toHaveText('Text changed.');
    await expect(to(page, 'Centre')).toBeFocused();
    await expect(whole(page)).toBeChecked();
    await expect(selected(page)).toHaveCount(1);
    await box(page, ({ x }) => x > before.x + 10);

    await to(page, 'Justify').click();
    await arranged(page, 'Justify', '30');
    await box(page, ({ x, width }) => Math.abs(x - before.x) < 1 && width > before.width + 20);

    await spacing(page).fill('24,5');
    await spacing(page).press('Enter');
    await arranged(page, 'Justify', '24.5');
    await expect(spacing(page)).toBeFocused();

    await reopen(page);
    await pickParagraph(page);
    await arranged(page, 'Justify', '24.5');
    // From the file too, they go back to how they were.
    await to(page, 'left').click();
    await arranged(page, 'left', '24.5');
    await box(page, ({ width }) => Math.abs(width - before.width) < 1);
  });

  test('take each change back with one undo', async ({ page }) => {
    await pickParagraph(page);
    await arranged(page, 'left', '30');
    await to(page, 'right').click();
    await arranged(page, 'right', '30');
    await to(page, 'Justify').click();
    await arranged(page, 'Justify', '30');
    await page.getByRole('button', { name: 'Lines closer together' }).click();
    await arranged(page, 'Justify', '29');
    await undoOnce(page);
    await arranged(page, 'Justify', '30');
    await undoOnce(page);
    await arranged(page, 'right', '30');
    await undoOnce(page);
    await arranged(page, 'left', '30');
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  });

  test('stay justified, and further apart, in another size typed right before', async ({ page }) => {
    await pickParagraph(page);
    await shows(page, '18', '#333333');
    await page.getByRole('textbox', { name: 'Size of the selected text, in points' }).fill('12');
    await to(page, 'Justify').click();
    await arranged(page, 'Justify', '20');
    await shows(page, '12', '#333333');
    await undoOnce(page);
    await arranged(page, 'left', '20');
    await undoOnce(page);
    await arranged(page, 'left', '30');
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  });

  test('refuse a spacing out of range with its reason, and are aligned all the same', async ({ page }) => {
    await pickParagraph(page);
    await arranged(page, 'left', '30');
    await spacing(page).fill('99');
    await spacing(page).press('Enter');
    await expect(page.getByText(WHY_SPACING)).toBeVisible({ timeout: 30_000 });
    await arranged(page, 'left', '30');
    // The reason stands over the page and leaves it in sight.
    await expect(selected(page)).toBeInViewport();
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
    await spacing(page).fill('99');
    await to(page, 'right').click();
    await arranged(page, 'right', '30');
    await expect(page.getByText(WHY_SPACING)).toBeVisible({ timeout: 30_000 });
    await undoOnce(page);
    await arranged(page, 'left', '30');
    await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
  });
});

test('lines that would leave the page stay, and say so', async ({ page }) => {
  const low: PageSpec = { ...PAGE, heightPt: 240 };
  await loadApp(page);
  await openBytes(page, 'low.pdf', buildPdf([low]));
  await enterMode(page);
  await pickParagraph(page, low);
  await arranged(page, 'left', '30');
  await spacing(page).fill('42');
  await spacing(page).press('Enter');
  await expect(page.getByText(WHY_CLIPPED)).toBeVisible({ timeout: 30_000 });
  await arranged(page, 'left', '30');
  await expect(whole(page)).toBeChecked();
  await expect(undo(page)).toHaveAttribute('aria-disabled', 'true');
});

test('the lines of a page shown turned cannot be moved, and say so', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'turned.pdf', buildPdf([{ ...PAGE, rotate: 90 }]));
  await enterMode(page);
  // Turned clockwise, what is up the page is to the right.
  await select(page, [lineBaseline(PAGE, 0) + 4, 160], FIRST);
  await whole(page).check();
  await expect(mode(page).getByText(WHY_TURNED)).toBeVisible({ timeout: 30_000 });
  await expect(to(page, 'right')).toHaveAttribute('aria-disabled', 'true');
  await expect(spacing(page)).not.toBeEditable();
});

for (const { locale, modes, edit, whole: wholeName, group, center, spacingName, more } of [
  { locale: 'en-US', modes: 'Modes', edit: 'Edit', whole: 'Whole paragraph', group: 'Alignment', center: 'Centre the lines', spacingName: 'Line spacing of the selected paragraph, in points', more: 'Lines further apart' },
  { locale: 'es-ES', modes: 'Modos', edit: 'Editar', whole: 'Todo el párrafo', group: 'Alineación', center: 'Centrar las líneas', spacingName: 'Interlineado del párrafo seleccionado, en puntos', more: 'Separar las líneas' },
]) {
  test.describe(`with a finger, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('the controls of the lines fit a 360 px screen and work', async ({ page }) => {
      await loadApp(page);
      await page.locator('.file-picker input[type="file"]').first().setInputFiles({ name: 'phone.pdf', mimeType: 'application/pdf', buffer: buildPdf([PAGE]) });
      await expect(pageSlot(page, 1)).toBeVisible({ timeout: 30_000 });
      await page.getByRole('navigation', { name: modes }).getByRole('link', { name: edit, exact: true }).click();
      await ready(page);
      const slot = (await pageSlot(page, 1).boundingBox())!;
      const scale = slot.width / PAGE.widthPt;
      const [x, y] = lineOf(PAGE, 0);
      await page.touchscreen.tap(slot.x + x * scale, slot.y + y * scale);
      await expect(selected(page)).toHaveCount(1, { timeout: 30_000 });
      await page.locator('.viewer-toolbar__toggle[aria-controls]').last().tap();

      const card = page.locator('.text-look');
      await card.getByRole('checkbox', { name: wholeName }).tap({ timeout: 30_000 });
      const field = card.getByRole('textbox', { name: spacingName });
      await expect(field).toHaveValue('30', { timeout: 30_000 });
      await expect(field).toBeEditable({ timeout: 30_000 });
      const buttons = card.getByRole('group', { name: group, exact: true }).getByRole('button');
      await expect(buttons).toHaveCount(4);
      for (const control of await card.locator('button, input').all()) {
        await control.scrollIntoViewIfNeeded();
        const at = (await control.boundingBox())!;
        expect(at.x).toBeGreaterThanOrEqual(0);
        expect(at.x + at.width).toBeLessThanOrEqual(360);
      }
      // The four of them in one row.
      const rows = await buttons.evaluateAll((all) => new Set(all.map((button) => Math.round(button.getBoundingClientRect().top))).size);
      expect(rows).toBe(1);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
      const left = async () => (await selected(page).first().boundingBox())?.x ?? 0;
      const before = await left();
      await card.getByRole('button', { name: center }).tap();
      await expect(card.getByRole('button', { name: center })).toHaveAttribute('aria-pressed', 'true', { timeout: 30_000 });
      // The moved lines are outlined only once the step is over: a press while it ends does nothing.
      await expect.poll(left, { timeout: 30_000 }).toBeGreaterThan(before + 2);
      await expect(field).toBeEditable({ timeout: 30_000 });
      await card.getByRole('button', { name: more }).tap();
      await expect(field).toHaveValue('31');
      await expect(field).toBeEditable({ timeout: 30_000 });
    });
  });
}
