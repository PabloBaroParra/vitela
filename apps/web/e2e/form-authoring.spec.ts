// Form authoring (T-270): from the Forms panel, arm each kind of field and
// click a page to place it; save, reopen the saved bytes and fill in what was
// placed. Resize, move and delete a placed field, each one undo step. A field
// placed on a /Rotate 90 page lands where it was clicked and reopens fillable.
// A document that forbids changing its form says why and offers nothing.

import { readFileSync } from 'node:fs';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { openForms } from './forms';
import { buildPdf, MODIFY_PROHIBITED } from './pdf';
import { annotationRects } from './pdfObjects';
import { expectOpened, loadApp, openBytes, pageSlot } from './support';

const LETTER = { widthPt: 612, heightPt: 792 } as const;

const saveButton = (page: Page) => page.getByRole('button', { name: 'Save', exact: true });
const undoButton = (page: Page) => page.getByRole('button', { name: 'Undo', exact: true });

async function saveAsDownload(page: Page): Promise<Buffer> {
  const [download] = await Promise.all([page.waitForEvent('download'), saveButton(page).click()]);
  return readFileSync(await download.path());
}

/** The placement layer over page `number` while a field is armed. */
const placementLayer = (page: Page, number = 1) => pageSlot(page, number).locator('.field-placement-layer');

/** Names the next field, arms `kind` and clicks page `number` at `position` (CSS px from its top-left). */
async function placeField(page: Page, panel: Locator, kind: string, name: string, position: { x: number; y: number }, number = 1) {
  await panel.getByLabel('New field name (optional)').fill(name);
  await panel.getByRole('button', { name: kind, exact: true }).click();
  await expect(panel.getByRole('button', { name: kind, exact: true })).toHaveAttribute('aria-pressed', 'true');
  // A locator click scrolls the layer into view first (a raw mouse click under the viewport is lost).
  await placementLayer(page, number).click({ position });
  await expect(panel.getByRole('group', { name: `Edit ${name}` })).toBeVisible({ timeout: 30_000 });
  await expect(placementLayer(page, number)).toHaveCount(0);
}

test('places each kind of field, and the saved file reopens with them fillable', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'blank.pdf', buildPdf([LETTER]));
  const panel = await openForms(page);

  await placeField(page, panel, 'Text field', 'applicant', { x: 60, y: 40 });
  await placeField(page, panel, 'Checkbox', 'agree', { x: 60, y: 110 });
  await placeField(page, panel, 'Radio group', 'plan', { x: 60, y: 160 });
  await placeField(page, panel, 'Dropdown', 'country', { x: 60, y: 260 });
  await expect(page.getByText('Unsaved changes.')).toBeVisible();

  const bytes = await saveAsDownload(page);
  // A text field, a checkbox, two radio buttons and a dropdown.
  expect(annotationRects(bytes, 'Widget')).toHaveLength(5);

  await openBytes(page, 'authored.pdf', bytes);
  const reopened = await openForms(page);
  // Fields the file already had are filled in, not authored.
  await expect(reopened.getByRole('group', { name: /^Edit / })).toHaveCount(0);
  await reopened.getByLabel('applicant').fill('Ada Lovelace');
  await reopened.getByLabel('applicant').press('Enter');
  await reopened.getByLabel('agree').check();
  await reopened.getByRole('radio', { name: 'Option 2' }).check();
  await reopened.getByLabel('country').selectOption('Option 2');

  const filled = await saveAsDownload(page);
  await openBytes(page, 'filled.pdf', filled);
  const final = await openForms(page);
  await expect(final.getByLabel('applicant')).toHaveValue('Ada Lovelace');
  await expect(final.getByLabel('agree')).toBeChecked();
  await expect(final.getByRole('radio', { name: 'Option 2' })).toBeChecked();
  await expect(final.getByLabel('country')).toHaveValue('Option 2');
});

test('resizes, moves and deletes a placed field, and Undo takes each step back', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'blank.pdf', buildPdf([LETTER]));
  const panel = await openForms(page);
  await placeField(page, panel, 'Text field', 'applicant', { x: 60, y: 40 });
  const controls = panel.getByRole('group', { name: 'Edit applicant' });
  await expect(controls.getByLabel('Width (pt)')).toHaveValue('144');
  await expect(controls.getByLabel('Height (pt)')).toHaveValue('36');
  const [placed] = annotationRects(await saveAsDownload(page), 'Widget');

  await controls.getByLabel('Width (pt)').fill('200');
  await controls.getByLabel('Height (pt)').fill('30');
  await controls.getByRole('button', { name: 'Resize' }).click();
  await expect(controls.getByLabel('Width (pt)')).toHaveValue('200');

  await controls.getByRole('button', { name: 'Move' }).click();
  await expect(controls.getByRole('button', { name: 'Move' })).toHaveAttribute('aria-pressed', 'true');
  await placementLayer(page).click({ position: { x: 200, y: 200 } });
  await expect(placementLayer(page)).toHaveCount(0);
  await expect(controls.getByRole('button', { name: 'Move' })).toHaveAttribute('aria-pressed', 'false');

  const [moved] = annotationRects(await saveAsDownload(page), 'Widget');
  const size = (rect: number[]) => [rect[2]! - rect[0]!, rect[3]! - rect[1]!].map(Math.round);
  expect(size(placed!)).toEqual([144, 36]);
  expect(size(moved!)).toEqual([200, 30]);
  // Moved right and down the page (PDF y grows upward).
  expect(moved![0]).toBeGreaterThan(placed![0]! + 50);
  expect(moved![3]).toBeLessThan(placed![3]! - 50);

  await controls.getByRole('button', { name: 'Delete' }).click();
  await expect(panel.getByRole('group', { name: 'Edit applicant' })).toHaveCount(0);

  await undoButton(page).click();
  await expect(controls).toBeVisible();
  await undoButton(page).click(); // the move
  await undoButton(page).click(); // the resize
  await expect(controls.getByLabel('Width (pt)')).toHaveValue('144');
  await expect(controls.getByLabel('Height (pt)')).toHaveValue('36');
  const [back] = annotationRects(await saveAsDownload(page), 'Widget');
  expect(back!.map(Math.round)).toEqual(placed!.map(Math.round));
});

test('Escape lets an armed field go without placing it', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'blank.pdf', buildPdf([LETTER]));
  const panel = await openForms(page);
  await panel.getByRole('button', { name: 'Checkbox', exact: true }).click();
  await expect(placementLayer(page)).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(placementLayer(page)).toHaveCount(0);
  await expect(panel.getByRole('button', { name: 'Checkbox', exact: true })).toHaveAttribute('aria-pressed', 'false');
  await expect(page.getByText('Unsaved changes.')).toHaveCount(0);
});

test('a field placed on a quarter-turned page lands where it was clicked and reopens fillable', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'rotated.pdf', buildPdf([{ ...LETTER, rotate: 90 }]));
  const panel = await openForms(page);
  // The page shows 792 wide by 612 tall: a click near its top-left corner…
  await placeField(page, panel, 'Text field', 'applicant', { x: 30, y: 30 });
  const bytes = await saveAsDownload(page);
  const [rect] = annotationRects(bytes, 'Widget');
  // …is the unrotated page's bottom-left (turned 90 clockwise for display). The
  // field's box is its own frame, 144 by 36 in PDF space: it turns with the page,
  // so it shows sideways, like a text box placed there.
  expect(rect![0]).toBeLessThan(150);
  expect(rect![1]).toBeLessThan(150);
  expect([rect![2]! - rect![0]!, rect![3]! - rect![1]!].map(Math.round)).toEqual([144, 36]);

  await openBytes(page, 'rotated-authored.pdf', bytes);
  const reopened = await openForms(page);
  await reopened.getByLabel('applicant').fill('Turned');
  await reopened.getByLabel('applicant').press('Enter');
  const filled = await saveAsDownload(page);
  await openBytes(page, 'rotated-filled.pdf', filled);
  await expect((await openForms(page)).getByLabel('applicant')).toHaveValue('Turned');
});

test('a document that forbids changing its form says why and offers no field to add', async ({ page }) => {
  const bytes = buildPdf([LETTER], { encrypt: { permissions: MODIFY_PROHIBITED, userPassword: 'reader' } });
  await loadApp(page);
  await page.getByLabel('Open PDF').setInputFiles({ name: 'locked.pdf', mimeType: 'application/pdf', buffer: bytes });
  const password = page.getByRole('dialog', { name: 'Password required' });
  await password.getByLabel('Password').fill('reader');
  await password.getByLabel('Password').press('Enter');
  await expectOpened(page, 'locked.pdf');

  const panel = await openForms(page);
  await expect(panel.getByText(/^Fields cannot be added or changed: .+\.$/)).toBeVisible();
  await expect(panel.getByRole('group', { name: 'Field kind' })).toHaveCount(0);
});
