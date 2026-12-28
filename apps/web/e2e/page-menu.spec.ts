// The right-click menu of a page in the editor: turn, duplicate, insert a
// blank page, extract and delete the page that was pressed (not the one in
// view), seen in the pages' pixels, undone and redone, saved and read back;
// what is greyed and why; and what keeps the right click it had. Pages are
// told apart by their size and their pixels (`buildPdf` prints their number).

import { expect, test, type Page } from '@playwright/test';
import { openForms, pagePixels, SIGNED } from './forms';
import { cards, saveAsDownload } from './organize';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { annotationRects, pageMediaBoxes } from './pdfObjects';
import { activeWorkspace, closeOtherTabs, expectPagePainted, fixtureBytes, goToMode, inkedPixelCount, loadApp, openBytes, openFixture, pageSlot, selectionMenu, selectionToolbar } from './support';

/** CSS px per point at 100%. */
const SCALE = 96 / 72;
/** Low pages: three fit the window. */
const low = (widthPt: number): PageSpec => ({ widthPt, heightPt: 120 });
const THREE = [low(300), low(360), low(420)];
/** Everything but changing the contents and assembling the document. */
const ASSEMBLY_PROHIBITED = -4 & ~(1 << 3) & ~(1 << 10);
const LAST_PAGE = 'A document needs at least one page.';

const slots = (page: Page) => activeWorkspace(page).locator('.page-slot');
const scroller = (page: Page) => page.getByLabel('Pages', { exact: true });
const pageMenu = (page: Page) => page.getByRole('menu', { name: /^Page \d+ actions$/ });
const entry = (page: Page, name: string) => pageMenu(page).getByRole('menuitem', { name, exact: true });

/** Waits until the pages have these sizes in points, in this order, each painted. */
async function drawn(page: Page, sizes: readonly string[]): Promise<void> {
  const sizesNow = () =>
    slots(page).evaluateAll(
      (nodes, scale) => nodes.map((node) => `${Math.round((node as HTMLElement).offsetWidth / scale)}x${Math.round((node as HTMLElement).offsetHeight / scale)}`),
      SCALE,
    );
  await expect.poll(sizesNow, { timeout: 30_000 }).toEqual(sizes);
  for (let number = 1; number <= sizes.length; number++) await expectPagePainted(page, number);
}

async function rightClick(page: Page, number: number, x = 60, y = 100): Promise<void> {
  const box = (await pageSlot(page, number).boundingBox())!;
  await page.mouse.click(Math.round(box.x + x * SCALE), Math.round(box.y + y * SCALE), { button: 'right' });
}

async function choose(page: Page, number: number, name: string, ...at: [] | [number, number]): Promise<void> {
  await rightClick(page, number, ...at);
  await expect(pageMenu(page)).toHaveAttribute('aria-label', `Page ${number} actions`);
  await entry(page, name).click();
  await expect(pageMenu(page)).toHaveCount(0);
}

async function openPages(page: Page, pages: readonly PageSpec[], sizes: readonly string[]): Promise<void> {
  await loadApp(page);
  await openBytes(page, 'pages.pdf', buildPdf(pages));
  await drawn(page, sizes);
}

async function reopen(page: Page, bytes: Buffer): Promise<void> {
  await openBytes(page, 'saved.pdf', bytes);
  await closeOtherTabs(page, 'saved.pdf');
}

const PLAIN = ['300x120', '360x120', '420x120'];

test('turn, duplicate and delete the page pressed: drawn, undone and redone, saved and read back', async ({ page }) => {
  await openPages(page, THREE, PLAIN);
  const [one, two, three] = [await pagePixels(page, 1), await pagePixels(page, 2), await pagePixels(page, 3)];

  await choose(page, 2, 'Rotate page right');
  const turned = ['300x120', '120x360', '420x120'];
  await drawn(page, turned);
  const right = await pagePixels(page, 2);
  await expect(scroller(page)).toBeFocused();
  await page.keyboard.press('Control+z');
  await drawn(page, PLAIN);
  expect(await pagePixels(page, 2)).toBe(two);
  await page.keyboard.press('Control+Shift+z');
  await drawn(page, turned);
  expect(await pagePixels(page, 2)).toBe(right);
  await page.keyboard.press('Control+z');
  await drawn(page, PLAIN);
  await choose(page, 2, 'Rotate page left');
  await drawn(page, turned);
  const left = await pagePixels(page, 2);
  expect(left).not.toBe(right);

  await choose(page, 1, 'Duplicate page');
  await drawn(page, ['300x120', ...turned]);
  expect(await pagePixels(page, 2)).toBe(one);
  await page.keyboard.press('Control+z');
  await drawn(page, turned);
  await page.keyboard.press('Control+Shift+z');
  await drawn(page, ['300x120', ...turned]);

  // Saved right after it is asked for: the step is in the file.
  await choose(page, 3, 'Delete page');
  const { bytes } = await saveAsDownload(page);
  await drawn(page, ['300x120', '300x120', '420x120']);
  expect(await pagePixels(page, 3)).toBe(three);
  expect(pageMediaBoxes(bytes)).toHaveLength(3);
  await page.keyboard.press('Control+z');
  await drawn(page, ['300x120', ...turned]);
  expect(await pagePixels(page, 3)).toBe(left);

  const again = await saveAsDownload(page);
  await reopen(page, bytes);
  await drawn(page, ['300x120', '300x120', '420x120']);
  expect([await pagePixels(page, 1), await pagePixels(page, 2), await pagePixels(page, 3)]).toEqual([one, one, three]);
  await openBytes(page, 'again.pdf', again.bytes);
  await closeOtherTabs(page, 'again.pdf');
  await drawn(page, ['300x120', ...turned]);
  expect(await pagePixels(page, 3)).toBe(left);
});

test('a blank page goes in on the side asked for, Extract starts on the page pressed, and Organize is one entry away', async ({ page }) => {
  await openPages(page, THREE, PLAIN);
  await choose(page, 1, 'Insert blank page after');
  // An A4 lying down, as the page does. The ones under it are out of view.
  await expect(pageSlot(page, 2)).toHaveCSS('width', /^112[23]/);
  await expectPagePainted(page, 2);
  expect((await inkedPixelCount(page, 2)).inked).toBe(0);
  await page.keyboard.press('Control+z');
  await drawn(page, PLAIN);
  await choose(page, 1, 'Insert blank page before');
  await expect(pageSlot(page, 1)).toHaveCSS('width', /^112[23]/);
  await expectPagePainted(page, 1);
  expect((await inkedPixelCount(page, 1)).inked).toBe(0);
  await page.keyboard.press('Control+z');
  await drawn(page, PLAIN);

  await choose(page, 3, 'Extract page…');
  const dialog = page.getByRole('dialog', { name: 'Extract pages' });
  await expect(dialog.getByLabel('Pages to extract')).toHaveValue('3', { timeout: 30_000 });
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(scroller(page)).toBeFocused();

  await choose(page, 1, 'Organize pages');
  await expect(cards(page)).toHaveCount(3);
});

test('a turned page stays in view, and the neighbour of a deleted one comes into it', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'tall.pdf', buildPdf([low(300), { widthPt: 300, heightPt: 900 }, { widthPt: 320, heightPt: 900 }]));
  const inView = (number: number) => expect(pageSlot(page, number)).toBeInViewport();
  // Over the foot of page 2.
  // Its event told, too: a scroll closes the menu.
  await scroller(page).evaluate((node) => {
    const told = new Promise((done) => node.addEventListener('scroll', done, { once: true }));
    node.scrollTop = 192 + 900;
    return told.then(() => {});
  });
  await expect(page.getByText('2 / 3', { exact: true })).toBeVisible();
  await expectPagePainted(page, 2);
  const at = (await scroller(page).boundingBox())!;
  const pressMiddle = () => page.mouse.click(Math.round(at.x + at.width / 2), Math.round(at.y + 60), { button: 'right' });
  await pressMiddle();
  await entry(page, 'Rotate page right').click();
  await expect(pageSlot(page, 2)).toHaveCSS('width', '1200px');
  await expectPagePainted(page, 2);
  await inView(2);

  await choose(page, 2, 'Delete page');
  await expect(pageSlot(page, 2)).toHaveCSS('height', '1200px');
  await expectPagePainted(page, 2);
  await inView(2);
});

test('two steps asked for in a row both go in, each on its own page', async ({ page }) => {
  await openPages(page, THREE, PLAIN);
  const third = await pagePixels(page, 3);
  // In one go, before the first can be drawn: the second is for the page then third.
  await page.evaluate(async () => {
    const press = async (number: number, label: string) => {
      const layer = document.querySelector(`[data-page="${number}"] .text-layer`)!;
      const { left, top } = layer.getBoundingClientRect();
      const init = { bubbles: true, cancelable: true, button: 2, clientX: left + 200, clientY: top + 130 };
      layer.dispatchEvent(new PointerEvent('pointerdown', { ...init, pointerId: 1, isPrimary: true }));
      layer.dispatchEvent(new MouseEvent('contextmenu', init));
      const item = () => [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((one) => one.textContent === label);
      // Only microtasks: the core cannot answer in between.
      for (let turn = 0; turn < 100 && !item(); turn++) await null;
      item()!.click();
      for (let turn = 0; turn < 100 && item(); turn++) await null;
    };
    await press(1, 'Delete page');
    await press(3, 'Rotate page right');
  });
  await drawn(page, ['360x120', '120x420']);
  await page.keyboard.press('Control+z');
  await drawn(page, ['360x120', '420x120']);
  expect(await pagePixels(page, 2)).toBe(third);
});

test('the only page stays, a protected document says why, and a signed one is asked about as it is saved', async ({ page }) => {
  await openPages(page, [low(300)], ['300x120']);
  await rightClick(page, 1);
  await expect(entry(page, 'Delete page')).toHaveAttribute('aria-disabled', 'true');
  await expect(entry(page, 'Delete page')).toHaveAccessibleDescription(LAST_PAGE);
  await expect(entry(page, 'Duplicate page')).not.toHaveAttribute('aria-disabled', 'true');
  await page.keyboard.press('Escape');

  const locked = buildPdf(THREE, { encrypt: { permissions: ASSEMBLY_PROHIBITED, userPassword: 'user-pass' } });
  await page.getByLabel('Open PDF').setInputFiles({ name: 'locked.pdf', mimeType: 'application/pdf', buffer: locked });
  const dialog = page.getByRole('dialog', { name: 'Password required' });
  await dialog.getByLabel('Password').fill('user-pass');
  await dialog.getByLabel('Password').press('Enter');
  await expect(page.getByText('locked.pdf — 3 pages')).toBeVisible({ timeout: 30_000 });
  await closeOtherTabs(page, 'locked.pdf');
  await drawn(page, PLAIN);
  await rightClick(page, 2);
  for (const name of ['Insert blank page before', 'Insert blank page after', 'Duplicate page', 'Rotate page left', 'Rotate page right', 'Delete page']) {
    await expect(entry(page, name)).toHaveAttribute('aria-disabled', 'true');
    await expect(entry(page, name)).toHaveAccessibleDescription(/^This PDF does not allow its pages/);
  }
  await entry(page, 'Delete page').click({ force: true });
  await expect(slots(page)).toHaveCount(3);
  await page.keyboard.press('Escape');

  await openFixture(page, SIGNED);
  await closeOtherTabs(page, 'rsa2048_sha256.pdf');
  await choose(page, 1, 'Duplicate page');
  await expect(page.getByRole('alert')).toHaveText(
    'Could not change the pages: page 1 carries a digital signature, which a copy of the page could not keep',
  );
  await choose(page, 1, 'Insert blank page after');
  await expect(page.getByText('rsa2048_sha256.pdf — 2 pages')).toBeVisible();
  await expectPagePainted(page, 1);
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByRole('dialog').getByRole('button', { name: 'Save anyway' })).toBeVisible({ timeout: 30_000 });
});

test('a signed page turned is saved with nothing to ask, its signed bytes as they were', async ({ page }) => {
  await loadApp(page);
  await openFixture(page, SIGNED);
  await expectPagePainted(page, 1);
  await choose(page, 1, 'Rotate page right');
  await expect(pageSlot(page, 1)).toHaveCSS('width', '1056px');
  await expectPagePainted(page, 1);
  const { bytes } = await saveAsDownload(page);
  const original = fixtureBytes(SIGNED);
  expect(bytes.subarray(0, original.length).equals(original)).toBe(true);
  await reopen(page, bytes);
  await expect(pageSlot(page, 1)).toHaveCSS('width', '1056px');
});

test('a copy has what is not saved yet: a highlight, a retyped line and a filled field, in the file too', async ({ page }) => {
  const spec: PageSpec = { widthPt: 500, heightPt: 420, lines: ['Hello Vitela', 'Second line'], fields: [{ name: 'note', rect: [60, 60, 200, 90], value: 'x' }] };
  await openPages(page, [spec, low(300)], ['500x420', '300x120']);
  const plain = await pagePixels(page, 1);
  const line = (index: number) => 420 - lineBaseline(spec, index) - 6;
  const at = async (x: number, y: number) => {
    const slot = (await pageSlot(page, 1).boundingBox())!;
    return [slot.x + x * SCALE, slot.y + y * SCALE] as const;
  };
  await page.mouse.dblclick(...(await at(95, line(0))));
  await selectionToolbar(page).getByRole('button', { name: 'Highlight' }).click();
  await expect(page.locator('.annotation-layer [data-kind="highlight"]')).toHaveCount(1);

  const panel = await openForms(page);
  const field = panel.getByRole('textbox', { name: 'note' });
  await field.fill('FILLED');
  await field.press('Enter');
  await expect.poll(() => pagePixels(page, 1)).not.toBe(plain);
  const filled = await pagePixels(page, 1);

  await goToMode(page, 'Edit');
  await expect(pageSlot(page, 1).locator('.content-layer')).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
  await page.mouse.dblclick(...(await at(95, line(1))));
  await page.locator('.text-run-editor').fill('Another text');
  await page.keyboard.press('Enter');
  await expect(page.locator('.text-run-editor')).toHaveCount(0);
  await expect.poll(() => pagePixels(page, 1)).not.toBe(filled);
  await expect(pageSlot(page, 1).locator('.content-layer')).toHaveAttribute('data-state', 'ready');

  await choose(page, 1, 'Duplicate page', 450, 200);
  // The last page is out of view: not drawn.
  const copied = ['500x420', '500x420'];
  await expect(page.getByText('pages.pdf — 3 pages')).toBeVisible();
  await drawn(page, copied);
  await expect(page.getByText(/The copy is not identical: .*its form fields have new names/)).toBeVisible();

  const { bytes } = await saveAsDownload(page);
  const marks = annotationRects(bytes, 'Highlight');
  expect(marks).toHaveLength(2);
  expect(marks[1]).toEqual(marks[0]);
  await reopen(page, bytes);
  await drawn(page, [...copied, '300x120']);
  // Only now: before the save the first page's highlight was drawn over it, not in it.
  expect(await pagePixels(page, 2)).toBe(await pagePixels(page, 1));
  const values = (await openForms(page)).getByRole('textbox', { name: /^note/ });
  await expect(values).toHaveCount(2);
  for (const index of [0, 1]) await expect(values.nth(index)).toHaveValue('FILLED');
  const find = page.getByRole('searchbox');
  await find.fill('Another text');
  await find.press('Enter');
  await expect(page.getByText('1 of 2', { exact: true })).toBeVisible();
});

test('selected text, an annotation, a form field and an item keep the right click they had', async ({ page }) => {
  const spec: PageSpec = {
    widthPt: 500,
    heightPt: 420,
    lines: ['Hello Vitela'],
    images: [[300, 60, 100, 50]],
    fields: [{ name: 'note', rect: [60, 60, 200, 90], value: 'x' }],
  };
  await openPages(page, [spec, low(300)], ['500x420', '300x120']);
  const own = () => expect(pageMenu(page)).toHaveCount(0);
  const line = 420 - lineBaseline(spec, 0) - 6;

  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.dblclick(slot.x + 95 * SCALE, slot.y + line * SCALE);
  await expect(selectionToolbar(page)).toBeVisible();
  await rightClick(page, 1, 95, line);
  await expect(selectionMenu(page)).toBeVisible();
  await own();
  await selectionMenu(page).getByRole('menuitem', { name: 'Highlight' }).click();
  await expect(page.locator('.annotation-layer [data-kind="highlight"]')).toHaveCount(1);
  await expect(page.locator('.text-selection')).toHaveCount(0);

  await rightClick(page, 1, 95, line);
  await own();
  await openForms(page);
  await rightClick(page, 1, 100, 345);
  await own();
  // Beside them it is the page's.
  await rightClick(page, 1, 450, 200);
  await expect(pageMenu(page)).toBeVisible();
  await page.keyboard.press('Escape');

  await goToMode(page, 'Edit');
  await expect(pageSlot(page, 1).locator('.content-layer')).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
  await rightClick(page, 1, 350, 335);
  await own();
  await choose(page, 1, 'Rotate page right', 450, 200);
  await expect(pageSlot(page, 1)).toHaveCSS('width', '560px');
});

test('what is being typed in Edit content goes in before the page is turned', async ({ page }) => {
  const spec: PageSpec = { widthPt: 500, heightPt: 420, lines: ['Hello Vitela'] };
  await openPages(page, [spec], ['500x420']);
  await goToMode(page, 'Edit');
  await expect(pageSlot(page, 1).locator('.content-layer')).toHaveAttribute('data-state', 'ready', { timeout: 30_000 });
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.dblclick(slot.x + 95 * SCALE, slot.y + (420 - lineBaseline(spec, 0) - 6) * SCALE);
  await page.locator('.text-run-editor').fill('Hello again');
  await choose(page, 1, 'Rotate page right', 450, 200);
  await expect(pageSlot(page, 1)).toHaveCSS('width', '560px');
  await expectPagePainted(page, 1);
  const { bytes } = await saveAsDownload(page);
  await reopen(page, bytes);
  await drawn(page, ['420x500']);
  const find = page.getByRole('searchbox');
  await find.fill('Hello again');
  await find.press('Enter');
  await expect(page.locator('.search-hit')).toHaveCount(1);
});

test('the Menu key and Shift+F10 open it for the page in view, and the arrows choose', async ({ page, browserName }) => {
  // Only Chromium turns a test's key press into a `contextmenu`, and a Mac has no key for it.
  test.skip(browserName !== 'chromium' || process.platform === 'darwin');
  await openPages(page, THREE, PLAIN);
  await scroller(page).focus();
  for (const key of ['ContextMenu', 'Shift+F10']) {
    await page.keyboard.press(key);
    await expect(entry(page, 'Insert blank page before')).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(scroller(page)).toBeFocused();
  }
  await page.keyboard.press('ContextMenu');
  const name = (await pageMenu(page).getAttribute('aria-label'))!;
  await page.keyboard.press('End');
  await page.keyboard.press('ArrowUp');
  await expect(entry(page, 'Delete page')).toBeFocused();
  await page.keyboard.press('Enter');
  const gone = Number(/\d+/.exec(name)![0]) - 1;
  await drawn(page, PLAIN.filter((_, index) => index !== gone));
});

test.describe('on a 360 px screen in Spanish', () => {
  test.use({ locale: 'es-ES', viewport: { width: 360, height: 740 } });

  test('the menu is whole on the screen', async ({ page }) => {
    await loadApp(page);
    await page.getByLabel('Abrir PDF').setInputFiles({ name: 'tres.pdf', mimeType: 'application/pdf', buffer: buildPdf(THREE) });
    await expectPagePainted(page, 1);
    const slot = (await pageSlot(page, 1).boundingBox())!;
    await page.mouse.click(Math.round(slot.x + slot.width - 4), Math.round(slot.y + slot.height - 4), { button: 'right' });
    const menu = page.getByRole('menu', { name: 'Acciones de la página 1' });
    const box = (await menu.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(360);
    expect(await menu.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
    await menu.getByRole('menuitem', { name: 'Eliminar página' }).click();
    await expect(page.getByText('tres.pdf — 2 páginas')).toBeVisible();
  });
});
