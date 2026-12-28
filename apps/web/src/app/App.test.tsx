import { act, cleanup, fireEvent, render, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { CommentThread, DocumentInfo, EngineClient, RenderedPage } from '@vitela/core';
import { fakeEngine } from '../test/fakeEngine';
import { watchLaunches, type LaunchConsumer, type LaunchedFile, type LaunchFileHandle } from '../features/launch/launchQueue';
import { createRecents, memoryStorage, type RecentHandle } from '../features/recent/recents';
import { documentHistory, type DocumentHistory } from '../features/history/documentHistory';
import { createAutosave, recoveryOffers } from '../features/recovery/autosave';
import { memoryRecoveryStorage, type RecoveryMeta, type RecoveryStorage } from '../features/recovery/recoveryStore';
import { documentPath } from '../features/modes/modes';
import { App, type Recovery } from './App';
import { en as seoEn, es as seoEs } from '../i18n/messages/seo';
import { en as contentEn, es as contentEs } from '../i18n/messages/toolContent';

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

const SAVED = new Uint8Array([37, 80, 68, 70, 45]);

/** An engine that opens any PDF and takes a Document properties edit, so a test can make the document dirty. */
function editingEngine({ encrypted = false }: { encrypted?: boolean } = {}): EngineClient {
  return {
    ...fakeEngine({
      open: async () => ({ handle: 1, info }),
      holdsEncryptedContent: async () => encrypted,
      saveToBytes: async () => SAVED,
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
async function openAndEdit(queries: Queries) {
  const { getByLabelText, getByRole } = queries;
  const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'edited.pdf', { type: 'application/pdf' });
  fireEvent.change(await waitFor(() => getByLabelText('Open PDF')), { target: { files: [pdf] } });
  await waitFor(() => getByRole('complementary', { name: 'Annotate tools' }));
  await editTitle(queries);
}

async function editTitle({ getByLabelText, getByRole, findByRole, findByText }: Queries) {
  fireEvent.click(within(getByRole('navigation', { name: 'Modes' })).getByRole('link', { name: 'Protect' }));
  fireEvent.click(await waitFor(() => within(getByRole('complementary', { name: 'Protect tools' })).getByRole('button', { name: 'Document properties' })));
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
    const hero = container.querySelector('.home');
    expect(hero).not.toBeNull();

    await act(async () => finish());

    expect(getByLabelText('Open PDF')).toBeTruthy();
    expect(container.querySelector('.home')).toBe(hero);
  });

  // Images to PDF has no document to open: its page takes images instead, and
  // the PDF it makes opens in a tab with nothing saved yet.
  it('makes a PDF of images on /images-to-pdf and opens it as an unsaved document', async () => {
    const made = new Uint8Array([37, 80, 68, 70, 45, 49]);
    const opened: Uint8Array[] = [];
    const engine = {
      ...fakeEngine({
        imagesToPdf: async () => ({ kind: 'created', bytes: made }),
        open: async (bytes) => (opened.push(bytes), { handle: 1, info }),
        renderPage: async () => page,
      }),
      ready: Promise.resolve(),
    } as unknown as EngineClient;
    const queries = render(<App engine={engine} pathname="/images-to-pdf" />);
    await act(async () => {});
    expect(queries.queryByLabelText('Open PDF')).toBeNull();
    const photo = new File([new Uint8Array([0xff, 0xd8])], 'photo.jpg', { type: 'image/jpeg' });
    fireEvent.change(queries.getByLabelText('Choose images'), { target: { files: [photo] } });
    fireEvent.click(queries.getByRole('button', { name: 'Create PDF' }));

    await waitFor(() => expect(opened).toEqual([made]));
    expect(await queries.findByText('Unsaved changes.')).toBeTruthy();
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
  it('opens a PDF dropped anywhere on the page, the mode bar included', async () => {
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
    const header = container.querySelector('.mode-bar')!;
    for (const type of ['dragenter', 'dragover', 'drop']) {
      const event = new Event(type, { bubbles: true, cancelable: true });
      Object.defineProperty(event, 'dataTransfer', { value: { types: ['Files'], files: [pdf], dropEffect: 'none' } });
      await act(async () => {
        header.dispatchEvent(event);
      });
    }
    await waitFor(() => expect(opened).toHaveLength(1));
  });

  describe("a tool's landing", () => {
    it('explains the tool and answers its questions in the page language', () => {
      const { getByRole, getByText } = render(<App engine={loadingEngine().engine} pathname="/es/compress" locale="es" />);
      expect(getByRole('heading', { level: 2, name: contentEs['toolContent.howTitle'] })).toBeTruthy();
      expect(getByText(contentEs['toolContent.compressIntro'])).toBeTruthy();
      expect(getByRole('heading', { level: 2, name: contentEs['toolContent.faqTitle'] })).toBeTruthy();
      expect(getByRole('heading', { level: 3, name: contentEs['toolContent.compressQ1'] })).toBeTruthy();
      expect(getByText(contentEs['toolContent.compressA1'])).toBeTruthy();
    });

    it('puts the explanation after the open action, and drops it once a document is open', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/merge" />);
      const { getByLabelText, findByText, queryByText, getByText } = queries;
      const intro = getByText(contentEn['toolContent.mergeIntro']);
      const open = await waitFor(() => getByLabelText('Open PDF'));
      expect(open.compareDocumentPosition(intro) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();

      const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'merged.pdf', { type: 'application/pdf' });
      fireEvent.change(open, { target: { files: [pdf] } });
      await findByText('merged.pdf — 1 page');
      expect(queryByText(contentEn['toolContent.mergeIntro'])).toBeNull();
      expect(queryByText(contentEn['toolContent.mergeQ1'])).toBeNull();
    });
  });

  describe('fixed-language pages', () => {
    const hrefs = (root: HTMLElement) => Array.from(root.querySelectorAll('a[href^="/"]'), (link) => link.getAttribute('href'));

    it('keeps the language prefix on every in-app link, and on the pages they go to', async () => {
      const { getByRole, findByRole, container } = render(<App engine={loadingEngine().engine} pathname="/es/edit" locale="es" />);
      const modes = getByRole('navigation', { name: 'Modos' });
      expect(within(modes).getByRole('link', { name: 'Inicio' }).getAttribute('href')).toBe('/es/');
      expect(within(modes).getByRole('link', { name: 'Firmar' }).getAttribute('href')).toBe('/es/sign');
      const seeAll = getByRole('link', { name: 'Ver todas las herramientas' });
      expect(seeAll.getAttribute('href')).toBe('/es/');

      fireEvent.click(seeAll);
      const merge = await findByRole('link', { name: /Unir PDF/ });
      expect(merge.getAttribute('href')).toBe('/es/merge');
      for (const href of hrefs(container)) expect(href, href ?? '').toMatch(/^\/es\//);

      fireEvent.click(merge);
      await findByRole('heading', { name: 'Unir PDF' });
      expect(getByRole('link', { name: 'Ver todas las herramientas' }).getAttribute('href')).toBe('/es/');
    });

    it('leaves the links of an unprefixed page unprefixed', () => {
      const { container } = render(<App engine={loadingEngine().engine} pathname="/" />);
      const links = hrefs(container);
      expect(links).toContain('/edit');
      for (const href of links) expect(href, href ?? '').not.toMatch(/^\/(es|en)\//);
    });
  });

  describe('tab title', () => {
    it("titles the tab as the route's static page does, in the page's language, and follows in-app moves", async () => {
      const { getByRole, findByRole } = render(<App engine={loadingEngine().engine} pathname="/edit" locale="es" />);
      expect(document.title).toBe(seoEs['seo.editTitle']);

      fireEvent.click(getByRole('link', { name: 'Ver todas las herramientas' }));
      fireEvent.click(await findByRole('link', { name: /Unir PDF/ }));
      await findByRole('heading', { name: 'Unir PDF' });
      expect(document.title).toBe(seoEs['seo.mergeTitle']);

      fireEvent.click(getByRole('link', { name: 'Ver todas las herramientas' }));
      await findByRole('link', { name: /Unir PDF/ });
      expect(document.title).toBe(seoEs['seo.homeTitle']);
    });

    it('titles the English home with its SEO title, and an unknown path plainly', () => {
      const home = render(<App engine={loadingEngine().engine} pathname="/" />);
      expect(document.title).toBe(seoEn['seo.homeTitle']);
      home.unmount();
      render(<App engine={loadingEngine().engine} pathname="/no-such-page" />);
      expect(document.title).toBe('Vitela');
    });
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
    const other = new File([new Uint8Array([37, 80, 68, 70])], 'other.pdf', { type: 'application/pdf' });
    fireEvent.change(queries.getByLabelText('Open PDF'), { target: { files: [other] } });
    await queries.findByText('other.pdf — 1 page');
    calls.length = 0;

    // The edits discarded with their tab: nothing unsaved is left.
    fireEvent.click(queries.getByRole('button', { name: 'Close edited.pdf' }));
    fireEvent.click(await queries.findByRole('button', { name: 'Discard' }));
    await waitFor(() => expect(calls).toEqual(['warn false', 'hold false']));
  });

  // T-274: several PDFs open at once, one tab each.
  describe('document tabs', () => {
    const pdf = (name: string, lastModified = 1) =>
      new File([new Uint8Array([37, 80, 68, 70])], name, { type: 'application/pdf', lastModified });
    const pick = async ({ getByLabelText }: Queries, file: File) =>
      fireEvent.change(await waitFor(() => getByLabelText('Open PDF')), { target: { files: [file] } });
    const tabNames = ({ queryAllByRole }: Queries) => queryAllByRole('tab').map((tab) => tab.textContent);
    const shown = (container: HTMLElement) => container.querySelector('.workspace:not(.workspace--inactive)')!;

    it('opens a second PDF in a tab of its own, and switches between them keeping each one', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" />);
      // The home page has no strip.
      await act(async () => {});
      expect(queries.queryByRole('tablist')).toBeNull();
      await pick(queries, pdf('a.pdf'));
      await queries.findByText('a.pdf — 1 page');
      // One document: nothing to switch to, no strip.
      expect(queries.queryByRole('tablist')).toBeNull();
      await pick(queries, pdf('b.pdf'));
      await queries.findByText('b.pdf — 1 page');
      expect(tabNames(queries)).toEqual(['a.pdf', 'b.pdf']);
      expect(queries.getByRole('tab', { name: 'b.pdf' }).getAttribute('aria-selected')).toBe('true');
      // Both documents stay open; only the active one shows.
      expect(queries.container.querySelectorAll('.workspace')).toHaveLength(2);
      expect(shown(queries.container).textContent).toContain('b.pdf — 1 page');

      fireEvent.click(queries.getByRole('tab', { name: 'a.pdf' }));
      expect(shown(queries.container).textContent).toContain('a.pdf — 1 page');
      expect(queries.getByRole('tab', { name: 'a.pdf' }).getAttribute('aria-selected')).toBe('true');
    });

    it('focuses the tab of a file that is open already instead of opening it twice', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" />);
      await pick(queries, pdf('a.pdf'));
      await queries.findByText('a.pdf — 1 page');
      await pick(queries, pdf('b.pdf'));
      await queries.findByText('b.pdf — 1 page');
      await pick(queries, pdf('a.pdf'));
      await waitFor(() => expect(queries.getByRole('tab', { name: 'a.pdf' }).getAttribute('aria-selected')).toBe('true'));
      expect(tabNames(queries)).toEqual(['a.pdf', 'b.pdf']);
      // Another file of the same name is another tab.
      await pick(queries, pdf('a.pdf', 2));
      await waitFor(() => expect(tabNames(queries)).toEqual(['a.pdf', 'b.pdf', 'a.pdf']));
    });

    it('steps through the tabs with Alt+Page Down and Alt+Page Up, wrapping round', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" />);
      await pick(queries, pdf('a.pdf'));
      await queries.findByText('a.pdf — 1 page');
      await pick(queries, pdf('b.pdf'));
      await queries.findByText('b.pdf — 1 page');
      const selected = () => queries.getByRole('tab', { selected: true }).textContent;
      fireEvent.keyDown(window, { key: 'PageDown', altKey: true });
      expect(selected()).toBe('a.pdf');
      fireEvent.keyDown(window, { key: 'PageUp', altKey: true });
      expect(selected()).toBe('b.pdf');
      fireEvent.keyDown(window, { key: 'PageDown', ctrlKey: true });
      expect(selected()).toBe('a.pdf');
    });

    it('closes a clean tab at once, by its close button or a middle click, handing over to its neighbour', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" />);
      for (const name of ['a.pdf', 'b.pdf', 'c.pdf']) {
        await pick(queries, pdf(name));
        await queries.findByText(`${name} — 1 page`);
      }
      fireEvent.click(queries.getByRole('tab', { name: 'b.pdf' }));
      fireEvent.click(queries.getByRole('button', { name: 'Close b.pdf' }));
      expect(tabNames(queries)).toEqual(['a.pdf', 'c.pdf']);
      // The right-hand neighbour takes over.
      expect(shown(queries.container).textContent).toContain('c.pdf — 1 page');
      fireEvent(queries.getByRole('tab', { name: 'c.pdf' }), new MouseEvent('auxclick', { bubbles: true, button: 1 }));
      // One document left: the strip goes, the document stays.
      await waitFor(() => expect(queries.queryByRole('tablist')).toBeNull());
      expect(shown(queries.container).textContent).toContain('a.pdf — 1 page');
      expect(queries.container.querySelectorAll('.workspace')).toHaveLength(1);
    });

    it('asks before closing a tab with unsaved edits, even from the background, and the page warns while any tab has some', async () => {
      const warnOnUnload = vi.fn();
      const queries = render(<App engine={editingEngine()} pathname="/" warnOnUnload={warnOnUnload} />);
      await openAndEdit(queries);
      await pick(queries, pdf('clean.pdf'));
      await queries.findByText('clean.pdf — 1 page');
      // The dirty tab is in the background: the page still warns.
      expect(warnOnUnload).toHaveBeenLastCalledWith(true);
      expect(queries.getByRole('tab', { name: 'edited.pdf, unsaved changes' })).toBeTruthy();

      fireEvent.click(queries.getByRole('button', { name: 'Close edited.pdf' }));
      const dialog = await queries.findByRole('dialog', { name: 'Discard changes?' });
      expect(dialog.textContent).toContain('Closing it will discard them.');
      // Asked on the tab itself.
      expect(queries.getByRole('tab', { name: 'edited.pdf, unsaved changes' }).getAttribute('aria-selected')).toBe('true');
      fireEvent.click(queries.getByRole('button', { name: 'Keep editing' }));
      expect(tabNames(queries)).toEqual(['•edited.pdf', 'clean.pdf']);

      fireEvent.click(queries.getByRole('button', { name: 'Close edited.pdf' }));
      fireEvent.click(await queries.findByRole('button', { name: 'Discard' }));
      expect(queries.queryByRole('tablist')).toBeNull();
      expect(shown(queries.container).textContent).toContain('clean.pdf — 1 page');
      expect(warnOnUnload).toHaveBeenLastCalledWith(false);
    });

    it('opens every launched PDF in a tab of its own', async () => {
      const files = [pdf('one.pdf'), pdf('two.pdf')].map((file) => ({ file }));
      let waiting: LaunchedFile[] = [...files];
      const listeners = new Set<() => void>();
      const launches = {
        subscribe: (listener: () => void) => (listeners.add(listener), () => void listeners.delete(listener)),
        pending: () => waiting[0] ?? null,
        take: (file: LaunchedFile) => {
          if (waiting[0] !== file) return false;
          waiting = waiting.slice(1);
          for (const listener of listeners) listener();
          return true;
        },
      };
      const queries = render(<App engine={editingEngine()} pathname="/" launches={launches} />);
      await waitFor(() => expect(tabNames(queries)).toEqual(['one.pdf', 'two.pdf']));
    });

    // T-276: with `focus-existing`, the window already open gets every later launch.
    describe('launches into the open window', () => {
      /** The browser's launch queue, as the app watches it, and a way to launch files into it. */
      function launchQueue() {
        let consumer!: LaunchConsumer;
        const launches = watchLaunches({ setConsumer: (next) => void (consumer = next) });
        return { launches, launch: (...files: LaunchFileHandle[]) => act(async () => consumer({ files })) };
      }
      /** A FileSystemFileHandle over a 4-byte PDF, the same file only as itself. */
      function launchHandle(name: string): LaunchFileHandle {
        const self = {
          kind: 'file',
          name,
          getFile: async () => pdf(name),
          createWritable: async () => ({ write: async () => {}, close: async () => {} }),
          isSameEntry: async (other: unknown) => other === self,
        };
        return self;
      }

      it('opens a later launch in a new tab, beside the document already open', async () => {
        const { launches, launch } = launchQueue();
        const queries = render(<App engine={editingEngine()} pathname="/" launches={launches} />);
        await launch(launchHandle('first.pdf'));
        await queries.findByText('first.pdf — 1 page');
        await launch(launchHandle('second.pdf'));
        await waitFor(() => expect(tabNames(queries)).toEqual(['first.pdf', 'second.pdf']));
        await waitFor(() => expect(shown(queries.container).textContent).toContain('second.pdf — 1 page'));
      });

      it('focuses the tab of a file launched again instead of opening it twice', async () => {
        const { launches, launch } = launchQueue();
        const queries = render(<App engine={editingEngine()} pathname="/" launches={launches} />);
        const first = launchHandle('first.pdf');
        await launch(first);
        await queries.findByText('first.pdf — 1 page');
        await launch(launchHandle('second.pdf'));
        await waitFor(() => expect(tabNames(queries)).toEqual(['first.pdf', 'second.pdf']));

        await launch(first);
        await waitFor(() => expect(queries.getByRole('tab', { name: 'first.pdf' }).getAttribute('aria-selected')).toBe('true'));
        expect(tabNames(queries)).toEqual(['first.pdf', 'second.pdf']);
      });

      it('saved over the file of another tab, a tab takes that file, and the other one is unsaved', async () => {
        const { launches, launch } = launchQueue();
        const recents = createRecents(memoryStorage());
        const queries = render(<App engine={editingEngine()} pathname="/" launches={launches} recents={recents} />);
        const first = launchHandle('first.pdf');
        await launch(first);
        await queries.findByText('first.pdf — 1 page');
        await launch(launchHandle('second.pdf'));
        await waitFor(() => expect(shown(queries.container).textContent).toContain('second.pdf — 1 page'));

        vi.stubGlobal('showSaveFilePicker', async () => first);
        fireEvent.keyDown(window, { key: 'S', ctrlKey: true, shiftKey: true });
        await waitFor(() => expect(tabNames(queries)).toEqual(['•first.pdf', 'first.pdf']));
        await waitFor(() => expect(recents.entries()![0]).toMatchObject({ name: 'first.pdf', handle: first }));

        // The file is the second tab's now: opening it again goes there.
        fireEvent.click(queries.getByRole('tab', { name: 'first.pdf, unsaved changes' }));
        await launch(first);
        await waitFor(() => expect(queries.getByRole('tab', { name: 'first.pdf' }).getAttribute('aria-selected')).toBe('true'));
        expect(tabNames(queries)).toHaveLength(2);

        // A Save as of the first tab that fails gives it nothing: the file is still the second's.
        fireEvent.click(queries.getByRole('tab', { name: 'first.pdf, unsaved changes' }));
        const full = { ...launchHandle('full.pdf'), createWritable: async () => Promise.reject(new Error('disk full')) };
        vi.stubGlobal('showSaveFilePicker', async () => full);
        fireEvent.keyDown(window, { key: 'S', ctrlKey: true, shiftKey: true });
        const problem = await queries.findByRole('dialog', { name: 'Could not write full.pdf' });
        fireEvent.click(within(problem).getByRole('button', { name: 'Close' }));
        await launch(first);
        await waitFor(() => expect(queries.getByRole('tab', { name: 'first.pdf' }).getAttribute('aria-selected')).toBe('true'));

        // The first tab writes it back: the file is its own again, and now the second is unsaved.
        fireEvent.click(queries.getByRole('tab', { name: 'first.pdf, unsaved changes' }));
        const bar = within(shown(queries.container) as HTMLElement);
        fireEvent.click(bar.getByRole('button', { name: 'Save' }));
        await waitFor(() => expect(tabNames(queries)).toEqual(['first.pdf', '•first.pdf']));
        fireEvent.click(queries.getByRole('tab', { name: 'first.pdf, unsaved changes' }));
        await launch(first);
        await waitFor(() => expect(queries.getByRole('tab', { name: 'first.pdf' }).getAttribute('aria-selected')).toBe('true'));

        // Closing the other asks first; once this one is closed, the file still finds a tab.
        fireEvent.click(queries.getAllByRole('button', { name: 'Close first.pdf' })[1]!);
        fireEvent.click(await queries.findByRole('button', { name: 'Keep editing' }));
        fireEvent.click(queries.getAllByRole('button', { name: 'Close first.pdf' })[0]!);
        await waitFor(() => expect(queries.queryAllByRole('tab')).toHaveLength(0));
        await launch(first);
        await act(async () => {});
        expect(queries.queryAllByRole('tab')).toHaveLength(0);
      });

      it('holds a launch that comes while a dialog is open, and opens it once the dialog closes', async () => {
        const { launches, launch } = launchQueue();
        const queries = render(<App engine={editingEngine()} pathname="/" launches={launches} />);
        await openAndEdit(queries);
        await pick(queries, pdf('other.pdf'));
        await queries.findByText('other.pdf — 1 page');
        fireEvent.click(queries.getByRole('button', { name: 'Close edited.pdf' }));
        await queries.findByRole('dialog', { name: 'Discard changes?' });

        await launch(launchHandle('launched.pdf'));
        await act(async () => {});
        // Not behind the dialog: the dialog is the tab on screen's.
        expect(tabNames(queries)).toEqual(['•edited.pdf', 'other.pdf']);
        expect(launches.pending()?.file.name).toBe('launched.pdf');

        fireEvent.click(queries.getByRole('button', { name: 'Keep editing' }));
        await waitFor(() => expect(tabNames(queries)).toEqual(['•edited.pdf', 'other.pdf', 'launched.pdf']));
        expect(launches.pending()).toBeNull();
      });
    });

    it('closes the tab Back is on, and goes home once none is left', async () => {
      window.history.replaceState(null, '', '/');
      const history = documentHistory(window, undefined, { documentPath });
      try {
        const queries = render(<App engine={editingEngine()} pathname="/" history={history} />);
        await pick(queries, pdf('a.pdf'));
        await queries.findByText('a.pdf — 1 page');
        await pick(queries, pdf('b.pdf'));
        await queries.findByText('b.pdf — 1 page');
        expect(window.location.hash).toBe('#document');

        await act(async () => window.history.back());
        await waitFor(() => expect(queries.queryByRole('tablist')).toBeNull());
        expect(shown(queries.container).textContent).toContain('a.pdf — 1 page');
        expect(window.location.hash).toBe('#document');

        await act(async () => window.history.back());
        await waitFor(() => expect(queries.container.querySelector('.home')).not.toBeNull());
        await waitFor(() => expect(window.location.hash).toBe(''));
      } finally {
        history.dispose();
        window.history.replaceState(null, '', '/');
      }
    });

    it('labels the strip in Spanish on a Spanish page', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" locale="es" />);
      for (const name of ['a.pdf', 'b.pdf']) {
        fireEvent.change(await waitFor(() => queries.getByLabelText('Abrir PDF')), { target: { files: [pdf(name)] } });
        await queries.findByText(`${name} — 1 página`);
      }
      expect(queries.getByRole('tablist', { name: 'Documentos abiertos' })).toBeTruthy();
      expect(queries.getByRole('button', { name: 'Cerrar a.pdf' })).toBeTruthy();
      expect(queries.getByRole('button', { name: 'Abrir otro PDF' })).toBeTruthy();
    });
  });

  // T-273: Back closes the open document instead of leaving Vitela.
  describe('back button', () => {
    let history: DocumentHistory;
    beforeEach(() => {
      window.history.replaceState(null, '', '/');
      history = documentHistory(window, undefined, { documentPath });
    });
    afterEach(() => {
      history.dispose();
      window.history.replaceState(null, '', '/');
    });

    const homeShows = (container: HTMLElement) => container.querySelector('.home') !== null;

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
      // Back off Protect (the edit's mode) to the mode the document opened in, then off the document.
      await act(async () => window.history.back());
      await waitFor(() => expect(window.location.pathname).toBe('/annotate'));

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
      // Back off Protect (the edit's mode) to the mode the document opened in, then off the document.
      await act(async () => window.history.back());
      await waitFor(() => expect(window.location.pathname).toBe('/annotate'));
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

    it('goes to a mode from the mode bar as a new entry, and Back steps back to the mode before', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" history={history} />);
      const pdf = new File([new Uint8Array([37, 80, 68, 70])], 'modes.pdf', { type: 'application/pdf' });
      fireEvent.change(await waitFor(() => queries.getByLabelText('Open PDF')), { target: { files: [pdf] } });
      await queries.findByText('modes.pdf — 1 page');
      // A document opened on Home lands on Annotate.
      await waitFor(() => expect(window.location.pathname).toBe('/annotate'));
      const modes = within(queries.getByRole('navigation', { name: 'Modes' }));
      expect(modes.getByRole('link', { name: 'Annotate' }).getAttribute('aria-current')).toBe('page');

      fireEvent.click(modes.getByRole('link', { name: 'Sign' }));
      await waitFor(() => expect(window.location.pathname).toBe('/sign'));
      expect(queries.getByRole('complementary', { name: 'Sign tools' })).toBeTruthy();
      expect(modes.getByRole('link', { name: 'Sign' }).getAttribute('aria-current')).toBe('page');

      await act(async () => window.history.back());
      await waitFor(() => expect(window.location.pathname).toBe('/annotate'));
      expect(queries.getByRole('complementary', { name: 'Annotate tools' })).toBeTruthy();
      expect(queries.getByText('modes.pdf — 1 page')).toBeTruthy();
    });

    it('shows Home over the open documents from the brand, keeping them open, and opens into them from there', async () => {
      const queries = render(<App engine={editingEngine()} pathname="/" history={history} />);
      await openAndEdit(queries);

      fireEvent.click(queries.getByRole('link', { name: 'Vitela, home' }));
      await waitFor(() => expect(window.location.pathname).toBe('/'));
      expect(queries.queryByRole('dialog', { name: 'Discard changes?' })).toBeNull();
      expect(queries.container.querySelector('.home-over .home')).not.toBeNull();
      expect(queries.getByText('Open documents stay open while you are on Home.')).toBeTruthy();
      // The document is behind, inactive, its edits kept.
      expect(queries.container.querySelector('.workspace--inactive')).not.toBeNull();

      await act(async () => window.history.back());
      await waitFor(() => expect(queries.container.querySelector('.home-over')).toBeNull());
      expect(queries.getByText('Unsaved changes.')).toBeTruthy();
    });

    it('goes to a mode with Alt+Shift and its number', async () => {
      render(<App engine={editingEngine()} pathname="/" history={history} />);
      await act(async () => {});
      act(() => void window.dispatchEvent(new KeyboardEvent('keydown', { code: 'Digit5', altKey: true, shiftKey: true, cancelable: true })));
      await waitFor(() => expect(window.location.pathname).toBe('/sign'));
      act(() => void window.dispatchEvent(new KeyboardEvent('keydown', { code: 'Digit1', altKey: true, shiftKey: true, cancelable: true })));
      await waitFor(() => expect(window.location.pathname).toBe('/'));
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

    /** Presses a recent file once it can be: it is off until the engine is ready, and a press before that is lost. */
    async function openRecent(findByRole: ReturnType<typeof render>['findByRole'], name: string) {
      const button = await findByRole('button', { name });
      await waitFor(() => expect((button as HTMLButtonElement).disabled).toBe(false));
      fireEvent.click(button);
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
      await openRecent(findByRole, 'Open again.pdf');
      expect(await findByText('again.pdf — 1 page')).toBeTruthy();
    });

    // T-273: a reopened file gets its history entry like a picked one.
    it('gives a reopened file a history entry, and Back brings the Recent list back', async () => {
      window.history.replaceState(null, '', '/');
      const history = documentHistory(window, undefined, { documentPath });
      try {
        const recents = createRecents(memoryStorage());
        await recents.remember({ handle: fileHandle('again.pdf'), name: 'again.pdf', size: 4, lastModified: 5, pageCount: 1 });
        const { findByRole, findByText } = render(<App engine={editingEngine()} pathname="/" recents={recents} history={history} />);
        await openRecent(findByRole, 'Open again.pdf');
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

  describe('crash recovery', () => {
    /** Autosave with no delay, and this window ('me') the only one alive. */
    function recoveryOf(storage: RecoveryStorage = memoryRecoveryStorage()): { storage: RecoveryStorage; recovery: Recovery } {
      return {
        storage,
        recovery: {
          autosave: createAutosave({ storage, session: 'me', delay: 0, maxWait: 0 }),
          offers: recoveryOffers(storage, { session: 'me', liveSessions: async () => new Set(['me']) }),
        },
      };
    }
    const left: RecoveryMeta = { id: 'old', owner: 'crashed', name: 'lost.pdf', pageCount: 1, savedAt: Date.now(), size: 5, breaksSignatures: false };

    it("keeps a copy of a tab's unsaved work, and deletes it when the tab is closed with Discard", async () => {
      const { storage, recovery } = recoveryOf();
      const queries = render(<App engine={editingEngine()} pathname="/" recovery={recovery} />);
      await openAndEdit(queries);
      await waitFor(async () => expect((await storage.list()).map((entry) => [entry.name, entry.owner])).toEqual([['edited.pdf', 'me']]));
      const [copy] = await storage.list();
      expect(await storage.bytes(copy!.id)).toEqual(SAVED);

      const clean = new File([new Uint8Array([37, 80, 68, 70])], 'clean.pdf', { type: 'application/pdf' });
      fireEvent.change(queries.getByLabelText('Open PDF'), { target: { files: [clean] } });
      await queries.findByText('clean.pdf — 1 page');
      fireEvent.click(queries.getByRole('button', { name: 'Close edited.pdf' }));
      fireEvent.click(await queries.findByRole('button', { name: 'Discard' }));
      await waitFor(async () => expect(await storage.list()).toEqual([]));
    });

    it('deletes the copy with the save, though a refused text of a comment keeps the tab unsaved', async () => {
      const { storage, recovery } = recoveryOf();
      const engine = editingEngine();
      const { applyEdit } = engine;
      const thread: CommentThread = {
        pageIndex: 0,
        rect: { left: 0, top: 0, width: 10, height: 10 },
        subtype: 'Text',
        contents: 'Check it',
        author: null,
        date: null,
        color: null,
        resolved: false,
        status: null,
        annotationId: 1,
        frozen: null,
        textEditable: true,
        replies: [],
        listed: [],
      };
      engine.commentThreads = async () => [thread];
      engine.applyEdit = async (handle, edit) => {
        if (edit.kind === 'addCommentReply') throw new Error('refused');
        return applyEdit(handle, edit);
      };
      const wrote = vi.fn(async () => {});
      const warnOnUnload = vi.fn();
      const file = new File([new Uint8Array([37, 80, 68, 70])], 'edited.pdf', { type: 'application/pdf' });
      const handle = {
        kind: 'file',
        name: 'edited.pdf',
        getFile: async () => file,
        createWritable: async () => ({ write: async () => {}, close: wrote }),
        isSameEntry: async () => true,
        queryPermission: async () => 'granted',
      } as unknown as LaunchedFile['handle'];
      let launched: LaunchedFile | null = { file, handle, stamp: { lastModified: file.lastModified, size: file.size } };
      const launches = { subscribe: () => () => {}, pending: () => launched, take: () => ((launched = null), true) };
      const queries = render(<App engine={engine} pathname="/" launches={launches} recovery={recovery} warnOnUnload={warnOnUnload} />);
      await queries.findByText('edited.pdf — 1 page');
      await editTitle(queries);
      await waitFor(async () => expect(await storage.list()).toHaveLength(1));

      fireEvent.click(within(queries.getByRole('navigation', { name: 'Modes' })).getByRole('link', { name: 'Annotate' }));
      fireEvent.click(await queries.findByRole('button', { name: 'Comments' }));
      fireEvent.click(await queries.findByRole('button', { name: 'Reply to Check it' }));
      fireEvent.change(queries.getByRole('textbox', { name: 'Reply to Check it' }), { target: { value: 'half' } });
      fireEvent.click(queries.getByRole('button', { name: 'Save' }));
      await waitFor(() => expect(wrote).toHaveBeenCalled());
      await waitFor(async () => expect(await storage.list()).toEqual([]));
      // Closing it still warns, and the text is still there.
      expect(warnOnUnload).toHaveBeenLastCalledWith(true);
      expect((queries.getByRole('textbox', { name: 'Reply to Check it' }) as HTMLTextAreaElement).value).toBe('half');
    });

    it('never keeps a copy of a document that holds encrypted content', async () => {
      const { storage, recovery } = recoveryOf();
      const queries = render(<App engine={editingEngine({ encrypted: true })} pathname="/" recovery={recovery} />);
      await openAndEdit(queries);
      await act(async () => await new Promise((resolve) => setTimeout(resolve, 20)));
      expect(await storage.list()).toEqual([]);
    });

    it('offers what a closed window left on the home page, and recovers it into a tab with unsaved changes', async () => {
      const { storage, recovery } = recoveryOf();
      await storage.put(left, SAVED);
      const queries = render(<App engine={editingEngine()} pathname="/" recovery={recovery} />);
      expect(await queries.findByRole('heading', { name: 'Recover unsaved work' })).toBeTruthy();
      // Nothing opens without the click.
      expect(queries.queryByText('Unsaved changes.')).toBeNull();

      fireEvent.click(await waitFor(() => queries.getByRole('button', { name: 'Recover lost.pdf' })));
      expect(await queries.findByText('Unsaved changes.')).toBeTruthy();
      expect(queries.getByText('lost.pdf — 1 page')).toBeTruthy();
      // The copy is this window's now: no other window offers it.
      expect((await storage.list()).map((entry) => [entry.id, entry.owner])).toEqual([['old', 'me']]);
    });
  });
});
