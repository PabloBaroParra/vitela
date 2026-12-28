import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { EngineError } from '@vitela/core';
import type { Engine } from '@vitela/core';
import type { WritableFileHandle } from '../../platform/fileHandle';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import { WorkspaceActiveContext } from '../document/workspaceActive';
import { browserDelivery, type DeliverRequest, type Delivery, type FileChoice } from './delivery';
import { SaveControls } from './SaveControls';
import { useSave, type SaveSession } from './useSave';

const opened: OpenDocument = { name: 'a.pdf', handle: 7, generation: 1, info: { pageCount: 1 } as OpenDocument['info'] };
const BYTES = new Uint8Array([37, 80, 68, 70]);
const OLD = new Uint8Array([1, 2, 3]);
const SAVED = 'Saved as new.pdf. It is now the open document.';

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
});
afterEach(cleanup);

/** A file with something in it; Chromium's picker empties it (`pick`), and a write replaces it only on close. */
function file(name: string) {
  const disk = { content: OLD, fails: false };
  const handle: WritableFileHandle = {
    name,
    getFile: async () => ({ lastModified: 1, size: disk.content.length }),
    createWritable: async () => {
      let swap = new Uint8Array();
      return {
        write: async (data) => {
          if (disk.fails) throw new Error('disk full');
          swap = data.slice();
        },
        close: async () => void (disk.content = swap),
      };
    },
  };
  return { handle, disk, pick: (): FileChoice => ((disk.content = new Uint8Array()), handle) };
}

interface Setup {
  readonly document?: OpenDocument;
  readonly choose?: () => FileChoice | Promise<FileChoice>;
  readonly engine?: Partial<Engine>;
  readonly shown?: () => boolean;
}

/** The workspace's role: owns the save state, and takes the new name and file. */
function setup({ document = opened, choose = () => 'unavailable', engine: over = {}, shown }: Setup = {}) {
  const log: string[] = [];
  const delivered: DeliverRequest[] = [];
  const delivery: Delivery = {
    ...browserDelivery,
    chooseFile: async (name) => (log.push(`choose ${name}`), choose()),
    deliver: async (request) => (delivered.push(request), { how: 'downloaded', name: request.name, fellBack: null }),
  };
  const engine = fakeEngine({ saveToBytes: async () => (log.push('engine'), BYTES), ...over });
  const session: { current: SaveSession } = { current: null! };
  const events = {
    shown,
    taken: (h: WritableFileHandle) => void log.push(`taken ${h.name}`),
    saved: (h: WritableFileHandle) => void log.push(`saved ${h.name}`),
  };
  const Harness = ({ document, active = true }: { document: OpenDocument; active?: boolean }) => {
    session.current = useSave(engine, document, delivery, undefined, events);
    return (
      <WorkspaceActiveContext.Provider value={active}>
        <SaveControls session={session.current} documentName={document.name} />
      </WorkspaceActiveContext.Provider>
    );
  };
  const { unmount, rerender } = render(<Harness document={document} />);
  const show = (next: OpenDocument, active?: boolean) => rerender(<Harness document={next} active={active} />);
  return { log, delivered, session, unmount, show, saveAs: () => act(() => session.current.saveAs!()) };
}

const menuButton = () => screen.getByRole('button', { name: 'More ways to save' });
const press = (name: string) => fireEvent.click(screen.getByRole('button', { name }));

/** An engine whose save ends when told. */
function slowEngine() {
  let finish!: (bytes: Uint8Array) => void;
  return { engine: { saveToBytes: () => new Promise<Uint8Array>((resolve) => (finish = resolve)) }, finish: () => act(async () => finish(BYTES)) };
}

describe('Save as, with the browser picker', () => {
  it('is in a small menu on Save: makes the bytes, then asks where, writes there, and the edits are saved', async () => {
    const target = file('new.pdf');
    const { log, session } = setup({ choose: target.pick });
    act(() => session.current.markDirty());
    fireEvent.click(menuButton());
    fireEvent.click(screen.getByRole('menuitem', { name: 'Save as…' }));
    await screen.findByText(SAVED);
    expect(log).toEqual(['engine', 'choose a.pdf', 'taken new.pdf', 'saved new.pdf']);
    expect(target.disk.content).toEqual(BYTES);
    expect(session.current.dirty).toBe(false);
  });

  it('cancelled, changes nothing', async () => {
    const { log, session, saveAs } = setup({ choose: () => 'cancelled' });
    saveAs();
    await screen.findByText('Save cancelled.');
    expect(log).toEqual(['engine', 'choose a.pdf']);
    expect(session.current.dirty).toBe(false);
  });

  it('never opens the picker when the engine fails: a file the user would have replaced is intact', async () => {
    const target = file('new.pdf');
    const { log, saveAs } = setup({ choose: target.pick, engine: { saveToBytes: async () => Promise.reject(new Error('boom')) } });
    saveAs();
    await screen.findByText('Could not save a.pdf: boom');
    expect(log).toEqual([]);
    expect(target.disk.content).toEqual(OLD);
  });

  it.each(['closed', 'hidden'])('never opens the picker for a document %s while the bytes were made', async (how) => {
    let visible = true;
    const slow = slowEngine();
    const { log, saveAs, unmount } = setup({ engine: slow.engine, shown: () => visible });
    saveAs();
    await act(async () => {});
    if (how === 'closed') unmount();
    else visible = false;
    await slow.finish();
    expect(log).toEqual([]);
  });

  it('waits for the edits asked for before it, and one save at a time runs', async () => {
    const target = file('new.pdf');
    const { log, session, saveAs } = setup({ choose: target.pick });
    let land!: () => void;
    const landed = new Promise<void>((resolve) => (land = resolve));
    act(() => void session.current.waitForEdits(() => landed));
    saveAs();
    act(() => session.current.save());
    saveAs();
    await act(async () => {});
    expect(log).toEqual([]);
    await act(async () => (session.current.markDirty(), land()));
    await screen.findByText(SAVED);
    expect(log).toEqual(['engine', 'choose a.pdf', 'taken new.pdf', 'saved new.pdf']);
  });

  it('sends a field still being typed in first, and leaves the focus in it', async () => {
    const { log, saveAs } = setup({ choose: () => 'cancelled' });
    const field = document.createElement('input');
    const editor = document.createElement('div');
    editor.className = 'vitela';
    editor.append(field);
    document.body.append(editor);
    field.addEventListener('focusout', () => log.push('field sent'));
    field.focus();
    saveAs();
    await screen.findByText('Save cancelled.');
    expect(log).toEqual(['field sent', 'engine', 'choose a.pdf']);
    expect(document.activeElement).toBe(field);
    editor.remove();
  });

  it('writes what was made, and keeps the unsaved mark for an edit that landed since', async () => {
    const target = file('new.pdf');
    let choose!: (choice: FileChoice) => void;
    const { log, session, saveAs } = setup({ choose: () => new Promise((resolve) => (choose = resolve)) });
    saveAs();
    await waitFor(() => expect(log).toContain('choose a.pdf'));
    act(() => session.current.markDirty());
    await act(async () => choose(target.pick()));
    await screen.findByText('Saved as new.pdf, but edits made while saving are not in it. Unsaved changes.');
    expect(log.filter((line) => line === 'engine')).toHaveLength(1);
    expect(session.current.dirty).toBe(true);
  });

  it('leaves alone a document opened while the picker was up, and still fills the emptied file', async () => {
    const target = file('new.pdf');
    let choose!: (choice: FileChoice) => void;
    const { log, session, saveAs, show } = setup({ choose: () => new Promise((resolve) => (choose = resolve)) });
    saveAs();
    await waitFor(() => expect(log).toContain('choose a.pdf'));
    show({ ...opened, name: 'b.pdf', handle: 8, generation: 2 });
    await act(async () => choose(target.pick()));
    await waitFor(() => expect(target.disk.content).toEqual(BYTES));
    expect(session.current.dirty).toBe(false);
    expect(log).not.toContain('saved new.pdf');
  });

  it('counts a clean document as unsaved from the pick until the write ends', async () => {
    const target = file('new.pdf');
    let release!: () => void;
    const create = target.handle.createWritable.bind(target.handle);
    target.handle.createWritable = async () => (await new Promise<void>((resolve) => (release = resolve)), create());
    const { session, saveAs } = setup({ choose: target.pick });
    saveAs();
    await waitFor(() => expect(session.current.dirty).toBe(true));
    await screen.findByText('Saving…');
    await act(async () => release());
    await screen.findByText(SAVED);
    expect(session.current.dirty).toBe(false);
  });

  it('asks for a fresh click when the first has gone stale, and does not make the bytes again', async () => {
    const target = file('new.pdf');
    let fresh = false;
    const { log, saveAs } = setup({ choose: () => (fresh ? target.pick() : 'needsGesture') });
    saveAs();
    await screen.findByRole('dialog', { name: 'Ready: choose where to save' });
    fresh = true;
    press('Choose where…');
    await screen.findByText(SAVED);
    expect(log).toEqual(['engine', 'choose a.pdf', 'choose a.pdf', 'taken new.pdf', 'saved new.pdf']);
  });

  describe('when the write fails', () => {
    const TITLE = (name: string) => `Could not write ${name}`;

    it.each([
      ['another existing file', undefined],
      ['the opened file', 'a.pdf'],
    ])('over %s: says it may be empty, and the document is unsaved', async (_which, own) => {
      const target = file(own ?? 'new.pdf');
      target.disk.fails = true;
      const document = own ? { ...opened, fileHandle: target.handle } : opened;
      const { log, session, saveAs } = setup({ document, choose: target.pick });
      saveAs();
      const dialog = await screen.findByRole('dialog', { name: TITLE(target.handle.name) });
      expect(dialog.textContent).toContain('may have been left empty. If it already existed, what it had is lost.');
      press('Close');
      expect(screen.getByText('Unsaved changes.')).toBeTruthy();
      expect(session.current.dirty).toBe(true);
      expect(globalThis.document.activeElement).toBe(menuButton());
      expect(log.some((line) => line.startsWith('saved'))).toBe(false);
    });

    it('is asked about once its tab is on screen again, never over another one', async () => {
      const target = file('new.pdf');
      target.disk.fails = true;
      const { saveAs, show } = setup({ choose: target.pick });
      show(opened, false);
      saveAs();
      await screen.findByText('Unsaved changes.');
      expect(screen.queryByRole('dialog')).toBeNull();
      show(opened, true);
      expect(screen.getByRole('dialog', { name: TITLE('new.pdf') })).toBeTruthy();
    });

    it('Try again writes the same bytes to the same file', async () => {
      const target = file('new.pdf');
      target.disk.fails = true;
      const { log, session, saveAs } = setup({ choose: target.pick });
      saveAs();
      await screen.findByRole('dialog', { name: TITLE('new.pdf') });
      press('Try again');
      await screen.findByText('Saving…');
      await screen.findByRole('dialog', { name: TITLE('new.pdf') });
      target.disk.fails = false;
      press('Try again');
      await screen.findByText(SAVED);
      expect(target.disk.content).toEqual(BYTES);
      expect(log.filter((line) => line === 'engine' || line.startsWith('choose'))).toEqual(['engine', 'choose a.pdf']);
      expect(session.current.dirty).toBe(false);
    });

    it('Save a copy downloads the same bytes, and the document stays unsaved', async () => {
      const target = file('new.pdf');
      target.disk.fails = true;
      const { delivered, session, saveAs } = setup({ choose: target.pick });
      saveAs();
      await screen.findByRole('dialog', { name: TITLE('new.pdf') });
      press('Save a copy');
      await screen.findByText('Downloaded new.pdf. The file you chose may still be empty, and the open document is unsaved.');
      expect(delivered).toEqual([{ bytes: BYTES, name: 'new.pdf', destination: { kind: 'newFile' } }]);
      expect(session.current.dirty).toBe(true);
    });
  });

  it('asks about a signature before the picker, in words true of whatever file is chosen', async () => {
    const target = file('new.pdf');
    const asked: boolean[] = [];
    const { log, saveAs } = setup({
      choose: target.pick,
      engine: {
        saveToBytes: async (_handle, invalidate) => {
          asked.push(invalidate);
          if (!invalidate) throw new EngineError('SignaturesWouldBeInvalidated', 'signed');
          return BYTES;
        },
      },
    });
    saveAs();
    const dialog = await screen.findByRole('dialog', { name: "Saving will break this document's signature" });
    expect(dialog.textContent).toContain('If you choose the original itself, its signature is broken too.');
    expect(dialog.textContent).not.toContain('copy');
    press('Cancel');
    expect(document.activeElement).toBe(menuButton());
    expect(log).toEqual([]);

    saveAs();
    fireEvent.click(await screen.findByRole('button', { name: 'Save as anyway' }));
    await screen.findByText(SAVED);
    expect(asked).toEqual([false, false, true]);
  });

  it('asks the same of a recovered copy that already broke one', async () => {
    const { log, saveAs } = setup({ document: { ...opened, recovered: { breaksSignatures: true } } });
    saveAs();
    await screen.findByRole('button', { name: 'Save as anyway' });
    expect(log).toEqual([]);
  });
});

describe('Save as, without a picker', () => {
  const field = () => screen.findByRole('textbox', { name: 'File name' }) as Promise<HTMLInputElement>;

  it('asks for the name, saying it is a copy in the downloads folder, and downloads it', async () => {
    const { log, delivered, session, saveAs } = setup();
    act(() => session.current.markDirty());
    saveAs();
    const input = await field();
    expect(input.value).toBe('a.pdf');
    expect(screen.getByRole('dialog', { name: 'Save as' }).textContent).toContain('downloads folder');
    fireEvent.change(input, { target: { value: 'Informe año/2' } });
    fireEvent.submit(input);
    await screen.findByText(/^Downloaded a copy as Informe año-2\.pdf\./);
    expect(delivered).toEqual([{ bytes: BYTES, name: 'Informe año-2.pdf', destination: { kind: 'newFile' } }]);
    expect(log).toEqual(['engine', 'choose a.pdf']);
    // The open document is still the one it was, its edits in no file of its own.
    expect(session.current.dirty).toBe(true);
    expect(document.activeElement).toBe(menuButton());
  });

  it('does not take an empty name, and Cancel gives the focus back', async () => {
    const { delivered, saveAs } = setup();
    saveAs();
    const input = await field();
    fireEvent.change(input, { target: { value: ' .pdf' } });
    fireEvent.submit(input);
    expect(screen.getByRole('alert').textContent).toBe('Type a name for the file.');
    expect(input.getAttribute('aria-invalid')).toBe('true');
    press('Cancel');
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(document.activeElement).toBe(menuButton());
    expect(delivered).toEqual([]);
  });

  it('is not offered where the host takes the bytes', () => {
    const Harness = () => <SaveControls session={useSave(fakeEngine(), opened, { ...browserDelivery, chooseFile: undefined })} documentName="a.pdf" />;
    render(<Harness />);
    expect(screen.getByRole('button', { name: 'Save' })).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'More ways to save' })).toBeNull();
  });
});
