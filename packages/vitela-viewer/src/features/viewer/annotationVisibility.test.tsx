// Hiding every annotation in the viewer and what shows them again: the page's
// two layers (pdfium's bitmap, the session's own), what can still be
// selected, and what neither the document nor its history hears of.

import { act, cleanup, fireEvent, render, waitFor, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Annotation, Comment, EditedDocument, Engine, PageSize, RenderedPage, TextSelection } from '@vitela/core';
import { DEFAULT_STROKE } from '../annotations/stroke';
import { AnnotationVisibilityContext, useAnnotationVisibilityStore } from '../annotations/visibilityStore';
import { LayoutSlotsContext } from '../document/layoutSlots';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext } from '../save/MarkDirtyContext';
import { fakeEngine } from '../../test/fakeEngine';
import { DocumentViewer, type ViewerMode } from './DocumentViewer';

const bitmap: RenderedPage = { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };
const pages: PageSize[] = [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }];
const box = { left: 100, top: 50, width: 80, height: 40 };
const shape: Annotation = { id: 3, pageIndex: 0, kind: 'shape', rect: box, color: { r: 220, g: 40, b: 40 }, stroke: DEFAULT_STROKE };
const fileComment: Comment = { pageIndex: 0, rect: { ...box, top: 400 }, contents: 'from the file', author: null, date: null, annotationId: null };
const word: TextSelection = { text: 'word', rects: new Float32Array([72, 100, 40, 18]) };
const PNG = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])], 'a.png', { type: 'image/png' });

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
  annotations: [shape],
  canUndo: true,
  canRedo: true,
};

async function open(overrides: Partial<Engine> = {}) {
  const answer: EditedDocument = {
    info: { ...doc.info },
    canUndo: true,
    canRedo: true,
    annotations: [shape],
    addedAnnotationId: 9,
    formFields: [],
  };
  const renders: (boolean | undefined)[] = [];
  const applyEdit = vi.fn(async () => answer);
  const markDirty = vi.fn();
  const engine = fakeEngine({
    renderPage: async (_document, _index, _dpi, options) => {
      // The rail's thumbnails ask for no options.
      if (options) renders.push(options.hideAnnotations);
      return bitmap;
    },
    comments: async () => [fileComment],
    selectWord: async () => word,
    selectText: async () => word,
    stampPlacement: async () => box,
    applyEdit,
    undo: async () => answer,
    redo: async () => answer,
    ...overrides,
  });
  const status = document.createElement('div');
  document.body.append(status);
  function Host({ mounted, mode }: { readonly mounted: boolean; readonly mode?: ViewerMode }) {
    const [shown, setShown] = useState(doc);
    return (
      <AnnotationVisibilityContext.Provider value={useAnnotationVisibilityStore()}>
        <LayoutSlotsContext.Provider value={{ toolbar: null, status }}>
          <MarkDirtyContext.Provider value={markDirty}>
            {mounted && (
              <DocumentViewer
                engine={engine}
                document={shown}
                mode={mode}
                onEdited={(_handle, edited) => {
                  setShown((before) => ({ ...before, ...edited }));
                  return true;
                }}
                onStampImage={() => {}}
              />
            )}
          </MarkDirtyContext.Provider>
        </LayoutSlotsContext.Provider>
      </AnnotationVisibilityContext.Provider>
    );
  }
  const view = render(<Host mounted />);
  await act(async () => {});
  const button = (name: string) => view.getByRole('button', { name });
  const click = (name: string) =>
    act(async () => {
      fireEvent.click(button(name));
    });
  const slot = () => view.container.querySelector<HTMLElement>('.page-slot')!;
  return {
    ...view,
    status,
    renders,
    applyEdit,
    markDirty,
    button,
    click,
    slot,
    toggle: () => click('Show annotations'),
    /** Whether the toggle, both layers and the status bar all say annotations are shown (or all that they are not). */
    shown: () => {
      const says = [
        button('Show annotations').getAttribute('aria-pressed') === 'true',
        renders.at(-1) === false,
        slot().querySelector('.annotation-layer [data-kind="shape"]') !== null,
        !status.textContent!.includes('Annotations hidden'),
      ];
      expect(new Set(says).size, JSON.stringify(says)).toBe(1);
      return says[0];
    },
    setMode: (mode: ViewerMode) => act(async () => view.rerender(<Host mounted mode={mode} />)),
    remount: async () => {
      view.rerender(<Host mounted={false} />);
      view.rerender(<Host mounted />);
      await act(async () => {});
    },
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
  document.body.replaceChildren();
});

describe('hiding annotations', () => {
  it('has its toggle right after Comments, and none in the bar above the pages', async () => {
    const view = await open();
    const buttons = within(view.getByRole('toolbar', { name: 'Annotations' })).getAllByRole('button');
    expect(buttons.map((button) => button.getAttribute('aria-label') ?? button.textContent)).toEqual([
      'Previous annotation',
      'Next annotation',
      'Comments',
      'Show annotations',
    ]);
    expect(view.getAllByRole('button', { name: 'Show annotations' })).toHaveLength(1);
  });

  it('takes both layers off the page and brings them back, and the document hears nothing', async () => {
    const view = await open();
    expect(view.shown()).toBe(true);
    await view.toggle();
    expect(view.shown()).toBe(false);
    await view.toggle();
    expect(view.shown()).toBe(true);
    expect(view.renders).toEqual([false, true, false]);
    expect(view.applyEdit).not.toHaveBeenCalled();
    expect(view.markDirty).not.toHaveBeenCalled();
  });

  it('lets the selected annotation go, and leaves none to select or focus', async () => {
    const view = await open();
    await view.click('Previous annotation');
    expect(view.getByRole('toolbar', { name: 'Annotation' })).toBeTruthy();
    await view.toggle();
    expect(view.queryByRole('toolbar', { name: 'Annotation' })).toBeNull();
    expect(view.container.querySelector('.annotation-edit-layer')).toBeNull();
    // A press selects text.
    expect(view.slot().querySelector('.text-layer')!.getAttribute('data-selectable')).toBe('true');
    await view.toggle();
    expect(view.button('Shape on page 1').getAttribute('aria-pressed')).toBe('false');
  });

  it('puts an armed tool down, and takes a marked file comment’s ring away', async () => {
    const view = await open();
    await view.click('Ink');
    await view.toggle();
    expect(view.shown()).toBe(false);
    expect(view.button('Ink').getAttribute('aria-pressed')).toBe('false');
    expect(view.slot().querySelector('.drawing-layer')).toBeNull();

    await view.toggle();
    await view.click('Next annotation');
    expect(view.container.querySelector('.annotation-ring')).not.toBeNull();
    await view.toggle();
    expect(view.container.querySelector('.annotation-ring')).toBeNull();
    await view.toggle();
    expect(view.container.querySelector('.annotation-ring')).toBeNull();
  });

  it('outlives the viewer: a trip to Organize keeps it', async () => {
    const view = await open();
    await view.toggle();
    await view.remount();
    expect(view.shown()).toBe(false);
  });

  it('stays through an undo and a redo', async () => {
    const view = await open();
    await view.toggle();
    await view.click('Undo');
    await view.click('Redo');
    expect(view.shown()).toBe(false);
  });
});

describe('what shows hidden annotations again', () => {
  it.each(['Ink', 'Shape', 'Note', 'Free text'])('arming %s, but not Select', async (tool) => {
    const view = await open();
    await view.toggle();
    await view.click('Select');
    expect(view.shown()).toBe(false);
    await view.click(tool);
    expect(view.shown()).toBe(true);
    expect(view.button(tool).getAttribute('aria-pressed')).toBe('true');
  });

  it('an image picked to stamp, once it is armed; not one that is no image', async () => {
    const view = await open();
    await view.toggle();
    const picker = view.getByLabelText('Stamp image');
    await act(async () => {
      fireEvent.change(picker, { target: { files: [new File(['text'], 'a.png', { type: 'image/png' })] } });
    });
    await waitFor(() => expect(view.getByRole('alert')).toBeTruthy());
    expect(view.shown()).toBe(false);
    await act(async () => {
      fireEvent.change(picker, { target: { files: [PNG] } });
    });
    await waitFor(() => expect(view.shown()).toBe(true));
  });

  it.each(['edit', 'sign', 'protect'] as const)('the status bar’s button, in %s mode, which leaves the focus on the pages', async (mode) => {
    const view = await open();
    await view.toggle();
    await view.setMode(mode);
    // The toggle is Annotate's; the notice is every mode's.
    expect(view.queryByRole('button', { name: 'Show annotations' })).toBeNull();
    const show = within(view.status).getByRole('button', { name: 'Show hidden annotations' });
    expect(show.textContent).toBe('Show');
    expect(show.title).toBe('Show annotations');
    // Not focused first: Safari does not focus a clicked button.
    await view.click('Show hidden annotations');
    expect(view.status.textContent).not.toContain('Annotations hidden');
    expect(document.activeElement).toBe(view.container.querySelector('.viewer__scroller'));
    await view.setMode('annotate');
    expect(view.shown()).toBe(true);
  });

  it('an image dropped on the page', async () => {
    const view = await open();
    await view.toggle();
    fireEvent.drop(view.slot(), { dataTransfer: { files: [PNG] }, clientX: 100, clientY: 100 });
    await waitFor(() => expect(view.shown()).toBe(true));
    expect(view.applyEdit).toHaveBeenCalledTimes(1);
  });

  it('marking up the selected text', async () => {
    const view = await open();
    await view.toggle();
    fireEvent.doubleClick(view.slot().querySelector('.text-layer')!, { clientX: 100, clientY: 140 });
    const toolbar = await waitFor(() => view.getByRole('toolbar', { name: 'Selection actions' }));
    expect(view.shown()).toBe(false);
    await act(async () => {
      fireEvent.click(within(toolbar).getByRole('button', { name: 'Highlight' }));
    });
    await waitFor(() => expect(view.shown()).toBe(true));
  });

  it('going to the previous (or next) annotation, which is selected', async () => {
    const view = await open();
    await view.toggle();
    await view.click('Previous annotation');
    expect(view.shown()).toBe(true);
    expect(view.button('Shape on page 1').getAttribute('aria-pressed')).toBe('true');
  });

  it('going to a comment of the file, which is ringed', async () => {
    const view = await open();
    await view.click('Comments');
    await view.toggle();
    await act(async () => {
      fireEvent.click(view.container.querySelector('.comment-row__go')!);
    });
    expect(view.shown()).toBe(true);
    expect(view.container.querySelector('.annotation-ring')).not.toBeNull();
  });
});
