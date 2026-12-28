// Finding text in the viewer: the keys that go to the search field and what
// they take from the selection, "Find in document" on selected text, and what
// Escape and "Match case" leave on the pages.

import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Engine, PageSize, RenderedPage, SearchHit, TextSelection } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext } from '../save/MarkDirtyContext';
import { DocumentViewer } from './DocumentViewer';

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
const hit = (left: number): SearchHit => ({ pageIndex: 0, rects: new Float32Array([left, 100, 40, 18]) });
const LINE = new DOMRect(100, 140, 60, 24);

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

function show(text = 'word', document = doc) {
  const search = vi.fn<Engine['search']>(async (_document, _query, options) => (options?.matchCase ? [hit(200)] : [hit(100), hit(200), hit(300)]));
  const selection: TextSelection = { text, rects: new Float32Array([72, 100, 40, 18]) };
  const engine = fakeEngine({ renderPage: async () => bitmap, selectWord: async () => selection, search });
  const view = render(
    <MarkDirtyContext.Provider value={() => {}}>
      <DocumentViewer engine={engine} document={document} onEdited={() => true} onStampImage={() => {}} />
    </MarkDirtyContext.Provider>,
  );
  const field = view.getByRole('searchbox') as HTMLInputElement;
  const area = view.container.querySelector<HTMLElement>('.viewer__scroller')!;
  return {
    ...view,
    search,
    field,
    area,
    layer: () => view.container.querySelector('[data-page="1"] .text-layer')!,
    results: () => view.getByLabelText('Search results').textContent,
    /** Presses a key where the focus is; `true` when the editor took it. */
    press: (key: string, held = {}) => !fireEvent.keyDown(globalThis.document.activeElement!, { key, ...held }),
    /** The text selected in the search field, while it has the focus. */
    marked: () => (globalThis.document.activeElement === field ? field.value.slice(field.selectionStart!, field.selectionEnd!) : null),
    select: async () => {
      fireEvent.doubleClick(view.container.querySelector('[data-page="1"] .text-layer')!, { clientX: 120, clientY: 150 });
      await waitFor(() => expect(view.queryByRole('toolbar', { name: 'Selection actions' })).not.toBeNull());
    },
  };
}
const CTRL = { ctrlKey: true };

describe('finding text', () => {
  it('Ctrl+F goes to the field and selects what is in it; again is the browser’s', () => {
    const view = show();
    fireEvent.change(view.field, { target: { value: 'beta' } });
    view.area.focus();
    expect(view.press('f', CTRL)).toBe(true);
    expect(view.marked()).toBe('beta');
    expect(view.press('f', CTRL)).toBe(false);
    expect(view.search).not.toHaveBeenCalled();
  });

  // Safari's focus shows the caret alone, and a phone's row scrolls sideways.
  it('Ctrl+F brings the whole field into view', () => {
    const scrolled = vi.fn();
    Object.defineProperty(Element.prototype, 'scrollIntoView', { configurable: true, value: scrolled });
    try {
      const view = show();
      act(() => view.area.focus());
      view.press('f', CTRL);
      expect(scrolled.mock.contexts).toContain(view.field);
    } finally {
      delete (Element.prototype as Partial<Element>).scrollIntoView;
    }
  });

  it('Ctrl+F takes a selected line, and searches for it at Enter', async () => {
    const view = show(' una niña ');
    await view.select();
    view.press('f', CTRL);
    expect(view.marked()).toBe('una niña');
    fireEvent.submit(view.field.closest('form')!);
    await waitFor(() => expect(view.results()).toBe('1 of 3'));
    expect(view.search).toHaveBeenCalledWith(1, 'una niña', { matchCase: false });
  });

  it('Ctrl+F leaves the field as it was with several lines selected', async () => {
    const view = show('two\r\nlines');
    fireEvent.change(view.field, { target: { value: 'beta' } });
    await view.select();
    view.press('f', CTRL);
    expect(view.marked()).toBe('beta');
  });

  it('F3 searches for what is typed, then goes on and back; with nothing typed it asks', async () => {
    const view = show();
    view.area.focus();
    expect(view.press('F3')).toBe(true);
    expect(view.marked()).toBe('');
    fireEvent.change(view.field, { target: { value: 'beta' } });
    view.area.focus();
    view.press('F3');
    await waitFor(() => expect(view.results()).toBe('1 of 3'));
    view.press('F3');
    expect(view.results()).toBe('2 of 3');
    view.press('F3', { shiftKey: true });
    view.press('F3', { shiftKey: true });
    expect(view.results()).toBe('3 of 3');
    expect(document.activeElement).toBe(view.area);
  });

  it('"Find in document" searches for the selected text at once, as one line', async () => {
    const view = show('two\r\nlines');
    await view.select();
    fireEvent.contextMenu(view.layer(), { button: 2, clientX: 120, clientY: 150 });
    fireEvent.click(view.getByRole('menuitem', { name: 'Find in document' }));
    expect(view.marked()).toBe('two lines');
    await waitFor(() => expect(view.results()).toBe('1 of 3'));
  });

  it('Escape goes back to the pages with the matches still there, and Match case stays by the current one', async () => {
    const view = show();
    fireEvent.change(view.field, { target: { value: 'beta' } });
    fireEvent.submit(view.field.closest('form')!);
    await waitFor(() => expect(view.results()).toBe('1 of 3'));
    view.field.focus();
    view.press('Escape');
    expect(document.activeElement).toBe(view.area);
    expect(view.field.value).toBe('beta');
    expect(view.container.querySelectorAll('.search-hit')).toHaveLength(3);

    view.press('F3');
    fireEvent.click(view.getByRole('button', { name: 'Match case' }));
    await waitFor(() => expect(view.results()).toBe('1 of 1'));
    fireEvent.click(view.getByRole('button', { name: 'Match case' }));
    await waitFor(() => expect(view.results()).toBe('2 of 3'));
  });

  it('leaves the keys to the browser where the text is withheld', async () => {
    const view = show('word', { ...doc, info: { ...doc.info, textExtractionAllowed: false } });
    view.area.focus();
    expect(view.press('f', CTRL)).toBe(false);
    await act(async () => {});
    expect(document.activeElement).toBe(view.area);
  });
});
