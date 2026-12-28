// The selected text's right-click menu, in the viewer: where it opens and
// where the browser's own menu is left alone, what it does through the
// viewer's own copy and markup, and what closes it.

import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { DocumentHandle, Edit, EditedDocument, Engine, PageSize, RenderedPage, TextSelection } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import { WorkspaceActiveContext } from '../document/workspaceActive';
import { MarkDirtyContext } from '../save/MarkDirtyContext';
import { DocumentViewer, type CertificatePlacement } from './DocumentViewer';

const bitmap: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };
const pages: PageSize[] = [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }];
const doc: OpenDocument = {
  name: 'a.pdf',
  info: {
    pageCount: 1,
    pages,
    pageIds: [0],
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
/** The selected line on screen (jsdom lays nothing out), and a point on it. */
const LINE = new DOMRect(100, 140, 60, 24);
const ON_LINE = { button: 2, clientX: 120, clientY: 150 };

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(1000);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ putImageData: () => {} } as unknown as CanvasRenderingContext2D);
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (this: HTMLElement) {
    return this.classList.contains('text-selection') ? LINE : new DOMRect(0, 0, 1000, 600);
  });
  vi.stubGlobal('ImageData', class {});
});
afterEach(cleanup);

interface Shown {
  readonly active?: boolean;
  readonly contentEditing?: boolean;
  readonly certificatePlacement?: CertificatePlacement | null;
}

function show(overrides: Partial<Engine> = {}, document = doc) {
  const engine = fakeEngine({ renderPage: async () => bitmap, selectWord: async () => word, selectText: async () => word, ...overrides });
  const element = ({ active = true, ...props }: Shown) => (
    <WorkspaceActiveContext.Provider value={active}>
      <MarkDirtyContext.Provider value={() => {}}>
        <DocumentViewer engine={engine} document={document} onEdited={() => true} onStampImage={() => {}} {...props} />
      </MarkDirtyContext.Provider>
    </WorkspaceActiveContext.Provider>
  );
  const view = render(element({}));
  const layer = () => view.container.querySelector('[data-page="1"] .text-layer')!;
  const toolbar = () => view.queryByRole('toolbar', { name: 'Selection actions' });
  return {
    ...view,
    change: (props: Shown) => view.rerender(element(props)),
    layer,
    toolbar,
    menu: () => view.queryByRole('menu', { name: 'Selection actions' }),
    pages: () => view.container.querySelector<HTMLElement>('.viewer__scroller')!,
    selected: () => view.container.querySelectorAll('.text-selection').length,
    /** `true` when the browser's own menu was left alone. */
    rightClick: (at: object = ON_LINE, on: Element = layer()) => fireEvent.contextMenu(on, at),
    choose: (name: string) => fireEvent.click(view.getByRole('menuitem', { name })),
    selectWord: async () => {
      fireEvent.doubleClick(layer(), { clientX: 120, clientY: 150 });
      await waitFor(() => expect(toolbar()).not.toBeNull());
    },
  };
}

describe('the selection menu', () => {
  it('opens at the pointer over the selected line, in the toolbar’s place, and Escape closes only it', async () => {
    const view = show();
    await view.selectWord();
    expect(view.rightClick()).toBe(false);
    expect(view.menu()!.parentElement!.style).toMatchObject({ left: '120px', top: '150px' });
    expect(document.activeElement?.textContent).toBe('Copy');
    expect(view.toolbar()).toBeNull();
    expect(view.selected()).toBe(1);

    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(view.menu()).toBeNull();
    expect(view.toolbar()).not.toBeNull();
    expect(view.selected()).toBe(1);
    expect(document.activeElement).toBe(view.pages());
  });

  it('opens also once Escape put the toolbar away, which stays away', async () => {
    const view = show();
    await view.selectWord();
    fireEvent.keyDown(view.pages(), { key: 'Escape' });
    expect(view.rightClick()).toBe(false);
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(view.menu()).toBeNull();
    expect(view.toolbar()).toBeNull();
    expect(view.selected()).toBe(1);
  });

  it('is not for anywhere else', async () => {
    const view = show();
    expect(view.rightClick()).toBe(true);
    await view.selectWord();
    expect(view.rightClick({ button: 2, clientX: 400, clientY: 150 })).toBe(true);
    // The toolbar floating over the page, and the pages' own background.
    expect(view.rightClick(ON_LINE, view.toolbar()!)).toBe(true);
    expect(view.rightClick(ON_LINE, view.pages())).toBe(true);
    expect(view.menu()).toBeNull();
    expect(view.selected()).toBe(1);

    // Still dragging: the selection is not finished.
    fireEvent.pointerDown(view.layer(), { button: 0, isPrimary: true, pointerId: 1, clientX: 96, clientY: 150 });
    fireEvent.pointerMove(view.layer(), { pointerId: 1, clientX: 150, clientY: 150 });
    await waitFor(() => expect(view.selected()).toBe(1));
    expect(view.rightClick()).toBe(true);
  });

  it('opens from the keyboard by the selection, whatever the browser says of the event', async () => {
    const view = show();
    await view.selectWord();
    view.pages().focus();
    for (const press of [{ key: 'ContextMenu' }, { key: 'F10', shiftKey: true }]) {
      fireEvent.keyDown(view.pages(), press);
      expect(view.rightClick({ button: -1, clientX: 0, clientY: 0 }, view.pages())).toBe(false);
      expect(view.menu()!.parentElement!.style).toMatchObject({ left: '100px', top: '164px' });
      fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
      expect(document.activeElement).toBe(view.pages());
    }
    // A key whose menu never came is forgotten at the next press: beside the selection the menu is the page's.
    fireEvent.keyDown(view.pages(), { key: 'F10', shiftKey: true });
    fireEvent.pointerDown(view.layer(), { button: 2, pointerId: 1 });
    expect(view.rightClick({ button: 2, clientX: 400, clientY: 150 })).toBe(false);
    expect(view.menu()).toBeNull();
    expect(view.getByRole('menu', { name: 'Page 1 actions' })).toBeTruthy();
  });

  it('copies through the viewer’s own copy, and keeps the selection', async () => {
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    const view = show();
    await view.selectWord();
    view.rightClick();
    view.choose('Copy');
    expect(view.menu()).toBeNull();
    await waitFor(() => expect(view.getByText('Copied')).toBeTruthy());
    expect(writeText).toHaveBeenCalledWith('word');
    expect(view.selected()).toBe(1);
    Reflect.deleteProperty(navigator, 'clipboard');
  });

  it('marks the selection up, the focus on the pages', async () => {
    const applyEdit = vi.fn(async (_handle: DocumentHandle, _edit: Edit) => edited);
    const view = show({ applyEdit });
    await view.selectWord();
    view.rightClick();
    view.choose('Underline');
    expect(document.activeElement).toBe(view.pages());
    await waitFor(() => expect(view.selected()).toBe(0));
    expect(applyEdit.mock.calls.map(([, edit]) => edit)).toMatchObject([{ kind: 'addMarkup', page: 0, markup: 'underline' }]);
    expect(view.toolbar()).toBeNull();
  });

  it('switches the markup off while an edit runs, and where annotations are forbidden', async () => {
    let answer = (_edited: EditedDocument) => {};
    const view = show({ applyEdit: () => new Promise((resolve) => (answer = resolve)) });
    const isOff = (name: string) => view.getByRole('menuitem', { name }).getAttribute('aria-disabled') === 'true';
    await view.selectWord();
    view.rightClick();
    view.choose('Highlight');
    await act(async () => {});
    view.rightClick();
    expect([isOff('Copy'), isOff('Highlight')]).toEqual([false, true]);
    // The edit lands and takes the selection: the menu goes with it, the focus to the pages.
    await act(async () => answer(edited));
    expect(view.menu()).toBeNull();
    await waitFor(() => expect(document.activeElement).toBe(view.pages()));
    view.unmount();

    const locked = show({}, { ...doc, info: { ...doc.info, annotationEditingAllowed: false } });
    await locked.selectWord();
    locked.rightClick();
    expect(locked.getAllByRole('menuitem').map((item) => item.getAttribute('aria-disabled'))).toEqual([null, null, 'true', 'true', 'true']);
  });

  it('closes when something else takes the pointer, on a zoom, and with its workspace, for good', async () => {
    const view = show();
    const opened = async () => {
      await view.selectWord();
      view.rightClick();
      expect(view.menu()).not.toBeNull();
    };
    await opened();
    view.change({ active: false });
    expect(view.menu()).toBeNull();
    view.change({ active: true });
    expect(view.menu()).toBeNull();

    await opened();
    fireEvent.click(view.getByRole('button', { name: 'Zoom in' }));
    expect(view.menu()).toBeNull();

    await opened();
    view.change({ certificatePlacement: { onPlace: () => {}, onCancel: () => {} } });
    expect(view.menu()).toBeNull();
    view.change({});

    await opened();
    view.change({ contentEditing: true });
    expect(view.menu()).toBeNull();
    expect(view.rightClick()).toBe(true);
  });
});
