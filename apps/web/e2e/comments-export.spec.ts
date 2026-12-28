// Export summary: the comments panel's menu, the real core's threads and the
// bytes of the files it downloads, which are the ones the Linux shell writes.

import { readFileSync } from 'node:fs';
import { expect, test, type Page } from '@playwright/test';
import { buildPdf, COPY_PROHIBITED, type PageSpec } from './pdf';
import { expectOpened, loadApp, openBytes } from './support';

const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
const at = (y: number) => [100, y, 120, y + 20] as const;

/** A text string in UTF-16, as `buildPdf` takes strings: one character per byte. */
const utf16 = (text: string) => Buffer.from(`\uFEFF${text}`, 'utf16le').swap16().toString('latin1');

/** A resolved highlight with a reply, a formula nobody signed, and a note on page 2; page 1's are listed bottom up. */
const PAGES: PageSpec[] = [
  {
    ...LETTER,
    notes: [
      { rect: at(500), contents: '=HYPERLINK("http://x", "total")' },
      { rect: at(700), contents: 'Check the total, *all* of it', author: 'Ana', date: 'D:20261210090500Z', subtype: 'Highlight', color: [1, 0.902, 0] },
      { rect: at(700), contents: 'Está corregido', author: 'Ben', date: "D:20261211090500+01'00'", replyTo: 1 },
      { rect: at(700), contents: '', author: 'Ben', replyTo: 1, state: 'Completed' },
    ],
  },
  { ...LETTER, notes: [{ rect: at(700), contents: utf16('Missing figure 📈\n# 2 مرحبا'), author: 'Ana', date: "D:20261212090500-05'30'" }] },
];

const panel = (page: Page, name = 'Comments') => page.getByRole('complementary', { name, exact: true });
const menu = (page: Page, name = 'Export summary') => page.getByRole('button', { name, exact: true });

/** What `act` downloads: its name and its bytes. */
async function downloaded(page: Page, act: () => Promise<unknown>): Promise<{ name: string; text: string }> {
  const [download] = await Promise.all([page.waitForEvent('download'), act()]);
  return { name: download.suggestedFilename(), text: readFileSync(await download.path()).toString('utf8') };
}

test('exports the shown comments as CSV and all of them as Markdown, from the keyboard', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'report.pdf', buildPdf(PAGES));
  await page.getByRole('button', { name: 'Comments', exact: true }).click();

  await panel(page).getByRole('searchbox').fill('TOTAL');
  await menu(page).focus();
  await page.keyboard.press('ArrowUp');
  await expect(page.getByRole('menuitem', { name: 'CSV spreadsheet (.csv)' })).toBeFocused();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Export which comments?' });
  await expect(dialog).toContainText('The search and filter show 2 of 3 comments.');
  await expect(dialog.getByRole('button', { name: 'Shown (2)' })).toBeFocused();
  const csv = await downloaded(page, () => page.keyboard.press('Enter'));
  expect(csv.name).toBe('report-comments.csv');
  expect(csv.text).toBe(
    '\uFEFFThread,Page,Type,Entry,Author,Date,Color,Status,Text\r\n' +
      '1,1,Highlight,Comment,Ana,2026-12-10 09:05 UTC,#FFE600,Resolved,"Check the total, *all* of it"\r\n' +
      '1,1,Highlight,Reply,Ben,2026-12-11 09:05 +01:00,#FFE600,Resolved,Está corregido\r\n' +
      '2,1,Note,Comment,No author,,,Open,"\'=HYPERLINK(""http://x"", ""total"")"\r\n',
  );
  await expect(page.getByText('Downloaded report-comments.csv: summary of 2 comments.')).toBeVisible();
  await expect(menu(page)).toBeFocused();

  // With nothing hidden, there is nothing to ask.
  await panel(page).getByRole('button', { name: 'Clear search and filter' }).click();
  await menu(page).click();
  const markdown = await downloaded(page, () => page.getByRole('menuitem', { name: 'Markdown (.md)' }).click());
  expect(markdown.name).toBe('report-comments.md');
  expect(markdown.text).toBe(`# Comments on report.pdf

3 comments.

## Page 1

### 1. Highlight · Ana · 2026-12-10 09:05 UTC · Resolved

Color: #FFE600

> Check the total, \\*all\\* of it

- **Ben** · 2026-12-11 09:05 +01:00: Está corregido

### 2. Note · No author · Open

> \\=HYPERLINK("http://x", "total")

## Page 2

### 3. Note · Ana · 2026-12-12 09:05 -05:30 · Open

> Missing figure 📈
> \\# 2 مرحبا
`);
  await expect(page.getByText('Downloaded report-comments.md: summary of 3 comments.')).toBeVisible();
  await expect(page.getByText('Unsaved changes.')).toHaveCount(0);
});

test('a comment whose reply the search finds is exported whole, a review state not as text but as its status', async ({ page }) => {
  await loadApp(page);
  const reviewed: PageSpec = {
    ...LETTER,
    notes: [
      { rect: at(700), contents: 'Check the total;=1+1', author: 'Ana' },
      { rect: at(700), contents: 'Fixed', author: 'Ben', replyTo: 0 },
      { rect: at(700), contents: 'Completed set by Ben', author: 'Ben', replyTo: 0, state: 'Completed' },
      { rect: at(500), contents: 'Typo', author: 'Ana' },
    ],
  };
  await openBytes(page, 'report.pdf', buildPdf([reviewed]));
  await page.getByRole('button', { name: 'Comments', exact: true }).click();
  await panel(page).getByRole('searchbox').fill('completed set');
  await expect(panel(page).getByText('No comments match.')).toBeVisible();
  await panel(page).getByRole('searchbox').fill('fixed');
  await expect(panel(page).locator('.comment-row')).toHaveCount(1);
  await menu(page).click();
  await page.getByRole('menuitem', { name: 'CSV spreadsheet (.csv)' }).click();
  const csv = await downloaded(page, () => page.getByRole('button', { name: 'Shown (1)' }).click());
  expect(csv.text).toBe(
    "\uFEFFThread,Page,Type,Entry,Author,Date,Color,Status,Text\r\n1,1,Note,Comment,Ana,,,Resolved,Check the total;'=1+1\r\n1,1,Note,Reply,Ben,,,Resolved,Fixed\r\n",
  );
});

test('a document that forbids extracting its text says so, and nothing downloads', async ({ page }) => {
  await loadApp(page);
  const locked = buildPdf(PAGES, { encrypt: { permissions: COPY_PROHIBITED, userPassword: 'user-e2e' } });
  await page.getByLabel('Open PDF').setInputFiles({ name: 'locked.pdf', mimeType: 'application/pdf', buffer: locked });
  const prompt = page.getByRole('dialog', { name: 'Password required' });
  await prompt.getByLabel('Password').fill('user-e2e');
  await prompt.getByLabel('Password').press('Enter');
  await expectOpened(page, 'locked.pdf');
  let downloads = 0;
  page.on('download', () => downloads++);

  await page.getByRole('button', { name: 'Comments', exact: true }).click();
  // Still there to read.
  await expect(panel(page).locator('.comment-row__go')).not.toHaveCount(0);
  await expect(menu(page)).toHaveAttribute('aria-disabled', 'true');
  await expect(menu(page)).toHaveAccessibleDescription(/does not permit copying or extracting its text/);
  await expect(panel(page).getByText('so its comments cannot be exported.')).toBeVisible();
  await menu(page).focus();
  await page.keyboard.press('Enter');
  await menu(page).click({ force: true });
  await expect(page.getByRole('menu')).toHaveCount(0);
  expect(downloads).toBe(0);
});

test.describe('in Spanish, on a phone', () => {
  test.use({ locale: 'es-ES' });

  test('the menu and the question fit at 360 px', async ({ page }) => {
    await page.setViewportSize({ width: 360, height: 740 });
    await loadApp(page);
    await page.getByLabel('Abrir PDF').setInputFiles({ name: 'informe.pdf', mimeType: 'application/pdf', buffer: buildPdf(PAGES) });
    await expect(page.getByText('informe.pdf —')).toBeAttached({ timeout: 30_000 });
    const toggle = page.getByRole('button', { name: 'Comentarios', exact: true });
    if (!(await toggle.isVisible())) await page.getByRole('button', { name: 'Panel de herramientas', exact: true }).click();
    await toggle.click();
    const inside = async (box: { x: number; width: number } | null) => {
      expect(box!.x).toBeGreaterThanOrEqual(0);
      expect(box!.x + box!.width).toBeLessThanOrEqual(360);
    };
    // One row, with room to spare for wider fonts.
    const export_ = menu(page, 'Exportar resumen');
    const title = (await panel(page, 'Comentarios').getByRole('heading', { level: 2 }).boundingBox())!;
    const button = (await export_.boundingBox())!;
    expect(button.x).toBeGreaterThan(title.x + title.width + 40);
    await panel(page, 'Comentarios').getByRole('searchbox').fill('total');
    await export_.click();
    await inside(await page.getByRole('menu').boundingBox());
    await page.getByRole('menuitem', { name: 'Hoja de cálculo CSV (.csv)' }).click();
    const dialog = page.getByRole('dialog', { name: '¿Qué comentarios quieres exportar?' });
    await inside(await dialog.boundingBox());
    expect(await dialog.evaluate((node) => node.scrollWidth <= node.clientWidth)).toBe(true);
    const file = await downloaded(page, () => dialog.getByRole('button', { name: 'Mostrados (2)' }).click());
    expect(file.name).toBe('informe-comentarios.csv');
    expect(file.text).toContain('1,1,Resaltado,Respuesta,Ben,2026-12-11 09:05 +01:00,#FFE600,Resuelto,Está corregido\r\n');
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(360);
  });
});
