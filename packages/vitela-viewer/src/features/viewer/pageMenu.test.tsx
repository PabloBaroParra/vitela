// The page's right-click menu, in the viewer: where it opens and what keeps
// its own right click, what each entry asks of the core for the page that was
// pressed, what is greyed and why, and what the viewer shows after the step.
// A small in-memory page list stands in for the core.

import { act, cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EngineError, UNSAVED_PAGE_EDITS } from '@vitela/core';
import type { Annotation, DocumentInfo, DuplicateNote, Edit, EditedDocument, Engine, FormField, PageContent, PageSize, RenderedPage } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext } from '../save/MarkDirtyContext';
import { DocumentViewer } from './DocumentViewer';

const bitmap: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };
const LETTER: PageSize = { widthPt: 612, heightPt: 792, rotationDegrees: 0 };
/** The scroll of the top of page 2 at 100%, less the room kept over a page gone to. */
const PAGE_2 = 16 + 1056 + 16 - 16;
const BARE = { clientX: 400, clientY: 500 };
const ENTRIES = [
  'Insert blank page before',
  'Insert blank page after',
  'Duplicate page',
  'Extract page…',
  'Rotate page left',
  'Rotate page right',
  'Delete page',
  'Organize pages',
];
const shape: Annotation = {
  id: 3,
  pageIndex: 0,
  kind: 'shape',
  rect: { left: 100, top: 200, width: 80, height: 40 },
  color: { r: 1, g: 2, b: 3 },
  stroke: { widthPt: 1, dash: null } as never,
};
const field = {
  id: 9, pageIndex: 0, name: 'n', rect: { left: 300, top: 300, width: 100, height: 20 }, existing: true,
  kind: 'text', multiline: false, maxLength: null, value: '',
} as FormField;

beforeEach(() => {
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(1000);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue({ putImageData: () => {} } as unknown as CanvasRenderingContext2D);
  vi.stubGlobal('ImageData', class {});
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

interface Setup {
  readonly ids?: readonly number[];
  readonly info?: Partial<DocumentInfo>;
  readonly engine?: Partial<Engine>;
  readonly annotations?: readonly Annotation[];
  readonly contentEditing?: boolean;
  readonly notes?: readonly DuplicateNote[];
  /** Holds every step until `release`. */
  readonly held?: boolean;
}

function show({ ids = [10, 11, 12], info: rules, engine: overrides, annotations, contentEditing, notes = [], held }: Setup = {}) {
  let list = ids.map((id) => ({ id, page: LETTER }));
  let next = 50;
  const infoNow = (): DocumentInfo => ({
    pageCount: list.length,
    pages: list.map(({ page }) => page),
    pageIds: list.map(({ id }) => id),
    textExtractionAllowed: true,
    documentAssemblyAllowed: true,
    blocks: [],
    importRefusal: null,
    annotationEditingAllowed: true,
    formFillAllowed: true,
    printAllowed: true,
    ...rules,
  });
  const edits: unknown[] = [];
  const waiting: (() => void)[] = [];
  const answer = async (): Promise<EditedDocument> => {
    if (held) await new Promise<void>((resolve) => waiting.push(resolve));
    return { info: infoNow(), canUndo: true, canRedo: false, annotations: annotations ?? [], addedAnnotationId: null, formFields: [] };
  };
  const engine = fakeEngine({
    renderPage: async () => bitmap,
    formFields: async () => [field],
    applyEdit: async (_handle, edit: Edit) => {
      edits.push(edit);
      if (edit.kind === 'rotate') {
        list = list.map((one, index) =>
          index === edit.from
            ? { ...one, page: { widthPt: one.page.heightPt, heightPt: one.page.widthPt, rotationDegrees: (one.page.rotationDegrees + edit.degrees + 360) % 360 } }
            : one,
        );
      } else if (edit.kind === 'remove') list = list.filter((_, index) => index !== edit.from);
      else if (edit.kind === 'insertBlank') list = [...list.slice(0, edit.at), { id: next++, page: LETTER }, ...list.slice(edit.at)];
      return answer();
    },
    duplicatePages: async (_handle, from, count) => {
      edits.push({ kind: 'duplicate', from, count });
      list = [...list.slice(0, from + 1), { ...list[from]!, id: next++ }, ...list.slice(from + 1)];
      return { ...(await answer()), notes };
    },
    ...overrides,
  });
  const onExtract = vi.fn();
  const onOrganize = vi.fn();
  const Host = () => {
    const [document, setDocument] = useState<OpenDocument>({ name: 'a.pdf', info: infoNow(), handle: 1, generation: 1, annotations });
    return (
      <MarkDirtyContext.Provider value={() => {}}>
        <DocumentViewer
          engine={engine}
          document={document}
          onEdited={(_handle, edited) => (setDocument((shown) => ({ ...shown, ...edited })), true)}
          onStampImage={() => {}}
          contentEditing={contentEditing}
          mode={contentEditing ? 'edit' : 'annotate'}
          pageTools={{ busy: false, extract: onExtract }}
          onOrganize={onOrganize}
        />
      </MarkDirtyContext.Provider>
    );
  };
  const view = render(<Host />);
  const pages = () => view.container.querySelector<HTMLElement>('.viewer__scroller')!;
  const layer = (number = 1) => view.container.querySelector(`[data-page="${number}"] .text-layer`)!;
  const menu = () => view.queryByRole('menu', { name: /^Page \d+ actions$/ });
  /** `true` when the browser's own menu was left alone. */
  const rightClick = (on: Element = layer(), at = BARE, press: object = { button: 2, pointerType: 'mouse' }) => {
    fireEvent.pointerDown(on, { pointerId: 1, isPrimary: true, ...at, ...press });
    return fireEvent.contextMenu(on, { button: 2, ...at });
  };
  const item = (name: string) => view.getByRole('menuitem', { name });
  const choose = async (name: string, on?: Element) => {
    rightClick(on);
    fireEvent.click(item(name));
    await act(async () => {});
  };
  const scrollTo = (top: number) => {
    pages().scrollTop = top;
    fireEvent.scroll(pages());
  };
  const release = () => act(async () => waiting.shift()!());
  return { ...view, edits, pages, layer, menu, rightClick, item, choose, scrollTo, release, onExtract, onOrganize, order: () => list.map(({ id }) => id) };
}

describe('the page menu', () => {
  it('opens at the pointer on a bare page, its entries in Linux’s order, and Escape goes back to the pages', () => {
    const view = show();
    expect(view.rightClick()).toBe(false);
    expect(view.menu()!.getAttribute('aria-label')).toBe('Page 1 actions');
    expect(view.menu()!.parentElement!.style).toMatchObject({ left: '400px', top: '500px' });
    expect(view.getAllByRole('menuitem').map((one) => one.textContent)).toEqual(ENTRIES);
    expect(view.getAllByRole('separator')).not.toHaveLength(0);
    expect(document.activeElement).toBe(view.item(ENTRIES[0]!));
    fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    expect(view.menu()).toBeNull();
    expect(document.activeElement).toBe(view.pages());
  });

  it.each([
    ['Insert blank page before', { kind: 'insertBlank', at: 1, orientation: 'portrait' }],
    ['Insert blank page after', { kind: 'insertBlank', at: 2, orientation: 'portrait' }],
    ['Duplicate page', { kind: 'duplicate', from: 1, count: 1 }],
    ['Rotate page left', { kind: 'rotate', from: 1, count: 1, degrees: -90 }],
    ['Rotate page right', { kind: 'rotate', from: 1, count: 1, degrees: 90 }],
    ['Delete page', { kind: 'remove', from: 1, count: 1 }],
  ])('%s acts on the page pressed, not the one in view', async (name, edit) => {
    const view = show();
    await view.choose(name, view.layer(2));
    expect(view.edits).toEqual([edit]);
    expect(view.menu()).toBeNull();
  });

  it('hands Extract the page pressed, and Organize is only a way there', async () => {
    const view = show();
    await view.choose('Extract page…', view.layer(2));
    expect(view.onExtract).toHaveBeenCalledWith({ from: 1, count: 1 });
    await view.choose('Organize pages');
    expect(view.onOrganize).toHaveBeenCalledTimes(1);
    expect(view.edits).toEqual([]);
  });

  it('greys Delete on the only page, and every page step where the document forbids them, with the reason', () => {
    const only = show({ ids: [10] });
    only.rightClick();
    expect(only.item('Delete page').getAttribute('aria-disabled')).toBe('true');
    expect(only.getByText('A document needs at least one page.')).toBeTruthy();
    expect(only.item('Delete page').title).toBe('A document needs at least one page.');
    fireEvent.click(only.item('Delete page'));
    expect(only.edits).toEqual([]);
    only.unmount();

    const locked = show({ info: { documentAssemblyAllowed: false } });
    locked.rightClick();
    const on = locked.getAllByRole('menuitem').filter((one) => !one.getAttribute('aria-disabled'));
    expect(on.map((one) => one.textContent)).toEqual(['Extract page…', 'Organize pages']);
    expect(locked.item('Rotate page left').title).toMatch(/^This PDF does not allow its pages/);
  });

  it('a second step waits for the first, and finds its page where that left it', async () => {
    const view = show({ held: true });
    await view.choose('Delete page');
    await view.choose('Rotate page right', view.layer(2));
    expect(view.edits).toEqual([{ kind: 'remove', from: 0, count: 1 }]);
    await view.release();
    expect(view.edits[1]).toEqual({ kind: 'rotate', from: 0, count: 1, degrees: 90 });
    await view.release();
    expect(view.order()).toEqual([11, 12]);
  });

  it('a page gone by its turn is said to be, and nothing is done; so is the last one asked away twice', async () => {
    const view = show({ ids: [10, 11], held: true });
    await view.choose('Delete page');
    await view.choose('Rotate page right');
    await view.choose('Delete page', view.layer(2));
    await view.release();
    expect(view.edits).toHaveLength(1);
    expect(view.getByRole('alert').textContent).toBe('Could not change the pages: A document needs at least one page.');
  });

  it('a step still waiting when the viewer goes away goes in all the same', async () => {
    const view = show({ held: true });
    await view.choose('Rotate page right');
    await view.choose('Delete page', view.layer(2));
    view.unmount();
    await view.release();
    expect(view.edits).toHaveLength(2);
  });

  it('says what a copy lacks until the next step, and why one was refused', async () => {
    const view = show({ notes: ['links'] });
    await view.choose('Duplicate page');
    expect(view.getByText(/The copy is not identical: links to other pages/)).toBeTruthy();
    await view.choose('Rotate page left');
    expect(view.queryByText(/The copy is not identical/)).toBeNull();
    view.unmount();

    const refused = show({ engine: { duplicatePages: async () => Promise.reject(new EngineError(UNSAVED_PAGE_EDITS, 'x')) } });
    await refused.choose('Duplicate page');
    expect(refused.getByRole('alert').textContent).toMatch(/^Could not change the pages: This PDF is protected\./);
  });

  it('a blank page stands as the page does by the time it goes in', async () => {
    const view = show({ held: true });
    await view.choose('Rotate page right');
    await view.choose('Insert blank page after');
    await view.release();
    expect(view.edits[1]).toEqual({ kind: 'insertBlank', at: 1, orientation: 'landscape' });
  });

  it('says each step as it lands, the same one twice, and on which side a blank page went', async () => {
    const view = show();
    // Read out only if it was there before what is said in it.
    const notes = view.getAllByRole('status');
    await view.choose('Rotate page right');
    const said = view.getByText('Page 1 rotated.');
    await view.choose('Rotate page right');
    expect(view.getByText('Page 1 rotated.')).not.toBe(said);
    await view.choose('Insert blank page before');
    expect(view.getByText('Blank page inserted before page 1.')).toBeTruthy();
    await view.choose('Insert blank page after');
    expect(view.getByText('Blank page inserted after page 1.')).toBeTruthy();
    view.unmount();

    const copied = show({ notes: ['links'] });
    const regions = copied.getAllByRole('status');
    await copied.choose('Duplicate page');
    expect(regions.some((region) => region.contains(copied.getByText(/The copy is not identical/)))).toBe(true);
    expect(notes).toHaveLength(regions.length);
  });

  it('Extract of a page gone by its turn is refused in its own words', async () => {
    const view = show({ held: true });
    await view.choose('Delete page');
    await view.choose('Extract page…');
    await view.release();
    expect(view.onExtract).not.toHaveBeenCalled();
    expect(view.getByRole('alert').textContent).toBe('Could not extract the page: it is no longer in the document.');
  });

  it('in Edit content opens on a page whose contents could not be read', async () => {
    const view = show({ contentEditing: true, engine: { readPageContent: async () => Promise.reject(new Error('damaged')) } });
    const layer = view.container.querySelector('[data-page="1"] .content-layer')!;
    await waitFor(() => expect(layer.getAttribute('data-state')).toBe('failed'));
    expect(view.rightClick(layer)).toBe(false);
    expect(view.menu()).not.toBeNull();
  });

  it('keeps the turned page in view, goes to the neighbour of a deleted one, and stays put for a copy', async () => {
    const view = show();
    // Over the foot of page 1, which a turn takes away.
    view.scrollTo(700);
    await view.choose('Rotate page right');
    await waitFor(() => expect(view.pages().scrollTop).toBe(0));

    view.scrollTo(PAGE_2 - 400);
    await view.choose('Duplicate page');
    expect(view.pages().scrollTop).toBe(PAGE_2 - 400);
    view.unmount();

    const second = show();
    second.scrollTo(900);
    await second.choose('Delete page');
    await waitFor(() => expect(second.pages().scrollTop).toBe(0));
    // One pressed at the foot of the view moves nothing over it.
    second.scrollTo(600);
    await second.choose('Delete page', second.layer(2));
    expect(second.pages().scrollTop).toBe(600);
  });

  it('opens from the keyboard for the page in view', async () => {
    const view = show();
    view.scrollTo(PAGE_2);
    for (const press of [{ key: 'ContextMenu' }, { key: 'F10', shiftKey: true }]) {
      view.pages().focus();
      fireEvent.keyDown(view.pages(), press);
      expect(fireEvent.contextMenu(view.pages(), { button: -1, clientX: 0, clientY: 0 })).toBe(false);
      expect(view.menu()!.getAttribute('aria-label')).toBe('Page 2 actions');
      fireEvent.keyDown(document.activeElement!, { key: 'Escape' });
    }
  });

  it('leaves alone a finger, a button pressed in a drag, what is around the pages, an annotation and a form field', async () => {
    const view = show({ annotations: [shape] });
    await act(async () => {});
    const left = (on?: Element, at?: typeof BARE, press?: object) => expect(view.rightClick(on, at, press)).toBe(true);
    left(view.layer(), BARE, { button: 0, pointerType: 'touch' });
    left(view.layer(), BARE, { button: 0, pointerType: 'mouse' });
    left(view.pages());
    left(view.container.querySelector('[data-target-id="3"]')!);
    // In CSS px at 100%: on the field, and just under it.
    left(view.layer(), { clientX: 410, clientY: 410 });
    expect(view.menu()).toBeNull();
    expect(view.rightClick(view.layer(), { clientX: 410, clientY: 440 })).toBe(false);
  });

  it('in Edit content opens beside the items, not on one, nor on a page still being read', async () => {
    const content = { runs: [], images: [{ id: 0, rect: { left: 100, top: 100, width: 90, height: 90 } }], paths: [] } as unknown as PageContent;
    const reads: ((content: PageContent) => void)[] = [];
    const view = show({ contentEditing: true, engine: { readPageContent: () => new Promise((resolve) => reads.push(resolve)) } });
    await act(async () => {});
    const layer = view.container.querySelector('[data-page="1"] .content-layer')!;
    expect(view.rightClick(layer)).toBe(true);
    while (reads.length > 0) await act(async () => reads.shift()!(content));
    await waitFor(() => expect(layer.getAttribute('data-state')).toBe('ready'));
    expect(view.rightClick(layer, { clientX: 180, clientY: 180 })).toBe(true);
    expect(view.menu()).toBeNull();
    expect(view.rightClick(layer)).toBe(false);
  });

  it('closes when the pages are others', async () => {
    const view = show({ held: true });
    await view.choose('Delete page');
    view.rightClick(view.layer(2));
    expect(view.menu()).not.toBeNull();
    await view.release();
    expect(view.menu()).toBeNull();
  });
});
