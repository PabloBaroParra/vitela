// The zoom menu (fit page, fit width, 100 % and the presets), the zoom keys
// and the page field: each zoom measured by the page's box, a fit kept as the
// viewer changes size, the keys the editor's only with the focus in it, and
// going to a page by its number. On a 360 px phone by touch, in both languages.

import { expect, test, type Locator, type Page } from '@playwright/test';
import { HOST_PORT } from './host/vite.config';
import { buildPdf, type PageSpec } from './pdf';
import { expectPagePainted, loadApp, openBytes, pageSlot } from './support';

const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
/** CSS px around the pages in the viewer. */
const PADDING = 16;

const WORDS = {
  'en-US': { level: /^Zoom level/, fitWidth: 'Fit width', fitPage: 'Fit page', goTo: 'Go to page', none: /There is no page “9”/ },
  'es-ES': { level: /^Nivel de zoom/, fitWidth: 'Ajustar ancho', fitPage: 'Ajustar página', goTo: 'Ir a la página', none: /No hay ninguna página «9»/ },
} as const;
type Words = (typeof WORDS)[keyof typeof WORDS];
const EN = WORDS['en-US'];

const scroller = (page: Page) => page.locator('.viewer__scroller');
const level = (page: Page, words: Words = EN) => page.getByRole('button', { name: words.level });
const field = (page: Page, words: Words = EN) => page.getByRole('textbox', { name: words.goTo, exact: true });
const choice = (page: Page, name: string) => page.getByRole('menuitemradio', { name, exact: true });

/** Page `number`, relative to the viewer's visible part, and that part's size. */
async function boxes(page: Page, number: number) {
  const slot = (await pageSlot(page, number).boundingBox())!;
  const view = await scroller(page).evaluate((element) => {
    const { left, top } = element.getBoundingClientRect();
    return { left, top, width: element.clientWidth, height: element.clientHeight };
  });
  return { x: slot.x - view.left, y: slot.y - view.top, width: slot.width, height: slot.height, view };
}

/** Within 2 px: browsers round what they lay out, each in its way. */
const near = (actual: number, expected: number) => expect(Math.abs(actual - expected)).toBeLessThanOrEqual(2);
/** Page `number` is `width` px wide. */
const expectWidth = (page: Page, number: number, width: number) =>
  expect(async () => near((await boxes(page, number)).width, width)).toPass({ timeout: 10_000 });

/** Page `number` is whole in view, as tall as the viewer allows. */
async function expectFitPage(page: Page, number: number) {
  await expect(async () => {
    const { y, height, view } = await boxes(page, number);
    near(height, view.height - 2 * PADDING);
    near(y, PADDING);
  }).toPass({ timeout: 10_000 });
}

/** Page `number` is as wide as the viewer allows. */
async function expectFitWidth(page: Page, number: number) {
  await expect(async () => {
    const { width, view } = await boxes(page, number);
    near(width, view.width - 2 * PADDING);
  }).toPass({ timeout: 10_000 });
}

async function choose(page: Page, name: string) {
  await level(page).click();
  await choice(page, name).click();
  await expect(page.getByRole('menu')).toHaveCount(0);
}

async function openPages(page: Page, pages: readonly PageSpec[]) {
  await loadApp(page);
  await openBytes(page, 'pages.pdf', buildPdf(pages));
}

async function goTo(page: Page, text: string) {
  await field(page).fill(text);
  await field(page).press('Enter');
}

/** Presses `key` and tells whether the editor took it (`true`) or left it to the browser. */
async function taken(page: Page, key: string): Promise<boolean> {
  await page.evaluate(() => {
    const state = window as unknown as { taken?: boolean };
    state.taken = undefined;
    // Added last to the window: it runs after the editor's own.
    window.addEventListener('keydown', function listener(event) {
      if (['Control', 'Meta'].includes(event.key)) return;
      window.removeEventListener('keydown', listener);
      state.taken = event.defaultPrevented;
      // The browser running this must not really zoom.
      event.preventDefault();
    });
  });
  await page.keyboard.press(key);
  await page.waitForFunction(() => (window as unknown as { taken?: boolean }).taken !== undefined);
  return page.evaluate(() => (window as unknown as { taken: boolean }).taken);
}

test('the menu fits the page or its width, and the fit stays as the window and the panels change size', async ({ page }) => {
  await openPages(page, Array(4).fill(LETTER));
  await goTo(page, '3');
  await expectPagePainted(page, 3);
  await choose(page, 'Fit page');
  await expectFitPage(page, 3);
  await level(page).click();
  await expect(choice(page, 'Fit page')).toHaveAttribute('aria-checked', 'true');
  await page.keyboard.press('Escape');
  await expect(level(page)).toBeFocused();

  await page.setViewportSize({ width: 1600, height: 560 });
  await expectFitPage(page, 3);

  await choose(page, 'Fit width');
  await expectFitWidth(page, 3);
  const { width } = await boxes(page, 3);
  await page.getByRole('button', { name: 'Page thumbnails panel' }).click();
  await expect(page.getByRole('navigation', { name: 'Page thumbnails' })).toHaveCount(0);
  await expectFitWidth(page, 3);
  expect((await boxes(page, 3)).width).toBeGreaterThan(width + 50);
  await expect(page.getByText('Page 3 of 4')).toBeAttached();

  // 100 % is a zoom of its own: a resize leaves it.
  await choose(page, '100%');
  await expectWidth(page, 3, 816);
  await page.setViewportSize({ width: 1300, height: 700 });
  await expect.poll(async () => (await boxes(page, 3)).view.height).toBeGreaterThan(450);
  near((await boxes(page, 3)).width, 816);
});

test('Fit page on the last page still shows it whole as the window grows', async ({ page }) => {
  await page.setViewportSize({ width: 1600, height: 480 });
  await openPages(page, Array(6).fill(LETTER));
  await goTo(page, '6');
  await expectPagePainted(page, 6);
  await choose(page, 'Fit page');
  await expectFitPage(page, 6);
  for (const height of [900, 600, 1000]) {
    await page.setViewportSize({ width: 1600, height });
    await expectFitPage(page, 6);
    await expect(field(page)).toHaveValue('6');
  }
});

test('Fit page from 200% on a page in the middle shows that page', async ({ page }) => {
  await openPages(page, Array(10).fill(LETTER));
  await choose(page, '200%');
  await expectWidth(page, 1, 1632);
  await goTo(page, '5');
  await expectPagePainted(page, 5);
  await choose(page, 'Fit page');
  await expectFitPage(page, 5);
  await expect(field(page)).toHaveValue('5');
});

test('Ctrl/⌘ with plus, minus and zero zoom the pages about their middle, with the focus in the editor', async ({ page }) => {
  await openPages(page, Array(4).fill(LETTER));
  await goTo(page, '2');
  await expect(scroller(page)).toBeFocused();
  await expect(page.getByText('Page 2 of 4')).toBeAttached();
  await expectPagePainted(page, 2);
  const middle = async () => {
    const { y, height, view } = await boxes(page, 2);
    return (view.height / 2 - y) / height;
  };
  const before = await middle();
  expect(await taken(page, 'ControlOrMeta+=')).toBe(true);
  await expect(level(page)).toHaveText('110%');
  await expectWidth(page, 2, 816 * 1.1);
  expect(await middle()).toBeCloseTo(before, 2);
  expect(await taken(page, 'ControlOrMeta+-')).toBe(true);
  expect(await taken(page, 'ControlOrMeta+-')).toBe(true);
  await expect(level(page)).toHaveText('90%');
  expect(await taken(page, 'ControlOrMeta+0')).toBe(true);
  await expect(level(page)).toHaveText('100%');
  await expectWidth(page, 2, 816);
});

test('the zoom keys stay the browser’s in a text field and outside the editor', async ({ page }) => {
  await openPages(page, [LETTER, LETTER]);
  await field(page).focus();
  expect(await taken(page, 'ControlOrMeta+=')).toBe(false);
  await page.getByLabel('Find in document').focus();
  expect(await taken(page, 'ControlOrMeta+0')).toBe(false);
  // The app's own bar, around the editor.
  await page.getByRole('navigation', { name: 'Modes' }).getByRole('link', { name: 'Home', exact: true }).focus();
  expect(await taken(page, 'ControlOrMeta+=')).toBe(false);
  await expect(level(page)).toHaveText('100%');
  await level(page).focus();
  expect(await taken(page, 'ControlOrMeta+=')).toBe(true);
  await expect(level(page)).toHaveText('110%');
});

test('in a page that is not ours, the keys are the host’s until the focus is in the editor, and the rest works', async ({ page }) => {
  await page.goto(`http://127.0.0.1:${HOST_PORT}/`);
  await expect(page.getByLabel('Open PDF')).toBeAttached({ timeout: 30_000 });
  await openBytes(page, 'hosted.pdf', buildPdf(Array(5).fill(LETTER)));
  const shown = await level(page).textContent();
  await page.locator('#host-button').focus();
  expect(await taken(page, 'ControlOrMeta+=')).toBe(false);
  await expect(level(page)).toHaveText(shown!);
  await goTo(page, '4');
  await expectPagePainted(page, 4);
  expect(await taken(page, 'ControlOrMeta+=')).toBe(true);
  await expect(level(page)).not.toHaveText(shown!);
  await choose(page, 'Fit page');
  await expectFitPage(page, 4);

  // The host hides the editor, and shows it again smaller.
  const frame = page.locator('#host-frame');
  const { height } = (await frame.boundingBox())!;
  await frame.evaluate((element) => (element.style.display = 'none'));
  await expect(scroller(page)).toBeHidden();
  await frame.evaluate((element, height) => {
    element.style.height = `${height}px`;
    element.style.display = '';
  }, height - 120);
  await expect(scroller(page)).toBeVisible();
  await expectFitPage(page, 4);
});

test('the page field goes to a page of a long document, follows the scroll, and puts back what is no page', async ({ page }) => {
  await openPages(page, Array(60).fill(LETTER));
  await expect(field(page)).toHaveValue('1');
  await field(page).click();
  // Its number is selected: typing replaces it.
  await page.keyboard.type('47');
  await expect(field(page)).toHaveValue('47');
  await page.keyboard.press('Enter');
  await expectPagePainted(page, 47);
  await expect(scroller(page)).toBeFocused();
  await expect(field(page)).toHaveValue('47');
  near((await boxes(page, 47)).y, PADDING);
  expect(await page.locator('.page-slot').count()).toBeLessThanOrEqual(5);

  for (const [typed, said] of [['61', 'There is no page “61”. Type a number from 1 to 60.'], ['abc', 'There is no page “abc”. Type a number from 1 to 60.']] as const) {
    await goTo(page, typed);
    await expect(page.getByRole('alert')).toHaveText(said);
    await expect(field(page)).toHaveValue('47');
    await expect(field(page)).toBeFocused();
  }
  await page.keyboard.type('12');
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(field(page)).toHaveValue('12');

  // Scrolled while it is typed in: the number typed stays. Escape puts the page in view back.
  await scroller(page).evaluate((element) => element.scrollTo({ top: element.scrollHeight }));
  await expect(page.getByText('Page 60 of 60')).toBeAttached();
  await expect(field(page)).toHaveValue('12');
  await page.keyboard.press('Escape');
  await expect(field(page)).toHaveValue('60');
  await expect(scroller(page)).toBeFocused();
  await scroller(page).evaluate((element) => element.scrollTo({ top: 0 }));
  await expect(field(page)).toHaveValue('1');
});

test('fits and goes to pages of other sizes, turned ones too', async ({ page }) => {
  // Drawn 1056 × 480: page 2 is wider than it is tall.
  await openPages(page, [LETTER, { widthPt: 360, heightPt: 792, rotate: 90 }, LETTER, { widthPt: 300, heightPt: 300 }]);
  await goTo(page, '2');
  await expectPagePainted(page, 2);
  const turned = await boxes(page, 2);
  expect(turned.width / turned.height).toBeCloseTo(792 / 360, 1);
  // Whole, in the middle of the view.
  near(turned.y + turned.height / 2, turned.view.height / 2);
  await expect(field(page)).toHaveValue('2');

  await choose(page, 'Fit page');
  await expect(field(page)).toHaveValue('2');
  await goTo(page, '3');
  await expectPagePainted(page, 3);
  await expectFitPage(page, 3);
  // The last page is short: it cannot reach the middle, and is still the page gone to.
  await goTo(page, '4');
  await expectPagePainted(page, 4);
  await expect(field(page)).toHaveValue('4');
});

/** At least 44 px each way, and inside the window. */
async function expectTarget(target: Locator, width: number) {
  const box = (await target.boundingBox())!;
  // A hair under for what the browser rounds.
  expect(Math.min(box.width, box.height)).toBeGreaterThan(43);
  expect(box.x).toBeGreaterThanOrEqual(-1);
  expect(box.x + box.width).toBeLessThanOrEqual(width + 1);
}

for (const locale of ['en-US', 'es-ES'] as const) {
  const words = WORDS[locale];

  test.describe(`on a phone, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 360, height: 640 }, hasTouch: true });

    test('the menu and the page field work by touch', async ({ page }) => {
      await loadApp(page);
      await page
        .locator('.file-picker input[type="file"]')
        .first()
        .setInputFiles({ name: 'pages.pdf', mimeType: 'application/pdf', buffer: buildPdf(Array(5).fill(LETTER)) });
      await expectPagePainted(page, 1);

      await level(page, words).scrollIntoViewIfNeeded();
      await expectTarget(level(page, words), 360);
      await level(page, words).tap();
      for (const name of [words.fitWidth, words.fitPage, '100%', '400%']) await expectTarget(choice(page, name), 360);
      await choice(page, '100%').tap();
      await expect(level(page, words)).toHaveText('100%');
      await expectWidth(page, 1, 816);
      await level(page, words).tap();
      await choice(page, words.fitPage).tap();
      // Narrow: the width is what limits it.
      await expectFitWidth(page, 1);
      const { height, view } = await boxes(page, 1);
      expect(height).toBeLessThanOrEqual(view.height - 2 * PADDING + 2);

      await field(page, words).scrollIntoViewIfNeeded();
      await expectTarget(field(page, words), 360);
      await field(page, words).tap();
      await page.keyboard.type('9');
      await page.keyboard.press('Enter');
      const said = page.getByRole('alert');
      await expect(said).toHaveText(words.none);
      const box = (await said.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(-1);
      expect(box.x + box.width).toBeLessThanOrEqual(361);
      await page.keyboard.type('4');
      await page.keyboard.press('Enter');
      await expectPagePainted(page, 4);
      await expect(field(page, words)).toHaveValue('4');
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
    });
  });

  test.describe(`at 1280 px, in ${locale}`, () => {
    test.use({ locale, viewport: { width: 1280, height: 720 } });

    test('the bar is one row', async ({ page }) => {
      await loadApp(page);
      await page
        .locator('.file-picker input[type="file"]')
        .first()
        .setInputFiles({ name: 'pages.pdf', mimeType: 'application/pdf', buffer: buildPdf(Array(60).fill(LETTER)) });
      await expectPagePainted(page, 1);
      const rows = await page
        .locator('.viewer__toolbars > *')
        .evaluateAll((nodes) => nodes.map((node) => node.getBoundingClientRect()).map(({ top, bottom }) => ({ top, bottom })));
      expect(Math.max(...rows.map(({ top }) => top))).toBeLessThan(Math.min(...rows.map(({ bottom }) => bottom)));
    });
  });
}
