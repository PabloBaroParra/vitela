// Text: search and moving between matches, selecting and copying, and a
// document that withholds its text. Every document is built in memory
// (pdf.ts) so each test knows exactly where its text is drawn.

import { expect, test, type Locator, type Page } from '@playwright/test';
import { COPY_PROHIBITED, LINE_FONT_PT, buildPdf, lineBaseline, type PageSpec } from './pdf';
import { copyButton, expectOpened, expectPagePainted, goToMode, loadApp, openBytes, pageSlot, selectionMenu, selectionToolbar } from './support';

const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
/** CSS px per point at 100%. */
const SCALE = 96 / 72;

const findBox = (page: Page) => page.getByLabel('Find in document');
const results = (page: Page) => page.getByLabel('Search results');
const scroller = (page: Page) => page.getByLabel('Pages', { exact: true });

async function box(locator: Locator) {
  const rect = await locator.boundingBox();
  if (!rect) throw new Error('no box');
  return rect;
}

/** Whether `inner` lies inside the scroller's visible area. */
async function expectInView(page: Page, inner: Locator) {
  const view = await box(scroller(page));
  const rect = await box(inner);
  expect(rect.y).toBeGreaterThanOrEqual(view.y);
  expect(rect.y + rect.height).toBeLessThanOrEqual(view.y + view.height);
  expect(rect.x).toBeGreaterThanOrEqual(view.x);
  expect(rect.x + rect.width).toBeLessThanOrEqual(view.x + view.width);
}

/**
 * How many dark canvas pixels of page `number` lie under `region` (CSS px,
 * page coordinates): the highlight must sit on the text pdfium drew.
 */
function inkUnder(page: Page, number: number, region: { x: number; y: number; width: number; height: number }) {
  return pageSlot(page, number)
    .locator('canvas.page-canvas')
    .evaluate((node, region) => {
      const canvas = node as HTMLCanvasElement;
      const ratio = canvas.width / canvas.getBoundingClientRect().width;
      const [x, y, w, h] = [region.x, region.y, region.width, region.height].map((v) => Math.round(v * ratio));
      const { data } = canvas.getContext('2d')!.getImageData(x!, y!, Math.max(1, w!), Math.max(1, h!));
      let inked = 0;
      for (let i = 0; i < data.length; i += 4) if (data[i]! < 128) inked++;
      return inked;
    }, region);
}

/** A highlight's box relative to its page slot, in CSS px. */
async function onPage(page: Page, number: number, highlight: Locator) {
  const slot = await box(pageSlot(page, number));
  const rect = await box(highlight);
  return { x: rect.x - slot.x, y: rect.y - slot.y, width: rect.width, height: rect.height };
}

test('searches the document and moves between matches, scrolling each into view', async ({ page }) => {
  await loadApp(page);
  const pages: PageSpec[] = Array.from({ length: 60 }, () => LETTER);
  pages[4] = { ...LETTER, lines: ['the first needle'] };
  pages[41] = { ...LETTER, lines: ['a needle far away'] };
  // Not a match once case matters (find.spec.ts is about the default).
  pages[57] = { ...LETTER, lines: ['Needle'] };
  await openBytes(page, 'needles.pdf', buildPdf(pages));

  await page.getByRole('button', { name: 'Match case' }).click();
  await findBox(page).fill('needle');
  await findBox(page).press('Enter');
  await expect(results(page)).toHaveText('1 of 2');
  const current = page.locator('.search-hit--current');
  await expect(pageSlot(page, 5).locator('.search-hit--current')).toHaveCount(1);
  await expectInView(page, current);

  // Next: page 42 was never mounted; the viewer scrolls there and shows it.
  await page.getByRole('button', { name: 'Next match' }).click();
  await expect(results(page)).toHaveText('2 of 2');
  await expect(pageSlot(page, 42).locator('.search-hit--current')).toHaveCount(1);
  await expectInView(page, current);
  await expectPagePainted(page, 42);
  // On the drawn word: about 160 pt from the top of the page, 72 pt in.
  const hit = await onPage(page, 42, current);
  expect(hit.x).toBeGreaterThan(72 * SCALE);
  expect(Math.abs(hit.y + hit.height / 2 - (792 - lineBaseline(LETTER, 0) - 6) * SCALE)).toBeLessThan(10 * SCALE);
  expect(await inkUnder(page, 42, hit)).toBeGreaterThan(50);

  // Enter on the same query moves on and wraps; Shift+Enter goes back.
  await findBox(page).press('Enter');
  await expect(results(page)).toHaveText('1 of 2');
  await expect(pageSlot(page, 5).locator('.search-hit--current')).toHaveCount(1);
  await expectInView(page, current);
  await findBox(page).press('Shift+Enter');
  await expect(results(page)).toHaveText('2 of 2');
  await expectInView(page, current);

  await findBox(page).fill('nowhere');
  await findBox(page).press('Enter');
  await expect(results(page)).toHaveText('No matches');
  await expect(page.locator('.search-hit')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Next match' })).toBeDisabled();
});

test('places a match on a rotated page over the text pdfium drew there', async ({ page }) => {
  await loadApp(page);
  const turned: PageSpec = { ...LETTER, rotate: 90, lines: ['turned words'] };
  await openBytes(page, 'turned.pdf', buildPdf([LETTER, turned]));

  await findBox(page).fill('turned');
  await findBox(page).press('Enter');
  await expect(results(page)).toHaveText('1 of 1');
  await expectPagePainted(page, 2);
  const hit = await onPage(page, 2, pageSlot(page, 2).locator('.search-hit--current'));
  // A quarter turn clockwise: the line now runs down the page, its PDF
  // baseline height becomes the distance from the left edge.
  expect(hit.height).toBeGreaterThan(hit.width);
  expect(hit.x).toBeGreaterThan((lineBaseline(turned, 0) - LINE_FONT_PT) * SCALE);
  expect(hit.x).toBeLessThan((lineBaseline(turned, 0) + LINE_FONT_PT) * SCALE);
  expect(await inkUnder(page, 2, hit)).toBeGreaterThan(50);
});

test('selects text by dragging and by double click, and copies it', async ({ page, context, browserName }) => {
  // Headless Chromium refuses clipboard access unless granted.
  if (browserName === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await recordClipboardWrites(page);
  await loadApp(page);
  const spec: PageSpec = { ...LETTER, lines: ['Hello Vitela copy test'] };
  await openBytes(page, 'copy.pdf', buildPdf([spec]));
  const copy = copyButton(page);
  await expect(copy).toBeDisabled();

  // The line's middle, in viewport coordinates.
  const slot = await box(pageSlot(page, 1));
  const y = slot.y + (792 - lineBaseline(spec, 0) - 6) * SCALE;
  const at = (pt: number) => slot.x + pt * SCALE;

  // Drag across "Hello Vitela" (Helvetica 18 pt: 72 pt to about 163 pt).
  await page.mouse.move(at(70), y);
  await page.mouse.down();
  await page.mouse.move(at(120), y, { steps: 4 });
  await page.mouse.move(at(164), y, { steps: 4 });
  await page.mouse.up();
  const selection = pageSlot(page, 1).locator('.text-selection');
  await expect(selection).toHaveCount(1);
  expect(await inkUnder(page, 1, await onPage(page, 1, selection))).toBeGreaterThan(50);
  await expect(copy).toBeEnabled();

  await page.keyboard.press('ControlOrMeta+C');
  await expect(page.getByText('Copied', { exact: true })).toBeVisible();
  await expectCopied(page, browserName, 'Hello Vitela');

  // A double click selects the word under it; the button copies it.
  await page.mouse.dblclick(at(140), y);
  await expect.poll(async () => (await box(selection)).width).toBeLessThan(60 * SCALE);
  await copy.click();
  await expect(page.getByText('Copied', { exact: true })).toBeVisible();
  await expectCopied(page, browserName, 'Vitela');

  // A click on blank paper drops the selection.
  await page.mouse.click(at(450), y);
  await expect(selection).toHaveCount(0);
  await expect(copy).toBeDisabled();
});

test('a toolbar floats by a finished selection in any mode: it copies, marks up, and Escape puts it away', async ({
  page,
  context,
  browserName,
}) => {
  if (browserName === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await recordClipboardWrites(page);
  await loadApp(page);
  const spec: PageSpec = { ...LETTER, lines: ['first line of text', 'second line of text'] };
  await openBytes(page, 'floating.pdf', buildPdf([spec, spec]));
  // A mode with no markup tools of its own.
  await goToMode(page, 'Protect');
  const toolbar = selectionToolbar(page);
  const selection = pageSlot(page, 1).locator('.text-selection');
  const at = async (line: number, pt: number) => {
    const slot = await box(pageSlot(page, 1));
    return [slot.x + pt * SCALE, slot.y + (792 - lineBaseline(spec, line) - 6) * SCALE] as const;
  };
  const drag = async () => {
    await page.mouse.move(...(await at(0, 70)));
    await page.mouse.down();
    await page.mouse.move(...(await at(1, 240)), { steps: 5 });
    await expect(selection).toHaveCount(2);
  };
  /** In view, and clear of the selected text. */
  const expectPlaced = async () => {
    await expectInView(page, toolbar);
    const bar = await box(toolbar);
    for (const line of await selection.all()) {
      const text = await box(line);
      expect(bar.y + bar.height <= text.y || bar.y >= text.y + text.height).toBe(true);
    }
    return bar;
  };

  await drag();
  await expect(toolbar).toHaveCount(0);
  await page.mouse.up();
  await expect(toolbar).toBeVisible();
  const before = await expectPlaced();

  // Bigger pages, the same toolbar; scrolled to the first line's edge, it goes under the text.
  await page.getByRole('button', { name: 'Zoom in', exact: true }).click();
  await expect.poll(async () => (await box(toolbar)).y).not.toBe(before.y);
  const zoomed = await expectPlaced();
  expect(Math.abs(zoomed.width - before.width)).toBeLessThan(1);
  expect(Math.abs(zoomed.height - before.height)).toBeLessThan(1);
  const top = (await box(selection.first())).y - (await box(scroller(page))).y;
  await scroller(page).evaluate((node, by) => node.scrollBy(0, by), top - 4);
  await expect.poll(async () => (await box(toolbar)).y > (await box(selection.last())).y).toBe(true);
  await expectPlaced();
  await page.getByRole('button', { name: 'Zoom out', exact: true }).click();
  await scroller(page).evaluate((node) => node.scrollTo(0, 0));

  // The keyboard gets to it from the pages; Escape puts it away and keeps the selection.
  await scroller(page).focus();
  await page.keyboard.press('Tab');
  await expect(toolbar.getByRole('button', { name: 'Copy' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByText('Copied', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(toolbar).toHaveCount(0);
  await expect(selection).toHaveCount(2);
  await expect(scroller(page)).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(selection).toHaveCount(0);

  // A press on it selects nothing else; the markup takes the selection, and the toolbar with it.
  await page.mouse.dblclick(...(await at(1, 95)));
  await expect(toolbar).toBeVisible();
  await expect(selection).toHaveCount(1);
  await toolbar.getByRole('button', { name: 'Copy' }).click();
  await expect(selection).toHaveCount(1);
  // Written, not only asked for: a paste before that gets the text copied above.
  await expect(page.getByText('Copied', { exact: true })).toBeVisible();
  await expectCopied(page, browserName, 'second');
  await toolbar.getByRole('button', { name: 'Highlight' }).click();
  await expect(page.locator('.annotation-layer [data-kind="highlight"]')).toHaveCount(1);
  await expect(selection).toHaveCount(0);
  await expect(toolbar).toHaveCount(0);
});

test('a right click on the selected text, or the keyboard, opens its menu; off it the page’s opens', async ({
  page,
  context,
  browserName,
}) => {
  if (browserName === 'chromium') await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  await recordClipboardWrites(page);
  await loadApp(page);
  const spec: PageSpec = { ...LETTER, lines: ['Hello Vitela menu test'] };
  await openBytes(page, 'menu.pdf', buildPdf([spec]));
  // Whether each `contextmenu` was taken from the browser, seen last of all.
  await page.evaluate(() => {
    const scope = window as unknown as { taken: boolean[] };
    scope.taken = [];
    window.addEventListener('contextmenu', (event) => setTimeout(() => scope.taken.push(event.defaultPrevented)), true);
  });
  const taken = () => page.evaluate(() => (window as unknown as { taken: boolean[] }).taken);
  const menu = selectionMenu(page);
  const toolbar = selectionToolbar(page);
  const selection = pageSlot(page, 1).locator('.text-selection');
  const slot = await box(pageSlot(page, 1));
  const y = slot.y + (792 - lineBaseline(spec, 0) - 6) * SCALE;
  const at = (pt: number) => slot.x + pt * SCALE;

  await page.mouse.dblclick(at(140), y);
  await expect(toolbar).toBeVisible();
  const selected = await box(selection);

  // Beside the selection: the page's own menu.
  await page.mouse.click(at(450), y, { button: 'right' });
  await expect.poll(taken).toEqual([true]);
  await expect(menu).toHaveCount(0);
  await expect(page.getByRole('menu', { name: 'Page 1 actions' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(selection).toHaveCount(1);

  // On it: at the pointer, in the toolbar's place, the selection as it was.
  await page.mouse.click(at(140), y, { button: 'right' });
  await expect.poll(taken).toEqual([true, true]);
  await expect(menu.getByRole('menuitem')).toHaveText(['Copy', 'Find in document', 'Highlight', 'Underline', 'Strikeout']);
  await expect(menu.getByRole('menuitem', { name: 'Copy' })).toBeFocused();
  await expect(toolbar).toHaveCount(0);
  const opened = await box(menu);
  expect(Math.abs(opened.x - at(140))).toBeLessThan(3);
  expect(Math.abs(opened.y - y)).toBeLessThan(3);
  expect(await box(selection)).toEqual(selected);
  await menu.getByRole('menuitem', { name: 'Copy' }).click();
  await expect(menu).toHaveCount(0);
  await expect(page.getByText('Copied', { exact: true })).toBeVisible();
  await expect(scroller(page)).toBeFocused();
  await expectCopied(page, browserName, 'Vitela');

  // From the keyboard, by the selection; Escape closes only the menu. A Mac has no key for it, and only
  // Chromium turns a test's key press into a `contextmenu`: the unit tests cover the shapes of the others'.
  await scroller(page).focus();
  if (browserName === 'chromium' && process.platform !== 'darwin') {
    for (const key of ['Shift+F10', 'ContextMenu']) {
      await page.keyboard.press(key);
      await expect(menu.getByRole('menuitem', { name: 'Copy' })).toBeFocused();
      expect(Math.abs((await box(menu)).x - selected.x)).toBeLessThan(3);
      await page.keyboard.press('ArrowDown');
      await expect(menu.getByRole('menuitem', { name: 'Find in document' })).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(menu).toHaveCount(0);
      await expect(toolbar).toBeVisible();
      await expect(selection).toHaveCount(1);
      await expect(scroller(page)).toBeFocused();
    }
  }

  // At the corner of a narrow window it is still whole.
  await page.setViewportSize({ width: 360, height: 640 });
  await expect(toolbar).toBeVisible();
  // The pages are still being laid out for the new size, which closes a menu: press again if it did.
  // Or the press fell beside the text: the page's menu it opened covers it, and goes first.
  const pageMenu = page.getByRole('menu', { name: 'Page 1 actions' });
  await expect(async () => {
    if (await pageMenu.isVisible()) await pageMenu.press('Escape');
    const line = await box(selection);
    await page.mouse.click(Math.min(line.x + line.width, 360) - 2, line.y + line.height / 2, { button: 'right' });
    const narrow = (await menu.boundingBox({ timeout: 500 }))!;
    expect(narrow.x).toBeGreaterThanOrEqual(0);
    expect(narrow.x + narrow.width).toBeLessThanOrEqual(360);
  }).toPass({ timeout: 10_000 });
  await menu.getByRole('menuitem', { name: 'Highlight' }).click();
  await expect(page.locator('.annotation-layer [data-kind="highlight"]')).toHaveCount(1);
  await expect(selection).toHaveCount(0);
  await expect(menu).toHaveCount(0);
  await expect(toolbar).toHaveCount(0);
});

test('without popovers the menu still opens at the pointer, though the viewer places a fixed box', async ({ page }) => {
  await page.addInitScript(() => {
    delete (HTMLElement.prototype as Partial<HTMLElement>).showPopover;
  });
  await loadApp(page);
  const spec: PageSpec = { ...LETTER, lines: ['Hello Vitela menu test'] };
  await openBytes(page, 'menu.pdf', buildPdf([spec]));
  // What its `container` did in the browsers this stands for; today's no longer do.
  await page.locator('.viewer').evaluate((viewer: HTMLElement) => (viewer.style.contain = 'layout'));
  const slot = await box(pageSlot(page, 1));
  const at = { x: slot.x + 140 * SCALE, y: slot.y + (792 - lineBaseline(spec, 0) - 6) * SCALE };
  await page.mouse.dblclick(at.x, at.y);
  await expect(selectionToolbar(page)).toBeVisible();
  await page.mouse.click(at.x, at.y, { button: 'right' });
  const menu = selectionMenu(page);
  await expect(menu.getByRole('menuitem', { name: 'Copy' })).toBeFocused();
  const opened = await box(menu);
  expect(Math.abs(opened.x - at.x)).toBeLessThan(3);
  expect(Math.abs(opened.y - at.y)).toBeLessThan(3);
  await menu.getByRole('menuitem', { name: 'Highlight' }).click();
  await expect(page.locator('.annotation-layer [data-kind="highlight"]')).toHaveCount(1);
});

test('a PDF that withholds its text opens, but search and selection are off and say why', async ({ page }) => {
  await loadApp(page);
  const spec: PageSpec = { ...LETTER, lines: ['Hello Vitela'] };
  const bytes = buildPdf([spec], { encrypt: { permissions: COPY_PROHIBITED, userPassword: 'reader' } });
  await page.getByLabel('Open PDF').setInputFiles({ name: 'no-copy.pdf', mimeType: 'application/pdf', buffer: bytes });
  // The user password opens it with the document's restrictions in force.
  const dialog = page.getByRole('dialog', { name: 'Password required' });
  await dialog.getByLabel('Password').fill('reader');
  await dialog.getByLabel('Password').press('Enter');
  await expectOpened(page, 'no-copy.pdf');

  await expect(page.getByRole('note')).toHaveText(
    'This PDF does not allow copying its text, so search and text selection are turned off.',
  );
  await expect(findBox(page)).toBeDisabled();
  await expect(copyButton(page)).toBeDisabled();

  // Dragging over the text selects nothing, and there is nothing to copy.
  const slot = await box(pageSlot(page, 1));
  const y = slot.y + (792 - lineBaseline(spec, 0) - 6) * SCALE;
  await page.mouse.move(slot.x + 70 * SCALE, y);
  await page.mouse.down();
  await page.mouse.move(slot.x + 160 * SCALE, y, { steps: 4 });
  await page.mouse.up();
  await page.mouse.dblclick(slot.x + 100 * SCALE, y);
  await expect(pageSlot(page, 1).locator('.text-layer')).toHaveAttribute('data-selectable', 'false');
  await expect(page.locator('.text-selection')).toHaveCount(0);
  await expect(copyButton(page)).toBeDisabled();
});

/** Notes every text the page writes to the clipboard, in `window.copied`. */
function recordClipboardWrites(page: Page) {
  return page.addInitScript(() => {
    const scope = window as unknown as { copied: string[] };
    scope.copied = [];
    const write = Clipboard.prototype.writeText;
    Clipboard.prototype.writeText = function (text: string) {
      scope.copied.push(text);
      return write.call(this, text);
    };
  });
}

/**
 * The app wrote `text` to the clipboard, and — where the browser lets a test
 * paste — the system clipboard really holds it: pasted into the search box
 * (a real paste, no clipboard-read permission), which is emptied again.
 * Playwright's WebKit neither pastes nor reads the clipboard, so there the
 * write itself, which resolved ("Copied"), is the evidence.
 */
async function expectCopied(page: Page, browserName: string, text: string) {
  expect(await page.evaluate(() => (window as unknown as { copied: string[] }).copied.at(-1))).toBe(text);
  if (browserName === 'webkit') return;
  const field = findBox(page);
  await field.fill('');
  await field.focus();
  await page.keyboard.press('ControlOrMeta+V');
  await expect(field).toHaveValue(text);
  await field.fill('');
}
