import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { useRef } from 'react';
import { EngineError, type Engine, type SignaturePlacement } from '@vitela/core';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { fakeEngine } from '../../test/fakeEngine';
import type { WritableFileHandle } from '../../platform/fileHandle';
import type { OpenDocument } from '../document/useDocument';
import type { DeliverRequest, Delivery, Destination } from '../save/delivery';
import { CertificateControls } from './CertificateControls';
import { certificateBusy, useCertificateSigning } from './useCertificateSigning';

const fileHandle = { name: 'a.pdf' } as unknown as WritableFileHandle;

const document: OpenDocument = {
  name: 'a.pdf',
  handle: 7,
  generation: 1,
  fileHandle,
  info: {
    pageCount: 1,
    pages: [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }],
    pageIds: [0],
    textExtractionAllowed: true,
    documentAssemblyAllowed: true,
    blocks: [],
    importRefusal: null,
    annotationEditingAllowed: true,
    formFillAllowed: true,
    printAllowed: true,
  },
};

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
});
afterEach(cleanup);

const SIGNED = new Uint8Array([37, 80, 68, 70, 45]);
const BOX = { left: 10, top: 20, width: 200, height: 60 };

function recording(prepared: Destination | null = { kind: 'overwrite', handle: fileHandle, permission: 'granted' }) {
  const delivered: DeliverRequest[] = [];
  const prepares: string[] = [];
  const delivery: Delivery = {
    prepare: async (mode) => (prepares.push(mode), prepared),
    deliver: async (request) => {
      delivered.push(request);
      return request.destination.kind === 'overwrite'
        ? { how: 'wrote', name: request.name }
        : { how: 'downloaded', name: request.name, fellBack: 'unverified' };
    },
  };
  return { delivery, delivered, prepares };
}

interface EngineOptions {
  readonly refusal?: string | null;
  readonly password?: string;
  readonly signFails?: Error;
}

function certificateEngine({ refusal = null, password = 'secret', signFails }: EngineOptions = {}) {
  const opened: [number[], string][] = [];
  const closed: number[] = [];
  const signs: [number, number, string, SignaturePlacement][] = [];
  const engine = fakeEngine({
    signingRefusal: async () => refusal,
    openSigningCertificate: async (bytes, typed) => {
      opened.push([[...bytes], typed]);
      if (typed !== password) throw new EngineError('WrongPassword', 'the password is wrong');
      return { id: 3, identities: [{ id: 'key-1', displayName: 'alias', signerName: 'Ana Pérez' }] };
    },
    closeSigningCertificate: async (id) => (closed.push(id), true),
    signToBytes: async (handle, certificate, identity, placement) => {
      signs.push([handle, certificate, identity, placement]);
      if (signFails) throw signFails;
      return SIGNED.slice();
    },
  });
  return { engine, opened, closed, signs };
}

function Harness({
  engine,
  delivery,
  reopened = [],
}: {
  engine: Engine;
  delivery: Delivery;
  reopened?: [string, number[], WritableFileHandle | undefined][];
}) {
  const session = useCertificateSigning(engine, document, delivery, {
    reopen: (name, bytes, handle) => reopened.push([name, [...bytes], handle]),
  });
  const trigger = useRef<HTMLButtonElement>(null);
  const busy = certificateBusy(session.activity);
  // Stand in for the Tools menu's entry and a page the placement is armed on.
  return (
    <>
      <button ref={trigger} type="button" aria-disabled={busy} onClick={busy ? undefined : () => void session.open()}>
        Sign with certificate
      </button>
      <button type="button" onClick={() => void session.place('0/0', BOX)}>
        Page 1
      </button>
      <CertificateControls session={session} documentName={document.name} pendingEdits={false} trigger={trigger} />
    </>
  );
}

const signButton = () => screen.getByRole('button', { name: 'Sign with certificate' });
const dialog = () => screen.findByRole('dialog', { name: 'Sign with a certificate' });
const fileField = (shown: HTMLElement) => within(shown).getByLabelText('Signing certificate (.pfx, .p12)') as HTMLInputElement;
const passwordField = (shown: HTMLElement) => within(shown).getByLabelText('Certificate password') as HTMLInputElement;

function fill(shown: HTMLElement, password: string, { reason = '', location = '' } = {}) {
  const pfx = new File([new Uint8Array([48, 130, 1])], 'me.p12', { type: 'application/x-pkcs12' });
  fireEvent.change(fileField(shown), { target: { files: [pfx] } });
  fireEvent.change(passwordField(shown), { target: { value: password } });
  fireEvent.change(within(shown).getByLabelText('Reason (optional)'), { target: { value: reason } });
  fireEvent.change(within(shown).getByLabelText('Location (optional)'), { target: { value: location } });
}

describe('CertificateControls', () => {
  it('unlocks the certificate, signs where the page is clicked, writes over the file and reopens it', async () => {
    const { engine, opened, closed, signs } = certificateEngine();
    const { delivery, delivered, prepares } = recording();
    const reopened: [string, number[], WritableFileHandle | undefined][] = [];
    render(<Harness engine={engine} delivery={delivery} reopened={reopened} />);
    fireEvent.click(signButton());

    const shown = await dialog();
    expect(fileField(shown)).toBe(window.document.activeElement);
    expect(fileField(shown).accept).toBe('.pfx,.p12,application/x-pkcs12');
    expect(passwordField(shown).type).toBe('password');
    expect(passwordField(shown).autocomplete).toBe('off');

    fill(shown, 'secret', { reason: 'Approved', location: 'Madrid' });
    fireEvent.click(within(shown).getByRole('button', { name: 'Unlock' }));
    expect(await screen.findByText('Click a page to place the signature of Ana Pérez.')).toBeTruthy();
    expect(opened).toEqual([[[48, 130, 1], 'secret']]);
    expect(screen.queryByRole('dialog')).toBeNull();

    fireEvent.click(screen.getByRole('button', { name: 'Page 1' }));
    expect(
      await screen.findByText('Signed and saved a.pdf. Changes made from now on are not covered by the signature.'),
    ).toBeTruthy();
    expect(prepares).toEqual(['overwrite']);
    expect(signs).toHaveLength(1);
    const [handle, certificate, identity, placement] = signs[0]!;
    expect([handle, certificate, identity]).toEqual([7, 3, 'key-1']);
    expect(placement.pageIndex).toBe(0);
    expect(placement.rect).toEqual(BOX);
    expect(placement.lines[0]).toBe('Digitally signed by Ana Pérez');
    expect(placement.lines.slice(2)).toEqual(['Reason: Approved', 'Location: Madrid']);
    expect([placement.reason, placement.location]).toEqual(['Approved', 'Madrid']);
    // The certificate is let go once the file is signed.
    expect(closed).toEqual([3]);
    expect(delivered).toHaveLength(1);
    expect(delivered[0]!.destination.kind).toBe('overwrite');
    expect(reopened).toEqual([['a.pdf', [...SIGNED], fileHandle]]);
  });

  it('says a wrong password in its own words, empties the field and keeps the dialog', async () => {
    const { engine, opened, closed } = certificateEngine();
    render(<Harness engine={engine} delivery={recording().delivery} />);
    fireEvent.click(signButton());
    const shown = await dialog();
    fill(shown, 'wrong');
    fireEvent.click(within(shown).getByRole('button', { name: 'Unlock' }));
    expect((await within(shown).findByRole('alert')).textContent).toBe(
      'The password is incorrect, or the file is not a valid PKCS#12 certificate.',
    );
    expect(passwordField(shown).value).toBe('');
    expect(passwordField(shown).getAttribute('aria-invalid')).toBe('true');
    expect(opened).toHaveLength(1);
    expect(closed).toEqual([]);

    // The right one, typed again, unlocks.
    fireEvent.change(passwordField(shown), { target: { value: 'secret' } });
    fireEvent.click(within(shown).getByRole('button', { name: 'Unlock' }));
    expect(await screen.findByText('Click a page to place the signature of Ana Pérez.')).toBeTruthy();
  });

  it('asks for a file before anything reaches the core', async () => {
    const { engine, opened } = certificateEngine();
    render(<Harness engine={engine} delivery={recording().delivery} />);
    fireEvent.click(signButton());
    const shown = await dialog();
    fireEvent.change(passwordField(shown), { target: { value: 'secret' } });
    fireEvent.click(within(shown).getByRole('button', { name: 'Unlock' }));
    expect((await within(shown).findByRole('alert')).textContent).toBe('Choose a certificate file.');
    expect(opened).toEqual([]);
  });

  it('says why a document cannot be signed and offers only Cancel', async () => {
    const { engine, opened } = certificateEngine({ refusal: 'this document does not permit signing' });
    render(<Harness engine={engine} delivery={recording().delivery} />);
    fireEvent.click(signButton());
    const shown = await dialog();
    expect(within(shown).getByRole('alert').textContent).toBe('This document does not permit signing.');
    expect(within(shown).getByRole('button', { name: 'Unlock' })).toHaveProperty('disabled', true);
    expect(passwordField(shown).disabled).toBe(true);
    expect(within(shown).getByRole('button', { name: 'Cancel' })).toBe(window.document.activeElement);
    fireEvent.click(within(shown).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(signButton()).toBe(window.document.activeElement);
    expect(opened).toEqual([]);
  });

  it('lets the certificate go when the placement is cancelled, signing nothing', async () => {
    const { engine, closed, signs } = certificateEngine();
    const { delivery, delivered } = recording();
    render(<Harness engine={engine} delivery={delivery} />);
    fireEvent.click(signButton());
    const shown = await dialog();
    fill(shown, 'secret');
    fireEvent.click(within(shown).getByRole('button', { name: 'Unlock' }));
    await screen.findByText('Click a page to place the signature of Ana Pérez.');

    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(await screen.findByText('Signing cancelled.')).toBeTruthy();
    expect(closed).toEqual([3]);
    fireEvent.click(screen.getByRole('button', { name: 'Page 1' }));
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(signs).toEqual([]);
    expect(delivered).toEqual([]);
  });

  it('downloads, and does not keep the file handle, when the opened file changed on disk', async () => {
    const { engine } = certificateEngine();
    const { delivery, delivered } = recording({ kind: 'changedOnDisk' });
    const reopened: [string, number[], WritableFileHandle | undefined][] = [];
    render(<Harness engine={engine} delivery={delivery} reopened={reopened} />);
    fireEvent.click(signButton());
    const shown = await dialog();
    fill(shown, 'secret');
    fireEvent.click(within(shown).getByRole('button', { name: 'Unlock' }));
    await screen.findByText('Click a page to place the signature of Ana Pérez.');
    fireEvent.click(screen.getByRole('button', { name: 'Page 1' }));
    expect(
      await screen.findByText('Signed and downloaded a.pdf. Changes made from now on are not covered by the signature.'),
    ).toBeTruthy();
    expect(delivered[0]!.destination).toEqual({ kind: 'unverified' });
    expect(reopened).toEqual([['a.pdf', [...SIGNED], undefined]]);
  });

  it('reports a failed signature on the status line and lets the certificate go', async () => {
    const { engine, closed } = certificateEngine({ signFails: new EngineError('SaveFailed', 'the writer broke') });
    const { delivery, delivered } = recording();
    render(<Harness engine={engine} delivery={delivery} />);
    fireEvent.click(signButton());
    const shown = await dialog();
    fill(shown, 'secret');
    fireEvent.click(within(shown).getByRole('button', { name: 'Unlock' }));
    await screen.findByText('Click a page to place the signature of Ana Pérez.');
    fireEvent.click(screen.getByRole('button', { name: 'Page 1' }));
    expect(await screen.findByText('Could not sign a.pdf: The writer broke.')).toBeTruthy();
    expect(closed).toEqual([3]);
    expect(delivered).toEqual([]);
  });
});

describe('CertificateControls in Spanish', () => {
  it('asks for the certificate in Spanish', async () => {
    const { engine } = certificateEngine();
    render(
      <LocaleProvider locale="es">
        <Harness engine={engine} delivery={recording().delivery} />
      </LocaleProvider>,
    );
    fireEvent.click(signButton());
    const shown = await screen.findByRole('dialog', { name: 'Firmar con un certificado' });
    expect(within(shown).getByLabelText('Contraseña del certificado')).toBeTruthy();
    expect(within(shown).getByRole('button', { name: 'Desbloquear' })).toBeTruthy();
    expect(within(shown).getByRole('button', { name: 'Cancelar' })).toBeTruthy();
  });
});
