// Pasting a picture with Ctrl+V: a stamp while reading, a picture of the
// page in "Edit content"; where it goes, what is selected, which clipboard
// wins and when a paste is left alone. A small in-memory engine stands in
// for the core.

import { act, cleanup, createEvent, fireEvent, render, waitFor, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Annotation, ContentClip, ContentImage, Edit, EditedDocument, Engine, PagePoint, PageSize } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { ContentClipContext, type ClipStore } from '../content/clipStore';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext, SaveWaitsForEditsContext } from '../save/MarkDirtyContext';
import { DocumentViewer } from './DocumentViewer';

const pages: PageSize[] = [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }];
const PNG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const png = () => new File([new Uint8Array(PNG)], 'image.png', { type: 'image/png' });
const photo: ContentImage = { kind: 'image', id: 1, pageIndex: 0, pending: false, inline: false, rect: { left: 20, top: 20, width: 40, height: 40 } };
const clip: ContentClip = { pdf: new Uint8Array(), bbox: [20, 732, 40, 40], rect: photo.rect, fromEncrypted: false };

const info = (allowed: boolean): OpenDocument['info'] => ({
  pageCount: 1,
  pages,
  pageIds: [0],
  textExtractionAllowed: true,
  documentAssemblyAllowed: true,
  blocks: [],
  importRefusal: null,
  annotationEditingAllowed: allowed,
  formFillAllowed: true,
  printAllowed: true,
});

function memoryEngine(allowed: boolean) {
  let annotations: readonly Annotation[] = [];
  let images: readonly ContentImage[] = [photo];
  let nextId = 5;
  const past: [readonly Annotation[], readonly ContentImage[]][] = [];
  const answer = (addedAnnotationId: number | null) =>
    ({ info: info(allowed), canUndo: past.length > 0, canRedo: false, annotations, addedAnnotationId, formFields: [], paintRevision: nextId }) as unknown as EditedDocument;
  const edits: Edit[] = [];
  const engine = {
    renderPage: async () => ({ width: 1, height: 1, rgba: new Uint8ClampedArray(4) }),
    readPageContent: async () => ({ runs: [], images, paths: [] }),
    checkImageReplacement: async () => {},
    stampPlacement: async (_handle: number, _page: number, _image: Uint8Array, at: PagePoint) => ({ left: at.x, top: at.y, width: 144, height: 72 }),
    applyEdit: async (_handle: number, edit: Edit) => {
      edits.push(edit);
      past.push([annotations, images]);
      const id = nextId++;
      if (edit.kind === 'addStamp') annotations = [...annotations, { id, pageIndex: 0, kind: 'stamp', rect: edit.rect }];
      if (edit.kind === 'insertImage') images = [...images, { ...photo, id, pending: true, rect: { left: edit.at.x, top: edit.at.y, width: 144, height: 72 } }];
      if (edit.kind === 'removeContentSelection') images = images.filter((image) => !edit.members.imageIds.includes(image.id));
      if (edit.kind === 'removeAnnotation') annotations = annotations.filter((annotation) => annotation.id !== edit.id);
      return answer(edit.kind === 'addStamp' ? id : null);
    },
    undo: async () => {
      nextId++;
      [annotations, images] = past.pop()!;
      return answer(null);
    },
  } satisfies Partial<Engine>;
  return { engine, edits, now: () => ({ stamps: annotations, images }) };
}

/** What a save waits for, as the viewer handed it over (see `useSave`). */
let settle: () => Promise<unknown> = async () => {};
const waitForEdits = (settled: () => Promise<unknown>) => {
  settle = settled;
  return () => {};
};

function open({ editing = false, allowed = true, held = null as ContentClip | null, newer = false, overrides = {} as Partial<Engine> } = {}) {
  const { engine, edits, now } = memoryEngine(allowed);
  const store: ClipStore = { clip: held, keep: vi.fn(), textWritten: vi.fn(), pictureIsNewer: () => newer };
  const onStampImage = vi.fn();
  const fake = fakeEngine({ ...engine, ...overrides });
  function Host() {
    const [document, setDocument] = useState<OpenDocument>({ name: 'a.pdf', info: info(allowed), handle: 1, generation: 1, annotations: [], canUndo: false, canRedo: false });
    return (
      <MarkDirtyContext.Provider value={() => {}}>
        <SaveWaitsForEditsContext.Provider value={waitForEdits}>
        <ContentClipContext.Provider value={store}>
          <input aria-label="A field" />
          <DocumentViewer
            engine={fake}
            document={document}
            contentEditing={editing}
            mode={editing ? 'edit' : 'annotate'}
            onEdited={(_handle, edited) => {
              setDocument((shown) => ({ ...shown, ...edited }));
              return true;
            }}
            onStampImage={onStampImage}
          />
        </ContentClipContext.Provider>
        </SaveWaitsForEditsContext.Provider>
      </MarkDirtyContext.Provider>
    );
  }
  const view = render(<Host />);
  const scroller = () => view.getByLabelText('Pages');
  const toolbar = () => view.queryByRole('toolbar', { name: 'Annotation' });
  const ready = () => waitFor(() => expect(view.container.querySelector<HTMLElement>('.content-layer')!.dataset.state).toBe('ready'));
  return { ...view, edits, now, onStampImage, scroller, toolbar, ready };
}

/** Pastes `files` with `element` focused; whether the browser's own paste was prevented. */
async function paste(element: HTMLElement, ...files: File[]): Promise<boolean> {
  element.focus();
  const event = createEvent.paste(element, { clipboardData: { files, getData: () => '' } });
  await act(async () => {
    fireEvent(element, event);
  });
  return event.defaultPrevented;
}

/** An engine method that answers only once the test lets it. */
function gate() {
  const waiting: (() => void)[] = [];
  return { wait: () => new Promise<void>((resolve) => waiting.push(resolve)), open: () => act(async () => waiting.splice(0).forEach((go) => go())) };
}

beforeAll(() => {
  HTMLDialogElement.prototype.showModal ??= function (this: HTMLDialogElement) {
    this.setAttribute('open', '');
  };
  HTMLDialogElement.prototype.close ??= function (this: HTMLDialogElement) {
    this.removeAttribute('open');
  };
});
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

describe('pasting a picture', () => {
  it('stamps it in the middle of what is seen, selected, its image kept and the focus where it was', async () => {
    const { edits, scroller, toolbar, onStampImage } = open();
    expect(await paste(scroller(), png())).toBe(true);
    await waitFor(() => expect(toolbar()).not.toBeNull());
    expect(edits).toHaveLength(1);
    const [edit] = edits as [Extract<Edit, { kind: 'addStamp' }>];
    expect(edit.kind).toBe('addStamp');
    // 584 px of the page are seen, 16 px below the top of the view: 438 pt.
    expect(edit.rect.left).toBeCloseTo(306 - 72);
    expect(edit.rect.top).toBeCloseTo(219 - 36);
    expect(onStampImage).toHaveBeenCalledWith(1, 5, expect.stringMatching(/^data:image\/png;base64,/));
    expect(document.activeElement).toBe(scroller());
  });

  it('makes it a picture of the page in "Edit content", selected there', async () => {
    const { edits, scroller, ready, getByRole } = open({ editing: true });
    await ready();
    await paste(scroller(), png());
    await waitFor(() => expect(within(getByRole('group', { name: 'Edit content' })).getByRole('status').textContent).toBe('Image selected on page 1.'));
    expect(edits).toEqual([expect.objectContaining({ kind: 'insertImage', page: 0, at: { x: expect.closeTo(234), y: expect.closeTo(183) } })]);
  });

  it.each([false, true])('puts in each of two pasted while a step runs, once and apart (Edit content: %s)', async (editing) => {
    const placing = gate();
    const { edits, scroller, ready } = open({
      editing,
      overrides: {
        stampPlacement: async (_handle, _page, _image, at) => {
          await placing.wait();
          return { left: at.x, top: at.y, width: 144, height: 72 };
        },
      },
    });
    if (editing) await ready();
    await paste(scroller(), png());
    await paste(scroller(), png());
    expect(edits).toEqual([]);
    await waitFor(async () => {
      await placing.open();
      expect(edits).toHaveLength(2);
    });
    await act(async () => {});
    expect(edits).toHaveLength(2);
    const [first, second] = edits.map((edit) => (edit.kind === 'addStamp' ? edit.rect.left : edit.kind === 'insertImage' ? edit.at.x : NaN));
    expect(second! - first!).toBeCloseTo(10);
  });

  it('pastes one picture for a key held down', async () => {
    const { edits, scroller, toolbar } = open();
    fireEvent.keyDown(scroller(), { key: 'v', ctrlKey: true });
    await paste(scroller(), png());
    fireEvent.keyDown(scroller(), { key: 'v', ctrlKey: true, repeat: true });
    await paste(scroller(), png());
    fireEvent.keyUp(scroller(), { key: 'v', ctrlKey: true });
    await waitFor(() => expect(toolbar()).not.toBeNull());
    expect(edits).toHaveLength(1);
  });

  it.each([false, true])('is a step from the key on: a save waits for it while its file is read, and an undo takes it back (Edit content: %s)', async (editing) => {
    const { edits, now, scroller, ready } = open({ editing });
    if (editing) await ready();
    const count = () => (editing ? now().images.length - 1 : now().stamps.length);
    await paste(scroller(), png());
    await waitFor(() => expect(count()).toBe(1));

    const reading = gate();
    const slow = png();
    slow.arrayBuffer = async () => (await reading.wait(), new Uint8Array(PNG).buffer);
    await paste(scroller(), slow);
    let saved = false;
    void settle().then(() => (saved = true));
    fireEvent.keyDown(scroller(), { key: 'z', ctrlKey: true });
    await act(async () => new Promise((resolve) => setTimeout(resolve, 20)));
    expect(saved).toBe(false);
    expect(count()).toBe(1);
    await reading.open();
    await waitFor(() => expect(edits).toHaveLength(2));
    // The undo was for the second, and took no other back.
    await waitFor(() => expect(count()).toBe(1));
    expect(saved).toBe(true);
  });

  it.each([false, true])('goes back to the middle once the one pasted there is undone (Edit content: %s)', async (editing) => {
    const { edits, now, scroller, ready } = open({ editing });
    if (editing) await ready();
    const lefts = () => edits.map((edit) => Math.round(edit.kind === 'addStamp' ? edit.rect.left : edit.kind === 'insertImage' ? edit.at.x : NaN));
    await paste(scroller(), png());
    await waitFor(() => expect(edits).toHaveLength(1));
    fireEvent.keyDown(scroller(), { key: 'z', ctrlKey: true });
    await waitFor(() => expect(editing ? now().images : [photo, ...now().stamps]).toHaveLength(1));
    await paste(scroller(), png());
    await paste(scroller(), png());
    await waitFor(() => expect(lefts()).toEqual([234, 234, 244]));
  });

  it('says each stamp pasted', async () => {
    const { scroller, findByText } = open();
    await paste(scroller(), png());
    const said = await findByText('Image pasted on page 1.');
    expect(said.closest('[aria-live="polite"]')).not.toBeNull();
    // Heard: the region was there before its words.
    expect(said.closest('.annotation-toolbar')).toBeNull();
  });

  it('takes neither the selection nor the tool from a user who went on', async () => {
    const placing = gate();
    const { now, scroller, toolbar, getByRole, getByLabelText, container } = open({
      overrides: { stampPlacement: async (_handle, _page, _image, at) => (await placing.wait(), { left: at.x, top: at.y, width: 144, height: 72 }) },
    });
    const land = async (count: number) => {
      await waitFor(async () => {
        await placing.open();
        expect(now().stamps).toHaveLength(count);
      });
      await act(async () => {});
    };
    // A tool armed meanwhile stays armed (an image picked arms its own while a step runs).
    await paste(scroller(), png());
    fireEvent.change(getByLabelText('Stamp image'), { target: { files: [png()] } });
    await waitFor(() => expect(scroller().dataset.tool).toBe('stamp'));
    await land(1);
    expect(scroller().dataset.tool).toBe('stamp');
    expect(toolbar()).toBeNull();

    // The one selected, with a dialog open on it, stays so.
    fireEvent.click(getByRole('button', { name: 'Select' }));
    const target = container.querySelector<HTMLElement>('.annotation-target')!;
    const at = { pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX: 420, clientY: 300 };
    fireEvent.pointerDown(target, at);
    fireEvent.pointerUp(target, { ...at, buttons: 0 });
    await waitFor(() => expect(toolbar()).not.toBeNull());
    await paste(scroller(), png());
    fireEvent.click(within(toolbar()!).getByRole('button', { name: 'Move to…' }));
    const field = getByRole('dialog').querySelector('input')!;
    fireEvent.change(field, { target: { value: '77' } });
    await land(2);
    expect(getByRole('dialog').querySelector('input')!.value).toBe('77');

    // Being dragged, too.
    fireEvent.click(within(getByRole('dialog')).getByRole('button', { name: 'Cancel' }));
    await paste(scroller(), png());
    fireEvent.pointerDown(container.querySelector('.annotation-target')!, at);
    await land(3);
    const pressed = [...container.querySelectorAll('.annotation-target')].map((each) => each.getAttribute('aria-pressed'));
    expect(pressed).toEqual(['true', 'false', 'false']);
  });

  it('leaves text, and a paste into a text field, to the browser', async () => {
    const { edits, scroller, getByLabelText } = open();
    expect(await paste(scroller())).toBe(false);
    expect(await paste(getByLabelText('A field'), png())).toBe(false);
    expect(edits).toEqual([]);
  });

  it('says why a file is refused, a damaged picture in the core’s words', async () => {
    const { edits, scroller, findByRole, getByRole } = open({
      overrides: { stampPlacement: async () => Promise.reject(new Error('the image is damaged')) },
    });
    await paste(scroller(), new File(['RIFF'], 'a.webp', { type: 'image/webp' }));
    expect((await findByRole('alert')).textContent).toBe('Only PNG and JPEG images can be added to a page.');
    await paste(scroller(), png());
    await waitFor(() => expect(getByRole('alert').textContent).toBe('The image is damaged.'));
    expect(edits).toEqual([]);
  });

  it('gives up on a file that does not answer, says so, and lets go of what waits behind it', async () => {
    const { edits, scroller, findByText } = open();
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    let answer: (bytes: ArrayBuffer) => void = () => {};
    const away = png();
    away.arrayBuffer = () => new Promise((resolve) => (answer = resolve));
    let saved = false;
    try {
      await paste(scroller(), away);
      void settle().then(() => (saved = true));
      await act(async () => vi.advanceTimersByTimeAsync(9_000));
      expect(saved).toBe(false);
      await act(async () => vi.advanceTimersByTimeAsync(2_000));
    } finally {
      vi.useRealTimers();
    }
    expect(saved).toBe(true);
    await findByText('The image could not be read. Nothing was added.');
    await act(async () => answer(new Uint8Array(PNG).buffer));
    expect(edits).toEqual([]);
  });

  it('adds nothing to a document that forbids annotations, and says so', async () => {
    const { edits, scroller, findByText } = open({ allowed: false });
    await paste(scroller(), png());
    await findByText('This PDF does not allow annotations, so the image was not added.');
    expect(edits).toEqual([]);
  });
});

describe('a picture and a content clip', () => {
  /** Ctrl+V as a browser gives it: the paste event only when the key was left to it. */
  async function press(element: HTMLElement, ...files: File[]) {
    element.focus();
    if (fireEvent.keyDown(element, { key: 'v', ctrlKey: true })) await paste(element, ...files);
    await act(async () => void fireEvent.keyUp(element, { key: 'v', ctrlKey: true }));
  }

  it.each([
    { newer: true, files: [png()], pasted: 'insertImage' },
    { newer: false, files: [png()], pasted: 'pasteContent' },
    { newer: true, files: [], pasted: 'pasteContent' },
    { newer: true, files: [new File(['%PDF'], 'a.pdf', { type: 'application/pdf' })], pasted: 'pasteContent' },
  ])('pastes $pasted (picture newer: $newer, files: $files.length)', async ({ newer, files, pasted }) => {
    const { edits, scroller, ready } = open({ editing: true, held: clip, newer });
    await ready();
    await press(scroller(), ...files);
    await waitFor(() => expect(edits.map(({ kind }) => kind)).toEqual([pasted]));
  });

  it('pastes the clip as the key is let go when the browser gave no paste', async () => {
    const { edits, scroller, ready } = open({ editing: true, held: clip, newer: true });
    await ready();
    fireEvent.keyDown(scroller(), { key: 'v', ctrlKey: true });
    expect(edits).toEqual([]);
    fireEvent.keyUp(scroller(), { key: 'v', ctrlKey: true });
    await waitFor(() => expect(edits.map(({ kind }) => kind)).toEqual(['pasteContent']));
  });

  it('goes in behind a cut still being read, and an undo pressed after it takes it back alone', async () => {
    const reading = gate();
    const { edits, now, scroller, ready, container } = open({
      editing: true,
      overrides: { copyContentSelection: async () => (await reading.wait(), clip) },
    });
    await ready();
    const layer = container.querySelector('.content-layer')!;
    const at = { pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX: 50, clientY: 50 };
    fireEvent.pointerDown(layer, at);
    fireEvent.pointerUp(layer, { ...at, buttons: 0 });
    await waitFor(() => expect(container.querySelector('.content-outline[data-state="selected"]')).not.toBeNull());
    fireEvent.keyDown(scroller(), { key: 'x', ctrlKey: true });
    await paste(scroller(), png());
    fireEvent.keyDown(scroller(), { key: 'z', ctrlKey: true });
    await act(async () => {});
    expect(edits).toEqual([]);
    await reading.open();
    await waitFor(() => expect(edits.map(({ kind }) => kind)).toEqual(['removeContentSelection', 'insertImage']));
    await waitFor(() => expect(now().images).toEqual([]));
  });

  it('goes in before a step on the page chosen after it, with a cut still being read', async () => {
    const reading = gate();
    const { edits, scroller, ready, container, getByRole } = open({
      editing: true,
      overrides: { copyContentSelection: async () => (await reading.wait(), clip) },
    });
    await ready();
    const layer = container.querySelector('.content-layer')!;
    const at = { pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX: 50, clientY: 50 };
    fireEvent.pointerDown(layer, at);
    fireEvent.pointerUp(layer, { ...at, buttons: 0 });
    await waitFor(() => expect(container.querySelector('.content-outline[data-state="selected"]')).not.toBeNull());
    fireEvent.keyDown(scroller(), { key: 'x', ctrlKey: true });
    await paste(scroller(), png());
    const off = { button: 2, pointerId: 1, isPrimary: true, clientX: 400, clientY: 400 };
    fireEvent.pointerDown(layer, off);
    fireEvent.contextMenu(layer, off);
    await act(async () => void fireEvent.click(getByRole('menuitem', { name: 'Rotate page right' })));
    expect(edits).toEqual([]);
    await reading.open();
    await waitFor(() => expect(edits.map(({ kind }) => kind)).toEqual(['removeContentSelection', 'insertImage', 'rotate']));
  });

  it('is a stamp outside "Edit content", whatever the clip', async () => {
    const { edits, scroller } = open({ held: clip });
    await press(scroller(), png());
    await waitFor(() => expect(edits.map(({ kind }) => kind)).toEqual(['addStamp']));
  });
});
