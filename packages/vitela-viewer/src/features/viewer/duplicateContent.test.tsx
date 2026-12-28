// Duplicating what is selected in "Edit content", with Ctrl+D and from its
// buttons: what is asked of the engine, what is selected, said and focused
// afterwards, and when the key is left alone. A small in-memory engine
// stands in for the core.

import { act, cleanup, createEvent, fireEvent, render, waitFor, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { ContentClip, ContentImage, ContentItem, ContentMembers, ContentPath, ContentRun, Edit, EditedDocument, Engine, PageContent, PageSize } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { ContentClipContext, type ClipStore } from '../content/clipStore';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext, SaveWaitsForEditsContext } from '../save/MarkDirtyContext';
import { DocumentViewer } from './DocumentViewer';

const SCALE = 96 / 72;
const pages: PageSize[] = [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }];
const at = (left: number, top: number, width: number, height: number) => ({ pageIndex: 0, pending: false, rect: { left, top, width, height } });
const hello: ContentRun = { kind: 'run', id: 1, ...at(100, 100, 40, 12), fontName: 'F1', fontKind: 'standard14', text: 'Hello', editable: true };
const photo: ContentImage = { kind: 'image', id: 2, ...at(100, 200, 100, 50), inline: false };
const box: ContentPath = { kind: 'path', id: 3, ...at(300, 200, 60, 40), paint: 'fill' };

const info: OpenDocument['info'] = {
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
};

const contentOf = (items: readonly ContentItem[]): PageContent => ({
  runs: items.filter((item) => item.kind === 'run'),
  images: items.filter((item) => item.kind === 'image'),
  paths: items.filter((item) => item.kind === 'path'),
});
const idsOf = ({ runIds, imageIds, pathIds }: ContentMembers) => [...runIds, ...imageIds, ...pathIds];

/** Copies and pastes as the core does; every read hands out new ids. */
function pastingEngine(initial: readonly ContentItem[]) {
  let history: (readonly ContentItem[])[] = [initial];
  let revision = 0;
  let nextId = 10;
  const clips = new Map<ContentClip, readonly ContentItem[]>();
  const edits: Edit[] = [];
  const copies: [ContentMembers, boolean | undefined][] = [];
  const answer = (): EditedDocument =>
    ({ info, canUndo: history.length > 1, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [], paintRevision: ++revision }) as unknown as EditedDocument;
  const engine = {
    renderPage: async () => ({ width: 1, height: 1, rgba: new Uint8ClampedArray(4) }),
    readPageContent: async () => {
      history = [...history.slice(0, -1), history.at(-1)!.map((item) => ({ ...item, id: nextId++ }))];
      return contentOf(history.at(-1)!);
    },
    textRunLook: async () => null,
    checkImageReplacement: async () => {},
    copyContentSelection: async (_handle: number, _page: number, members: ContentMembers, forCut?: boolean) => {
      copies.push([members, forCut]);
      const items = history.at(-1)!.filter((item) => idsOf(members).includes(item.id));
      const left = Math.min(...items.map(({ rect }) => rect.left));
      const top = Math.min(...items.map(({ rect }) => rect.top));
      const width = Math.max(...items.map(({ rect }) => rect.left + rect.width)) - left;
      const height = Math.max(...items.map(({ rect }) => rect.top + rect.height)) - top;
      const clip: ContentClip = { pdf: new Uint8Array(), bbox: [left, 792 - top - height, width, height], rect: { left, top, width, height }, fromEncrypted: false };
      clips.set(clip, items);
      return clip;
    },
    applyEdit: async (_handle: number, edit: Edit) => {
      edits.push(edit);
      if (edit.kind === 'pasteContent') {
        const [dx, dy] = [edit.at.x - edit.clip.rect.left, edit.at.y - edit.clip.rect.top];
        const added = clips.get(edit.clip)!.map((item) => ({ ...item, pending: true, rect: { ...item.rect, left: item.rect.left + dx, top: item.rect.top + dy } }));
        history = [...history, [...history.at(-1)!, ...added]];
      }
      return answer();
    },
    undo: async () => {
      history = history.slice(0, -1);
      return answer();
    },
  } satisfies Partial<Engine>;
  return { engine, edits, copies };
}

/** `engine`, its copies read at once but handed over only when `wait` lets them. */
const slowCopies = (engine: ReturnType<typeof pastingEngine>['engine'], wait: () => Promise<void>): Partial<Engine> => ({
  ...engine,
  copyContentSelection: async (...args) => {
    const clip = await engine.copyContentSelection(...args);
    await wait();
    return clip;
  },
});

/** What a save waits for, as the viewer handed it over (see `useSave`). */
let settle: () => Promise<unknown> = async () => {};
const waitForEdits = (settled: () => Promise<unknown>) => {
  settle = settled;
  return () => {};
};

function Host({ engine, store }: { engine: Engine; store: ClipStore }) {
  const [contentEditing, setContentEditing] = useState(true);
  const [document, setDocument] = useState<OpenDocument>({ name: 'a.pdf', info, handle: 1, generation: 1, annotations: [], canUndo: false, canRedo: false });
  return (
    <MarkDirtyContext.Provider value={() => {}}>
      <SaveWaitsForEditsContext.Provider value={waitForEdits}>
        <ContentClipContext.Provider value={store}>
          <input aria-label="Beside the editor" />
          <button type="button" onClick={() => setContentEditing(true)}>
            Turn it on
          </button>
          <DocumentViewer
            engine={engine}
            document={document}
            contentEditing={contentEditing}
            onContentEditingEnd={() => setContentEditing(false)}
            mode="edit"
            onEdited={(_handle, edited) => {
              setDocument((shown) => ({ ...shown, ...edited }));
              return true;
            }}
            onStampImage={() => {}}
          />
        </ContentClipContext.Provider>
      </SaveWaitsForEditsContext.Provider>
    </MarkDirtyContext.Provider>
  );
}

async function open(items: readonly ContentItem[], overrides: Partial<Engine> = {}) {
  const { engine, edits, copies } = pastingEngine(items);
  const store: ClipStore = { clip: null, keep: vi.fn(), textWritten: () => {}, pictureIsNewer: () => false };
  const view = render(<Host engine={fakeEngine({ ...engine, ...overrides })} store={store} />);
  const layer = () => view.container.querySelector<HTMLElement>('.content-layer')!;
  const ready = () => waitFor(() => expect(layer().dataset.state).toBe('ready'));
  await ready();
  const outlines = () =>
    [...view.container.querySelectorAll<HTMLElement>('.content-outline[data-state="selected"]')].map(
      ({ dataset, style }) => `${dataset.kind} ${Math.round(parseFloat(style.left) / SCALE)},${Math.round(parseFloat(style.top) / SCALE)}`,
    );
  const point = (x: number, y: number, buttons: number) => ({ pointerId: 1, button: 0, buttons, isPrimary: true, clientX: x * SCALE, clientY: y * SCALE });
  const down = (x: number, y: number) => fireEvent.pointerDown(layer(), point(x, y, 1));
  const move = (x: number, y: number) => fireEvent.pointerMove(layer(), point(x, y, 1));
  const up = (x: number, y: number) => fireEvent.pointerUp(layer(), point(x, y, 0));
  const click = (x: number, y: number) => {
    down(x, y);
    up(x, y);
  };
  const status = () => within(view.getByRole('group', { name: 'Edit content' })).getByRole('status').textContent;
  const scroller = () => view.getByLabelText('Pages');
  const rowButton = () => within(view.getByRole('group', { name: 'Edit content' })).getByRole('button', { name: 'Duplicate' });
  return { ...view, edits, copies, store, ready, outlines, down, move, up, click, status, scroller, rowButton };
}

/** Presses Ctrl+D on `element`; whether the browser's own (a bookmark) was prevented. */
async function ctrlD(element: Element, init: { repeat?: boolean } = {}): Promise<boolean> {
  const event = createEvent.keyDown(element, { key: 'd', ctrlKey: true, ...init });
  await act(async () => {
    fireEvent(element, event);
  });
  return event.defaultPrevented;
}

/** An engine method that answers only when the test lets the oldest call go on. */
function gate() {
  const waiting: (() => void)[] = [];
  return {
    wait: () => new Promise<void>((resolve) => waiting.push(resolve)),
    land: () => act(async () => waiting.shift()!()),
  };
}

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

describe('duplicating the selected content', () => {
  it.each([
    ['a text run', 110, 105, 'run 110,110', 'run 120,120'],
    ['an image', 150, 220, 'image 110,210', 'image 120,220'],
    ['a shape', 320, 220, 'path 310,210', 'path 320,220'],
  ])('copies %s with Ctrl+D as one step, selects the copy and says so; again moves on from it', async (_kind, x, y, first, second) => {
    const { click, scroller, outlines, edits, status, store } = await open([hello, photo, box]);
    click(x, y);
    expect(await ctrlD(scroller())).toBe(true);
    await waitFor(() => expect(outlines()).toEqual([first]));
    expect(edits.map(({ kind }) => kind)).toEqual(['pasteContent']);
    expect(status()).toBe('Duplicated 1 item.');

    await ctrlD(scroller());
    await waitFor(() => expect(outlines()).toEqual([second]));
    expect(edits).toHaveLength(2);
    // The clip the user copied into is not touched.
    expect(store.keep).not.toHaveBeenCalled();
  });

  it('copies several items together', async () => {
    const { down, move, up, scroller, outlines, edits, status, copies } = await open([hello, photo, box]);
    down(50, 180);
    move(200, 230);
    move(400, 260);
    up(400, 260);
    expect(outlines()).toEqual(['image 100,200', 'path 300,200']);
    await ctrlD(scroller());
    await waitFor(() => expect(outlines()).toEqual(['image 110,210', 'path 310,210']));
    expect(edits).toHaveLength(1);
    expect(status()).toBe('Duplicated 2 items.');
    // Never as a cut.
    expect(copies[0]![1]).toBeFalsy();
  });

  it.each([
    ['Text run', 110, 105, 'run 110,110'],
    ['Image', 150, 220, 'image 110,210'],
    ['Shape', 320, 220, 'path 310,210'],
  ])('copies from the button of the “%s” toolbar', async (name, x, y, copy) => {
    const { click, getByRole, outlines, scroller } = await open([hello, photo, box]);
    click(x, y);
    const button = within(getByRole('toolbar', { name })).getByRole('button', { name: 'Duplicate' });
    await act(async () => void fireEvent.click(button));
    await waitFor(() => expect(outlines()).toEqual([copy]));
    // As its siblings do: the arrows go on with the copy.
    expect(document.activeElement).toBe(scroller());
  });

  it('copies from the status row, whose button keeps the focus and copies again', async () => {
    const { click, rowButton, outlines, edits } = await open([hello]);
    expect(rowButton().getAttribute('aria-disabled')).toBe('true');
    fireEvent.click(rowButton());
    expect(edits).toEqual([]);
    click(110, 105);
    expect(rowButton().getAttribute('aria-disabled')).toBeNull();
    rowButton().focus();
    await act(async () => void fireEvent.click(rowButton()));
    await waitFor(() => expect(outlines()).toEqual(['run 110,110']));
    expect(document.activeElement).toBe(rowButton());
    await act(async () => void fireEvent.click(rowButton()));
    await waitFor(() => expect(outlines()).toEqual(['run 120,120']));
  });

  it('gives the focus back where the key was pressed, or to the pages when that toolbar is gone', async () => {
    const { click, getByRole, outlines, scroller } = await open([hello]);
    click(110, 105);
    const copy = within(getByRole('group', { name: 'Clipboard' })).getByRole('button', { name: 'Copy' });
    copy.focus();
    await ctrlD(copy);
    await waitFor(() => expect(outlines()).toEqual(['run 110,110']));
    expect(document.activeElement).toBe(copy);

    click(105, 103);
    const edit = getByRole('button', { name: 'Edit text' });
    edit.focus();
    await ctrlD(edit);
    await waitFor(() => expect(outlines()).toEqual(['run 110,110']));
    await waitFor(() => expect(document.activeElement).toBe(scroller()));
  });

  it('makes one copy however long the key is held, or pressed again before the first lands', async () => {
    const { wait, land } = gate();
    const { engine } = pastingEngine([hello]);
    let asked = 0;
    const { click, scroller, edits, outlines } = await open([hello], {
      copyContentSelection: async () => {
        asked++;
        await wait();
        return engine.copyContentSelection(1, 0, { runIds: [1], imageIds: [], pathIds: [] });
      },
      applyEdit: async (_handle, edit) => {
        edits.push(edit);
        throw new Error('not this time');
      },
    });
    click(110, 105);
    fireEvent.keyDown(scroller(), { key: 'd', ctrlKey: true });
    fireEvent.keyDown(scroller(), { key: 'd', ctrlKey: true });
    // Held, or too soon: still not the browser's bookmark.
    expect(await ctrlD(scroller(), { repeat: true })).toBe(true);
    expect(await ctrlD(scroller())).toBe(true);
    await land();
    expect(asked).toBe(1);
    expect(edits).toHaveLength(1);
    // Refused: the original is still selected.
    expect(outlines()).toEqual(['run 100,100']);
  });

  it.each([
    ['the copy', { copyContentSelection: async () => Promise.reject(new Error('this text cannot be copied')) }, 'This text cannot be copied'],
    ['the paste', { applyEdit: async () => Promise.reject(new Error('this page cannot be edited')) }, 'this page cannot be edited'],
  ])('says why when the core refuses %s, and keeps the original selected', async (_step, overrides, said) => {
    const { click, scroller, getByRole, outlines, status } = await open([photo], overrides);
    click(150, 220);
    await ctrlD(scroller());
    expect(getByRole('alert').textContent).toContain(said);
    expect(outlines()).toEqual(['image 100,200']);
    expect(status()).toBe('Image selected on page 1.');
  });

  it('leaves the key to the browser with nothing selected, in a text field and behind a dialog', async () => {
    const { click, scroller, getByLabelText, edits, container } = await open([hello]);
    expect(await ctrlD(scroller())).toBe(false);
    click(110, 105);
    expect(await ctrlD(getByLabelText('Beside the editor'))).toBe(false);
    const dialog = container.appendChild(document.createElement('div'));
    dialog.setAttribute('aria-modal', 'true');
    expect(await ctrlD(scroller())).toBe(false);
    dialog.remove();
    expect(edits).toEqual([]);
  });

  it('does nothing while a retype box is open, and keeps what is typed', async () => {
    const { click, scroller, getByRole, getByLabelText, copies } = await open([hello]);
    click(110, 105);
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Edit text' })));
    const field = getByLabelText('Edit text “Hello”') as HTMLInputElement;
    fireEvent.change(field, { target: { value: 'Hello there' } });
    // Typed into: the browser's. Pressed elsewhere: taken, and nothing done.
    expect(await ctrlD(field)).toBe(false);
    await ctrlD(scroller());
    expect(copies).toEqual([]);
    expect(field.isConnected).toBe(true);
    expect(field.value).toBe('Hello there');
  });

  it('does nothing while the selection is being dragged, which goes on', async () => {
    const { click, down, move, up, scroller, copies, edits } = await open([photo]);
    click(150, 220);
    down(150, 220);
    move(180, 240);
    await ctrlD(scroller());
    expect(copies).toEqual([]);
    await act(async () => void up(180, 240));
    expect(edits).toMatchObject([{ kind: 'moveImage', dx: expect.closeTo(30), dy: expect.closeTo(20) }]);
  });

  it('leaves the original selected when it is being dragged as the copy lands, and the drag moves it', async () => {
    const { wait, land } = gate();
    const { engine, edits } = pastingEngine([photo]);
    const { click, down, move, up, scroller, outlines, status, ready } = await open([photo], slowCopies(engine, wait));
    click(150, 220);
    await ctrlD(scroller());
    down(150, 220);
    move(180, 240);
    await land();
    await ready();
    expect(outlines()).toEqual(['image 100,200']);
    expect(status()).toBe('Image selected on page 1.');
    await act(async () => void up(180, 240));
    expect(edits.map(({ kind }) => kind)).toEqual(['pasteContent', 'moveImage']);
    expect(edits[1]).toMatchObject({ dx: expect.closeTo(30), dy: expect.closeTo(20) });
  });

  it('keeps what was selected while the copy was being read, and says nothing over it', async () => {
    const { wait, land } = gate();
    const { engine, edits } = pastingEngine([hello, photo]);
    const { click, scroller, outlines, status, ready } = await open([hello, photo], slowCopies(engine, wait));
    click(110, 105);
    await ctrlD(scroller());
    click(150, 220);
    await land();
    await ready();
    expect(edits).toHaveLength(1);
    await waitFor(() => expect(outlines()).toEqual(['image 100,200']));
    expect(status()).toBe('Image selected on page 1.');
  });

  it('selects the copy with a second press held on its button, whose click copies nothing more', async () => {
    const { wait, land } = gate();
    const { engine, edits, copies } = pastingEngine([hello]);
    const { click, rowButton, outlines, status } = await open([hello], slowCopies(engine, wait));
    click(110, 105);
    const press = { pointerId: 1, button: 0, isPrimary: true };
    fireEvent.pointerDown(rowButton(), { ...press, buttons: 1 });
    fireEvent.pointerUp(rowButton(), { ...press, buttons: 0 });
    await act(async () => void fireEvent.click(rowButton()));
    fireEvent.pointerDown(rowButton(), { ...press, buttons: 1 });
    await land();
    await waitFor(() => expect(outlines()).toEqual(['run 110,110']));
    expect(status()).toBe('Duplicated 1 item.');
    fireEvent.pointerUp(rowButton(), { ...press, buttons: 0 });
    await act(async () => void fireEvent.click(rowButton()));
    expect(copies).toHaveLength(1);
    expect(edits).toHaveLength(1);

    // A press begun now goes on from the copy, and so does a click with no press (a screen reader's).
    fireEvent.pointerDown(rowButton(), { ...press, buttons: 1 });
    fireEvent.pointerUp(rowButton(), { ...press, buttons: 0 });
    await act(async () => void fireEvent.click(rowButton()));
    await land();
    await waitFor(() => expect(outlines()).toEqual(['run 120,120']));
    await act(async () => void fireEvent.click(rowButton()));
    await land();
    await waitFor(() => expect(outlines()).toEqual(['run 130,130']));
  });

  it('selects the copy while a scrollbar is held', async () => {
    const { wait, land } = gate();
    const { engine } = pastingEngine([photo]);
    const { click, scroller, outlines, status } = await open([photo], slowCopies(engine, wait));
    click(150, 220);
    await ctrlD(scroller());
    fireEvent.pointerDown(scroller(), { pointerId: 1, button: 0, buttons: 1, isPrimary: true });
    fireEvent.pointerMove(scroller(), { pointerId: 1, button: -1, buttons: 1, isPrimary: true });
    await land();
    await waitFor(() => expect(outlines()).toEqual(['image 110,210']));
    expect(status()).toBe('Duplicated 1 item.');
  });

  it('does nothing while a handle of the selection is held', async () => {
    const { click, scroller, container, copies, outlines } = await open([photo]);
    click(150, 220);
    const handle = container.querySelector<HTMLElement>('.content-layer .image-edit__handle')!;
    const press = { pointerId: 1, button: 0, buttons: 1, isPrimary: true };
    fireEvent.pointerDown(handle, press);
    await ctrlD(scroller());
    expect(copies).toEqual([]);
    fireEvent.pointerUp(handle, { ...press, buttons: 0 });
    await ctrlD(scroller());
    await waitFor(() => expect(outlines()).toEqual(['image 110,210']));
  });

  it('says nothing once the mode was left, not even when it is turned on again', async () => {
    const { wait, land } = gate();
    const { engine, edits } = pastingEngine([hello]);
    const { click, scroller, getByRole, status, ready } = await open([hello], slowCopies(engine, wait));
    const hint = status();
    click(110, 105);
    await ctrlD(scroller());
    fireEvent.click(getByRole('button', { name: 'Done' }));
    await land();
    expect(edits).toHaveLength(1);
    fireEvent.click(getByRole('button', { name: 'Turn it on' }));
    await ready();
    expect(status()).toBe(hint);
  });

  it.each([
    ['Duplicate', 'pasteContent'],
    ['Cut', 'removeContentSelection'],
  ])('has a save wait for a %s whose copy is still being read', async (name, kind) => {
    const { wait, land } = gate();
    const { engine, edits } = pastingEngine([hello]);
    const { click, getByRole } = await open([hello], slowCopies(engine, wait));
    click(110, 105);
    const row = within(getByRole('group', { name: 'Edit content' }));
    await act(async () => void fireEvent.click(row.getByRole('button', { name })));
    let written: string[] | null = null;
    await act(async () => void settle().then(() => (written = edits.map((edit) => edit.kind))));
    expect(written).toBeNull();
    await land();
    await waitFor(() => expect(written).toEqual([kind]));
  });

  it('asks nothing more once the document is closed', async () => {
    const { wait, land } = gate();
    const { engine, edits } = pastingEngine([hello]);
    const { click, scroller, unmount } = await open([hello], slowCopies(engine, wait));
    click(110, 105);
    await ctrlD(scroller());
    unmount();
    await land();
    expect(edits).toEqual([]);
  });
});
