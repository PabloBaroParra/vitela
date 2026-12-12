// Images to PDF, through the real core: the /images-to-pdf page takes JPEG
// and PNG images (anything else is refused when picked, by name), lists
// them in page order to reorder and remove, and Create PDF makes one page per
// image, which opens in Organize with its changes unsaved, as a merge does.
// An image the core cannot read names its file and makes no PDF.

import { expect, test, type Page } from '@playwright/test';
import { cards, saveAsDownload } from './organize';
import { buildPng } from './png';
import { modeLink } from './support';

/** A 60 × 30 baseline JPEG (RGB, one colour): wider than tall. */
const WIDE_JPEG = Buffer.from(
  '/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAAYEBQYFBAYGBQYHBwYIChAKCgkJChQODwwQFxQYGBcUFhYaHSUfGhsjHBYWICwgIyYnKSopGR8tMC0oMCUoKSj/2wBDAQcHBwoIChMKChMoGhYaKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCgoKCj/wAARCAAeADwDASIAAhEBAxEB/8QAHwAAAQUBAQEBAQEAAAAAAAAAAAECAwQFBgcICQoL/8QAtRAAAgEDAwIEAwUFBAQAAAF9AQIDAAQRBRIhMUEGE1FhByJxFDKBkaEII0KxwRVS0fAkM2JyggkKFhcYGRolJicoKSo0NTY3ODk6Q0RFRkdISUpTVFVWV1hZWmNkZWZnaGlqc3R1dnd4eXqDhIWGh4iJipKTlJWWl5iZmqKjpKWmp6ipqrKztLW2t7i5usLDxMXGx8jJytLT1NXW19jZ2uHi4+Tl5ufo6erx8vP09fb3+Pn6/8QAHwEAAwEBAQEBAQEBAQAAAAAAAAECAwQFBgcICQoL/8QAtREAAgECBAQDBAcFBAQAAQJ3AAECAxEEBSExBhJBUQdhcRMiMoEIFEKRobHBCSMzUvAVYnLRChYkNOEl8RcYGRomJygpKjU2Nzg5OkNERUZHSElKU1RVVldYWVpjZGVmZ2hpanN0dXZ3eHl6goOEhYaHiImKkpOUlZaXmJmaoqOkpaanqKmqsrO0tba3uLm6wsPExcbHyMnK0tPU1dbX2Nna4uPk5ebn6Onq8vP09fb3+Pn6/9oADAMBAAIRAxEAPwChRRRXxp+hhRRRQAUUUUAFFFFABRRRQAUUUUAFFFFABRRRQB//2Q==',
  'base64',
);
/** A 30 × 60 PNG: taller than wide. */
const TALL_PNG = buildPng(30, 60, [20, 120, 200]);

const choose = (page: Page) => page.getByLabel('Choose images');
const create = (page: Page) => page.getByRole('button', { name: 'Create PDF' });
const listed = (page: Page) => page.getByRole('list', { name: 'Images, in page order' }).locator('.images-to-pdf__name');

async function loadTool(page: Page): Promise<void> {
  await page.goto('/images-to-pdf');
  await expect(page.locator('main.app')).toHaveAttribute('data-engine', 'ready', { timeout: 30_000 });
}

/** Each Organize card's page as `portrait` or `landscape`, from its drawn thumbnail. */
async function orientations(page: Page): Promise<string[]> {
  return page
    .locator('.page-card__page')
    .evaluateAll((nodes) =>
      nodes.map((node) => {
        const box = node.getBoundingClientRect();
        return box.width > box.height ? 'landscape' : 'portrait';
      }),
    );
}

test('makes one A4 page per image, in the order chosen, and opens it unsaved in Organize', async ({ page }) => {
  await loadTool(page);
  await expect(page.getByLabel('Open PDF')).toHaveCount(0);
  await expect(create(page)).toBeDisabled();

  await choose(page).setInputFiles([
    { name: 'wide.jpg', mimeType: 'image/jpeg', buffer: WIDE_JPEG },
    { name: 'notes.gif', mimeType: 'image/gif', buffer: Buffer.from('GIF89a') },
    { name: 'tall.png', mimeType: 'image/png', buffer: TALL_PNG },
  ]);
  await expect(page.getByRole('alert')).toContainText('notes.gif');
  await expect(listed(page)).toHaveText(['wide.jpg', 'tall.png']);

  await page.getByRole('button', { name: 'Move tall.png up' }).click();
  await expect(listed(page)).toHaveText(['tall.png', 'wide.jpg']);
  const margin = page.getByLabel('Margin');
  await expect(margin).toBeDisabled();
  await page.getByLabel('Page size').selectOption('a4');
  await margin.selectOption('small');

  await create(page).click();
  await expect(page.getByText('tall.pdf —')).toBeVisible({ timeout: 30_000 });
  await expect(modeLink(page, 'Organize')).toHaveAttribute('aria-current', 'page');
  await expect(cards(page)).toHaveCount(2, { timeout: 30_000 });
  await expect(page.locator('.page-card:not([data-state="rendered"])')).toHaveCount(0, { timeout: 30_000 });
  // The tall image on a portrait A4 page, the wide one turned to landscape.
  expect(await orientations(page)).toEqual(['portrait', 'landscape']);
  await expect(page.getByText('Unsaved changes.')).toBeVisible();

  const { download, bytes } = await saveAsDownload(page);
  expect(download.suggestedFilename()).toBe('tall.pdf');
  const text = bytes.toString('latin1');
  expect(text.startsWith('%PDF-')).toBe(true);
  // The JPEG went in as it was.
  expect(text).toContain('/DCTDecode');
});

test('names an image the core cannot read and makes no PDF', async ({ page }) => {
  await loadTool(page);
  await choose(page).setInputFiles([
    { name: 'fine.png', mimeType: 'image/png', buffer: TALL_PNG },
    { name: 'broken.png', mimeType: 'image/png', buffer: Buffer.from('not really a png') },
  ]);
  await create(page).click();
  await expect(page.getByRole('alert')).toContainText('broken.png could not be read');
  await expect(cards(page)).toHaveCount(0);
  await expect(page.getByText('Unsaved changes.')).toHaveCount(0);

  // Removing it lets the rest through.
  await page.getByRole('button', { name: 'Remove broken.png' }).click();
  await create(page).click();
  await expect(page.getByText('fine.pdf —')).toBeVisible({ timeout: 30_000 });
});

test('speaks Spanish under /es/', async ({ page }) => {
  await page.goto('/es/images-to-pdf');
  await expect(page.locator('main.app')).toHaveAttribute('data-engine', 'ready', { timeout: 30_000 });
  await expect(page.getByRole('heading', { name: 'Imágenes a PDF' })).toBeVisible();
  await expect(page.getByLabel('Elegir imágenes')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Crear PDF' })).toBeDisabled();
});
