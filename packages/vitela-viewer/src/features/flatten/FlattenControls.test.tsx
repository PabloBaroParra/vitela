import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { useRef } from 'react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { EngineError, type Engine, type FlattenedDocument } from '@vitela/core';
import { LocaleProvider } from '../../i18n/LocaleContext';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import type { DeliverRequest, Delivery } from '../save/delivery';
import type { SaveOutcome } from '../save/outcome';
import { FlattenControls } from './FlattenControls';
import { flattenBusy, useFlatten } from './useFlatten';

const opened: OpenDocument = {
  name: 'Report.Pdf',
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
const another: OpenDocument = { ...opened, name: 'other.pdf', handle: 8, generation: 2 };

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
});
afterEach(cleanup);

const copy: FlattenedDocument = {
  bytes: new Uint8Array([37, 80]),
  flattened: 3,
  keptWithoutAppearance: 0,
  keptHidden: 0,
  signed: false,
};

/** A delivery that records what it was handed and answers `outcome`. */
function recording(outcome?: (request: DeliverRequest) => SaveOutcome | Promise<SaveOutcome>) {
  const delivered: DeliverRequest[] = [];
  const delivery: Delivery = {
    prepare: async () => {
      throw new Error('a new file needs no prepare');
    },
    deliver: async (request) => {
      delivered.push(request);
      return outcome ? outcome(request) : { how: 'downloaded', name: request.name, fellBack: null };
    },
  };
  return { delivery, delivered };
}

interface EngineOptions {
  readonly refusal?: string | null | Error;
  readonly signed?: boolean | Error;
  readonly result?: () => FlattenedDocument | Promise<FlattenedDocument>;
}

function flattenEngine({ refusal = null, signed = false, result = () => copy }: EngineOptions = {}) {
  const asked: string[] = [];
  const answer = <T,>(value: T | Error): T => {
    if (value instanceof Error) throw value;
    return value;
  };
  const engine = fakeEngine({
    flattenRefusal: async (handle) => (asked.push(`refusal:${handle}`), answer(refusal)),
    extractSourceIsSigned: async (handle) => (asked.push(`signed:${handle}`), answer(signed)),
    flattenToBytes: async (handle) => (asked.push(`flatten:${handle}`), result()),
  });
  return { engine, asked };
}

interface HarnessProps {
  readonly engine: Engine;
  readonly delivery: Delivery;
  readonly document?: OpenDocument;
  readonly settle?: () => Promise<unknown>;
}

function Harness({ engine, delivery, document = opened, settle }: HarnessProps) {
  const session = useFlatten(engine, document, delivery, settle);
  const trigger = useRef<HTMLButtonElement>(null);
  const busy = flattenBusy(session.activity);
  // Stands in for the tools panel's button, which the workspace wires the same way.
  return (
    <>
      <button ref={trigger} type="button" aria-disabled={busy} onClick={() => void session.open()}>
        Flatten
      </button>
      <FlattenControls session={session} trigger={trigger} />
    </>
  );
}

const tool = () => screen.getByRole('button', { name: 'Flatten' });
const dialog = () => screen.findByRole('dialog', { name: 'Flatten annotations into a copy' });
const accept = async () => within(await dialog()).getByRole('button', { name: 'Save copy' });

/** Opens the dialog and confirms it. */
async function run() {
  fireEvent.click(tool());
  fireEvent.click(await accept());
}

describe('FlattenControls', () => {
  it('says what stays interactive, then downloads the flattened copy and says what it holds', async () => {
    const { engine, asked } = flattenEngine();
    const { delivery, delivered } = recording();
    render(<Harness engine={engine} delivery={delivery} />);
    fireEvent.click(tool());

    const shown = await dialog();
    expect(within(shown).getByText('Saves a copy whose annotations are part of its pages. The open document stays as it is.')).toBeTruthy();
    expect(within(shown).getByText(/^Not flattened: links, form fields, .*hidden annotations and those that cannot be drawn\. The text and replies of flattened comments are not in the copy\.$/)).toBeTruthy();
    expect(within(shown).queryByText(/signed/)).toBeNull();
    expect(asked).toEqual(['refusal:7', 'signed:7']);
    expect(await accept()).toBe(window.document.activeElement);

    fireEvent.click(await accept());
    expect(await screen.findByText('Downloaded Report-flattened.pdf: 3 annotations flattened.')).toBeTruthy();
    expect(delivered).toEqual([{ bytes: copy.bytes, name: 'Report-flattened.pdf', destination: { kind: 'newFile' } }]);
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(tool()).toBe(window.document.activeElement);
  });

  it('says so when some could not be drawn, and when the host took the file', async () => {
    const { engine } = flattenEngine({ result: () => ({ ...copy, flattened: 1, keptWithoutAppearance: 2 }) });
    const { delivery } = recording(({ name }) => ({ how: 'delivered', name }));
    render(<Harness engine={engine} delivery={delivery} />);
    await run();
    expect(
      await screen.findByText('Saved Report-flattened.pdf: 1 annotation flattened. 2 annotations that cannot be drawn were kept.'),
    ).toBeTruthy();
  });

  it('still hands over the copy of a document with nothing to flatten, and says there was nothing', async () => {
    const { engine } = flattenEngine({ result: () => ({ ...copy, flattened: 0 }) });
    const { delivery, delivered } = recording();
    render(<Harness engine={engine} delivery={delivery} />);
    await run();
    expect(await screen.findByText('There were no annotations to flatten. Downloaded Report-flattened.pdf.')).toBeTruthy();
    expect(delivered).toHaveLength(1);
  });

  it("refuses in the dialog with the core's reason, before anything runs", async () => {
    const { engine, asked } = flattenEngine({ refusal: 'this document does not permit changing its pages or annotations' });
    render(<Harness engine={engine} delivery={recording().delivery} />);
    fireEvent.click(tool());
    const shown = await dialog();
    expect(within(shown).getByRole('alert').textContent).toBe('This document does not permit changing its pages or annotations.');
    expect(await accept()).toHaveProperty('disabled', true);
    fireEvent.submit(shown.querySelector('form')!);
    fireEvent.click(within(shown).getByRole('button', { name: 'Cancel' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull());
    expect(tool()).toBe(window.document.activeElement);
    expect(asked).toEqual(['refusal:7']);
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('says a signature will not verify in the copy, and refuses when that question fails', async () => {
    render(<Harness engine={flattenEngine({ signed: true }).engine} delivery={recording().delivery} />);
    fireEvent.click(tool());
    expect(within(await dialog()).getByText('This document is signed. Its signature will not verify in the copy.')).toBeTruthy();
    expect(await accept()).toHaveProperty('disabled', false);
    cleanup();

    const failing = flattenEngine({ signed: new Error('could not read the signatures') });
    render(<Harness engine={failing.engine} delivery={recording().delivery} />);
    fireEvent.click(tool());
    expect(within(await dialog()).getByRole('alert').textContent).toBe('Could not read the signatures.');
    expect(await accept()).toHaveProperty('disabled', true);
  });

  it('waits for the edits already asked for, says it is working, and runs one at a time', async () => {
    const { engine, asked } = flattenEngine();
    let release!: () => void;
    const settled = new Promise<void>((resolve) => (release = resolve));
    render(<Harness engine={engine} delivery={recording().delivery} settle={() => settled} />);
    fireEvent.click(tool());
    fireEvent.click(tool());
    fireEvent.click(await accept());
    expect(await screen.findByText('Flattening annotations…')).toBeTruthy();
    expect(tool().getAttribute('aria-disabled')).toBe('true');
    fireEvent.click(tool());
    expect(asked).toEqual(['refusal:7', 'signed:7']);
    release();
    expect(await screen.findByText(/^Downloaded/)).toBeTruthy();
    expect(asked).toEqual(['refusal:7', 'signed:7', 'flatten:7']);
    expect(tool().getAttribute('aria-disabled')).toBe('false');
  });

  it('shows a failure of the engine, of the delivery and of the queued edits, and can run again', async () => {
    const reason = async (props: HarnessProps) => {
      render(<Harness {...props} />);
      await run();
      const said = (await screen.findByRole('alert')).textContent;
      expect(tool().getAttribute('aria-disabled')).toBe('false');
      cleanup();
      return said;
    };
    const failing = flattenEngine({
      result: () => {
        throw new EngineError('SaveFailed', 'out of memory');
      },
    });
    expect(await reason({ engine: failing.engine, delivery: recording().delivery })).toBe('Could not flatten annotations: Out of memory.');
    const { engine } = flattenEngine();
    const rejecting = recording(() => {
      throw new Error('the host refused it');
    });
    expect(await reason({ engine, delivery: rejecting.delivery })).toBe('Could not flatten annotations: The host refused it.');
    const settle = () => Promise.reject(new Error('the engine stopped'));
    expect(await reason({ engine, delivery: recording().delivery, settle })).toBe('Could not flatten annotations: The engine stopped.');
  });

  it('drops a copy that arrives after its document was closed, and works on the next one', async () => {
    let finish!: (result: FlattenedDocument) => void;
    const results = [new Promise<FlattenedDocument>((resolve) => (finish = resolve)), Promise.resolve(copy)];
    const { engine, asked } = flattenEngine({ result: () => results.shift()! });
    const { delivery, delivered } = recording();
    const { rerender } = render(<Harness engine={engine} delivery={delivery} />);
    await run();
    await waitFor(() => expect(asked).toContain('flatten:7'));

    rerender(<Harness engine={engine} delivery={delivery} document={another} />);
    expect(screen.queryByRole('status')).toBeNull();
    finish(copy);
    await run();
    expect(await screen.findByText('Downloaded other-flattened.pdf: 3 annotations flattened.')).toBeTruthy();
    expect(delivered.map(({ name }) => name)).toEqual(['other-flattened.pdf']);
  });
});

describe('FlattenControls in Spanish', () => {
  it('names the file and says everything in Spanish', async () => {
    const { engine } = flattenEngine({ signed: true, result: () => ({ ...copy, keptWithoutAppearance: 1 }) });
    render(
      <LocaleProvider locale="es">
        <Harness engine={engine} delivery={recording().delivery} />
      </LocaleProvider>,
    );
    fireEvent.click(tool());
    const shown = await screen.findByRole('dialog', { name: 'Aplanar anotaciones en una copia' });
    expect(within(shown).getByText('Este documento está firmado. Su firma no será válida en la copia.')).toBeTruthy();
    fireEvent.click(within(shown).getByRole('button', { name: 'Guardar copia' }));
    expect(
      await screen.findByText('Se descargó Report-aplanado.pdf: 3 anotaciones aplanadas. Se ha conservado 1 anotación que no se puede dibujar.'),
    ).toBeTruthy();
  });
});
