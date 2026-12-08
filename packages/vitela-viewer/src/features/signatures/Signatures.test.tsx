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
  signedAtSource: 'signer',
  status: 'valid',
  problem: null,
  unsupportedReason: null,
  identity: 'notTrusted',
  identityProblem: null,
  signerCertificate: ANA,
  ...overrides,
});

/** An engine whose one signature is trusted once Ana's certificate is on the list. */
function engineWith(signatures: (trusted: readonly Uint8Array[]) => DocumentSignature[]): Engine {
  return fakeEngine({
    readSignatures: vi.fn(async (_handle: number, trusted: readonly Uint8Array[]) => ({
      signatures: signatures(trusted),
      pendingEdits: false,
    })),
    describeCertificate: async (der: Uint8Array): Promise<CertificateInfo | null> =>
      der[0] === 0x30 ? { commonName: `Signer ${der[1]}`, subject: `CN=Signer ${der[1]}`, notAfter: Date.UTC(2040, 0, 1), der } : null,
  });
}

const trustsAna = (trusted: readonly Uint8Array[]) => [
  signature({ identity: trusted.some((der) => der[1] === 1) ? 'trusted' : 'notTrusted' }),
];

function show(
  engine: Engine,
  storage: TrustedCertificateStorage = memoryTrustStorage(),
  locale: 'en' | 'es' = 'en',
  pendingEdits = false,
) {
  const onGo = vi.fn();
  const onClose = vi.fn();
  const wrapper = ({ children }: { children: ReactNode }) => (
    <LocaleProvider locale={locale}>
      <SignatureTrustProvider storage={storage}>{children}</SignatureTrustProvider>
    </LocaleProvider>
  );
  const view = render(<Signatures id="signatures" engine={engine} handle={1} pendingEdits={pendingEdits} onGo={onGo} onClose={onClose} />, {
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
    expect(within(row).getByText("This time comes from the signer's computer and was not independently confirmed.")).toBeTruthy();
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
      ),
      memoryTrustStorage(),
      'en',
      true,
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

  it('words a claimed signing time after now, a rejected chain and a certificate not valid now', async () => {
    show(
      engineWith(() => [
        signature({ fieldName: 'a', identity: 'signingTimeInFuture' }),
        signature({ fieldName: 'b', identity: 'rejected', identityProblem: 'pathLengthExceeded' }),
        signature({ fieldName: 'c', identity: 'rejected', identityProblem: 'unknownCriticalExtension' }),
        signature({ fieldName: 'd', identity: 'rejected', identityProblem: 'signerKeyUsage' }),
        signature({ fieldName: 'e', identity: 'rejected', identityProblem: 'signerExtendedKeyUsage' }),
        signature({ fieldName: 'f', identity: 'expired', signedAt: null, signedAtSource: null }),
        signature({ fieldName: 'g', identity: 'rejected', identityProblem: 'policyMappingAnyPolicy' }),
      ]),
    );
    expect(await screen.findByText("The signer's claimed signing time is later than now, so the certificate's dates cannot be checked")).toBeTruthy();
    expect(screen.getAllByText("Signer's certificate chain breaks a certificate rule")).toHaveLength(5);
    expect(screen.getByText('A certificate authority in the chain allows fewer intermediate authorities than the chain has.')).toBeTruthy();
    expect(screen.getByText('A certificate in the chain has a critical extension that cannot be checked here.')).toBeTruthy();
    expect(screen.getByText("The signer's certificate is not allowed to sign (key usage).")).toBeTruthy();
    expect(screen.getByText("The signer's certificate is not meant for signing documents (extended key usage).")).toBeTruthy();
    expect(
      screen.getByText("A certificate authority in the chain maps a policy to or from 'any policy', which is not allowed."),
    ).toBeTruthy();
    expect(screen.getByText("Signer's certificate is not valid now, and the signature gives no signing time")).toBeTruthy();
    // Trusting the signer would change none of these verdicts.
    expect(screen.queryByRole('button', { name: "Trust this signer's certificate" })).toBeNull();
  });

  it("trusts the signer's certificate, which verifies again as trusted, and lists it", async () => {
    const storage = memoryTrustStorage();
    show(engineWith(trustsAna), storage);
    fireEvent.click(await screen.findByRole('button', { name: "Trust this signer's certificate" }));
    expect(await screen.findByText('Signer is trusted')).toBeTruthy();
    expect(screen.queryByRole('button', { name: "Trust this signer's certificate" })).toBeNull();
    expect(screen.getByText('Signer 1')).toBeTruthy();
    expect((await storage.list()).map((entry) => entry.der)).toEqual([ANA]);
  });

  it('imports certificate files, says which held none, and removes a trusted one', async () => {
    show(engineWith(trustsAna));
    await screen.findByText('Signer is not in your trusted certificates');
    const input = screen.getByLabelText('Import certificates (.cer, .crt, .pem, .der)');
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

  it('lists the signatures while the trust list loads, their signers not yet judged nor offered to trust', async () => {
    const hung = { ...memoryTrustStorage(), list: () => new Promise<never>(() => {}) };
    show(engineWith(trustsAna), hung);
    expect(await screen.findByText('Signature is valid')).toBeTruthy();
    expect(screen.getByText('Checking whether the signer is trusted...')).toBeTruthy();
    expect(screen.queryByText('Signer is not in your trusted certificates')).toBeNull();
    expect(screen.queryByRole('button', { name: "Trust this signer's certificate" })).toBeNull();
  });

  it('says the signers could not be checked when the trust list cannot be read, and tries the list again', async () => {
    let reads = 0;
    const storage = memoryTrustStorage();
    const broken = {
      ...storage,
      list: () => (reads++ === 0 ? Promise.reject(new Error('blocked')) : storage.list()),
    };
    show(engineWith(trustsAna), broken);
    expect(await screen.findByText('Could not check whether the signer is trusted: the trusted certificates could not be read')).toBeTruthy();
    expect(screen.getByText('Signature is valid')).toBeTruthy();
    expect(screen.queryByText('Checking whether the signer is trusted...')).toBeNull();
    expect(screen.queryByText('Signer is not in your trusted certificates')).toBeNull();
    expect(screen.queryByRole('button', { name: "Trust this signer's certificate" })).toBeNull();
    expect(screen.getByText('Could not read the trusted certificates: blocked')).toBeTruthy();

    fireEvent.click(within(screen.getByRole('region', { name: 'Trusted certificates' })).getByRole('button', { name: 'Try again' }));
    expect(await screen.findByText('Signer is not in your trusted certificates')).toBeTruthy();
    expect(screen.getByText('No trusted certificates yet.')).toBeTruthy();
  });

  it('says which imported files held certificates it could not all read', async () => {
    show(engineWith(trustsAna));
    await screen.findByText('Signer is not in your trusted certificates');
    const bundle = `-----BEGIN CERTIFICATE-----
${btoa(String.fromCharCode(0x30, 1))}
-----END CERTIFICATE-----
-----BEGIN CERTIFICATE-----
!!!
-----END CERTIFICATE-----
`;
    fireEvent.change(screen.getByLabelText('Import certificates (.cer, .crt, .pem, .der)'), {
      target: { files: [new File([bundle], 'bundle.pem')] },
    });
    expect(await screen.findByText('Some certificates in bundle.pem could not be read; the others were imported.')).toBeTruthy();
    expect(screen.getByText('Signer is trusted')).toBeTruthy();
  });

  it('shows every signature, even ones whose fields share a name', async () => {
    const error = vi.spyOn(console, 'error');
    show(engineWith(() => [signature({ fieldName: '' }), signature({ fieldName: '', signerName: 'Bea Signer' })]));
    expect(await screen.findAllByRole('listitem')).toHaveLength(2);
    expect(screen.getByText('Bea Signer')).toBeTruthy();
    expect(error.mock.calls.flat().join(' ')).not.toMatch(/same key/);
  });

  it('shows a certificate trusted in another panel', async () => {
    const storage = memoryTrustStorage();
    const engine = engineWith(trustsAna);
    show(engine, storage);
    render(<Signatures id="other" engine={engine} handle={2} pendingEdits={false} onGo={() => {}} onClose={() => {}} />, {
      wrapper: ({ children }: { children: ReactNode }) => (
        <LocaleProvider locale="en">
          <SignatureTrustProvider storage={storage}>{children}</SignatureTrustProvider>
        </LocaleProvider>
      ),
    });
    await waitFor(() => expect(screen.getAllByRole('button', { name: "Trust this signer's certificate" })).toHaveLength(2));
    fireEvent.click(screen.getAllByRole('button', { name: "Trust this signer's certificate" })[0]!);
    await waitFor(() => expect(screen.getAllByText('Signer is trusted')).toHaveLength(2));
    expect(screen.getAllByText('Signer 1')).toHaveLength(2);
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
    expect(screen.getByText('Esta hora procede del equipo del firmante y no se ha confirmado de forma independiente.')).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Confiar en el certificado de este firmante' })).toBeTruthy();
    expect(screen.getByRole('complementary', { name: 'Firmas' })).toBeTruthy();
    expect(screen.getByText('Certificados de confianza')).toBeTruthy();
  });
});
