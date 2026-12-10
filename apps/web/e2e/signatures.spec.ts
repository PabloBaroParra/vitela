// The signatures panel (T-279): a PDF from the signed corpus shows its signer
// and a valid signature that is not trusted; importing the signer's
// certificate as a PEM file makes it trusted, the list survives a reload
// (IndexedDB), and removing the certificate makes it untrusted again. A
// signer trusted in one window shows as trusted in another's open panel.
//
// The certificate is taken out of the fixture's own CMS value here (a few
// lines of DER walking), so the corpus needs no separate .cer file.

import { expect, test, type Page } from '@playwright/test';
import { buildPdf } from './pdf';
import { fixtureBytes, loadApp, openBytes, openFixture, goToMode } from './support';

const FIXTURE = 'signed/rsa2048_sha256.pdf';

const panel = (page: Page) => page.getByRole('complementary', { name: 'Signatures' });
const toggle = (page: Page) => page.getByRole('button', { name: 'Signatures', exact: true });

/** One DER element at `offset`: where its content starts and where it ends. */
function element(der: Buffer, offset: number): { content: number; end: number } {
  const first = der[offset + 1]!;
  if (first < 0x80) return { content: offset + 2, end: offset + 2 + first };
  const count = first & 0x7f;
  let length = 0;
  for (let i = 0; i < count; i++) length = length * 256 + der[offset + 2 + i]!;
  return { content: offset + 2 + count, end: offset + 2 + count + length };
}

/** The children of the constructed element at `offset`, as their start offsets. */
function children(der: Buffer, offset: number): number[] {
  const { content, end } = element(der, offset);
  const found: number[] = [];
  for (let at = content; at < end; at = element(der, at).end) found.push(at);
  return found;
}

/** The first certificate the signature's CMS `SignedData` carries, as PEM. */
function signerCertificatePem(pdf: Buffer): string {
  const hex = /\/Contents\s*<([0-9A-Fa-f]+)>/.exec(pdf.toString('latin1'))![1]!;
  const cms = Buffer.from(hex, 'hex');
  const signedData = children(cms, children(cms, 0)[1]!)[0]!;
  const certificates = children(cms, signedData).find((at) => cms[at] === 0xa0)!;
  const first = children(cms, certificates)[0]!;
  const der = cms.subarray(first, element(cms, first).end);
  const lines = der.toString('base64').match(/.{1,64}/g)!.join('\n');
  return `-----BEGIN CERTIFICATE-----\n${lines}\n-----END CERTIFICATE-----\n`;
}

test('lists the signer as valid, and trusts them once their certificate is imported', async ({ page }) => {
  await loadApp(page);
  await openFixture(page, FIXTURE);

  await goToMode(page, 'Sign');

  await toggle(page).click();
  const row = panel(page).locator('.signature-row');
  await expect(row).toHaveCount(1, { timeout: 30_000 });
  await expect(row.getByText('Signature is valid')).toBeVisible();
  await expect(row.getByText('Signer is not in your trusted certificates')).toBeVisible();
  const signer = (await row.locator('.signature-row__signer').textContent())!;
  expect(signer.length).toBeGreaterThan(0);

  await panel(page)
    .getByLabel('Import certificates (.cer, .crt, .pem, .der)')
    .setInputFiles({ name: 'signer.pem', mimeType: 'application/x-pem-file', buffer: Buffer.from(signerCertificatePem(fixtureBytes(FIXTURE))) });
  await expect(row.getByText('Signer is trusted')).toBeVisible({ timeout: 30_000 });
  await expect(panel(page).locator('.trusted-row')).toHaveCount(1);

  // Kept in IndexedDB: still trusted after a reload.
  await loadApp(page);
  await openFixture(page, FIXTURE);
  await goToMode(page, 'Sign');
  await toggle(page).click();
  await expect(panel(page).locator('.signature-row').getByText('Signer is trusted')).toBeVisible({ timeout: 30_000 });

  await panel(page).getByRole('button', { name: /^Remove .* from trusted certificates$/ }).click();
  await expect(panel(page).locator('.signature-row').getByText('Signer is not in your trusted certificates')).toBeVisible();
  await expect(panel(page).getByText('No trusted certificates yet.')).toBeVisible();

  await panel(page).focus();
  await page.keyboard.press('Escape');
  await expect(panel(page)).toHaveCount(0);
});

test("trusting a signer in one window updates another window's open panel", async ({ context }) => {
  const [here, there] = [await context.newPage(), await context.newPage()];
  for (const page of [here, there]) {
    await loadApp(page);
    await openFixture(page, FIXTURE);
    await goToMode(page, 'Sign');
    await toggle(page).click();
    await expect(panel(page).locator('.signature-row').getByText('Signer is not in your trusted certificates')).toBeVisible({
      timeout: 30_000,
    });
  }

  await panel(here).getByRole('button', { name: "Trust this signer's certificate" }).click();
  await expect(panel(here).locator('.signature-row').getByText('Signer is trusted')).toBeVisible({ timeout: 30_000 });
  await expect(panel(there).locator('.signature-row').getByText('Signer is trusted')).toBeVisible({ timeout: 30_000 });
  await expect(panel(there).locator('.trusted-row')).toHaveCount(1);
});

test('says when a document has no signatures', async ({ page }) => {
  await loadApp(page);
  await openBytes(page, 'plain.pdf', buildPdf([{ widthPt: 612, heightPt: 792 }]));
  await goToMode(page, 'Sign');
  await toggle(page).click();
  await expect(panel(page).getByText('This document has no digital signatures.')).toBeVisible({ timeout: 30_000 });
});
