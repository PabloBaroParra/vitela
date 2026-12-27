// The floating toolbar over a finished text selection, in the viewer: when it
// shows, what it does through the viewer's own copy and markup, and how it
// goes away.

import { act, cleanup, fireEvent, render, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EDIT_NOT_PERMITTED, EngineError } from '@vitela/core';
import type { DocumentHandle, Edit, EditedDocument, Engine, PageSize, RenderedPage, TextSelection } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext } from '../save/MarkDirtyContext';
import { DocumentViewer, type CertificatePlacement, type ViewerMode } from './DocumentViewer';

const SCALE = 96 / 72;
const bitmap: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };
const pages: PageSize[] = Array(3).fill({ widthPt: 612, heightPt: 792, rotationDegrees: 0 });
const doc: OpenDocument = {
  name: 'a.pdf',
  info: {
    pageCount: pages.length,
    pages,
    pageIds: pages.map((_, index) => index),
    textExtractionAllowed: true,
    documentAssemblyAllowed: true,
    blocks: [],
    importRefusal: null,
    annotationEditingAllowed: true,
    formFillAllowed: true,
    printAllowed: true,
  },
  handle: 1,
  generation: 1,
};
const edited: EditedDocument = { info: doc.info, canUndo: true, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [] };
const word: TextSelection = { text: 'word', rects: new Float32Array([72, 100, 40, 18]) };

let restore: (() => void)[] = [];
beforeEach(() => {
  // jsdom lays nothing out: every element gets the viewer's viewport.
  const spies = [
    vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(1000),
    vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600),
    vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ putImageData: () => {} } as unknown as CanvasRenderingContext2D),
  ];
  restore = spies.map((spy) => () => spy.mockRestore());
  vi.stubGlobal('ImageData', class {});
});
afterEach(() => {
  cleanup();
  restore.forEach((undo) => undo());
  vi.unstubAllGlobals();
});

interface Options {
  readonly engine?: Partial<Engine>;
  readonly document?: OpenDocument;
}

interface Shown {
  readonly mode?: ViewerMode;
  readonly contentEditing?: boolean;
  readonly certificatePlacement?: CertificatePlacement | null;
}

function show({ engine: overrides, document = doc }: Options = {}, first: Shown = {}) {
  const engine = fakeEngine({ renderPage: async () => bitmap, selectWord: async () => word, selectText: async () => word, ...overrides });
  const element = (props: Shown) => (
    <MarkDirtyContext.Provider value={() => {}}>
      <DocumentViewer engine={engine} document={document} onEdited={() => true} onStampImage={() => {}} {...props} />
    </MarkDirtyContext.Provider>
  );
  const view = render(element(first));
  const layer = () => view.container.querySelector('[data-page="1"] .text-layer')!;
  return {
    ...view,
    change: (props: Shown) => view.rerender(element(props)),
    layer,
    pages: () => view.container.querySelector<HTMLElement>('.viewer__scroller')!,
    selected: () => view.container.querySelectorAll('.text-selection').length,
    toolbar: () => view.queryByRole('toolbar', { name: 'Selection actions' }),
    selectWord: async () => {
      fireEvent.doubleClick(layer(), { clientX: 100, clientY: 140 });
      await waitFor(() => expect(view.queryByRole('toolbar', { name: 'Selection actions' })).not.toBeNull());
    },
  };
}

const press = (toolbar: HTMLElement | null, name: string) => fireEvent.click(within(toolbar!).getByRole('button', { name }));

describe('the selection toolbar', () => {
  it('waits for the drag to be released, then floats by the selection', async () => {
    const view = show();
    expect(view.toolbar()).toBeNull();
    fireEvent.pointerDown(view.layer(), { button: 0, isPrimary: true, pointerId: 1, clientX: 96, clientY: 140 });
    fireEvent.pointerMove(view.layer(), { pointerId: 1, clientX: 150, clientY: 140 });
    await waitFor(() => expect(view.selected()).toBe(1));
    expect(view.toolbar()).toBeNull();

    fireEvent.pointerUp(view.layer(), { pointerId: 1 });
    await waitFor(() => expect(view.toolbar()).not.toBeNull());
    // On the pages, so it scrolls with them: over the line, 16 px of padding down.
    expect(view.toolbar()!.closest('.viewer__content')).not.toBeNull();
    const top = parseFloat(view.toolbar()!.style.top);
    expect(top).toBeGreaterThan(16);
    expect(top).toBeLessThan(16 + 100 * SCALE);

    // A new press takes it away.
    fireEvent.pointerDown(view.layer(), { button: 0, isPrimary: true, pointerId: 1, clientX: 300, clientY: 300 });
    expect(view.toolbar()).toBeNull();
  });

  it.each(['edit', 'annotate', 'sign', 'protect'] as const)('shows in %s mode', async (mode) => {
    const view = show({}, { mode });
    await view.selectWord();
  });

  it('copies through the viewer’s own copy, whose status says so, and stays', async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    restore.push(() => Reflect.deleteProperty(navigator, 'clipboard'));
    const view = show();
    await view.selectWord();
    press(view.toolbar(), 'Copy');
    await waitFor(() => expect(view.getByText('Copied')).toBeTruthy());
    expect(writeText).toHaveBeenCalledWith('word');
    expect(view.toolbar()).not.toBeNull();
    expect(view.selected()).toBe(1);
  });

  it('marks the selection up, goes with it and leaves the focus on the pages', async () => {
    const applyEdit = vi.fn(async (_handle: DocumentHandle, _edit: Edit) => edited);
    const view = show({ engine: { applyEdit } }, { mode: 'protect' });
    await view.selectWord();
    within(view.toolbar()!).getByRole('button', { name: 'Strikeout' }).focus();
    press(view.toolbar(), 'Strikeout');
    await waitFor(() => expect(view.toolbar()).toBeNull());
    expect(applyEdit.mock.calls.map(([, edit]) => edit)).toMatchObject([{ kind: 'addMarkup', page: 0, markup: 'strikeout' }]);
    expect(view.selected()).toBe(0);
    expect(document.activeElement).toBe(view.pages());
  });

  it('offers only Copy when annotations are forbidden, also once the core says so', async () => {
    const buttons = (toolbar: HTMLElement | null) => within(toolbar!).getAllByRole('button').map((button) => button.textContent);
    const locked = show({ document: { ...doc, info: { ...doc.info, annotationEditingAllowed: false } } });
    await locked.selectWord();
    expect(buttons(locked.toolbar())).toEqual(['Copy']);
    locked.unmount();

    const applyEdit = vi.fn(async () => Promise.reject(new EngineError(EDIT_NOT_PERMITTED, 'annotating is not permitted')));
    const view = show({ engine: { applyEdit } });
    await view.selectWord();
    within(view.toolbar()!).getByRole('button', { name: 'Underline' }).focus();
    press(view.toolbar(), 'Underline');
    await waitFor(() => expect(buttons(view.toolbar())).toEqual(['Copy']));
    expect(document.activeElement).toBe(view.pages());
  });

  it('goes with a first Escape, which keeps the selection; the next one drops it', async () => {
    const view = show();
    await view.selectWord();
    const copy = within(view.toolbar()!).getByRole('button', { name: 'Copy' });
    copy.focus();
    fireEvent.keyDown(copy, { key: 'Escape' });
    expect(view.toolbar()).toBeNull();
    expect(view.selected()).toBe(1);
    expect(document.activeElement).toBe(view.pages());
    fireEvent.keyDown(view.pages(), { key: 'Escape' });
    expect(view.selected()).toBe(0);

    // Selected again, it is back; Escape with nothing focused dismisses it too.
    await view.selectWord();
    act(() => (document.activeElement as HTMLElement).blur());
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(view.toolbar()).toBeNull();
    expect(view.selected()).toBe(1);
  });

  it('leaves Escape to a text field, and to whoever took it first', async () => {
    const view = show();
    await view.selectWord();
    fireEvent.keyDown(view.getByLabelText('Find in document'), { key: 'Escape' });
    expect(view.toolbar()).not.toBeNull();
    const taken = (event: Event) => event.preventDefault();
    document.body.addEventListener('keydown', taken);
    fireEvent.keyDown(document.body, { key: 'Escape' });
    document.body.removeEventListener('keydown', taken);
    expect(view.toolbar()).not.toBeNull();
  });

  it('is not there while something else has the pointer', async () => {
    const view = show();
    await view.selectWord();
    fireEvent.click(view.getByRole('button', { name: 'Ink' }));
    expect(view.toolbar()).toBeNull();
    fireEvent.click(view.getByRole('button', { name: 'Select' }));

    await view.selectWord();
    view.change({ certificatePlacement: { onPlace: () => {}, onCancel: () => {} } });
    expect(view.toolbar()).toBeNull();
    view.change({ certificatePlacement: null });

    await view.selectWord();
    view.change({ mode: 'edit', contentEditing: true });
    expect(view.toolbar()).toBeNull();
  });

  it('goes while the selection is scrolled out of view, and comes back with it', async () => {
    let top = 0;
    const scroll = vi.spyOn(Element.prototype, 'scrollTop', 'get').mockImplementation(() => top);
    restore.push(() => scroll.mockRestore());
    const view = show();
    await view.selectWord();
    const scrollTo = (to: number) => {
      top = to;
      fireEvent.scroll(view.pages());
    };
    scrollTo(700);
    expect(view.toolbar()).toBeNull();
    // The line just under the top edge: no room over it.
    scrollTo(140);
    expect(parseFloat(view.toolbar()!.style.top)).toBeGreaterThan(16 + 118 * SCALE);
  });

  it('shows for a drag whose page was scrolled away under it, once that page is back', async () => {
    let top = 0;
    const scroll = vi.spyOn(Element.prototype, 'scrollTop', 'get').mockImplementation(() => top);
    restore.push(() => scroll.mockRestore());
    const view = show();
    const scrollTo = (to: number) => {
      top = to;
      fireEvent.scroll(view.pages());
    };
    fireEvent.pointerDown(view.layer(), { button: 0, isPrimary: true, pointerId: 1, clientX: 96, clientY: 140 });
    fireEvent.pointerMove(view.layer(), { pointerId: 1, clientX: 150, clientY: 140 });
    await waitFor(() => expect(view.selected()).toBe(1));
    scrollTo(2000);
    expect(view.layer()).toBeNull();
    scrollTo(0);
    await waitFor(() => expect(view.toolbar()).not.toBeNull());
  });

  it('does not show for a touch the browser took for a scroll', async () => {
    const view = show();
    fireEvent.pointerDown(view.layer(), { button: 0, isPrimary: true, pointerId: 1, pointerType: 'touch', clientX: 96, clientY: 140 });
    fireEvent.pointerMove(view.layer(), { pointerId: 1, clientX: 150, clientY: 140 });
    await waitFor(() => expect(view.selected()).toBe(1));
    fireEvent.pointerCancel(view.layer(), { pointerId: 1 });
    expect(view.selected()).toBe(0);
    expect(view.toolbar()).toBeNull();
  });

  it('takes an image pick still being read with it on Escape', async () => {
    const view = show();
    await view.selectWord();
    const file = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])], 'a.png', { type: 'image/png' });
    let read = () => {};
    Object.defineProperty(file, 'arrayBuffer', {
      value: () =>
        new Promise<ArrayBuffer>((resolve) => {
          read = () => resolve(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]).buffer);
        }),
    });
    fireEvent.change(view.container.querySelector('input[type="file"]')!, { target: { files: [file] } });
    fireEvent.keyDown(view.pages(), { key: 'Escape' });
    expect(view.toolbar()).toBeNull();
    await act(async () => read());
    expect(view.pages().dataset.tool).toBe('select');
    expect(view.selected()).toBe(1);
  });
});
