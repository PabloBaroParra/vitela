// Sign with a certificate (T-277): Tools > Sign with certificate… unlocks a
// .pfx/.p12 in the engine's worker, a click on a page places the visible
// signature, and the signed file goes out the way Save sends it (a download
// here: a picked file has no handle to write over). The signed bytes carry a
// /Sig dictionary with its /ByteRange and /Contents, and the document is
// reopened from them, clean.

import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { expect, test, type Locator, type Page } from '@playwright/test';
import { buildPdf, type PageSpec } from './pdf';
import { expectPagePainted, loadApp, openBytes, openTool, pageSlot, toolsButton } from './support';

const LETTER: PageSpec = { widthPt: 612, heightPt: 792 };
/** CSS px per point at 100%. */
const SCALE = 96 / 72;
// The pdf-sign-pfx adapter's own test certificates (core/pdf-sign-pfx/tests/fixtures/README.md).
const CERTIFICATE = resolve(import.meta.dirname, '../../../core/pdf-sign-pfx/tests/fixtures/rsa-pbes2-aes-256.p12');
// Test fixture credential, not a secret.
const CERTIFICATE_PASSWORD = 'password';

const dialog = (page: Page) => page.getByRole('dialog', { name: 'Sign with a certificate' });

async function openDialog(page: Page): Promise<Locator> {
  await openTool(page, 'Sign with certificate…');
  const shown = dialog(page);
  await expect(shown).toBeVisible({ timeout: 30_000 });
  return shown;
}

async function unlock(shown: Locator, password: string, reason = ''): Promise<void> {
  await shown.getByLabel('Signing certificate (.pfx, .p12)').setInputFiles(CERTIFICATE);
  await shown.getByLabel('Certificate password').fill(password);
  await shown.getByLabel('Reason (optional)').fill(reason);
  await shown.getByRole('button', { name: 'Unlock' }).click();
}

/** Clicks page 1 at (`x`, `y`) points as drawn. */
async function clickPage(page: Page, x: number, y: number) {
  const slot = (await pageSlot(page, 1).boundingBox())!;
  await page.mouse.click(slot.x + x * SCALE, slot.y + y * SCALE);
}

test('signs with a .pfx where the page is clicked, downloads the signed file and reopens it clean', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'contract.pdf', buildPdf([LETTER]));

  const shown = await openDialog(page);
  await expect(shown.getByLabel('Certificate password')).toHaveAttribute('type', 'password');
  await unlock(shown, CERTIFICATE_PASSWORD, 'Approved');
  await expect(dialog(page)).toHaveCount(0, { timeout: 30_000 });
  await expect(page.getByText(/^Click a page to place the signature of /)).toBeVisible();

  const [download] = await Promise.all([page.waitForEvent('download', { timeout: 60_000 }), clickPage(page, 100, 150)]);
  expect(download.suggestedFilename()).toBe('contract.pdf');
  const bytes = readFileSync(await download.path()).toString('latin1');
  expect(bytes.startsWith('%PDF-')).toBe(true);
  expect(bytes).toMatch(/\/Type\s*\/Sig\b/);
  expect(bytes).toMatch(/\/ByteRange\s*\[\s*0\s+\d+\s+\d+\s+\d+\s*\]/);
  expect(bytes).toMatch(/\/Contents\s*<[0-9A-Fa-f]{64,}/);
  expect(bytes).toMatch(/\/SubFilter\s*\/adbe\.pkcs7\.detached/);
  expect(bytes).toMatch(/\/Reason\s*\(Approved\)/);
  // An incremental update: the original file is still there, untouched, in front.
  expect(bytes.match(/%%EOF/g)!.length).toBeGreaterThanOrEqual(2);

  await expect(
    page.getByText('Signed and downloaded contract.pdf. Changes made from now on are not covered by the signature.'),
  ).toBeVisible();
  // Reopened from the signed bytes, with nothing left to save.
  await expectPagePainted(page, 1);
  await expect(page.getByText('Unsaved changes.')).toHaveCount(0);
});

test('a wrong password keeps the dialog, says so, and empties the field', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'contract.pdf', buildPdf([LETTER]));

  const shown = await openDialog(page);
  await unlock(shown, 'not-the-password');
  await expect(shown.getByRole('alert')).toHaveText(
    'The password is incorrect, or the file is not a valid PKCS#12 certificate.',
    { timeout: 30_000 },
  );
  await expect(shown.getByLabel('Certificate password')).toHaveValue('');
  await shown.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog(page)).toHaveCount(0);
  await expect(toolsButton(page)).toBeFocused();
});

test.describe('in Spanish', () => {
  test.use({ locale: 'es-ES' });

  test('the Tools item and the dialog are Spanish', async ({ page }) => {
    await loadApp(page);
    await page.getByLabel('Abrir PDF').setInputFiles({ name: 'contrato.pdf', mimeType: 'application/pdf', buffer: buildPdf([LETTER]) });
    await expectPagePainted(page, 1);
    await page.locator('.workspace__bar').getByRole('button', { name: 'Herramientas', exact: true }).click();
    await page.getByRole('menu', { name: 'Herramientas' }).getByRole('menuitem', { name: 'Firmar con certificado…' }).click();
    const shown = page.getByRole('dialog', { name: 'Firmar con un certificado' });
    await expect(shown).toBeVisible({ timeout: 30_000 });
    await expect(shown.getByLabel('Contraseña del certificado')).toBeVisible();
    await expect(shown.getByRole('button', { name: 'Desbloquear' })).toBeVisible();
  });
});
