// Duplicating the selected annotation in the viewer, from its toolbar and
// with Ctrl+D: what is asked of the engine, what is selected and focused
// afterwards, and when the key is left alone. A small in-memory engine
// stands in for the core.

import { act, cleanup, createEvent, fireEvent, render, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Annotation, Edit, EditedDocument, Engine, PageSize } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { DEFAULT_STROKE } from '../annotations/stroke';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext } from '../save/MarkDirtyContext';
import { DocumentViewer } from './DocumentViewer';

const pages: PageSize[] = Array(2).fill({ widthPt: 612, heightPt: 792, rotationDegrees: 0 });
const box = { left: 100, top: 200, width: 80, height: 40 };
const shape: Annotation = { id: 3, pageIndex: 0, kind: 'shape', rect: box, color: { r: 220, g: 40, b: 40 }, stroke: DEFAULT_STROKE };
const stamp: Annotation = { id: 6, pageIndex: 0, kind: 'stamp', rect: box };

function openDocument(annotations: readonly Annotation[], allowed: boolean): OpenDocument {
  return {
    name: 'a.pdf',
    info: {
      pageCount: pages.length,
      pages,
      pageIds: [0, 1],
      textExtractionAllowed: true,
      documentAssemblyAllowed: true,
      blocks: [],
      importRefusal: null,
      annotationEditingAllowed: allowed,
      formFillAllowed: true,
      printAllowed: true,
    },
    handle: 1,
    generation: 1,
    annotations,
    stampImages: new Map([[6, 'data:image/png;base64,AAAA']]),
    canUndo: false,
    canRedo: false,
  };
}

/** Copies, and undoes the copies, as the core does; ids are never used twice. */
function copyingEngine(initial: readonly Annotation[]) {
  let history: (readonly Annotation[])[] = [initial];
  let nextId = 10;
  const edits: Edit[] = [];
  const answer = (addedAnnotationId: number | null): EditedDocument => ({
    info: openDocument(initial, true).info,
    canUndo: history.length > 1,
    canRedo: false,
    annotations: history.at(-1)!,
    addedAnnotationId,
    formFields: [],
  });
  const engine = {
    renderPage: async () => ({ width: 1, height: 1, rgba: new Uint8ClampedArray(4) }),
    applyEdit: async (_handle: number, edit: Edit) => {
      edits.push(edit);
      if (edit.kind !== 'duplicateAnnotation') throw new Error(`unexpected ${edit.kind}`);
      const original = history.at(-1)!.find(({ id }) => id === edit.id) as Extract<Annotation, { rect: unknown }>;
      const { left, top, width, height } = original.rect;
      const copy = { ...original, id: nextId++, rect: { left: left + edit.dx, top: top + edit.dy, width, height } } as Annotation;
      history = [...history, [...history.at(-1)!, copy]];
      return answer(copy.id);
    },
    undo: async () => {
      history = history.slice(0, -1);
      return answer(null);
    },
  } satisfies Partial<Engine>;
  return { engine, edits };
}

function Host({ engine, initial, onStampImage }: { engine: Engine; initial: OpenDocument; onStampImage: (handle: number, id: number, href: string) => void }) {
  const [document, setDocument] = useState(initial);
  return (
    <MarkDirtyContext.Provider value={() => {}}>
      <input aria-label="Beside the editor" />
      <DocumentViewer
        engine={engine}
        document={document}
        onEdited={(_handle, edited) => {
          setDocument((shown) => ({ ...shown, ...edited }));
          return true;
        }}
        onStampImage={onStampImage}
      />
    </MarkDirtyContext.Provider>
  );
}

function open(annotations: readonly Annotation[], overrides: Partial<Engine> = {}, allowed = true) {
  const { engine, edits } = copyingEngine(annotations);
  const onStampImage = vi.fn();
  const view = render(
    <Host engine={fakeEngine({ ...engine, ...overrides })} initial={openDocument(annotations, allowed)} onStampImage={onStampImage} />,
  );
  const targets = () => [...view.container.querySelectorAll<HTMLElement>('.annotation-target')];
  const toolbar = () => view.queryByRole('toolbar', { name: 'Annotation' });
  const duplicateButton = () => within(toolbar()!).getByRole('button', { name: 'Duplicate' });
  return { ...view, edits, onStampImage, targets, toolbar, duplicateButton };
}

function press(element: Element) {
  const at = { pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX: 150, clientY: 280 };
  fireEvent.pointerDown(element, at);
  fireEvent.pointerUp(element, at);
}

/** Presses Ctrl+D on `element`; whether the browser's own (a bookmark) was prevented. */
async function ctrlD(element: Element, init: { repeat?: boolean } = {}): Promise<boolean> {
  const event = createEvent.keyDown(element, { key: 'd', ctrlKey: true, ...init });
  await act(async () => {
    fireEvent(element, event);
  });
  return event.defaultPrevented;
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

describe('duplicating the selected annotation', () => {
  it('copies it with Ctrl+D, selects and focuses the copy, and says so; again moves on from the copy', async () => {
    const { targets, edits, toolbar } = open([shape]);
    press(targets()[0]!);
    targets()[0]!.focus();
    expect(await ctrlD(targets()[0]!)).toBe(true);

    expect(edits).toEqual([{ kind: 'duplicateAnnotation', id: 3, dx: 10, dy: 10 }]);
    expect(targets().map((target) => target.getAttribute('aria-pressed'))).toEqual(['false', 'true']);
    expect(document.activeElement).toBe(targets()[1]);
    const place = toolbar()!.querySelector('[aria-live="polite"]')!;
    expect(place.textContent).toContain('Annotation duplicated.');
    expect(place.textContent).toContain('Shape at 110, 210 pt');

    expect(await ctrlD(document.activeElement!)).toBe(true);
    expect(edits[1]).toEqual({ kind: 'duplicateAnnotation', id: 10, dx: 10, dy: 10 });
    expect(document.activeElement).toBe(targets()[2]);
  });

  it('copies it from its toolbar, which keeps the focus, and one undo takes only the copy away', async () => {
    const { targets, edits, duplicateButton, getByRole, toolbar } = open([shape]);
    press(targets()[0]!);
    await act(async () => {
      fireEvent.click(duplicateButton());
    });
    expect(edits).toHaveLength(1);
    expect(targets()[1]!.getAttribute('aria-pressed')).toBe('true');
    expect(document.activeElement).toBe(duplicateButton());

    await act(async () => {
      fireEvent.click(getByRole('button', { name: 'Undo' }));
    });
    expect(targets().map((target) => target.dataset.targetId)).toEqual(['3']);
    expect(toolbar()).toBeNull();
  });

  it('gives the copy of a stamp the picture of the original', async () => {
    const { targets, onStampImage } = open([stamp]);
    press(targets()[0]!);
    await ctrlD(targets()[0]!);
    expect(onStampImage).toHaveBeenCalledWith(1, 10, 'data:image/png;base64,AAAA');
  });

  it('makes one copy however long the key is held, or pressed again before the first lands', async () => {
    const { targets, edits } = open([shape]);
    const [body] = targets();
    press(body!);
    fireEvent.keyDown(body!, { key: 'd', ctrlKey: true });
    fireEvent.keyDown(body!, { key: 'd', ctrlKey: true });
    // Held: still not the browser's bookmark.
    expect(await ctrlD(body!, { repeat: true })).toBe(true);
    expect(edits).toHaveLength(1);
  });

  it('leaves the key to the browser with nothing selected, in a text field and behind a dialog', async () => {
    const { targets, edits, getByLabelText, getByRole } = open([shape]);
    expect(await ctrlD(getByLabelText('Pages'))).toBe(false);
    press(targets()[0]!);
    expect(await ctrlD(getByLabelText('Beside the editor'))).toBe(false);
    fireEvent.click(getByRole('button', { name: 'Move to…' }));
    expect(await ctrlD(getByRole('dialog', { name: 'Move to' }))).toBe(false);
    expect(edits).toEqual([]);
  });

  it('says why when the core refuses, and keeps the original selected', async () => {
    const { targets, getByRole } = open([shape], {
      applyEdit: async () => {
        throw new Error('this comment is locked');
      },
    });
    press(targets()[0]!);
    await ctrlD(targets()[0]!);
    expect(getByRole('alert').textContent).toContain('this comment is locked');
    expect(targets()).toHaveLength(1);
    expect(targets()[0]!.getAttribute('aria-pressed')).toBe('true');
  });

  /** An editor whose copies wait for `land`, which lets the oldest one still waiting go in. */
  function openSlow(annotations: readonly Annotation[]) {
    const waiting: (() => void)[] = [];
    const slow = copyingEngine(annotations);
    const view = open(annotations, {
      ...slow.engine,
      applyEdit: async (handle, edit) => {
        await new Promise<void>((resolve) => waiting.push(resolve));
        return slow.engine.applyEdit(handle, edit);
      },
    });
    const land = () => act(async () => waiting.shift()!());
    return { ...view, edits: slow.edits, land };
  }

  it('keeps what was selected while the copy was being made', async () => {
    const { targets, land } = openSlow([shape, stamp]);
    press(targets()[0]!);
    await ctrlD(targets()[0]!);
    press(targets()[1]!);
    await land();
    expect(targets().map((target) => target.getAttribute('aria-pressed'))).toEqual(['false', 'true', 'false']);
  });

  it('copies another annotation while the first copy is still being made', async () => {
    const { targets, edits, land } = openSlow([shape, stamp]);
    press(targets()[0]!);
    await ctrlD(targets()[0]!);
    press(targets()[1]!);
    await ctrlD(targets()[1]!);
    await land();
    await land();
    expect(edits.map((edit) => 'id' in edit && edit.id)).toEqual([3, 6]);
    expect(targets().map((target) => target.getAttribute('aria-pressed'))).toEqual(['false', 'false', 'false', 'true']);
  });

  it('leaves a dialog opened on the original meanwhile as it is, what was typed included', async () => {
    const { targets, land, getByRole } = openSlow([shape]);
    press(targets()[0]!);
    await ctrlD(targets()[0]!);
    fireEvent.click(getByRole('button', { name: 'Move to…' }));
    const left = within(getByRole('dialog', { name: 'Move to' })).getByLabelText('Left (pt)') as HTMLInputElement;
    fireEvent.change(left, { target: { value: '55' } });
    await land();
    expect(targets().map((target) => target.getAttribute('aria-pressed'))).toEqual(['true', 'false']);
    expect(left.isConnected).toBe(true);
    expect(left.value).toBe('55');
  });

  it.each([
    ['a drag', '.annotation-target'],
    ['a resize', '.annotation-handle[data-corner="se"]'],
  ])('leaves the original selected while %s of it is under way, which goes on', async (_name, held) => {
    const { targets, land, container } = openSlow([shape]);
    press(targets()[0]!);
    await ctrlD(targets()[0]!);
    const grip = container.querySelector(held)!;
    const at = (clientX: number) => ({ pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX, clientY: 280 });
    const drawnBox = () => {
      const drawn = container.querySelector('.annotation-layer [data-annotation-id="3"]')!;
      return ['x', 'width'].map((name) => Number(drawn.getAttribute(name))).join();
    };
    const before = drawnBox();
    fireEvent.pointerDown(grip, at(150));
    fireEvent.pointerMove(grip, at(190));
    const moved = drawnBox();
    expect(moved).not.toBe(before);
    await land();
    expect(targets().map((target) => target.getAttribute('aria-pressed'))).toEqual(['true', 'false']);
    expect(grip.isConnected).toBe(true);
    expect(drawnBox()).toBe(moved);

    // Let go of, it holds the selection no longer: the next copy is selected.
    fireEvent.pointerCancel(grip, at(190));
    await ctrlD(targets()[0]!);
    await land();
    expect(targets().map((target) => target.getAttribute('aria-pressed'))).toEqual(['false', 'false', 'true']);
  });

  it('keeps the focus on the stroke dropdown it was asked from', async () => {
    const { targets, getByLabelText } = open([shape]);
    press(targets()[0]!);
    const opacity = getByLabelText('Opacity');
    opacity.focus();
    expect(await ctrlD(opacity)).toBe(true);
    expect(targets()[1]!.getAttribute('aria-pressed')).toBe('true');
    expect(document.activeElement).toBe(getByLabelText('Opacity'));
  });

  it('is not there where the document forbids annotating', async () => {
    const { targets, toolbar, edits, getByLabelText } = open([shape], {}, false);
    expect(targets()).toEqual([]);
    expect(toolbar()).toBeNull();
    expect(await ctrlD(getByLabelText('Pages'))).toBe(false);
    expect(edits).toEqual([]);
  });
});
