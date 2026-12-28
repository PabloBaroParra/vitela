// The place and the size of what is selected in "Edit content", typed in the
// tools panel, and centring it on the page: what the fields show and take,
// what is asked of the engine and when, what is refused, and what is selected,
// said and focused afterwards. A small in-memory engine stands in for the core.

import { act, cleanup, fireEvent, render, waitFor, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EngineError, type ContentImage, type ContentMembers, type ContentPath, type ContentRun, type Edit, type EditedDocument, type Engine, type PageContent } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { LocaleProvider } from '../../i18n/LocaleContext';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext, SaveWaitsForEditsContext } from '../save/MarkDirtyContext';
import { DocumentViewer } from './DocumentViewer';

const SCALE = 96 / 72;
type Item = ContentRun | ContentImage | ContentPath;
const at = (left: number, top: number, width: number, height: number) => ({ pageIndex: 0, pending: false, rect: { left, top, width, height } });
const hello: Item = { kind: 'run', id: 1, ...at(100, 100, 40, 12), fontName: 'F1', fontKind: 'standard14', text: 'Hello', editable: true };
const photo: Item = { kind: 'image', id: 2, ...at(90, 200, 100, 50), inline: false };
const square: Item = { kind: 'path', id: 3, ...at(300, 200, 60, 60), paint: 'fill' };
const rule: Item = { kind: 'path', id: 4, ...at(100, 400, 200, 0), paint: 'stroke' };

const info: OpenDocument['info'] = {
  pageCount: 1,
  pages: [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }],
  pageIds: [0],
  textExtractionAllowed: true,
  documentAssemblyAllowed: true,
  blocks: [],
  importRefusal: null,
  annotationEditingAllowed: true,
  formFillAllowed: true,
  printAllowed: true,
};

/** Moves and resizes its items; with `rewrites`, each step first writes the page anew, which gives them other ids. */
function movingEngine({ rewrites, oblique, more }: { readonly rewrites: boolean; readonly oblique: boolean; readonly more: readonly Item[] }) {
  let states: { readonly items: readonly Item[]; readonly revision: number; readonly base: number }[] = [{ items: [hello, photo, square, rule, ...more], revision: 0, base: 0 }];
  let revision = 0;
  const now = () => states.at(-1)!;
  const edits: Edit[] = [];
  const answer = (more: Partial<EditedDocument> = {}): EditedDocument =>
    ({ info, canUndo: states.length > 1, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [], paintRevision: now().revision, contentBaseGeneration: now().base, ...more }) as EditedDocument;
  const step = (change: (item: Item) => Item['rect']) => {
    const items = now().items.map((item) => ({ ...item, id: item.id + (rewrites ? 10 : 0), rect: change(item) }) as Item);
    states = [...states, { items, revision: ++revision, base: now().base + (rewrites ? 1 : 0) }];
  };
  const shifted = (ids: readonly number[], dx: number, dy: number) => {
    if (ids.some((id) => !now().items.some((item) => item.id === id))) throw new EngineError('UnsupportedOperation', 'the page has no item with that id now');
    step(({ id, rect }) => (ids.includes(id) ? { ...rect, left: rect.left + dx, top: rect.top + dy } : rect));
  };
  const engine = {
    renderPage: async () => ({ width: 1, height: 1, rgba: new Uint8ClampedArray(4) }),
    readPageContent: async (): Promise<PageContent> => ({
      runs: now().items.filter((item) => item.kind === 'run'),
      images: now().items.filter((item) => item.kind === 'image'),
      paths: now().items.filter((item) => item.kind === 'path'),
    }),
    readParagraphBlocks: async () => [],
    textRunLook: async () => null,
    textRunStyle: async () => null,
    textRunFontProgram: async () => null,
    checkImageReplacement: async () => {},
    textOffer: async () => ({ runs: [{ sizePt: 12, color: { r: 0, g: 0, b: 0 }, letterSpacingPt: 0, sizeRefusal: null, colorRefusal: null }], paragraph: null }),
    restackOffer: async () => null,
    cropOffer: async () => ({ refusal: 'CropInline' as const, hidden: { left: 0, top: 0, right: 0, bottom: 0 }, corners: null, least: 0 }),
    transformOffer: async () => ({ refusal: null, angle: 0, oblique }),
    applyEdit: async (_handle: number, edit: Edit) => {
      edits.push(edit);
      if (edit.kind === 'moveImage') shifted([edit.imageId], edit.dx, edit.dy);
      else if (edit.kind === 'movePath') shifted([edit.pathId], edit.dx, edit.dy);
      else if (edit.kind === 'moveTextRun') shifted([edit.runId], edit.dx, edit.dy);
      else if (edit.kind === 'moveContentSelection') shifted([...edit.members.runIds, ...edit.members.imageIds, ...edit.members.pathIds], edit.dx, edit.dy);
      else if (edit.kind === 'resizeImage') step(({ id, rect }) => (id === edit.imageId ? edit.rect : rect));
      else if (edit.kind === 'resizePath') step(({ id, rect }) => (id === edit.pathId ? edit.rect : rect));
      else if (edit.kind === 'setTextStyle') {
        // Twice the size is twice the box.
        step(({ id, rect }) => (edit.members.runIds.includes(id) ? { ...rect, width: rect.width * 2, height: rect.height * 2 } : rect));
        return answer({ styledMembers: edit.members });
      } else if (edit.kind === 'removeImage' || edit.kind === 'removeContentSelection') {
        const gone = edit.kind === 'removeImage' ? [edit.imageId] : edit.members.runIds;
        const items = now().items.filter((item) => !gone.includes(item.id));
        states = [...states, { items, revision: ++revision, base: now().base }];
      } else if (edit.kind === 'giveTextFormat') {
        step(({ rect }) => rect);
        return answer({ styledMembers: edit.members, formatGiven: { changed: true } } as Partial<EditedDocument>);
      } else if (edit.kind === 'restackContent') {
        step(({ rect }) => rect);
        return answer({ restackedMembers: edit.members });
      }
      return answer();
    },
    undo: async () => {
      states = states.slice(0, -1);
      return answer();
    },
  } satisfies Partial<Engine>;
  return { engine, edits, rects: () => now().items.map(({ rect }) => rect) };
}

let settle: () => Promise<unknown> = async () => {};
const waits = (settled: () => Promise<unknown>) => {
  settle = settled;
  return () => {};
};

function Host({ engine }: { readonly engine: Engine }) {
  const [contentEditing, setContentEditing] = useState(true);
  const [document, setDocument] = useState<OpenDocument>({ name: 'a.pdf', info, handle: 1, generation: 1, annotations: [], canUndo: false, canRedo: false });
  return (
    <MarkDirtyContext.Provider value={() => {}}>
      <SaveWaitsForEditsContext.Provider value={waits}>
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
      </SaveWaitsForEditsContext.Provider>
    </MarkDirtyContext.Provider>
  );
}

const NAMES = {
  en: { mode: 'Edit content', card: 'Position and size', keep: 'Keep proportions', horizontal: 'Center horizontally on the page', vertical: 'Center vertically on the page' },
  es: { mode: 'Editar contenido', card: 'Posición y tamaño', keep: 'Mantener proporciones', horizontal: 'Centrar horizontalmente en la página', vertical: 'Centrar verticalmente en la página' },
} as const;
const FIELDS = { X: 0, Y: 1, W: 2, H: 3 } as const;
type Field = keyof typeof FIELDS;

async function open({ locale = 'en' as 'en' | 'es', overrides = {} as Partial<Engine>, rewrites = false, oblique = false, more = [] as readonly Item[] } = {}) {
  const fake = movingEngine({ rewrites, oblique, more });
  const names = NAMES[locale];
  const view = render(
    <LocaleProvider locale={locale}>
      <Host engine={fakeEngine({ ...fake.engine, ...overrides })} />
    </LocaleProvider>,
  );
  const layer = () => view.container.querySelector<HTMLElement>('.content-layer')!;
  await waitFor(() => expect(layer().dataset.state).toBe('ready'));
  const click = (x: number, y: number, more = {}) => {
    const point = (buttons: number) => ({ pointerId: 1, button: 0, buttons, isPrimary: true, clientX: x * SCALE, clientY: y * SCALE, ...more });
    fireEvent.pointerDown(layer(), point(1));
    fireEvent.pointerUp(layer(), point(0));
  };
  const card = () => view.queryByRole('group', { name: names.card });
  const field = (which: Field) => within(card()!).getAllByRole<HTMLInputElement>('textbox')[FIELDS[which]]!;
  const values = () => (['X', 'Y', 'W', 'H'] as const).map((which) => field(which).value).join(' ');
  const type = (which: Field, text: string) => fireEvent.change(field(which), { target: { value: text } });
  const key = (which: Field, name: string) => act(async () => void fireEvent.keyDown(field(which), { key: name }));
  const enter = async (which: Field, text: string) => {
    type(which, text);
    await key(which, 'Enter');
  };
  const button = (way: 'horizontal' | 'vertical') => within(card()!).getByRole('button', { name: names[way] });
  const center = async (way: 'horizontal' | 'vertical') => {
    fireEvent.mouseDown(button(way));
    await act(async () => void fireEvent.click(button(way)));
  };
  const keep = () => within(card()!).queryByRole<HTMLInputElement>('checkbox', { name: names.keep });
  const status = () => within(view.getByRole('group', { name: names.mode })).getByRole('status').textContent;
  const says = (said: string) => waitFor(() => expect(status()).toBe(said));
  /** A press as a browser makes it: the field being typed in is left at once, unless the button keeps it. */
  const press = async (pressed: HTMLElement) => {
    if (fireEvent.mouseDown(pressed)) act(() => pressed.focus());
    await act(async () => void fireEvent.click(pressed));
  };
  const typeIn = (which: Field, text: string) => {
    act(() => field(which).focus());
    type(which, text);
  };
  const selected = () => view.container.querySelectorAll('.content-outline[data-state="selected"]').length;
  const ready = (shown: string) => waitFor(() => expect([values(), field('X').readOnly]).toEqual([shown, false]));
  return { ...view, ...fake, click, card, field, values, type, key, enter, button, center, keep, says, press, typeIn, selected, ready };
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

describe('the position and size of the selected content', () => {
  it('moves and resizes an image, a step each, in proportion until that is let go', async () => {
    const { click, card, enter, ready, edits, keep, says, selected, field } = await open();
    expect(card()).toBeNull();
    click(140, 225);
    await ready('90 200 100 50');
    await enter('X', '72.5');
    await ready('72.5 200 100 50');
    await says('Position changed.');
    await enter('Y', '-10');
    await ready('72.5 -10 100 50');
    expect(keep()!.checked).toBe(true);
    await enter('W', '200');
    await ready('72.5 -10 200 100');
    await says('Size changed.');
    fireEvent.click(keep()!);
    await enter('H', '40');
    await ready('72.5 -10 200 40');
    expect(edits).toEqual([
      { kind: 'moveImage', page: 0, imageId: 2, dx: -17.5, dy: 0 },
      { kind: 'moveImage', page: 0, imageId: 2, dx: 0, dy: -210 },
      { kind: 'resizeImage', page: 0, imageId: 2, rect: { left: 72.5, top: -10, width: 200, height: 100 } },
      { kind: 'resizeImage', page: 0, imageId: 2, rect: { left: 72.5, top: -10, width: 200, height: 40 } },
    ]);
    expect(selected()).toBe(1);
    expect(field('W').getAttribute('aria-label')).toBe('Width, in points');
  });

  it('gives a shape one side alone, and a flat one no other', async () => {
    const { click, enter, ready, keep, field } = await open();
    click(330, 230);
    await ready('300 200 60 60');
    expect(keep()!.checked).toBe(false);
    await enter('W', '90');
    await ready('300 200 90 60');
    click(200, 400);
    await ready('100 400 200 0');
    expect([keep(), field('W').readOnly, field('H').readOnly]).toEqual([null, false, true]);
  });

  it('only moves text, and several items as one', async () => {
    const { click, enter, ready, keep, field, edits, selected } = await open();
    click(110, 105);
    await ready('100 100 40 12');
    expect([keep(), field('W').readOnly, field('H').readOnly]).toEqual([null, true, true]);
    await enter('X', '50');
    await ready('50 100 40 12');
    expect(edits).toEqual([{ kind: 'moveTextRun', page: 0, runId: 1, dx: -50, dy: 0 }]);
    click(140, 225, { shiftKey: true });
    await ready('50 100 140 150');
    await enter('Y', '110');
    await ready('50 110 140 150');
    const members: ContentMembers = { runIds: [1], imageIds: [2], pathIds: [] };
    expect(edits[1]).toEqual({ kind: 'moveContentSelection', page: 0, members, dx: 0, dy: 10 });
    expect([field('W').readOnly, selected()]).toEqual([true, 2]);
  });

  it('centres either way, says when it is there, and keeps the focus on the button', async () => {
    const { click, center, ready, says, button, edits } = await open();
    click(140, 225);
    await ready('90 200 100 50');
    await center('horizontal');
    await ready('256 200 100 50');
    await says('Centered horizontally on the page.');
    expect(document.activeElement).toBe(button('horizontal'));
    await center('horizontal');
    await says('It is already centered that way.');
    expect(edits).toHaveLength(1);
    click(330, 230, { shiftKey: true });
    await ready('256 200 104 60');
    await center('vertical');
    await ready('256 366 104 60');
  });

  for (const rewrites of [false, true]) {
    it(`takes quick presses one after another on the same item${rewrites ? ', though each gives it another name' : ''}`, async () => {
      const { click, button, ready, type, field, rects, edits, selected } = await open({ rewrites });
      click(140, 225);
      await ready('90 200 100 50');
      type('W', '200');
      await act(async () => {
        fireEvent.keyDown(field('W'), { key: 'Enter' });
        fireEvent.click(button('horizontal'));
        fireEvent.click(button('vertical'));
      });
      await ready('206 346 200 100');
      expect(rects()[1]).toEqual({ left: 206, top: 346, width: 200, height: 100 });
      expect([edits.length, selected()]).toEqual([3, 1]);
    });
  }

  it('refuses what is no number, off the page or no size, says it and puts the field back', async () => {
    const { click, enter, ready, edits, findByText } = await open({ locale: 'es' });
    click(140, 225);
    await ready('90 200 100 50');
    for (const [field, text, said] of [
      ['X', 'diez', 'Escribe un número de puntos. Se ha restaurado el campo.'],
      ['Y', '900', 'Ese valor dejaría la selección fuera de la página. Se ha restaurado el campo.'],
      ['H', '1,5', 'El ancho y el alto deben estar entre 4 y 14400 puntos. Se ha restaurado el campo.'],
    ] as const) {
      await enter(field, text);
      expect(await findByText(said)).toBeTruthy();
      await ready('90 200 100 50');
    }
    expect(edits).toEqual([]);
    await enter('X', '12,5');
    await ready('12,5 200 100 50');
  });

  it('takes a value back with Escape, and one typed as it reads is no step', async () => {
    const { click, type, key, enter, ready, edits } = await open();
    click(140, 225);
    await ready('90 200 100 50');
    type('X', '300');
    await key('X', 'Escape');
    await ready('90 200 100 50');
    await enter('X', '90.0');
    await ready('90 200 100 50');
    expect(edits).toEqual([]);
  });

  it('gives what is typed to its own item when another is pressed, and selects that one', async () => {
    const { click, type, ready, edits, rects } = await open();
    click(140, 225);
    await ready('90 200 100 50');
    type('X', '10');
    await act(async () => click(330, 230));
    await ready('300 200 60 60');
    expect(edits).toEqual([{ kind: 'moveImage', page: 0, imageId: 2, dx: -80, dy: 0 }]);
    // Joined to another, the value is still of the one it was typed for.
    type('Y', '250');
    await act(async () => click(110, 105, { shiftKey: true }));
    await ready('100 100 260 210');
    expect(rects()[2]).toEqual({ left: 300, top: 250, width: 60, height: 60 });
  });

  it('moves several items by what was typed when one of others is pressed, and drags from where a value put them', async () => {
    const { click, type, ready, edits, container } = await open();
    click(140, 225);
    click(330, 230, { shiftKey: true });
    await ready('90 200 270 60');
    type('X', '100');
    await act(async () => click(110, 105));
    await ready('100 100 40 12');
    expect(edits).toEqual([{ kind: 'moveContentSelection', page: 0, members: { runIds: [], imageIds: [2], pathIds: [3] }, dx: 10, dy: 0 }]);
    type('X', '50');
    const layer = container.querySelector('.content-layer')!;
    const point = (x: number, buttons: number) => ({ pointerId: 1, button: 0, buttons, isPrimary: true, clientX: x * SCALE, clientY: 105 * SCALE });
    fireEvent.pointerDown(layer, point(110, 1));
    fireEvent.pointerMove(layer, point(140, 1));
    await act(async () => void fireEvent.pointerUp(layer, point(140, 0)));
    await ready('80 100 40 12');
    expect(edits.slice(1).map((edit) => 'dx' in edit && Math.round(edit.dx))).toEqual([-50, 30]);
  });

  it('takes what is typed before a save, an undo, an order and the end of the mode', async () => {
    const { click, type, ready, edits, findByRole, getByRole } = await open();
    click(140, 225);
    await ready('90 200 100 50');
    type('X', '10');
    await act(async () => void (await settle()));
    await ready('10 200 100 50');
    type('X', '20');
    await act(async () => void fireEvent.click(await findByRole('button', { name: 'Bring to front' })));
    await ready('20 200 100 50');
    expect(edits.map(({ kind }) => kind)).toEqual(['moveImage', 'moveImage', 'restackContent']);
    type('X', '30');
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Undo' })));
    expect(edits.at(-1)).toMatchObject({ kind: 'moveImage', dx: 10 });
    click(70, 225);
    await ready('20 200 100 50');
    type('X', '40');
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Done' })));
    expect(edits.at(-1)).toMatchObject({ kind: 'moveImage', dx: 20 });
  });

  it('centres text by the size typed for it just before', async () => {
    const { click, center, ready, getByRole, edits } = await open();
    click(110, 105);
    await ready('100 100 40 12');
    const size = getByRole('textbox', { name: 'Size of the selected text, in points' });
    await waitFor(() => expect((size as HTMLInputElement).readOnly).toBe(false));
    fireEvent.change(size, { target: { value: '24' } });
    await center('horizontal');
    await ready('266 100 80 24');
    expect(edits.map(({ kind }) => kind)).toEqual(['setTextStyle', 'moveTextRun']);
  });

  it('an image that leans keeps its proportions whatever is wanted', async () => {
    const { click, ready, keep, enter } = await open({ oblique: true });
    click(140, 225);
    await ready('90 200 100 50');
    expect([keep()!.checked, keep()!.getAttribute('aria-disabled')]).toEqual([true, 'true']);
    fireEvent.click(keep()!);
    await enter('W', '50');
    await ready('90 200 50 25');
  });

  it('shows where it is again when the core refuses, and is off while text is typed', async () => {
    const refusing = await open({
      overrides: {
        applyEdit: async () => {
          throw new EngineError('SaveFirst', 'There is already an unsaved edit here');
        },
      },
    });
    refusing.click(140, 225);
    await refusing.ready('90 200 100 50');
    await refusing.enter('X', '10');
    expect(await refusing.findByText('It has unsaved changes: save the document and open the saved file to move or resize it.')).toBeTruthy();
    await refusing.ready('90 200 100 50');
    refusing.click(110, 105);
    await refusing.ready('100 100 40 12');
    await act(async () => void fireEvent.keyDown(refusing.getByLabelText(/Pages/), { key: 'Enter' }));
    await waitFor(() => expect(refusing.field('X').readOnly).toBe(true));
    await refusing.center('horizontal');
    await refusing.says('Finish typing to move or resize.');
  });

  for (const [item, at, shown, handle, typed, kinds, box] of [
    ['an image', [140, 225], '90 200 100 50', /the right side/, '50 200 100 50', ['moveImage', 'resizeImage'], { left: 50, top: 200, width: 130, height: 50 }],
    ['a shape', [330, 230], '300 200 60 60', /the right side/, '50 200 60 60', ['movePath', 'resizePath'], { left: 50, top: 200, width: 90, height: 60 }],
  ] as const) {
    it(`takes what is typed before a handle of ${item} is let go, and resizes it from there`, async () => {
      const { click, typeIn, ready, edits, rects, getByRole, selected } = await open();
      click(at[0], at[1]);
      await ready(shown);
      typeIn('X', '50');
      const side = getByRole('button', { name: handle });
      const point = (x: number) => ({ pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX: x * SCALE, clientY: 0 });
      fireEvent.pointerDown(side, point(0));
      fireEvent.pointerMove(side, point(30));
      await act(async () => void fireEvent.pointerUp(side, point(30)));
      await waitFor(() => expect(edits.map(({ kind }) => kind)).toEqual(kinds));
      expect(rects().some((rect) => JSON.stringify(rect) === JSON.stringify(box))).toBe(true);
      await ready(typed.replace(/(\d+) (\d+)$/, `${box.width} ${box.height}`));
      expect(selected()).toBe(1);
    });
  }

  it('gives the format to the text pressed with a place still typed for the one before', async () => {
    const world: Item = { kind: 'run', id: 9, ...at(100, 500, 40, 12), fontName: 'F1', fontKind: 'standard14', text: 'World', editable: true };
    const { click, typeIn, ready, edits, getByRole } = await open({ more: [world], overrides: { copyTextFormat: async () => ({ sizePt: 12 }) as never } });
    click(110, 105);
    await ready('100 100 40 12');
    const painter = getByRole('button', { name: 'Copy format' });
    await act(async () => void fireEvent.click(painter));
    await waitFor(() => expect(painter.getAttribute('aria-pressed')).toBe('true'));
    await ready('100 100 40 12');
    typeIn('X', '50');
    await act(async () => click(110, 505));
    await waitFor(() => expect(edits.map(({ kind }) => kind)).toEqual(['moveTextRun', 'giveTextFormat']));
    expect(edits[1]).toMatchObject({ members: { runIds: [9] } });
    await ready('100 500 40 12');
  });

  for (const where of ['panel', 'toolbar'] as const) {
    it(`begins a crop from the ${where} once a place typed has gone in`, async () => {
      const hidden = { left: 0, top: 0, right: 0, bottom: 0 };
      const corners = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 50 }, { x: 0, y: 50 }];
      const { click, typeIn, ready, press, edits, getByRole, queryAllByRole } = await open({
        overrides: { cropOffer: async () => ({ refusal: null, hidden, corners, least: 1 }) as never, renderUncropped: async () => ({ width: 1, height: 1, rgba: new Uint8ClampedArray(4) }) as never },
      });
      click(140, 225);
      await ready('90 200 100 50');
      const crop = () => within(getByRole(where === 'panel' ? 'group' : 'toolbar', { name: where === 'panel' ? 'Crop the image' : 'Image' })).getByRole('button', { name: 'Crop' });
      await waitFor(() => expect(crop().getAttribute('aria-disabled')).toBeNull());
      typeIn('X', '50');
      await press(crop());
      await waitFor(() => expect(queryAllByRole('button', { name: 'Apply crop' })).not.toEqual([]));
      await act(async () => void (await new Promise((resolve) => setTimeout(resolve, 50))));
      expect(queryAllByRole('button', { name: 'Apply crop' })).not.toEqual([]);
      expect(edits.map(({ kind }) => kind)).toEqual(['moveImage']);
    });
  }

  it('says again why a value was refused once the centring asked for after it is in', async () => {
    const { click, typeIn, ready, press, button, findByText, says } = await open();
    click(140, 225);
    await ready('90 200 100 50');
    typeIn('Y', 'ten');
    await press(button('horizontal'));
    await ready('256 200 100 50');
    await says('Centered horizontally on the page.');
    expect(await findByText('Type a number of points. The field was put back.')).toBeTruthy();
  });

  it('does not lose the press on a button that finds a value still typed, and a save waits for it', async () => {
    const { click, typeIn, ready, press, edits, getByRole } = await open();
    click(140, 225);
    await ready('90 200 100 50');
    typeIn('X', '50');
    await press(getByRole('button', { name: 'Delete image' }));
    await act(async () => void (await settle()));
    expect(edits.map(({ kind }) => kind)).toEqual(['moveImage', 'removeImage']);
  });

  it('lets a press go that still waits when something else is selected, or undone', async () => {
    const { click, typeIn, ready, press, edits, rects, getByRole } = await open();
    click(140, 225);
    await ready('90 200 100 50');
    typeIn('X', '50');
    fireEvent.click(getByRole('button', { name: 'Delete image' }));
    await act(async () => click(330, 230));
    await act(async () => void (await settle()));
    click(330, 230);
    await ready('300 200 60 60');
    typeIn('X', '310');
    fireEvent.click(getByRole('button', { name: 'Delete shape' }));
    await press(getByRole('button', { name: 'Undo' }));
    await act(async () => void (await settle()));
    await waitFor(() => expect(rects()[2]).toEqual({ left: 300, top: 200, width: 60, height: 60 }));
    expect(edits.map(({ kind }) => kind)).toEqual(['moveImage', 'movePath']);
  });

  it('is called what it is to the eye too, and says why the proportions of an image that leans are kept', async () => {
    const { click, ready, card, keep } = await open({ oblique: true });
    click(140, 225);
    await ready('90 200 100 50');
    expect(within(card()!).getByText('Position and size')).toBeTruthy();
    expect(document.getElementById(keep()!.getAttribute('aria-describedby') ?? '')?.textContent).toMatch(/^The sides of this image do not run along/);
  });

  it('selects nothing rather than a twin that lies exactly over it once the page is written anew', async () => {
    const twin: Item = { ...photo, id: 7, ...at(50, 200, 100, 50) } as Item;
    const { click, enter, ready, edits, selected, card } = await open({ rewrites: true, more: [twin] });
    click(170, 225);
    await ready('90 200 100 50');
    await enter('X', '50');
    await waitFor(() => expect([edits.length, selected(), card()]).toEqual([1, 0, null]));
  });

  /** Two lines of one paragraph, as long as they start less than 20 points apart, and its look. */
  const paragraph = async (beforeLook = async () => {}) => {
    const second: Item = { ...hello, id: 5, ...at(100, 114, 40, 12), text: 'World' } as Item;
    const look = { sizePt: 12, color: { r: 0, g: 0, b: 0 }, letterSpacingPt: 0, sizeRefusal: null, colorRefusal: null };
    const lefts = () => [opened.rects()[0]!.left, opened.rects().at(-1)!.left];
    const opened: Awaited<ReturnType<typeof open>> = await open({
      more: [second],
      overrides: {
        readParagraphBlocks: async () => {
          const [a, b] = opened ? lefts() : [100, 100];
          const line = { text: '', rect: hello.rect, runIds: [1] };
          return (Math.abs(a! - b!) < 20 ? [{ text: 'Hello\nWorld', rect: hello.rect, runIds: [1, 5], lines: [line, line] }] : []) as never;
        },
        textOffer: async (_handle: number, _page: number, runIds: readonly number[]) => {
          await beforeLook();
          return { runs: runIds.map(() => look), paragraph: null } as never;
        },
      },
    });
    const { click, ready, getByRole, findByRole } = opened;
    click(110, 105);
    await ready('100 100 40 12');
    const whole = () => getByRole('checkbox', { name: 'Whole paragraph' }) as HTMLInputElement;
    const red = () => getByRole('button', { name: 'Red' });
    await findByRole('checkbox', { name: 'Whole paragraph' });
    await waitFor(() => expect(whole().getAttribute('aria-disabled')).toBeNull());
    fireEvent.click(whole());
    await waitFor(() => expect([whole().checked, red().getAttribute('aria-disabled')]).toEqual([true, null]));
    return { ...opened, whole, red };
  };

  it('goes on being of the whole paragraph once a line of it has moved, for the colour pressed with the place still typed', async () => {
    const { typeIn, press, edits, whole, red } = await paragraph();
    typeIn('X', '105');
    await press(red());
    await waitFor(() => expect(edits.map(({ kind }) => kind)).toEqual(['moveTextRun', 'setTextStyle']));
    expect(edits[1]).toMatchObject({ members: { runIds: [1, 5] } });
    expect(whole().checked).toBe(true);
  });

  it('changes nothing, and says so, when the line has left its paragraph', async () => {
    const { typeIn, press, edits, red, says } = await paragraph();
    typeIn('X', '300');
    await press(red());
    await says('The line is no longer part of that paragraph, so only its position changed.');
    expect(edits.map(({ kind }) => kind)).toEqual(['moveTextRun']);
  });

  it('refuses a second press along with the first when the line has left its paragraph', async () => {
    let look = Promise.resolve();
    const { typeIn, press, edits, says, getByRole, queryByRole } = await paragraph(() => look);
    let read = () => {};
    look = new Promise((resolve) => (read = resolve));
    typeIn('X', '300');
    const larger = () => getByRole('button', { name: 'Larger text' });
    fireEvent.click(larger());
    // Still held, as the look is not read; the paragraph is, and the line is in none.
    await waitFor(() => expect([edits.length, queryByRole('checkbox', { name: 'Whole paragraph' })]).toEqual([1, null]));
    await press(larger());
    await act(async () => read());
    await says('The line is no longer part of that paragraph, so only its position changed.');
    await act(async () => void (await settle()));
    expect(edits.map(({ kind }) => kind)).toEqual(['moveTextRun']);
  });

  it('does both of two quick presses on a step of the size, and one of two on Delete', async () => {
    const { click, typeIn, ready, edits, getByRole } = await open();
    click(110, 105);
    await ready('100 100 40 12');
    typeIn('X', '50');
    await act(async () => {
      fireEvent.click(getByRole('button', { name: 'Larger text' }));
      fireEvent.click(getByRole('button', { name: 'Larger text' }));
    });
    await waitFor(() => expect(edits.map((edit) => (edit.kind === 'setTextStyle' ? edit.change : edit.kind))).toEqual(['moveTextRun', { sizePt: 13 }, { sizePt: 14 }]));
    click(140, 225);
    await ready('90 200 100 50');
    typeIn('X', '50');
    const remove = getByRole('button', { name: 'Delete image' });
    await act(async () => {
      fireEvent.click(remove);
      fireEvent.click(remove);
    });
    await act(async () => void (await settle()));
    expect(edits.slice(3).map(({ kind }) => kind)).toEqual(['moveImage', 'removeImage']);
  });

  for (const [name, refused, said] of [
    ['Copy', false, 'Copied 1 item.'],
    ['Copy', true, 'Copied 1 item. The browser kept its text from the system clipboard: it can be pasted only in Vitela.'],
    ['Cut', false, 'Cut 1 item.'],
    ['Cut', true, 'Cut 1 item. The browser kept its text from the system clipboard: it can be pasted only in Vitela.'],
  ] as const) {
    it(`begins the system clipboard's write in the press itself of a ${name} that waits${refused ? ', and says when it is refused' : ''}`, async () => {
      const wrote: string[] = [];
      const write = vi.fn(async ([item]: { readonly entries: Record<string, Promise<Blob>> }[]) => {
        if (refused) throw new DOMException('No gesture', 'NotAllowedError');
        wrote.push(await (await item!.entries['text/plain']!).text());
      });
      vi.spyOn(console, 'debug').mockImplementation(() => {});
      vi.stubGlobal('ClipboardItem', class { constructor(readonly entries: unknown) {} });
      Object.defineProperty(navigator, 'clipboard', { value: { write }, configurable: true });
      try {
        const { click, typeIn, ready, edits, says, getByRole } = await open({ overrides: { copyContentSelection: async () => ({ rect: hello.rect, bbox: [0, 0, 1, 1] }) as never } });
        click(110, 105);
        await ready('100 100 40 12');
        typeIn('X', '50');
        fireEvent.click(within(getByRole('group', { name: 'Clipboard' })).getByRole('button', { name }));
        expect(write).toHaveBeenCalledTimes(1);
        await says(said);
        expect([write.mock.calls.length, wrote]).toEqual([1, refused ? [] : ['Hello']]);
        expect(edits.map(({ kind }) => kind)).toEqual(name === 'Cut' ? ['moveTextRun', 'removeContentSelection'] : ['moveTextRun']);
      } finally {
        Reflect.deleteProperty(navigator, 'clipboard');
      }
    });
  }

  it('a step of the page menu waiting behind what was typed leaves on show why that was refused', async () => {
    const fake = movingEngine({ rewrites: false, oblique: false, more: [] });
    let refuse = () => {};
    const refused = new Promise<never>((_, reject) => (refuse = () => reject(new EngineError('UnsupportedOperation', 'the core cannot move it'))));
    const page = await open({ overrides: { applyEdit: (handle, edit) => (edit.kind === 'rotate' ? fake.engine.applyEdit(handle, edit) : refused) } });
    page.click(120, 220);
    await waitFor(() => expect(page.card() && page.field('X').readOnly).toBe(false));
    page.typeIn('X', '100');
    const layer = page.container.querySelector('.content-layer')!;
    fireEvent.pointerDown(layer, { pointerId: 1, button: 2, isPrimary: true, clientX: 700, clientY: 60 });
    fireEvent.contextMenu(layer, { button: 2, clientX: 700, clientY: 60 });
    await act(async () => void fireEvent.click(page.getByRole('menuitem', { name: 'Rotate page right' })));
    await act(async () => refuse());
    expect(await page.findByText('Page 1 rotated.')).toBeTruthy();
    expect(page.getByRole('alert').textContent).toMatch(/the core cannot move it/i);
  });
});
