// The signatures panel against a fake engine and an in-memory trust list:
// what each row says, trusting a signer, importing and removing a trusted
// certificate, Escape, going to a page, and Spanish.

import type { ReactNode } from 'react';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { CertificateInfo, DocumentSignature, Engine } from '@vitela/core';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { fakeEngine } from '../../test/fakeEngine';
import { Signatures } from './Signatures';
import { memoryTrustStorage, SignatureTrustProvider, type TrustedCertificateStorage } from './trustStore';

afterEach(cleanup);

const ANA = new Uint8Array([0x30, 1]);

const signature = (overrides: Partial<DocumentSignature> = {}): DocumentSignature => ({
  fieldName: 'Signature1',
  pageIndex: 1,
  signerName: 'Ana Signer',
  reason: 'Approval',
  location: 'Madrid',
  signedAt: Date.UTC(2026, 0, 2, 10, 30),
  status: 'valid',
  problem: null,
  unsupportedReason: null,
  identity: 'notTrusted',
  signerCertificate: ANA,
  ...overrides,
});

/** An engine whose one signature is trusted once Ana's certificate is on the list. */
function engineWith(signatures: (trusted: readonly Uint8Array[]) => DocumentSignature[], pendingEdits = false): Engine {
  return fakeEngine({
    readSignatures: vi.fn(async (_handle: number, trusted: readonly Uint8Array[]) => ({
      signatures: signatures(trusted),
      pendingEdits,
    })),
    describeCertificate: async (der: Uint8Array): Promise<CertificateInfo | null> =>
      der[0] === 0x30 ? { commonName: `Signer ${der[1]}`, subject: `CN=Signer ${der[1]}`, notAfter: Date.UTC(2040, 0, 1), der } : null,
  });
}

const trustsAna = (trusted: readonly Uint8Array[]) => [
  signature({ identity: trusted.some((der) => der[1] === 1) ? 'trusted' : 'notTrusted' }),
];

function show(engine: Engine, storage: TrustedCertificateStorage = memoryTrustStorage(), locale: 'en' | 'es' = 'en') {
  const onGo = vi.fn();
  const onClose = vi.fn();
  const wrapper = ({ children }: { children: ReactNode }) => (
    <LocaleProvider locale={locale}>
      <SignatureTrustProvider storage={storage}>{children}</SignatureTrustProvider>
    </LocaleProvider>
  );
  const view = render(<Signatures id="signatures" engine={engine} handle={1} revision={{}} onGo={onGo} onClose={onClose} />, {
    wrapper,
  });
  return { ...view, onGo, onClose };
}

describe('the signatures panel', () => {
  it('lists the signer, date, reason, location and both verdicts in words', async () => {
    show(engineWith(trustsAna));
    const row = await screen.findByRole('listitem');
    expect(within(row).getByText('Ana Signer')).toBeTruthy();
    expect(within(row).getByText(/^Signed /)).toBeTruthy();
    expect(within(row).getByText('Reason: Approval')).toBeTruthy();
    expect(within(row).getByText('Location: Madrid')).toBeTruthy();
    expect(within(row).getByText('Signature is valid')).toBeTruthy();
    expect(within(row).getByText('Signer is not in your trusted certificates')).toBeTruthy();
    expect(screen.getByText('No trusted certificates yet.')).toBeTruthy();
  });

  it('says when the document has no signatures', async () => {
    show(engineWith(() => []));
    expect(await screen.findByText('This document has no digital signatures.')).toBeTruthy();
  });

  it('words each other verdict, and tells unsaved changes apart', async () => {
    show(
      engineWith(
        () => [
          signature({ fieldName: 'a', status: 'modifiedAfter', identity: 'expired' }),
          signature({ fieldName: 'b', status: 'invalid', problem: 'digestMismatch', identity: 'unknown', signerCertificate: null }),
          signature({ fieldName: 'c', status: 'unsupported', unsupportedReason: 'the digest algorithm 1.3.14.3.2.26 is not supported', identity: 'unknown' }),
        ],
        true,
      ),
    );
    expect(await screen.findByText('Valid, but the document was changed after signing')).toBeTruthy();
    expect(screen.getByText("Signer's certificate was expired when it signed")).toBeTruthy();
    expect(screen.getByText('Signature is not valid')).toBeTruthy();
    expect(screen.getByText('The document was altered after it was signed.')).toBeTruthy();
    expect(screen.getByText('Cannot be checked: unsupported signature format')).toBeTruthy();
    expect(screen.getAllByText('Signer could not be identified')).toHaveLength(2);
    expect(screen.getByText(/Changes made since the document was opened are not part of this check/)).toBeTruthy();
    // Nothing to trust on a signature that does not hold.
    expect(screen.queryByRole('button', { name: "Trust this signer's certificate" })).toBeNull();
  });

  it("trusts the signer's certificate, which verifies again as trusted, and lists it", async () => {
    const storage = memoryTrustStorage();
    show(engineWith(trustsAna), storage);
    fireEvent.click(await screen.findByRole('button', { name: "Trust this signer's certificate" }));
    expect(await screen.findByText('Signer is trusted')).toBeTruthy();
    expect(screen.queryByRole('button', { name: "Trust this signer's certificate" })).toBeNull();
    expect(screen.getByText('Signer 1')).toBeTruthy();
    expect((await storage.list()).map((entry) => entry.commonName)).toEqual(['Signer 1']);
  });

  it('imports certificate files, says which held none, and removes a trusted one', async () => {
    show(engineWith(trustsAna));
    await screen.findByText('Signer is not in your trusted certificates');
    const input = screen.getByLabelText('Import certificates (.cer, .crt, .pem)');
    const pem = `-----BEGIN CERTIFICATE-----\n${btoa(String.fromCharCode(0x30, 1))}\n-----END CERTIFICATE-----\n`;
    fireEvent.change(input, {
      target: { files: [new File([pem], 'ana.pem'), new File(['hello'], 'notes.txt')] },
    });
    expect(await screen.findByText('Signer is trusted')).toBeTruthy();
    expect(screen.getByRole('alert').textContent).toBe('No certificate found in notes.txt.');
    fireEvent.click(screen.getByRole('button', { name: 'Remove Signer 1 from trusted certificates' }));
    expect(await screen.findByText('Signer is not in your trusted certificates')).toBeTruthy();
    expect(screen.getByText('No trusted certificates yet.')).toBeTruthy();
  });

  it('checks the signatures against no anchors while the trust list never loads', async () => {
    const hung = { ...memoryTrustStorage(), list: () => new Promise<never>(() => {}) };
    show(engineWith(trustsAna), hung);
    expect(await screen.findByText('Signer is not in your trusted certificates')).toBeTruthy();
  });

  it('says when a change to the trusted certificates failed', async () => {
    const storage = { ...memoryTrustStorage(), put: () => Promise.reject(new Error('quota exceeded')) };
    show(engineWith(trustsAna), storage);
    fireEvent.click(await screen.findByRole('button', { name: "Trust this signer's certificate" }));
    expect(await screen.findByText('Could not change the trusted certificates: quota exceeded')).toBeTruthy();
  });

  it("goes to a signature's page, and closes on Escape", async () => {
    const { onGo, onClose } = show(engineWith(trustsAna));
    fireEvent.click(await screen.findByRole('button', { name: 'Go to the signature of Ana Signer on page 2' }));
    expect(onGo).toHaveBeenCalledWith(1);
    fireEvent.keyDown(screen.getByRole('complementary', { name: 'Signatures' }), { key: 'Escape' });
    expect(onClose).toHaveBeenCalled();
  });

  it('says why the signatures could not be checked, and tries again', async () => {
    let fail = true;
    const engine = fakeEngine({
      readSignatures: async () => {
        if (fail) throw Object.assign(new Error('the document could not be read'), { name: 'UnsupportedOperation' });
        return { signatures: [], pendingEdits: false };
      },
      describeCertificate: async () => null,
    });
    show(engine);
    expect((await screen.findByRole('alert')).textContent).toContain('Could not check the signatures');
    fail = false;
    fireEvent.click(screen.getByRole('button', { name: 'Try again' }));
    await waitFor(() => expect(screen.getByText('This document has no digital signatures.')).toBeTruthy());
  });

  it('speaks Spanish', async () => {
    show(engineWith(trustsAna), memoryTrustStorage(), 'es');
    expect(await screen.findByText('La firma es válida')).toBeTruthy();
    expect(screen.getByText('El firmante no está en sus certificados de confianza')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Confiar en el certificado de este firmante' })).toBeTruthy();
    expect(screen.getByRole('complementary', { name: 'Firmas' })).toBeTruthy();
    expect(screen.getByText('Certificados de confianza')).toBeTruthy();
  });
});
