// Remove password: Protect's inverse, through the real core. Only the owner
// may lift the protection: a document opened with its permissions password
// needs nothing typed, one opened with its open password asks for the
// permissions password in the dialog, and the core checks it. The copy is a
// download that opens with no prompt, and the open document keeps its
// protection. (Pending edits in the copy are pinned by the
// core's tests: a one-password open cannot save page edits, so none is made here.)
// The Unlock PDF tile (/unlock) lands in the Protect mode, next to Protect.

import { readFileSync } from 'node:fs';
import { expect, test, type Download, type Locator, type Page } from '@playwright/test';
import { cards, openOrganize, tool } from './organize';
import { expectOpened, fixtureBytes, goToMode, loadApp, openFixture, openTool, openToolsPanel, toolButton, toolsButton } from './support';

const THREE_PAGES = 'compress/vector_only.pdf';
// tests/fixtures/README.md, encrypted/ corpus.
const ENCRYPTED = 'encrypted/aes_128_user_and_owner.pdf';
const ENCRYPTED_USER_PASSWORD = 'user-aes-pass';
const ENCRYPTED_OWNER_PASSWORD = 'owner-aes-pass';
const OPEN_PASSWORD = 'open-e2e-pass';
const PERMISSIONS_PASSWORD = 'permissions-e2e-pass';

const unlockDialog = (page: Page) => page.getByRole('dialog', { name: 'Remove password' });
const passwordPrompt = (page: Page) => page.getByRole('dialog', { name: 'Password required' });

async function openDialog(page: Page): Promise<Locator> {
  await openTool(page, 'Remove password');
  const dialog = unlockDialog(page);
  await expect(dialog).toBeVisible({ timeout: 30_000 });
  return dialog;
}

async function toDownload(page: Page, confirm: Locator): Promise<{ download: Download; bytes: Buffer }> {
  const [download] = await Promise.all([page.waitForEvent('download', { timeout: 60_000 }), confirm.click()]);
  return { download, bytes: readFileSync(await download.path()) };
}

async function openWithPassword(page: Page, name: string, bytes: Buffer, password: string): Promise<void> {
  await page.getByLabel('Open PDF').setInputFiles({ name, mimeType: 'application/pdf', buffer: bytes });
  const prompt = passwordPrompt(page);
  await expect(prompt).toBeVisible({ timeout: 30_000 });
  await prompt.getByLabel('Password').fill(password);
  await prompt.getByLabel('Password').press('Enter');
  await expect(prompt).toBeHidden();
  await expectOpened(page, name);
}

/** A three-page copy of THREE_PAGES under OPEN_PASSWORD and PERMISSIONS_PASSWORD, made by Protect. */
async function protectedCopy(page: Page): Promise<Buffer> {
  await openFixture(page, THREE_PAGES);
  await openTool(page, 'Protect');
  const dialog = page.getByRole('dialog', { name: 'Protect with a password' });
  await dialog.getByLabel('Password to open the document').fill(OPEN_PASSWORD);
  await dialog.getByLabel('Permissions password').fill(PERMISSIONS_PASSWORD);
  const { bytes } = await toDownload(page, dialog.getByRole('button', { name: 'Protect', exact: true }));
  await goToMode(page, 'Annotate');
  return bytes;
}

test('the permissions password removes it: the copy opens with no prompt, the session still protected', async ({ page }) => {
  await loadApp(page);
  const locked = await protectedCopy(page);
  await openWithPassword(page, 'locked.pdf', locked, PERMISSIONS_PASSWORD);

  const dialog = await openDialog(page);
  await expect(dialog.getByText(/opens without a password/)).toBeVisible();
  await expect(dialog.getByLabel('Permissions password')).toHaveCount(0);
  const accept = dialog.getByRole('button', { name: 'Remove password', exact: true });
  await expect(accept).toBeFocused();
  const { download, bytes } = await toDownload(page, accept);
  expect(download.suggestedFilename()).toBe('locked-unlocked.pdf');
  expect(bytes.subarray(0, 5).toString('latin1')).toBe('%PDF-');
  expect(bytes.toString('latin1')).not.toContain('/Encrypt');
  await expect(unlockDialog(page)).toHaveCount(0);
  await expect(toolsButton(page)).toBeFocused();
  await expect(
    page.getByText('Downloaded locked-unlocked.pdf without a password. The open document is still protected.'),
  ).toBeVisible();
  // Not an edit: nothing became unsaved.
  await expect(page.getByText('Unsaved changes.')).toHaveCount(0);

  // No password prompt: the copy opens straight away, and its pages can be reorganised.
  await goToMode(page, 'Annotate');
  await page.getByLabel('Open PDF').setInputFiles({ name: 'plain.pdf', mimeType: 'application/pdf', buffer: bytes });
  await expectOpened(page, 'plain.pdf');
  await expect(passwordPrompt(page)).toHaveCount(0);
  await expect(page.getByText('plain.pdf — 3 pages')).toBeVisible();
  await openOrganize(page);
  await cards(page).nth(0).click();
  await expect(tool(page, 'Delete')).toHaveAttribute('aria-disabled', 'false');
});

test('opened with the open password, the dialog asks for the permissions password and a wrong one can be retried', async ({ page }) => {
  await loadApp(page);
  await openWithPassword(page, 'restricted.pdf', fixtureBytes(ENCRYPTED), ENCRYPTED_USER_PASSWORD);
  let downloads = 0;
  page.on('download', () => downloads++);

  const dialog = await openDialog(page);
  await expect(dialog.getByText(/was not opened with its permissions password/)).toBeVisible();
  const field = dialog.getByLabel('Permissions password');
  await expect(field).toBeFocused();
  await expect(field).toHaveAttribute('type', 'password');
  const accept = dialog.getByRole('button', { name: 'Remove password', exact: true });

  // The open password is not the permissions password: refused, the dialog stays.
  await field.fill(ENCRYPTED_USER_PASSWORD);
  await accept.click();
  await expect(dialog.getByRole('alert')).toHaveText("That is not this document's permissions password.");
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await expect(field).toHaveValue(ENCRYPTED_USER_PASSWORD);
  // Back in the field, not on the button that was clicked.
  await expect(field).toBeFocused();
  await expect(unlockDialog(page)).toBeVisible();
  expect(downloads).toBe(0);

  await field.fill(ENCRYPTED_OWNER_PASSWORD);
  const { download, bytes } = await toDownload(page, accept);
  expect(download.suggestedFilename()).toBe('restricted-unlocked.pdf');
  expect(bytes.toString('latin1')).not.toContain('/Encrypt');
  await expect(unlockDialog(page)).toHaveCount(0);
  await expect(toolsButton(page)).toBeFocused();
  // The password is nowhere in the page once the dialog is gone: its field is
  // detached, and no password field left holds it (an input's value is not in
  // the markup, so each is read).
  await expect(field).toHaveCount(0);
  for (const value of await page.locator('input[type="password"]').evaluateAll((inputs) =>
    inputs.map((input) => (input as HTMLInputElement).value),
  )) {
    expect(value).not.toContain(ENCRYPTED_OWNER_PASSWORD);
  }
  expect(await page.content()).not.toContain(ENCRYPTED_OWNER_PASSWORD);
  expect(page.url()).not.toContain(ENCRYPTED_OWNER_PASSWORD);

  // The copy opens with no prompt.
  await goToMode(page, 'Annotate');
  await page.getByLabel('Open PDF').setInputFiles({ name: 'plain.pdf', mimeType: 'application/pdf', buffer: bytes });
  await expectOpened(page, 'plain.pdf');
  await expect(passwordPrompt(page)).toHaveCount(0);
});

test('a document without a password says there is none to remove', async ({ page }) => {
  await loadApp(page);
  await openFixture(page, THREE_PAGES);

  const dialog = await openDialog(page);
  await expect(dialog.getByRole('alert')).toHaveText('This document is not password-protected.');
  await expect(dialog.getByRole('button', { name: 'Remove password', exact: true })).toBeDisabled();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(unlockDialog(page)).toHaveCount(0);
});

test('the Unlock PDF tool opens a document in the Protect tools, next to Remove password', async ({ page }) => {
  await page.goto('/unlock');
  await expect(page.locator('main.app')).toHaveAttribute('data-engine', 'ready', { timeout: 30_000 });
  await expect(page.getByRole('heading', { name: 'Unlock PDF' })).toBeVisible();
  await openWithPassword(page, 'owner.pdf', fixtureBytes(ENCRYPTED), ENCRYPTED_OWNER_PASSWORD);
  await openToolsPanel(page);
  await toolButton(page, 'Remove password').click();
  const dialog = unlockDialog(page);
  await expect(dialog).toBeVisible({ timeout: 30_000 });
  await expect(dialog.getByRole('button', { name: 'Remove password', exact: true })).toBeEnabled();
  // Opened with the permissions password: nothing to type.
  await expect(dialog.getByLabel('Permissions password')).toHaveCount(0);
});
