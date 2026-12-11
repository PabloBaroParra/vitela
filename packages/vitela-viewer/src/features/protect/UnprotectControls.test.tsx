import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { EngineError, type Engine } from '@vitela/core';
import { useRef } from 'react';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import type { DeliverRequest, Delivery } from '../save/delivery';
import { UnprotectControls } from './UnprotectControls';
import { unprotectBusy, useUnprotect } from './useUnprotect';

const document: OpenDocument = {
  name: 'a.pdf',
  handle: 7,
  generation: 1,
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

const UNLOCKED = new Uint8Array([37, 80, 68, 70]);

function recording() {
  const delivered: DeliverRequest[] = [];
  const delivery: Delivery = {
    prepare: async () => {
      throw new Error('an unlocked copy needs no destination prepared');
    },
    deliver: async (request) => {
      delivered.push(request);
      return { how: 'downloaded', name: request.name, fellBack: null };
    },
  };
  return { delivery, delivered };
}

interface EngineOptions {
  /** The permissions-password question's answer, or what it throws (no password to remove). */
  readonly needs?: boolean | Error;
  readonly signed?: boolean | Error;
  readonly answer?: (permissionsPassword: string | null) => Uint8Array;
}

const OWNER = 'owner-pw';

/** As the core answers a typed permissions password. */
function checked(permissionsPassword: string | null): Uint8Array {
  if (permissionsPassword === null) {
    throw new EngineError('EditNotPermitted', 'removing the password needs its permissions password');
  }
  if (permissionsPassword !== OWNER) {
    throw new EngineError('WrongPassword', "that is not this document's permissions password");
  }
  return UNLOCKED;
}

function unprotectEngine({ needs = false, signed = false, answer = () => UNLOCKED }: EngineOptions = {}) {
  const asked: string[] = [];
  const runs: [number, string | null, boolean][] = [];
  const engine = fakeEngine({
    unprotectionNeedsPermissionsPassword: async (handle) => {
      asked.push(`needs:${handle}`);
      if (needs instanceof Error) throw needs;
      return needs;
    },
    unprotectionInvalidatesSignatures: async (handle) => {
      asked.push(`signed:${handle}`);
      if (signed instanceof Error) throw signed;
      return signed;
    },
    unprotectToBytes: async (handle, permissionsPassword, invalidate) => {
      runs.push([handle, permissionsPassword, invalidate]);
      return answer(permissionsPassword);
    },
  });
  return { engine, asked, runs };
}

const notProtected = () => new EngineError('UnsupportedOperation', 'this document is not password-protected');

function Harness({ engine, delivery, settle }: { engine: Engine; delivery: Delivery; settle?: () => Promise<unknown> }) {
  const session = useUnprotect(engine, document, delivery, settle);
  const trigger = useRef<HTMLButtonElement>(null);
  const busy = unprotectBusy(session.activity);
  // Stands in for the Tools menu's entry, which the workspace wires the same way.
  return (
    <>
      <button ref={trigger} type="button" aria-disabled={busy} onClick={busy ? undefined : () => void session.open()}>
        Unlock
      </button>
      <UnprotectControls session={session} documentName={document.name} trigger={trigger} />
    </>
  );
}

const unlockButton = () => screen.getByRole('button', { name: 'Unlock' });
const dialog = () => screen.findByRole('dialog', { name: 'Remove password' });

describe('UnprotectControls', () => {
  it('asks the gates, then downloads a copy without the password under -unlocked', async () => {
    const { engine, asked, runs } = unprotectEngine();
    const { delivery, delivered } = recording();
    let settled = 0;
    render(<Harness engine={engine} delivery={delivery} settle={async () => void settled++} />);
    fireEvent.click(unlockButton());

    const shown = await dialog();
    expect(asked).toEqual(['needs:7', 'signed:7']);
    expect(within(shown).getByText(/opens without a password/)).toBeTruthy();
    // Opened with the permissions password: nothing to type.
    expect(within(shown).queryByLabelText('Permissions password')).toBeNull();
    const accept = within(shown).getByRole('button', { name: 'Remove password' });
    expect(accept).toBe(window.document.activeElement);
    fireEvent.click(accept);

    expect(
      await screen.findByText('Downloaded a-unlocked.pdf without a password. The open document is still protected.'),
    ).toBeTruthy();
    expect(settled).toBe(1);
    expect(runs).toEqual([[7, null, false]]);
    expect(delivered).toEqual([{ bytes: UNLOCKED, name: 'a-unlocked.pdf', destination: { kind: 'newFile' } }]);
    expect(screen.queryByRole('dialog')).toBeNull();
  });

  it('asks for the permissions password when the document was not opened with it, and a wrong one can be retried', async () => {
    const { engine, runs } = unprotectEngine({ needs: true, answer: checked });
    const { delivery, delivered } = recording();
    render(<Harness engine={engine} delivery={delivery} />);
    fireEvent.click(unlockButton());

    const shown = await dialog();
    const field = within(shown).getByLabelText('Permissions password') as HTMLInputElement;
    expect(field.type).toBe('password');
    expect(field).toBe(window.document.activeElement);
    expect(within(shown).getByText(/was not opened with its permissions password/)).toBeTruthy();

    fireEvent.change(field, { target: { value: 'open-pw' } });
    const accept = within(shown).getByRole('button', { name: 'Remove password' });
    // As a real click does: the button takes the focus.
    accept.focus();
    fireEvent.click(accept);
    const error = await within(shown).findByRole('alert');
    expect(error.textContent).toBe("That is not this document's permissions password.");
    expect(field.getAttribute('aria-invalid')).toBe('true');
    // Back in the field, for retyping.
    expect(field).toBe(window.document.activeElement);
    // The dialog stays, with what was typed, and nothing was delivered.
    expect(screen.getByRole('dialog', { name: 'Remove password' })).toBe(shown);
    expect(field.value).toBe('open-pw');
    expect(delivered).toEqual([]);

    fireEvent.change(field, { target: { value: OWNER } });
    fireEvent.click(within(shown).getByRole('button', { name: 'Remove password' }));
    expect(
      await screen.findByText('Downloaded a-unlocked.pdf without a password. The open document is still protected.'),
    ).toBeTruthy();
    expect(runs).toEqual([
      [7, 'open-pw', false],
      [7, OWNER, false],
    ]);
    expect(delivered).toHaveLength(1);
  });

  it('an empty field sends no password, and the dialog asks for one instead of calling it wrong', async () => {
    const { engine, runs } = unprotectEngine({ needs: true, answer: checked });
    const { delivery, delivered } = recording();
    render(<Harness engine={engine} delivery={delivery} />);
    fireEvent.click(unlockButton());
    const shown = await dialog();
    const field = within(shown).getByLabelText('Permissions password') as HTMLInputElement;
    const accept = within(shown).getByRole('button', { name: 'Remove password' });
    accept.focus();
    fireEvent.click(accept);
    expect((await within(shown).findByRole('alert')).textContent).toBe(
      'Type the permissions password to remove the protection.',
    );
    expect(runs).toEqual([[7, null, false]]);
    expect(screen.getByRole('dialog', { name: 'Remove password' })).toBe(shown);
    expect(field).toBe(window.document.activeElement);
    expect(delivered).toEqual([]);
  });

  it('warns about a signed document and "Remove anyway" is the consent', async () => {
    const { engine, runs } = unprotectEngine({ signed: true });
    const { delivery, delivered } = recording();
    render(<Harness engine={engine} delivery={delivery} />);
    fireEvent.click(unlockButton());
    const shown = await dialog();
    expect(within(shown).getByText(/This document is signed\./)).toBeTruthy();
    expect(within(shown).queryByRole('button', { name: 'Remove password' })).toBeNull();

    fireEvent.click(within(shown).getByRole('button', { name: 'Remove anyway' }));
    await waitFor(() => expect(delivered).toHaveLength(1));
    expect(runs).toEqual([[7, null, true]]);
  });

  it('says there is no password to remove and offers only Cancel', async () => {
    const { engine, asked, runs } = unprotectEngine({ needs: notProtected() });
    render(<Harness engine={engine} delivery={recording().delivery} />);
    fireEvent.click(unlockButton());
    const shown = await dialog();
    expect(within(shown).getByRole('alert').textContent).toBe('This document is not password-protected.');
    expect(asked).toEqual(['needs:7']);
    expect(within(shown).queryByLabelText('Permissions password')).toBeNull();
    expect(within(shown).getByRole('button', { name: 'Remove password' })).toHaveProperty('disabled', true);
    expect(within(shown).getByRole('button', { name: 'Cancel' })).toBe(window.document.activeElement);
    fireEvent.click(within(shown).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(runs).toEqual([]);
    expect(unlockButton()).toBe(window.document.activeElement);
  });

  it('refuses rather than guessing "unsigned" when the signature question fails', async () => {
    const { engine } = unprotectEngine({ signed: new EngineError('SaveFailed', 'could not read the signatures') });
    render(<Harness engine={engine} delivery={recording().delivery} />);
    fireEvent.click(unlockButton());
    const shown = await dialog();
    expect(within(shown).getByRole('alert').textContent).toBe('Could not read the signatures.');
    expect(within(shown).getByRole('button', { name: 'Remove password' })).toHaveProperty('disabled', true);
  });

  it('closes the dialog and reports a failed save on the status line', async () => {
    const { engine } = unprotectEngine({
      answer: () => {
        throw new EngineError('SaveFailed', 'the writer broke');
      },
    });
    const { delivery, delivered } = recording();
    render(<Harness engine={engine} delivery={delivery} />);
    fireEvent.click(unlockButton());
    fireEvent.click(within(await dialog()).getByRole('button', { name: 'Remove password' }));
    expect(await screen.findByText('Could not remove the password from a.pdf: the writer broke')).toBeTruthy();
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(delivered).toEqual([]);
  });
});

describe('UnprotectControls in Spanish', () => {
  const inSpanish = (engine: Engine) =>
    render(
      <LocaleProvider locale="es">
        <Harness engine={engine} delivery={recording().delivery} />
      </LocaleProvider>,
    );

  it('asks and reports in Spanish', async () => {
    const { engine } = unprotectEngine({ signed: true });
    inSpanish(engine);
    fireEvent.click(unlockButton());
    const shown = await screen.findByRole('dialog', { name: 'Quitar contraseña' });
    expect(within(shown).getByRole('button', { name: 'Cancelar' })).toBeTruthy();
    fireEvent.click(within(shown).getByRole('button', { name: 'Quitar de todos modos' }));
    expect(
      await screen.findByText('Se descargó a-unlocked.pdf sin contraseña. El documento abierto sigue protegido.'),
    ).toBeTruthy();
  });

  it('says the refusals in Spanish, not in the core\'s English', async () => {
    const { engine } = unprotectEngine({ needs: true, answer: checked });
    inSpanish(engine);
    fireEvent.click(unlockButton());
    const shown = await screen.findByRole('dialog', { name: 'Quitar contraseña' });
    const field = within(shown).getByLabelText('Contraseña de permisos');
    fireEvent.change(field, { target: { value: 'mal' } });
    fireEvent.click(within(shown).getByRole('button', { name: 'Quitar contraseña' }));
    expect((await within(shown).findByRole('alert')).textContent).toBe(
      'Esa no es la contraseña de permisos de este documento.',
    );
  });

  it('says there is no password to remove in Spanish', async () => {
    const { engine } = unprotectEngine({ needs: notProtected() });
    inSpanish(engine);
    fireEvent.click(unlockButton());
    const shown = await screen.findByRole('dialog', { name: 'Quitar contraseña' });
    expect(within(shown).getByRole('alert').textContent).toBe('Este documento no está protegido con contraseña.');
  });

  it('keeps a message it does not know in the core\'s words, as a parameter', async () => {
    const { engine } = unprotectEngine({
      answer: () => {
        throw new EngineError('SaveFailed', 'the writer broke');
      },
    });
    inSpanish(engine);
    fireEvent.click(unlockButton());
    const shown = await screen.findByRole('dialog', { name: 'Quitar contraseña' });
    fireEvent.click(within(shown).getByRole('button', { name: 'Quitar contraseña' }));
    expect(await screen.findByText('No se pudo quitar la contraseña de a.pdf: the writer broke')).toBeTruthy();
  });
});
