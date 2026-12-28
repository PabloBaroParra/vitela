// Finding text: case ignored until "Match case" is on, the place kept when it
// changes, accents, and the keys (Ctrl/⌘+F, Enter, F3, Escape) with the focus
// on the pages, in a text editor, outside the editor, with a selection, in two
// tabs and in a page that is not ours. On a 360 px phone by touch, in both
// languages.

import { expect, test, type Page } from '@playwright/test';
import { HOST_PORT } from './host/vite.config';
import { buildPdf, lineBaseline, type PageSpec } from './pdf';
import { activeWorkspace, documentTab, expectOpened, expectPagePainted, goToMode, loadApp, modeLink, openBytes, pageSlot, selectionMenu, selectionToolbar } from './support';

const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
const withLines = (...lines: string[]): PageSpec => ({ ...LETTER, lines });
/** "vitela" on the odd pages, each written its own way but the last. */
const VITELAS = [withLines('vitela'), LETTER, withLines('Vitela'), LETTER, withLines('VITELA'), LETTER, withLines('vitela')];
const SCALE = 96 / 72;

const field = (page: Page) => activeWorkspace(page).getByRole('searchbox', { name: 'Find in document' });
const results = (page: Page) => activeWorkspace(page).getByLabel('Search results');
const matchCase = (page: Page) => activeWorkspace(page).getByRole('button', { name: 'Match case' });
const pages = (page: Page) => activeWorkspace(page).locator('.viewer__scroller');
/** The current match is drawn on page `number`. */
const expectCurrentOn = (page: Page, number: number) => expect(pageSlot(page, number).locator('.search-hit--current')).toHaveCount(1);
/** What is selected in the search field, while it has the focus. */
const marked = (page: Page) =>
  field(page).evaluate((node: HTMLInputElement) =>
    document.activeElement === node ? node.value.slice(node.selectionStart!, node.selectionEnd!) : null,
  );

async function find(page: Page, text: string, answer: string) {
  await field(page).fill(text);
  await field(page).press('Enter');
  await expect(results(page)).toHaveText(answer);
}

/** Double-clicks `pt` points along the first line of page 1. */
async function selectWordAt(page: Page, pt: number) {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.dblclick(slot.x + pt * SCALE, slot.y + (792 - lineBaseline(LETTER, 0) - 6) * SCALE);
  await expect(selectionToolbar(page)).toBeVisible();
}

/** Presses `key` and tells whether the editor took it (`true`) or left it to the browser. */
async function taken(page: Page, key: string): Promise<boolean> {
  await page.evaluate(() => {
    const state = window as unknown as { taken?: boolean };
    state.taken = undefined;
    // Captured, as the editor's own, and added after it: it runs next.
    const listener = (event: KeyboardEvent) => {
      if (['Control', 'Meta', 'Shift'].includes(event.key)) return;
      window.removeEventListener('keydown', listener, true);
      state.taken = event.defaultPrevented;
      // The browser running this must not open its own find.
      event.preventDefault();
    };
    window.addEventListener('keydown', listener, true);
  });
  await page.keyboard.press(key);
  await page.waitForFunction(() => (window as unknown as { taken?: boolean }).taken !== undefined);
  return page.evaluate(() => (window as unknown as { taken: boolean }).taken);
}

test('finds whatever the case, and Match case narrows it down without losing the place', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'vitelas.pdf', buildPdf(VITELAS));
  await expect(matchCase(page)).toHaveAttribute('aria-pressed', 'false');
  await find(page, 'vitela', '1 of 4');
  await expectCurrentOn(page, 1);
  await field(page).press('Enter');
  await field(page).press('Enter');
  await expect(results(page)).toHaveText('3 of 4');
  await expectCurrentOn(page, 5);

  // "VITELA" is no match any more: on to the closest one, not back to the first.
  await matchCase(page).click();
  await expect(matchCase(page)).toHaveAttribute('aria-pressed', 'true');
  await expect(results(page)).toHaveText('2 of 2');
  await expectCurrentOn(page, 7);
  await matchCase(page).click();
  await expect(results(page)).toHaveText('4 of 4');
  await expectCurrentOn(page, 7);

  await matchCase(page).click();
  await expect(results(page)).toHaveText('2 of 2');
  await find(page, 'VITELA', '1 of 1');
  await expectCurrentOn(page, 5);
});

test('an accent is part of the letter, whatever its case', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'accents.pdf', buildPdf([withLines('El Niño y el NIÑO, un nino', 'Ácido y acido')], { accents: true }));
  await find(page, 'niño', '1 of 2');
  await find(page, 'nino', '1 of 1');
  await find(page, 'ÁCIDO', '1 of 1');
  await matchCase(page).click();
  await expect(results(page)).toHaveText('No matches');
});

test('Ctrl/⌘+F goes from the pages to the field, Enter and F3 go through the matches, Escape goes back', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'vitelas.pdf', buildPdf(VITELAS));
  await pages(page).focus();
  expect(await taken(page, 'ControlOrMeta+f')).toBe(true);
  await expect(field(page)).toBeFocused();
  await page.keyboard.type('vitela');
  await page.keyboard.press('Enter');
  await expect(results(page)).toHaveText('1 of 4');
  await page.keyboard.press('Shift+Enter');
  await expect(results(page)).toHaveText('4 of 4');
  await expectCurrentOn(page, 7);

  await page.keyboard.press('Escape');
  await expect(pages(page)).toBeFocused();
  await expect(field(page)).toHaveValue('vitela');
  await expectCurrentOn(page, 7);
  expect(await taken(page, 'F3')).toBe(true);
  await expect(results(page)).toHaveText('1 of 4');
  await expectCurrentOn(page, 1);
  expect(await taken(page, 'Shift+F3')).toBe(true);
  await expect(results(page)).toHaveText('4 of 4');

  // What is there is selected, to type over; once more is the browser's own find.
  await page.keyboard.press('ControlOrMeta+f');
  await expect.poll(() => marked(page)).toBe('vitela');
  expect(await taken(page, 'ControlOrMeta+f')).toBe(false);
  await field(page).fill('');
  await expect(page.locator('.search-hit')).toHaveCount(0);
});

test('selected text is what to look for: Ctrl/⌘+F takes it, "Find in document" searches at once', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'words.pdf', buildPdf([withLines('Hello Vitela words'), withLines('VITELA')]));
  await selectWordAt(page, 140);
  await page.keyboard.press('ControlOrMeta+f');
  await expect.poll(() => marked(page)).toBe('Vitela');
  await expect(results(page)).toHaveText('');
  await page.keyboard.press('Enter');
  await expect(results(page)).toHaveText('1 of 2');

  await selectWordAt(page, 90);
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.click(slot.x + 90 * SCALE, slot.y + (792 - lineBaseline(LETTER, 0) - 6) * SCALE, { button: 'right' });
  await expect(selectionMenu(page).getByRole('menuitem', { name: 'Copy' })).toBeFocused();
  await selectionMenu(page).getByRole('menuitem', { name: 'Find in document' }).click();
  await expect(results(page)).toHaveText('1 of 1');
  await expect.poll(() => marked(page)).toBe('Hello');
});

test('outside the editor the key is the browser’s; from an open text editor it keeps what was typed there', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'line.pdf', buildPdf([withLines('first line')]));
  await modeLink(page, 'Home').focus();
  expect(await taken(page, 'ControlOrMeta+f')).toBe(false);
  expect(await taken(page, 'F3')).toBe(false);
  await expect(modeLink(page, 'Home')).toBeFocused();

  await goToMode(page, 'Edit');
  await expect(pageSlot(page, 1).locator('.content-layer')).toHaveAttribute('data-state', 'ready');
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.click(slot.x + 100 * SCALE, slot.y + (792 - lineBaseline(LETTER, 0) - 6) * SCALE);
  await expect(page.locator('.content-outline[data-state="selected"]')).toHaveCount(1);
  await page.keyboard.press('Enter');
  const editor = page.getByRole('textbox', { name: 'Edit text “first line”' });
  await expect(editor).toBeFocused();
  await editor.fill('second line');
  expect(await taken(page, 'ControlOrMeta+f')).toBe(true);
  await expect(field(page)).toBeFocused();
  await expect(editor).toHaveCount(0);
  await expect(page.getByText('Unsaved changes.')).toBeVisible();
  await find(page, 'SECOND', '1 of 1');
});

test('each tab has a search of its own, and the key goes to the one on screen', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'first.pdf', buildPdf(VITELAS));
  await find(page, 'vitela', '1 of 4');
  await openBytes(page, 'second.pdf', buildPdf([withLines('Vitela')]));
  await expect(field(page)).toHaveValue('');
  await pages(page).focus();
  await page.keyboard.press('ControlOrMeta+f');
  await expect(field(page)).toBeFocused();
  await matchCase(page).click();
  await find(page, 'vitela', 'No matches');

  await documentTab(page, 'first.pdf').click();
  await expectOpened(page, 'first.pdf');
  await expect(results(page)).toHaveText('1 of 4');
  await expect(matchCase(page)).toHaveAttribute('aria-pressed', 'false');
  await pages(page).focus();
  await page.keyboard.press('ControlOrMeta+f');
  await expect.poll(() => marked(page)).toBe('vitela');
});

test('in a page that is not ours the key is the host’s until the focus is in the editor', async ({ page }) => {
  await page.goto(`http://127.0.0.1:${HOST_PORT}/`);
  await expect(page.getByLabel('Open PDF')).toBeAttached({ timeout: 30_000 });
  await openBytes(page, 'hosted.pdf', buildPdf(VITELAS));
  await page.locator('#host-button').focus();
  expect(await taken(page, 'ControlOrMeta+f')).toBe(false);
  await pages(page).focus();
  expect(await taken(page, 'ControlOrMeta+f')).toBe(true);
  await expect(field(page)).toBeFocused();
  await find(page, 'vitela', '1 of 4');
});

const WORDS = {
  'en-US': { open: 'Open PDF', find: 'Find in document', matchCase: 'Match case', all: '1 of 4', exact: '1 of 2' },
  'es-ES': { open: 'Abrir PDF', find: 'Buscar en el documento', matchCase: 'Distinguir mayúsculas', all: '1 de 4', exact: '1 de 2' },
} as const;

async function openVitelas(page: Page, open: string) {
  await loadApp(page);
  await page.getByLabel(open).setInputFiles({ name: 'vitelas.pdf', mimeType: 'application/pdf', buffer: buildPdf(VITELAS) });
  await expectPagePainted(page, 1);
}

for (const [locale, words] of Object.entries(WORDS)) {
  test.describe(locale, () => {
    test.use({ locale });

    test('the toggle sits inside the field, which is no wider for it', async ({ page }) => {
      await page.setViewportSize({ width: 1280, height: 720 });
      await openVitelas(page, words.open);
      const input = (await page.getByRole('searchbox', { name: words.find }).boundingBox())!;
      const toggle = (await page.getByRole('button', { name: words.matchCase }).boundingBox())!;
      // The field is as wide as it was without the toggle: 12em and its 18 px of edges.
      expect(Math.abs(input.width - 186)).toBeLessThan(2);
      expect(toggle.x).toBeGreaterThan(input.x + input.width / 2);
      expect(toggle.x + toggle.width).toBeLessThanOrEqual(input.x + input.width + 1);
      expect(toggle.y).toBeGreaterThanOrEqual(input.y - 1);
      expect(toggle.y + toggle.height).toBeLessThanOrEqual(input.y + input.height + 1);
    });

    test.describe('by touch', () => {
      test.use({ viewport: { width: 360, height: 740 }, hasTouch: true });

      test('at 360 px Ctrl/⌘+F brings the field into view, and its controls take a finger', async ({ page, browserName }) => {
        await openVitelas(page, words.open);
        await pages(page).focus();
        await page.keyboard.press('ControlOrMeta+f');
        const input = page.getByRole('searchbox', { name: words.find });
        const toggle = page.getByRole('button', { name: words.matchCase });
        await expect(input).toBeFocused();
        await expect(input).toBeInViewport({ ratio: 0.95 });
        await page.keyboard.type('vitela');
        await page.keyboard.press('Enter');
        await expect(page.locator('.text-toolbar__result')).toHaveText(words.all);
        await toggle.tap();
        await expect(page.locator('.text-toolbar__result')).toHaveText(words.exact);
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
        // Only Chromium's touch screen is a coarse pointer to the page's styles.
        if (browserName !== 'chromium') return;
        for (const button of await page.locator('.text-toolbar__search button, .text-toolbar__search input').all()) {
          const { width, height } = (await button.boundingBox())!;
          expect(width).toBeGreaterThanOrEqual(43.5);
          expect(height).toBeGreaterThanOrEqual(43.5);
        }
      });
    });
  });
}
