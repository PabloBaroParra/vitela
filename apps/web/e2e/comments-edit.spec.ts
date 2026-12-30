// What is done to a comment from the comments panel, over the real core: reply,
// edit, resolve and delete, on one the file carries and on one of the session,
// saved and opened again, undone and redone; what is being typed and Save; the
// comments that take no change; the search and the filter; and a phone.

import { readFileSync } from 'node:fs';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { buildPdf, type PageSpec } from './pdf';
import { documentTab, expectOpened, inkedPixelCount, loadApp, openBytes, pageSlot } from './support';

const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
const SCALE = 96 / 72;
/** `/P` granting everything but bit 6, adding or changing annotations. */
const ANNOTATE_PROHIBITED = -4 & ~(1 << 5);
const at = (y: number) => [100, y, 200, y + 40] as const;

/** A red box the page paints with a reply, and a note. */
const PAGES: PageSpec[] = [
  {
    ...LETTER,
    notes: [
      { rect: at(600), contents: 'Check the total', author: 'Ana', subtype: 'Square', color: [1, 0, 0] },
      { rect: at(600), contents: 'Which one?', author: 'Ben', replyTo: 0 },
      { rect: at(300), contents: 'Typo', author: 'Eve' },
    ],
  },
];

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const rows = (page: Page) => page.locator('.comment-row');
const texts = (page: Page) => page.locator('.comment-row__text');
const go = (page: Page, index: number) => rows(page).nth(index).locator('.comment-row__go');
const replies = (page: Page) => page.locator('.comment-reply__text');
const field = (page: Page) => page.locator('.comment-composer textarea');
const said = (page: Page) => page.locator('.viewer__pages > [aria-live]');
const count = (page: Page) => page.locator('.comments-filter__count');

async function openCommented(page: Page, bytes = buildPdf(PAGES), listed = 2) {
  await loadApp(page);
  await openBytes(page, 'commented.pdf', bytes);
  await button(page, 'Comments').click();
  await expect(rows(page)).toHaveCount(listed);
}

async function save(page: Page, ask: () => Promise<void> = () => button(page, 'Save').click()): Promise<Buffer> {
  const [download] = await Promise.all([page.waitForEvent('download'), ask()]);
  await expect(page.getByText(/^Downloaded /)).toBeVisible();
  return readFileSync(await download.path());
}

async function reopen(page: Page, bytes: Buffer) {
  await openBytes(page, 'again.pdf', bytes);
  const comments = page.locator('.workspace:not(.workspace--inactive)').getByRole('button', { name: 'Comments', exact: true });
  if ((await comments.getAttribute('aria-expanded')) !== 'true') await comments.click();
}

/** Undoes or redoes, once the step before it is drawn. */
async function step(page: Page, which: 'Undo' | 'Redo', drawn: () => Promise<void>) {
  await expect(button(page, which)).toHaveAttribute('aria-disabled', 'false');
  await button(page, which).click();
  await drawn();
}

/** Replies to, edits and resolves the comment of row `index`, whose name is `whose`. */
async function change(page: Page, index: number, whose: string, edited: string) {
  await button(page, `Reply to ${whose}`).click();
  await expect(field(page)).toBeFocused();
  await field(page).fill('Yes\n\nboth of them');
  await field(page).press('ControlOrMeta+Enter');
  await expect(replies(page).last()).toHaveText('Yes\n\nboth of them', { useInnerText: true });
  await expect(said(page)).toHaveText('Reply added.');
  await expect(button(page, `Reply to ${whose}`)).toBeFocused();

  await button(page, `Edit comment: ${whose}`).click();
  await expect(field(page)).toBeFocused();
  await field(page).fill(edited);
  await button(page, 'Save comment').click();
  await expect(texts(page).nth(index)).toHaveText(edited);
  await expect(said(page)).toHaveText('Comment edited.');

  await rows(page).nth(index).getByRole('button', { name: /^Resolve comment/ }).click();
  await expect(go(page, index)).toContainText('Status: Completed');
  await expect(said(page)).toHaveText('Comment resolved.');
}

test('a comment of the file is answered, edited and resolved, a step each, and saved', async ({ page }) => {
  await openCommented(page);
  await change(page, 0, 'Ana, Check the total', 'Check it twice');
  await expect(replies(page)).toHaveCount(2);

  await step(page, 'Undo', () => expect(go(page, 0)).not.toContainText('Status'));
  await step(page, 'Undo', () => expect(texts(page).first()).toHaveText('Check the total'));
  await step(page, 'Undo', () => expect(button(page, '1 reply to: Check the total')).toBeVisible());
  await expect(button(page, 'Undo')).toHaveAttribute('aria-disabled', 'true');
  await step(page, 'Redo', () => expect(button(page, '2 replies to: Check the total')).toBeVisible());
  await step(page, 'Redo', () => expect(texts(page).first()).toHaveText('Check it twice'));
  await step(page, 'Redo', () => expect(go(page, 0)).toContainText('Status: Completed'));

  await reopen(page, await save(page));
  const again = page.locator('.workspace:not(.workspace--inactive)');
  await expect(again.locator('.comment-row__go').first()).toHaveText(/^Check it twiceAnaStatus: Completed$/);
  await again.getByRole('button', { name: '2 replies to: Check it twice' }).click();
  await expect(again.locator('.comment-reply__text')).toHaveText(['Which one?', /Yes\s+both of them/]);
});

test('a note of the session takes the same, its mark goes with it, and it is saved', async ({ page }) => {
  await openCommented(page, buildPdf([LETTER]), 0);
  await button(page, 'Note').click();
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.click(slot.x + 300 * SCALE, slot.y + 60 * SCALE);
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('textbox').fill('Mine');
  await dialog.getByRole('button', { name: 'Add note' }).click();
  await expect(rows(page)).toHaveCount(1);
  await change(page, 0, 'Mine', 'Still mine');
  await rows(page).getByRole('button', { name: /^Read note/ }).click();
  await expect(dialog.getByRole('textbox')).toHaveValue('Still mine');
  await dialog.getByRole('button', { name: 'Close' }).click();
  await expect(dialog).toHaveCount(0);

  const mark = page.locator('.annotation-layer [data-kind="note"]');
  await expect(mark).toHaveCount(1);
  await button(page, 'Delete comment: Still mine').click();
  await expect(rows(page)).toHaveCount(0);
  await expect(mark).toHaveCount(0);
  await step(page, 'Undo', () => expect(go(page, 0)).toContainText('Status: Completed'));
  await expect(mark).toHaveCount(1);

  await reopen(page, await save(page));
  const again = page.locator('.workspace:not(.workspace--inactive)');
  await expect(again.locator('.comment-row__go')).toHaveText(/^Still mineStatus: Completed$/);
  await expect(again.getByRole('button', { name: '1 reply to: Still mine' })).toBeVisible();
});

test('deleting a comment of the file takes its replies and its mark off the page, and undo brings them back', async ({ page }) => {
  await openCommented(page);
  const inked = async () => (await inkedPixelCount(page)).inked;
  await expect.poll(inked).toBeGreaterThan(0);
  const before = await inked();
  await button(page, 'Delete comment: Ana, Check the total').click();
  await expect(texts(page)).toHaveText(['Typo']);
  await expect(said(page)).toHaveText('Comment deleted.');
  await expect(go(page, 0)).toBeFocused();
  await expect.poll(inked).toBeLessThan(before);
  await step(page, 'Undo', () => expect(button(page, '1 reply to: Check the total')).toBeVisible());
  await expect.poll(inked).toBe(before);
  await step(page, 'Redo', () => expect(rows(page)).toHaveCount(1));
  await reopen(page, await save(page));
  await expect(page.locator('.workspace:not(.workspace--inactive) .comment-row__text')).toHaveText(['Typo']);
});

test('what is being typed is part of a save, asked for with its key or its button', async ({ page }) => {
  await openCommented(page);
  await button(page, 'Reply to Eve, Typo').click();
  await field(page).fill('By the key');
  await save(page, () => page.keyboard.press('ControlOrMeta+S'));
  await expect(field(page)).toHaveCount(0);
  await expect(replies(page)).toHaveText(['By the key']);
  await expect(button(page, 'Reply to Eve, Typo')).toBeFocused();

  await button(page, 'Edit comment: Eve, Typo').click();
  await field(page).fill('By the button');
  await expect(field(page)).toHaveValue('By the button');
  await button(page, 'Save').click();
  await expect(texts(page).nth(1)).toHaveText('By the button');
  await expect(field(page)).toHaveCount(0);
});

test('a text not sent makes closing the tab or the page ask, until it is put back', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'commented.pdf', buildPdf(PAGES));
  // The tabs are drawn from the second document on.
  await openBytes(page, 'beside.pdf', buildPdf([LETTER]));
  await documentTab(page, 'commented.pdf').click();
  await expect(documentTab(page, 'commented.pdf')).toHaveAttribute('aria-selected', 'true');
  await button(page, 'Comments').click();
  await expect(rows(page)).toHaveCount(2);
  const leavingAsks = () =>
    page.evaluate(() => {
      const leaving = new Event('beforeunload', { cancelable: true });
      window.dispatchEvent(leaving);
      return leaving.defaultPrevented;
    });
  expect(await leavingAsks()).toBe(false);

  await button(page, 'Reply to Eve, Typo').click();
  await field(page).fill('Half a');
  await expect(documentTab(page, 'commented.pdf, unsaved changes')).toBeVisible();
  expect(await leavingAsks()).toBe(true);
  await button(page, 'Close commented.pdf').click();
  const question = page.getByRole('dialog', { name: 'Discard changes?' });
  await question.getByRole('button', { name: 'Keep editing' }).click();
  await expect(question).toHaveCount(0);
  await expect(field(page)).toHaveValue('Half a');

  await button(page, 'Cancel').click();
  await expect(documentTab(page, 'commented.pdf')).toBeVisible();
  expect(await leavingAsks()).toBe(false);
  await button(page, 'Close commented.pdf').click();
  await expectOpened(page, 'beside.pdf');
  await expect(question).toHaveCount(0);
});

test('a comment deleted takes the ones grouped with it, says so, and undo brings them back', async ({ page }) => {
  const notes = [
    { rect: at(600), contents: 'Reworded', author: 'Ana', subtype: 'StrikeOut' },
    { rect: at(600), contents: 'Say it better', author: 'Ana', subtype: 'Caret', replyTo: 0, grouped: true },
    { rect: at(300), contents: 'Typo' },
  ];
  await openCommented(page, buildPdf([{ ...LETTER, notes }]), 3);
  await button(page, 'Delete comment: Ana, Reworded').click();
  await expect(texts(page)).toHaveText(['Typo']);
  await expect(said(page)).toHaveText('Comment deleted, with 1 comment grouped with it.');
  await step(page, 'Undo', () => expect(rows(page)).toHaveCount(3));
  await step(page, 'Redo', () => expect(rows(page)).toHaveCount(1));
  await reopen(page, await save(page));
  await expect(page.locator('.workspace:not(.workspace--inactive) .comment-row__text')).toHaveText(['Typo']);
});

test('a locked comment says so and offers nothing; the others still do', async ({ page }) => {
  const notes = [{ rect: at(600), contents: 'Agreed', author: 'Ana', locked: true }, { rect: at(300), contents: 'Typo' }];
  await openCommented(page, buildPdf([{ ...LETTER, notes }]));
  await expect(rows(page).first()).toContainText('This comment is locked, so it cannot be changed.');
  await expect(rows(page).first().getByRole('button')).toHaveCount(2);
  await expect(button(page, 'Delete comment: Typo')).toBeVisible();
});

test('a file that forbids annotations has its comments read only', async ({ page }) => {
  await loadApp(page);
  const buffer = buildPdf(PAGES, { encrypt: { permissions: ANNOTATE_PROHIBITED, userPassword: 'reader' } });
  await page.getByLabel('Open PDF').setInputFiles({ name: 'restricted.pdf', mimeType: 'application/pdf', buffer });
  const password = page.getByRole('dialog', { name: 'Password required' }).getByLabel('Password');
  await password.fill('reader');
  await password.press('Enter');
  await expectOpened(page, 'restricted.pdf');
  await button(page, 'Comments').click();
  await expect(rows(page)).toHaveCount(2);
  await expect(page.getByText('This PDF does not allow annotations, so its comments can only be read.')).toBeVisible();
  await expect(page.locator('.comment-row__action')).toHaveCount(0);
});

test('with a search on, the count and the list follow each step', async ({ page }) => {
  await openCommented(page);
  const search = page.getByRole('searchbox', { name: 'Search comments' });
  await search.fill('total');
  await expect(count(page)).toHaveText('1 of 2 comments');
  await button(page, 'Edit comment: Ana, Check the total').click();
  await field(page).fill('Done');
  await button(page, 'Save comment').click();
  await expect(rows(page)).toHaveCount(0);
  await expect(count(page)).toHaveText('0 of 2 comments');
  await step(page, 'Undo', () => expect(count(page)).toHaveText('1 of 2 comments'));
  await button(page, 'Delete comment: Ana, Check the total').click();
  await expect(count(page)).toHaveText('0 of 1 comment');
  await search.fill('');
  await expect(texts(page)).toHaveText(['Typo']);

  // The author filter, on who only answered.
  await step(page, 'Undo', () => expect(rows(page)).toHaveCount(2));
  await page.getByText('Filter by author').click();
  await page.getByRole('checkbox', { name: 'Ben' }).check();
  await expect(count(page)).toHaveText('1 of 2 comments');
  await button(page, 'Resolve comment: Ana, Check the total').click();
  await expect(go(page, 0)).toContainText('Status: Completed');
  await expect(count(page)).toHaveText('1 of 2 comments');
});

test('two actions at once are two steps, in order, each on its own comment', async ({ page }) => {
  await openCommented(page);
  const names = ['Delete comment: Ana, Check the total', 'Resolve comment: Eve, Typo'];
  // In one go: the second is pressed on the list as it was before the first.
  await page.evaluate((names) => names.forEach((name) => document.querySelector<HTMLElement>(`[aria-label="${name}"]`)!.click()), names);
  await expect(rows(page)).toHaveCount(1);
  await expect(go(page, 0)).toHaveText(/^TypoEveStatus: Completed$/);
  await step(page, 'Undo', () => expect(go(page, 0)).not.toContainText('Status'));
  await step(page, 'Undo', () => expect(rows(page)).toHaveCount(2));
});

for (const words of [
  { locale: 'en-US', open: 'Open PDF', comments: 'Comments', tools: 'Tools panel', reply: 'Reply to Ana, Check the total', send: 'Send', edit: 'Edit comment: Ana, Check the total', cancel: 'Cancel' },
  { locale: 'es-ES', open: 'Abrir PDF', comments: 'Comentarios', tools: 'Panel de herramientas', reply: 'Responder a Ana, Check the total', send: 'Enviar', edit: 'Editar comentario: Ana, Check the total', cancel: 'Cancelar' },
]) {
  test.describe(`at 360 px in ${words.locale}`, () => {
    test.use({ locale: words.locale, viewport: { width: 360, height: 740 }, hasTouch: true });

    test('everything fits and works to the finger', async ({ page }) => {
      await loadApp(page);
      await page.getByLabel(words.open).setInputFiles({ name: 'commented.pdf', mimeType: 'application/pdf', buffer: buildPdf(PAGES) });
      await expect(page.getByText('commented.pdf —')).toBeAttached({ timeout: 30_000 });
      const toggle = button(page, words.comments);
      if (!(await toggle.isVisible())) await button(page, words.tools).click();
      await toggle.click();
      await expect(rows(page)).toHaveCount(2);

      await button(page, words.reply).tap();
      await expect(field(page)).toBeFocused();
      const send = button(page, words.send);
      await expect(send).toBeInViewport({ ratio: 1 });
      await field(page).fill(`${'x'.repeat(120)}\nend`);
      await expect(send).toBeEnabled();
      expect(await page.locator('.comments-panel').evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
      expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
      // Only where the browser says a finger points: Chromium's emulation does.
      if (await page.evaluate(() => matchMedia('(pointer: coarse)').matches)) await expectTouchable(rows(page).first());
      await send.tap();
      await expect(replies(page)).toHaveCount(2);

      await button(page, words.edit).tap();
      await expect(field(page)).toHaveValue('Check the total');
      await button(page, words.cancel).tap();
      await expect(field(page)).toHaveCount(0);
    });
  });
}

async function expectTouchable(row: Locator) {
  for (const control of await row.getByRole('button').all()) {
    const box = (await control.boundingBox())!;
    expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(43.9);
  }
}
