import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocumentInfo, EngineClient, RenderedPage } from '@vitela/core';
import { fakeEngine } from '../test/fakeEngine';
import type { LaunchedFile } from '../features/launch/launchQueue';
import { createRecents, memoryStorage, type RecentHandle } from '../features/recent/recents';
import { documentHistory, type DocumentHistory } from '../features/history/documentHistory';
import { App } from './App';

beforeEach(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({
    putImageData: () => {},
  } as unknown as CanvasRenderingContext2D);
  vi.stubGlobal('ImageData', class {});
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

const info: DocumentInfo = {
  pageCount: 1,
  pages: [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }],
  pageIds: [0],
  textExtractionAllowed: true,
  documentAssemblyAllowed: true,
  blocks: [{ source: { kind: 'base' }, part: null, start: 0, count: 1 }],
  importRefusal: null,
  annotationEditingAllowed: true,
  formFillAllowed: true,
  printAllowed: true,
};
const page: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };

/** An engine that opens any PDF and takes a Document properties edit, so a test can make the document dirty. */
function editingEngine(): EngineClient {
  return {
    ...fakeEngine({
      open: async () => ({ handle: 1, info }),
      renderPage: async () => page,
      documentProperties: async () => ({ title: null, author: null, subject: null, keywords: null, creator: null, producer: null }),
      metadataRefusal: async () => null,
      applyEdit: async () => ({ info, annotations: [], addedAnnotationId: null, formFields: [], canUndo: true, canRedo: false }),
    }),
    ready: Promise.resolve(),
  } as unknown as EngineClient;
}

type Queries = ReturnType<typeof render>;

/** Opens a PDF through the page's Open action, then edits its title: the document now has unsaved edits. */
async function openAndEdit({ getByLabelText, getByRole, findByRole, findByText }: Queries) {
  const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'edited.pdf', { type: 'application/pdf' });
  fireEvent.change(await waitFor(() => getByLabelText('Open PDF')), { target: { files: [pdf] } });
  fireEvent.click(await waitFor(() => getByRole('button', { name: 'Tools' })));
  fireEvent.click(getByRole('menuitem', { name: 'Document properties' }));
  const dialog = await findByRole('dialog', { name: 'Document properties' });
  fireEvent.change(getByLabelText('Title'), { target: { value: 'Annual report' } });
  fireEvent.click(dialog.querySelector('button[type="submit"]')!);
  await findByText('Unsaved changes.');
}

function loadingEngine() {
  let finish!: () => void;
  const ready = new Promise<void>((resolve) => (finish = resolve));
  const engine = { ...fakeEngine(), ready } as unknown as EngineClient;
  return { engine, finish };
}

describe('App', () => {
  // A remount replays the landing's entrance animation, so the page jumps
  // twice on every load.
  it('keeps the home page mounted while the engine finishes loading', async () => {
    const { engine, finish } = loadingEngine();
    const { container, getByLabelText } = render(<App engine={engine} pathname="/" />);
    const hero = container.querySelector('.hero');
    expect(hero).not.toBeNull();

    await act(async () => finish());

    expect(getByLabelText('Open PDF')).toBeTruthy();
    expect(container.querySelector('.hero')).toBe(hero);
  });

  it('speaks English by default and Spanish when given the Spanish locale, editor included', async () => {
    const { unmount, getByText } = render(<App engine={loadingEngine().engine} pathname="/" />);
    expect(getByText('Loading the PDF engine…')).toBeTruthy();
    unmount();

    const { engine, finish } = loadingEngine();
    const spanish = render(<App engine={engine} pathname="/" locale="es" />);
    expect(spanish.getByText('Cargando el motor PDF…')).toBeTruthy();
    await act(async () => finish());
    // The open action comes from the editor (@vitela/viewer): same language.
    expect(spanish.getByLabelText('Abrir PDF')).toBeTruthy();
  });

  // The page is all editor: a PDF dropped anywhere on it opens, not only
  // one dropped on the editor (the default of an embedded editor).
  it('opens a PDF dropped anywhere on the page, the site header included', async () => {
    const opened: Uint8Array[] = [];
    const engine = {
      ...fakeEngine({
        open: (bytes) => {
          opened.push(bytes);
          return new Promise(() => {});
        },
      }),
      ready: Promise.resolve(),
    } as unknown as EngineClient;
    const { container } = render(<App engine={engine} pathname="/" />);
    await act(async () => {});

    const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'dropped.pdf', { type: 'application/pdf' });
    const header = container.querySelector('.site-header')!;
    for (const type of ['dragenter', 'dragover', 'drop']) {
      const event = new Event(type, { bubbles: true, cancelable: true });
      Object.defineProperty(event, 'dataTransfer', { value: { types: ['Files'], files: [pdf], dropEffect: 'none' } });
      await act(async () => {
        header.dispatchEvent(event);
      });
    }
    await waitFor(() => expect(opened).toHaveLength(1));
  });

  describe('updates', () => {
    function fakeUpdates(ready: boolean) {
      const state = { ready, held: false, blocked: false };
      return {
        subscribe: () => () => {},
        state: () => state,
        hold: vi.fn(),
        apply: vi.fn(),
      };
    }
    const readyEngine = () => ({ ...fakeEngine(), ready: Promise.resolve() }) as unknown as EngineClient;

    it('shows no update banner while there is no new version', async () => {
      const { queryByRole } = render(<App engine={readyEngine()} pathname="/" updates={fakeUpdates(false)} />);
      await act(async () => {});
      expect(queryByRole('button', { name: 'Reload' })).toBeNull();
    });

    it('offers a new version and reloads into it on request', async () => {
      const updates = fakeUpdates(true);
      const { getByRole } = render(<App engine={readyEngine()} pathname="/" updates={updates} />);
      await act(async () => {});
      fireEvent.click(getByRole('button', { name: 'Reload' }));
      expect(updates.apply).toHaveBeenCalledTimes(1);
    });

    it('tells the updates whether the open document has unsaved edits', async () => {
      const updates = fakeUpdates(false);
      render(<App engine={readyEngine()} pathname="/" updates={updates} />);
      await act(async () => {});
      expect(updates.hold).toHaveBeenLastCalledWith(false);
    });
  });

  // T-267: the browser asks before a close or reload would lose the edits.
  it('tells the unload warning whether the open document has unsaved edits', async () => {
    const warnOnUnload = vi.fn();
    const queries = render(<App engine={editingEngine()} pathname="/" warnOnUnload={warnOnUnload} />);
    await act(async () => {});
    expect(warnOnUnload).toHaveBeenLastCalledWith(false);

    await openAndEdit(queries);
    expect(warnOnUnload).toHaveBeenLastCalledWith(true);
  });

  // Releasing the hold can reload into a new build at once: by then the
  // warning must be gone, or the reload itself asks "Leave site?".
  it('drops the unload warning before it lets a held update reload', async () => {
    const calls: string[] = [];
    const state = { ready: true, held: false, blocked: false };
    const updates = {
      subscribe: () => () => {},
      state: () => state,
      hold: (dirty: boolean) => void calls.push(`hold ${dirty}`),
      apply: () => {},
    };
    const warnOnUnload = (dirty: boolean) => void calls.push(`warn ${dirty}`);
    const queries = render(<App engine={editingEngine()} pathname="/" updates={updates} warnOnUnload={warnOnUnload} />);
    await act(async () => {});
    await openAndEdit(queries);
    calls.length = 0;

    // A new document starts clean.
    const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'other.pdf', { type: 'application/pdf' });
    fireEvent.change(queries.getByLabelText('Open PDF'), { target: { files: [pdf] } });
    await waitFor(() => expect(calls).toEqual(['warn false', 'hold false']));
  });

  // T-273: Back closes the open document instead of leaving Vitela.
  describe('back button', () => {
    let history: DocumentHistory;
    beforeEach(() => {
      window.history.replaceState(null, '', '/');
      history = documentHistory(window);
    });
    afterEach(() => {
      history.dispose();
      window.history.replaceState(null, '', '/');
    });

    const homeShows = (container: HTMLElement) => container.querySelector('.hero') !== null;

    it('closes a clean document on Back and shows the home page again', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" history={history} />);
      const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'clean.pdf', { type: 'application/pdf' });
      fireEvent.change(await waitFor(() => queries.getByLabelText('Open PDF')), { target: { files: [pdf] } });
      await queries.findByText('clean.pdf — 1 page');
      expect(window.location.hash).toBe('#document');
      expect(homeShows(queries.container)).toBe(false);

      await act(async () => window.history.back());

      await waitFor(() => expect(homeShows(queries.container)).toBe(true));
      expect(window.location.hash).toBe('');
      expect(queries.queryByRole('dialog')).toBeNull();
    });

    it('asks before Back discards unsaved edits: Keep editing keeps them, Discard goes home', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" history={history} />);
      await openAndEdit(queries);

      await act(async () => window.history.back());
      const dialog = await queries.findByRole('dialog', { name: 'Discard changes?' });
      fireEvent.click(queries.getByRole('button', { name: 'Keep editing' }));
      await waitFor(() => expect(queries.queryByRole('dialog', { name: 'Discard changes?' })).toBeNull());
      expect(queries.getByText('Unsaved changes.')).toBeTruthy();
      expect(window.location.hash).toBe('#document');
      expect(dialog.isConnected).toBe(false);

      await act(async () => window.history.back());
      await queries.findByRole('dialog', { name: 'Discard changes?' });
      fireEvent.click(queries.getByRole('button', { name: 'Discard' }));

      await waitFor(() => expect(homeShows(queries.container)).toBe(true));
      await waitFor(() => expect(window.location.hash).toBe(''));
      expect(queries.queryByRole('dialog')).toBeNull();
    });

    it('keeps editing on Escape', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" history={history} />);
      await openAndEdit(queries);
      await act(async () => window.history.back());
      const dialog = await queries.findByRole('dialog', { name: 'Discard changes?' });

      fireEvent(dialog, new Event('cancel', { cancelable: true }));

      await waitFor(() => expect(queries.queryByRole('dialog', { name: 'Discard changes?' })).toBeNull());
      expect(queries.getByText('Unsaved changes.')).toBeTruthy();
    });

    it('asks in Spanish on a Spanish page', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" history={history} locale="es" />);
      const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'editado.pdf', { type: 'application/pdf' });
      fireEvent.change(await waitFor(() => queries.getByLabelText('Abrir PDF')), { target: { files: [pdf] } });
      await queries.findByText('editado.pdf — 1 página');
      // Unsaved edits, as the workspace reports them.
      act(() => history.dirtyChanged(true));

      await act(async () => window.history.back());

      expect(await queries.findByRole('dialog', { name: '¿Descartar los cambios?' })).toBeTruthy();
      expect(queries.getByRole('button', { name: 'Seguir editando' })).toBeTruthy();
      expect(queries.getByRole('button', { name: 'Descartar' })).toBeTruthy();
    });

    it("leaves the document through the header's Vitela link as Back does, asking first", async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" history={history} />);
      await openAndEdit(queries);

      const home = queries.getByRole('link', { name: 'Vitela' });
      const click = new MouseEvent('click', { bubbles: true, cancelable: true, button: 0 });
      act(() => void home.dispatchEvent(click));

      expect(click.defaultPrevented).toBe(true);
      await queries.findByRole('dialog', { name: 'Discard changes?' });
      fireEvent.click(queries.getByRole('button', { name: 'Discard' }));
      await waitFor(() => expect(homeShows(queries.container)).toBe(true));
      await waitFor(() => expect(window.location.hash).toBe(''));
    });

    it('lets the Vitela link navigate as a link while no document is open', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" history={history} />);
      await act(async () => {});
      const click = new MouseEvent('click', { bubbles: true, cancelable: true, button: 0 });
      // jsdom does not navigate; the app only must not take the click.
      queries.getByRole('link', { name: 'Vitela' }).addEventListener('click', (event) => event.preventDefault(), { once: true });
      const taken = vi.spyOn(history, 'leave');
      act(() => void queries.getByRole('link', { name: 'Vitela' }).dispatchEvent(click));
      expect(taken).toHaveReturnedWith(false);
    });
  });

  // T-266: a PDF the OS opened with the installed app.
  describe('launched files', () => {
    function fakeLaunches(launched: LaunchedFile | null) {
      let pending = launched;
      return {
        subscribe: () => () => {},
        pending: () => pending,
        take: vi.fn((file: LaunchedFile) => {
          if (pending !== file) return false;
          pending = null;
          return true;
        }),
      };
    }

    it('opens a launched PDF once the engine is ready, with its handle, and only once', async () => {
      const { engine, finish } = loadingEngine();
      const opened: Uint8Array[] = [];
      const recording = {
        ...engine,
        open: (bytes: Uint8Array) => {
          opened.push(bytes);
          return new Promise(() => {});
        },
      } as unknown as EngineClient;
      const file = new File([new Uint8Array([37, 80, 68, 70])], 'launched.pdf', { type: 'application/pdf' });
      const launches = fakeLaunches({ file });
      const { getByText } = render(<App engine={recording} pathname="/" launches={launches} />);
      // Not while the engine loads: the open action is not there yet.
      await act(async () => {});
      expect(launches.take).not.toHaveBeenCalled();

      await act(async () => finish());
      await waitFor(() => expect(opened).toHaveLength(1));
      expect(getByText('Opening launched.pdf…')).toBeTruthy();
      expect(launches.pending()).toBeNull();
    });

    // A launch whose files could not be read is not dropped silently.
    it('shows the usual open error for a launch it could not read', async () => {
      const unreadable = { name: 'gone.pdf', arrayBuffer: () => Promise.reject(new Error('the file is gone')) };
      const { findByText } = render(
        <App engine={editingEngine()} pathname="/" launches={fakeLaunches({ file: unreadable })} />,
      );
      expect(await findByText('Could not open gone.pdf: the file is gone')).toBeTruthy();
    });

    // The stamp is the file as the launch read it, so a change made while
    // the engine loaded is caught on Save, not written over.
    it('opens a launched file with the stamp it was read with, so Save notices a change made since', async () => {
      const file = new File([new Uint8Array([37, 80, 68, 70])], 'launched.pdf', { type: 'application/pdf', lastModified: 1000 });
      const handle = {
        kind: 'file',
        name: 'launched.pdf',
        getFile: async () => ({ lastModified: 2000, size: 4 }) as File,
        createWritable: async () => ({ write: async () => {}, close: async () => {} }),
        queryPermission: async () => 'granted' as PermissionState,
      };
      const launches = fakeLaunches({ file, handle, stamp: { lastModified: 1000, size: 4 } });
      const { findByText, getByRole, findByRole } = render(<App engine={editingEngine()} pathname="/" launches={launches} />);
      await findByText('launched.pdf — 1 page');
      fireEvent.click(getByRole('button', { name: 'Save' }));
      expect(await findByRole('dialog', { name: 'This file changed on disk since you opened it' })).toBeTruthy();
    });
  });

  describe('recent documents', () => {
    /** A fake FileSystemFileHandle over a 4-byte PDF. */
    function fileHandle(name: string): RecentHandle {
      const self: RecentHandle = {
        kind: 'file',
        name,
        getFile: async () => new File([new Uint8Array([37, 80, 68, 70])], name, { type: 'application/pdf', lastModified: 5 }),
        createWritable: async () => ({ write: async () => {}, close: async () => {} }),
        isSameEntry: async (other) => other === self,
        queryPermission: async () => 'granted',
      };
      return self;
    }

    it('remembers a file opened with a handle, with its size, modified time and page count', async () => {
      const recents = createRecents(memoryStorage());
      const handle = fileHandle('launched.pdf');
      const file = await handle.getFile();
      let launched: LaunchedFile | null = { file, handle, stamp: { lastModified: 5, size: 4 } };
      const launches = {
        subscribe: () => () => {},
        pending: () => launched,
        take: vi.fn(() => ((launched = null), true)),
      };
      const { findByText } = render(<App engine={editingEngine()} pathname="/" launches={launches} recents={recents} />);
      await findByText('launched.pdf — 1 page');
      await waitFor(() => expect(recents.entries()).toHaveLength(1));
      const [entry] = recents.entries()!;
      expect(entry).toMatchObject({ name: 'launched.pdf', size: 4, lastModified: 5, pageCount: 1 });
      expect(entry!.handle).toBe(handle);
    });

    it('remembers nothing for a file opened without a handle', async () => {
      const recents = createRecents(memoryStorage());
      const queries = render(<App engine={editingEngine()} pathname="/" recents={recents} />);
      const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'picked.pdf', { type: 'application/pdf' });
      fireEvent.change(await waitFor(() => queries.getByLabelText('Open PDF')), { target: { files: [pdf] } });
      await queries.findByText('picked.pdf — 1 page');
      await act(async () => {});
      expect(recents.entries()).toEqual([]);
    });

    it('lists the recent files on the home page and opens one as a picked file, handle and all', async () => {
      const recents = createRecents(memoryStorage());
      await recents.remember({ handle: fileHandle('again.pdf'), name: 'again.pdf', size: 4, lastModified: 5, pageCount: 1 });
      const { findByRole, findByText } = render(<App engine={editingEngine()} pathname="/" recents={recents} />);
      fireEvent.click(await findByRole('button', { name: 'Open again.pdf' }));
      expect(await findByText('again.pdf — 1 page')).toBeTruthy();
    });

    // T-273: a reopened file gets its history entry like a picked one.
    it('gives a reopened file a history entry, and Back brings the Recent list back', async () => {
      window.history.replaceState(null, '', '/');
      const history = documentHistory(window);
      try {
        const recents = createRecents(memoryStorage());
        await recents.remember({ handle: fileHandle('again.pdf'), name: 'again.pdf', size: 4, lastModified: 5, pageCount: 1 });
        const { findByRole, findByText } = render(<App engine={editingEngine()} pathname="/" recents={recents} history={history} />);
        fireEvent.click(await findByRole('button', { name: 'Open again.pdf' }));
        await findByText('again.pdf — 1 page');
        expect(window.location.hash).toBe('#document');

        await act(async () => window.history.back());

        expect(await findByRole('button', { name: 'Open again.pdf' })).toBeTruthy();
        expect(window.location.hash).toBe('');
      } finally {
        history.dispose();
        window.history.replaceState(null, '', '/');
      }
    });

    it('shows no list on a tool page', async () => {
      const recents = createRecents(memoryStorage());
      await recents.remember({ handle: fileHandle('a.pdf'), name: 'a.pdf', size: 4, lastModified: 5, pageCount: 1 });
      const { queryByRole, findByLabelText } = render(<App engine={editingEngine()} pathname="/organize" recents={recents} />);
      await findByLabelText('Open PDF');
      expect(queryByRole('heading', { name: 'Recent' })).toBeNull();
    });
  });
});
