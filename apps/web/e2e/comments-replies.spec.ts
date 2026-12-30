// The conversation of each comment in the comments panel, over the real core's
// threads: its replies folded under it and its status in words, unfolded by
// hand, by going to the comment and by a search that finds something in them;
// an undo that takes a conversation away; and a phone, in Spanish.

import { expect, test, type Page } from '@playwright/test';
import { cards, openOrganize, toolbar } from './organize';
import { buildPdf, type PageSpec } from './pdf';
import { goToMode, loadApp, openBytes } from './support';

const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
const at = (y: number) => [100, y, 120, y + 20] as const;
/** As `buildPdf` takes strings: one character per byte. */
const utf16 = (text: string) => Buffer.from(`\uFEFF${text}`, 'utf16le').swap16().toString('latin1');

/** Page 1: a comment completed with three replies (the second to the first), a rejected one and an open one; page 2: one with no replies. */
const PAGES: PageSpec[] = [
  {
    ...LETTER,
    notes: [
      { rect: at(700), contents: 'Check the total', author: 'Ana', date: 'D:20261210090500Z', subtype: 'Highlight' },
      { rect: at(700), contents: 'Which one?', author: 'Ben', date: "D:20261211090500+01'00'", replyTo: 0 },
      { rect: at(700), contents: utf16('شكرا جزيلا'), author: utf16('سارة'), replyTo: 1 },
      { rect: at(700), contents: `See ${'x'.repeat(300)}`, replyTo: 0 },
      { rect: at(700), contents: 'Completed set by Ben', author: 'Ben', replyTo: 0, state: 'Completed' },
      { rect: at(500), contents: 'Drop this page', author: 'Ben' },
      { rect: at(500), contents: '', author: 'Ana', replyTo: 5, state: 'Rejected' },
      { rect: at(300), contents: 'Typo', author: 'Ana' },
      { rect: at(300), contents: 'Where?', author: 'Ben', replyTo: 7 },
    ],
  },
  { ...LETTER, notes: [{ rect: at(700), contents: 'Loose end' }] },
];

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const panel = (page: Page, name = 'Comments') => page.getByRole('complementary', { name, exact: true });
const rows = (page: Page) => page.locator('.comment-row');
const replies = (page: Page) => page.locator('.comment-reply');
const TOTAL = '3 replies to: Check the total';

async function openReviewed(page: Page) {
  await loadApp(page);
  await openBytes(page, 'reviewed.pdf', buildPdf(PAGES));
  await button(page, 'Comments').click();
  await expect(rows(page)).toHaveCount(4);
}

test('the replies and the status are under their comment, unfolded from the keyboard', async ({ page }) => {
  await openReviewed(page);
  await expect(rows(page).locator('.comment-row__go')).toHaveText([
    /Check the total.*Ana · 2026-12-10 09:05.*Status: Completed/,
    /Drop this page.*Status: Rejected/,
    /^TypoAna$/,
    'Loose end',
  ]);
  await expect(rows(page).locator('.comment-row__toggle')).toHaveText(['3 replies', '1 reply']);
  await expect(replies(page)).toHaveCount(0);

  const toggle = button(page, TOTAL);
  await toggle.focus();
  await page.keyboard.press('Enter');
  await expect(toggle).toHaveAttribute('aria-expanded', 'true');
  const list = rows(page).first().getByRole('list', { name: 'Replies' });
  await expect(list.getByRole('listitem')).toHaveText([/^Ben · 2026-12-11 09:05Which one\?$/, /^سارةشكرا جزيلا$/, /^See x{300}$/]);
  // Long text wraps in the panel, and a right-to-left one starts at the right.
  expect(await panel(page).evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
  expect(await list.locator('.comment-reply__text').nth(1).evaluate((node) => getComputedStyle(node).direction)).toBe('rtl');
  await page.keyboard.press('Space');
  await expect(toggle).toHaveAttribute('aria-expanded', 'false');
  await expect(replies(page)).toHaveCount(0);
  await expect(toggle).toBeFocused();
});

test('a comment grouped with an annotation without text is listed, and dates read as the file writes them', async ({ page }) => {
  await loadApp(page);
  const grouped: PageSpec = {
    ...LETTER,
    notes: [
      { rect: at(700), contents: '', subtype: 'StrikeOut' },
      { rect: at(700), contents: 'Say it better', author: 'Ana', date: 'D:20240305', subtype: 'Caret', replyTo: 0, grouped: true },
      { rect: at(500), contents: 'Old', date: 'D:2024' },
      { rect: at(500), contents: 'Made on a Mac', date: "D:20240306101500Z00'00'", replyTo: 2 },
      { rect: at(500), contents: 'No last apostrophe', date: "D:20240307101500+01'00", replyTo: 2 },
    ],
  };
  await openBytes(page, 'grouped.pdf', buildPdf([grouped]));
  await button(page, 'Comments').click();
  await expect(rows(page).locator('.comment-row__go')).toHaveText(['Say it betterAna · 2024-03-05', 'Old2024']);
  await button(page, '2 replies to: Old').click();
  await expect(replies(page)).toHaveText(['2024-03-06 10:15Made on a Mac', '2024-03-07 10:15No last apostrophe']);
  await rows(page).first().getByRole('button', { name: /^Read note/ }).click();
  await expect(page.getByRole('dialog').locator('.note-dialog__byline')).toHaveText('Ana · 2024-03-05');
});

test('replies are no stops of their own; going to a comment marks it and unfolds them', async ({ page }) => {
  await openReviewed(page);
  const status = page.locator('.annotation-nav__status');
  await button(page, 'Next annotation').click();
  await expect(status).toHaveText('Comment on page 1, 1 of 4');
  await expect(replies(page)).toHaveCount(3);
  await button(page, 'Next annotation').click();
  await expect(status).toHaveText('Comment on page 1, 2 of 4');
  await expect(replies(page)).toHaveCount(0);

  await rows(page).nth(2).locator('.comment-row__go').click();
  await expect(status).toHaveText('Comment on page 1, 3 of 4');
  await expect(page.locator('.annotation-ring')).toBeVisible();
  await expect(replies(page)).toHaveText(['BenWhere?']);
  await expect(page.getByText('Unsaved changes.')).toHaveCount(0);
});

test('the search and the author filter look into the replies, and unfold what they find', async ({ page }) => {
  await openReviewed(page);
  const search = panel(page).getByRole('searchbox');
  const count = page.locator('.comments-filter__count');
  await search.fill('which');
  await expect(rows(page)).toHaveCount(1);
  await expect(replies(page)).toHaveCount(3);
  await expect(count).toHaveText('1 of 4 comments');
  // Words across the conversation; only the comment has this one.
  await search.fill('total ben');
  await expect(count).toHaveText('1 of 4 comments');
  await search.fill('total');
  await expect(replies(page)).toHaveCount(0);
  await expect(rows(page)).toHaveCount(1);
  await search.fill('');
  await expect(rows(page)).toHaveCount(4);

  await panel(page).getByText('Filter by author').click();
  await panel(page).getByRole('checkbox', { name: 'Ben' }).check();
  await expect(count).toHaveText('3 of 4 comments');
  await expect(replies(page)).toHaveCount(4);
});

test('an undo takes away a conversation that came with an added PDF', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'base.pdf', buildPdf([LETTER]));
  await openOrganize(page);
  await page.getByLabel('Add PDFs').setInputFiles({ name: 'reviewed.pdf', mimeType: 'application/pdf', buffer: buildPdf(PAGES) });
  await expect(cards(page)).toHaveCount(3, { timeout: 30_000 });
  await expect(toolbar(page).getByRole('button', { name: 'Undo', exact: true })).toHaveAttribute('aria-disabled', 'false');
  await goToMode(page, 'Annotate');
  await button(page, 'Comments').click();
  await expect(rows(page)).toHaveCount(4);
  await button(page, TOTAL).click();
  await expect(replies(page)).toHaveCount(3);
  await button(page, 'Undo').click();
  await expect(rows(page)).toHaveCount(0);
  await expect(panel(page)).toContainText('This document has no comments.');
  await button(page, 'Redo').click();
  await expect(rows(page)).toHaveCount(4);
});

test.describe('in Spanish at 360 px', () => {
  test.use({ locale: 'es-ES', viewport: { width: 360, height: 740 }, hasTouch: true });

  test('the conversation fits, and works to the finger', async ({ page }) => {
    await loadApp(page);
    await page.getByLabel('Abrir PDF').setInputFiles({ name: 'informe.pdf', mimeType: 'application/pdf', buffer: buildPdf(PAGES) });
    await expect(page.getByText('informe.pdf —')).toBeAttached({ timeout: 30_000 });
    const toggle = button(page, 'Comentarios');
    if (!(await toggle.isVisible())) await button(page, 'Panel de herramientas').click();
    await toggle.click();
    await expect(rows(page)).toHaveCount(4);
    await expect(rows(page).first()).toContainText('Estado: Completado');
    await expect(rows(page).nth(1)).toContainText('Estado: Rechazado');
    const unfold = button(page, '3 respuestas a: Check the total');
    await unfold.tap();
    await expect(rows(page).first().getByRole('list', { name: 'Respuestas' }).getByRole('listitem')).toHaveCount(3);
    expect(await panel(page, 'Comentarios').evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
    // Only where the browser says a finger points: Chromium's emulation does.
    if (await page.evaluate(() => matchMedia('(pointer: coarse)').matches)) {
      for (const control of await rows(page).first().getByRole('button').all()) {
        const box = (await control.boundingBox())!;
        expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(43.9);
      }
    }
  });
});
