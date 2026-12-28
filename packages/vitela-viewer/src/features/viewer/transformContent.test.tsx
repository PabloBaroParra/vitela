// Mirroring and turning what is selected in "Edit content": what the tools
// panel offers and why not, what is asked of the engine, the angle field, and
// what is still selected, said and focused afterwards. A small in-memory
// engine stands in for the core.

import { act, cleanup, fireEvent, render, waitFor, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  EngineError,
  type ContentImage,
  type ContentMembers,
  type ContentPath,
  type ContentRun,
  type Edit,
  type EditedDocument,
  type Engine,
  type PageContent,
  type TransformChange,
  type TransformOffer,
} from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { LocaleProvider } from '../../i18n/LocaleContext';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext, SaveWaitsForEditsContext } from '../save/MarkDirtyContext';
import { DocumentViewer } from './DocumentViewer';

const SCALE = 96 / 72;
/** An item with a name of its own, as ids change, and the angle it is at. */
type Named = (ContentRun | ContentImage | ContentPath) & { readonly name: string; readonly angle: number };
const at = (left: number, top: number, width: number, height: number) => ({ angle: 0, pageIndex: 0, pending: false, rect: { left, top, width, height } });
const hello: Named = { name: 'hello', kind: 'run', id: 1, ...at(100, 100, 40, 12), fontName: 'F1', fontKind: 'standard14', text: 'Hello', editable: true };
const photo: Named = { name: 'photo', kind: 'image', id: 2, ...at(90, 200, 100, 50), inline: false };
const square: Named = { name: 'square', kind: 'path', id: 3, ...at(300, 200, 60, 60), paint: 'fill' };
/** Under the square, in the very same place. */
const twin: Named = { ...square, name: 'twin', id: 4 };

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
const idsOf = ({ runIds, imageIds, pathIds }: ContentMembers) => [...runIds, ...imageIds, ...pathIds];
/** `degrees` over -180 and up to 180. */
const wrapped = (degrees: number) => 180 - ((((180 - degrees) % 360) + 360) % 360);
const written = (change: TransformChange) => ('mirror' in change ? change.mirror : String(change.turn));

/** Turns items by their angle only, each time under other ids, as a checkpoint would leave them. */
function turningEngine(initial: readonly Named[]) {
  let states: { readonly items: readonly Named[]; readonly revision: number }[] = [{ items: initial, revision: 0 }];
  let revision = 0;
  const now = () => states.at(-1)!.items;
  const edits: Edit[] = [];
  /** The names of the items each change was asked for, and which. */
  const asked: string[] = [];
  const named = (members: ContentMembers) =>
    idsOf(members).map((id) => {
      const item = now().find((item) => item.id === id);
      if (!item) throw new EngineError('UnsupportedOperation', 'the page has no item with that id now');
      return item;
    });
  const answer = (more: Partial<EditedDocument> = {}): EditedDocument =>
    ({
      info,
      canUndo: states.length > 1,
      canRedo: false,
      annotations: [],
      addedAnnotationId: null,
      formFields: [],
      paintRevision: states.at(-1)!.revision,
      ...more,
    }) as EditedDocument;
  const engine = {
    renderPage: async () => ({ width: 1, height: 1, rgba: new Uint8ClampedArray(4) }),
    readPageContent: async (): Promise<PageContent> => ({
      runs: now().filter((item) => item.kind === 'run'),
      images: now().filter((item) => item.kind === 'image'),
      paths: now().filter((item) => item.kind === 'path'),
    }),
    readParagraphBlocks: async () => [],
    textRunLook: async () => null,
    textRunStyle: async () => null,
    textRunFontProgram: async () => null,
    checkImageReplacement: async () => {},
    textOffer: async () => ({ runs: [{ sizePt: 12, color: { r: 0, g: 0, b: 0 }, letterSpacingPt: 0, sizeRefusal: null, colorRefusal: null }], paragraph: null }),
    restackOffer: async () => null,
    transformOffer: async (_handle: number, _page: number, members: ContentMembers): Promise<TransformOffer> => {
      const items = named(members);
      const alone = items.length === 1 && items[0]!.kind === 'image' ? items[0]! : null;
      const text = items.some(({ kind }) => kind === 'run');
      return { refusal: text ? 'TransformText' : null, angle: alone && alone.angle, oblique: alone !== null && alone.angle % 90 !== 0 };
    },
    applyEdit: async (_handle: number, edit: Edit) => {
      edits.push(edit);
      if (edit.kind === 'setTextStyle') {
        states = [...states, { items: now(), revision: ++revision }];
        return answer({ styledMembers: edit.members });
      }
      if (edit.kind !== 'transformContent') return answer();
      const { members, change } = edit;
      const chosen = named(members);
      asked.push(`${chosen.map(({ name }) => name).join('+')} ${written(change)}`);
      if (chosen.some(({ kind }) => kind === 'run')) throw new EngineError('TransformText', 'the core says why');
      const by = 'turn' in change ? change.turn : 0;
      const items = now().map((item) => ({ ...item, id: item.id + 10, angle: chosen.includes(item) ? wrapped(item.angle + by) : item.angle }));
      states = [...states, { items, revision: ++revision }];
      const renamed = (ids: readonly number[]) => ids.map((id) => id + 10);
      return answer({ transformedMembers: { runIds: [], imageIds: renamed(members.imageIds), pathIds: renamed(members.pathIds) } });
    },
    undo: async () => {
      states = states.slice(0, -1);
      return answer();
    },
  } satisfies Partial<Engine>;
  return { engine, edits, asked, angles: () => Object.fromEntries(now().map(({ name, angle }) => [name, angle])) };
}

function Host({ engine }: { readonly engine: Engine }) {
  const [contentEditing, setContentEditing] = useState(true);
  const [document, setDocument] = useState<OpenDocument>({ name: 'a.pdf', info, handle: 1, generation: 1, annotations: [], canUndo: false, canRedo: false });
  return (
    <MarkDirtyContext.Provider value={() => {}}>
      <SaveWaitsForEditsContext.Provider value={() => () => {}}>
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
  en: { mode: 'Edit content', card: 'Mirror and rotate', horizontal: 'Mirror horizontally', vertical: 'Mirror vertically', left: 'Rotate 90° left', right: 'Rotate 90° right', apply: 'Apply the angle' },
  es: {
    mode: 'Editar contenido',
    card: 'Reflejar y girar',
    horizontal: 'Reflejar horizontalmente',
    vertical: 'Reflejar verticalmente',
    left: 'Girar 90° a la izquierda',
    right: 'Girar 90° a la derecha',
    apply: 'Aplicar el ángulo',
  },
} as const;
type Button = 'horizontal' | 'vertical' | 'left' | 'right' | 'apply';

async function open(items: readonly Named[] = [hello, photo, square], overrides: (fake: ReturnType<typeof turningEngine>['engine']) => Partial<Engine> = () => ({}), locale: 'en' | 'es' = 'en') {
  const fake = turningEngine(items);
  const names = NAMES[locale];
  const view = render(
    <LocaleProvider locale={locale}>
      <Host engine={fakeEngine({ ...fake.engine, ...overrides(fake.engine) })} />
    </LocaleProvider>,
  );
  const layer = () => view.container.querySelector<HTMLElement>('.content-layer')!;
  await waitFor(() => expect(layer().dataset.state).toBe('ready'));
  const point = (x: number, y: number, buttons: number, more = {}) => ({ pointerId: 1, button: 0, buttons, isPrimary: true, clientX: x * SCALE, clientY: y * SCALE, ...more });
  const down = (x: number, y: number) => fireEvent.pointerDown(layer(), point(x, y, 1));
  const click = (x: number, y: number, more = {}) => {
    fireEvent.pointerDown(layer(), point(x, y, 1, more));
    fireEvent.pointerUp(layer(), point(x, y, 0, more));
  };
  const card = () => view.queryByRole('group', { name: names.card });
  const button = (which: Button) => within(card()!).getByRole('button', { name: names[which] });
  const off = () => (['horizontal', 'vertical', 'left', 'right', 'apply'] as const).filter((which) => button(which).getAttribute('aria-disabled') === 'true');
  const press = async (which: Button) => {
    fireEvent.mouseDown(button(which));
    await act(async () => void fireEvent.click(button(which)));
  };
  const field = () => within(card()!).getByRole<HTMLInputElement>('textbox');
  const type = (text: string) => fireEvent.change(field(), { target: { value: text } });
  const key = async (name: string) => act(async () => void fireEvent.keyDown(field(), { key: name }));
  /** Until every control is on. */
  const ready = () => waitFor(() => expect([off(), field().readOnly]).toEqual([[], false]));
  const status = () => within(view.getByRole('group', { name: names.mode })).getByRole('status').textContent;
  const selected = () => view.container.querySelectorAll('.content-outline[data-state="selected"]').length;
  const handles = () => view.container.querySelectorAll('.image-edit__handle').length;
  const scroller = () => view.getByLabelText(/Pages|Páginas/);
  return { ...view, ...fake, down, click, card, button, off, press, field, type, key, ready, status, selected, handles, scroller };
}

/** An engine method that answers only when the test lets the oldest call go on. */
function gate() {
  const waiting: (() => void)[] = [];
  return {
    wait: () => new Promise<void>((resolve) => waiting.push(resolve)),
    land: () => act(async () => waiting.shift()!()),
    waiting: () => waiting.length,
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

describe('mirroring and turning the selected content', () => {
  it('is a step for each button, on the same image, said, with the focus where it was', async () => {
    const { click, card, press, button, ready, asked, status, selected } = await open();
    expect(card()).toBeNull();
    click(140, 225);
    for (const [which, change, said] of [
      ['horizontal', 'horizontal', 'Mirrored horizontally.'],
      ['vertical', 'vertical', 'Mirrored vertically.'],
      ['left', '-90', 'Rotated.'],
      ['right', '90', 'Rotated.'],
    ] as const) {
      await ready();
      await press(which);
      await ready();
      expect(asked.at(-1)).toBe(`photo ${change}`);
      expect(status()).toBe(said);
      expect(document.activeElement).toBe(button(which));
      expect(selected()).toBe(1);
    }
    expect(asked).toHaveLength(4);
  });

  it('keeps the very item selected though another is in its place', async () => {
    const { click, press, ready, asked } = await open([square, twin]);
    click(330, 230);
    await ready();
    await press('left');
    await ready();
    await press('right');
    expect(asked[1]!.split(' ')[0]).toBe(asked[0]!.split(' ')[0]);
  });

  it('turns several items together and keeps them selected together', async () => {
    const { click, press, type, key, field, ready, asked, selected } = await open();
    click(140, 225);
    click(330, 230, { shiftKey: true });
    await ready();
    expect(field().value).toBe('0');
    expect(field().getAttribute('aria-label')).toBe('Rotate by, in degrees clockwise');
    await press('horizontal');
    await ready();
    type('-12.5');
    await key('Enter');
    await ready();
    expect(asked).toEqual(['photo+square horizontal', 'photo+square -12.5']);
    expect(field().value).toBe('0');
    expect(selected()).toBe(2);
  });

  it('makes a step for each of two quick presses, both on the same item', async () => {
    const step = gate();
    const { click, button, ready, asked, angles, scroller } = await open(undefined, (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        return engine.applyEdit(...args);
      },
    }));
    click(330, 230);
    await ready();
    await act(async () => {
      fireEvent.click(button('right'));
      fireEvent.click(button('right'));
    });
    await act(async () => void fireEvent.keyDown(scroller(), { key: 'z', ctrlKey: true }));
    await step.land();
    await step.land();
    expect(asked).toEqual(['square 90', 'square 90']);
    await waitFor(() => expect(angles().square).toBe(90));
  });

  it('is off for text, alone or among others, says why and asks nothing', async () => {
    const { click, card, button, press, field, key, off, edits, status } = await open(undefined, undefined, 'es');
    const why = 'El texto no se puede reflejar ni girar. Selecciona solo imágenes y formas.';
    click(110, 105);
    await waitFor(() => expect(card()!.textContent).toContain(why));
    expect(off()).toHaveLength(5);
    expect(button('left').title).toBe(`Girar 90° a la izquierda: ${why}`);
    click(140, 225, { shiftKey: true });
    await waitFor(() => expect(card()!.textContent).toContain(why));
    for (const which of ['horizontal', 'right', 'apply'] as const) await press(which);
    expect(status()).toBe(why);
    expect(field().readOnly).toBe(true);
    await key('Enter');
    expect(edits).toEqual([]);
  });

  it('words what the core refuses where the page did not say it, and puts the field back', async () => {
    const { click, type, key, field, ready, status } = await open(undefined, () => ({
      applyEdit: async () => {
        throw new EngineError('TransformUnmeasured', 'the core says why');
      },
    }));
    click(330, 230);
    await ready();
    type('30');
    await key('Enter');
    await waitFor(() => expect(status()).toBe('The exact outline of the selection cannot be read, so it can only be rotated by multiples of 90°.'));
    await ready();
    expect(field().value).toBe('0');
  });

  it('says to save and open the saved file when only that would tell the item from another', async () => {
    const { click, press, ready, findByText } = await open(undefined, () => ({
      applyEdit: async () => {
        throw new EngineError('SaveFirst', 'There is already an unsaved edit here');
      },
    }));
    click(140, 225);
    await ready();
    await press('left');
    expect(await findByText('It has unsaved changes: save the document and open the saved file to mirror or rotate it.')).toBeTruthy();
  });

  it('refuses a press made behind an undo: the item has other names by then', async () => {
    const step = gate();
    const { click, button, ready, asked, scroller, findByText } = await open(undefined, (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        return engine.applyEdit(...args);
      },
    }));
    click(140, 225);
    await ready();
    await act(async () => void fireEvent.click(button('left')));
    await act(async () => void fireEvent.keyDown(scroller(), { key: 'z', ctrlKey: true }));
    await act(async () => void fireEvent.click(button('left')));
    await step.land();
    expect(await findByText('The page changed before the selection could be mirrored or rotated. Nothing was changed.')).toBeTruthy();
    expect(asked).toEqual(['photo -90']);
  });

  it('asks nothing while a copy is read or something is dragged', async () => {
    const copy = gate();
    const { click, down, press, off, ready, edits, getByRole } = await open(undefined, () => ({
      copyContentSelection: async () => {
        await copy.wait();
        return { pdf: new Uint8Array(), bbox: [0, 0, 1, 1], rect: { left: 0, top: 0, width: 1, height: 1 }, fromEncrypted: false };
      },
    }));
    click(330, 230);
    await ready();
    await act(async () => void fireEvent.click(within(getByRole('group', { name: 'Clipboard' })).getByRole('button', { name: 'Copy' })));
    expect(off()).toHaveLength(5);
    await press('left');
    await copy.land();
    await ready();
    down(330, 230);
    await press('left');
    expect(edits).toEqual([]);
  });

  it('says again why a value still being typed was refused, which the step would hide', async () => {
    const read = gate();
    const { click, press, status, asked, container, findByText } = await open(undefined, (engine) => ({
      transformOffer: async (...args) => {
        await read.wait();
        return engine.transformOffer(...args);
      },
    }));
    click(110, 105);
    const size = container.querySelector<HTMLInputElement>('.text-look input[inputmode="decimal"]')!;
    await waitFor(() => expect(size.readOnly).toBe(false));
    act(() => size.focus());
    fireEvent.change(size, { target: { value: 'big' } });
    // Before it is known that text cannot be: the step itself says it.
    await press('left');
    await waitFor(() => expect(status()).toBe('Text cannot be mirrored or rotated. Select only images and shapes.'));
    expect(asked).toEqual(['hello -90']);
    expect(await findByText(/The field was put back/)).toBeTruthy();
  });

  it('leaves the look to its own steps once it is in, though what can be turned now is not read yet', async () => {
    const step = gate();
    let offers = 0;
    const { click, press, ready, off, edits, asked, getByRole } = await open(undefined, (engine) => ({
      // Never read again after the turn.
      transformOffer: (...args) => (++offers > 1 ? new Promise(() => {}) : engine.transformOffer(...args)),
      applyEdit: async (...args) => {
        if (args[1].kind === 'setTextStyle') await step.wait();
        return engine.applyEdit(...args);
      },
    }));
    click(140, 225);
    await ready();
    await press('left');
    await waitFor(() => expect(offers).toBe(2));
    // A line of text, and + twice at once.
    click(110, 105);
    const larger = await waitFor(() => getByRole('button', { name: 'Larger text' }));
    await waitFor(() => expect(larger.getAttribute('aria-disabled')).toBeNull());
    fireEvent.click(larger);
    await waitFor(() => expect(step.waiting()).toBe(1));
    expect(larger.getAttribute('aria-disabled')).toBeNull();
    expect(off()).toHaveLength(5);
    fireEvent.click(larger);
    await step.land();
    await waitFor(() => expect(step.waiting()).toBe(1));
    await step.land();
    expect(asked).toEqual(['photo -90']);
    expect(edits.slice(1)).toMatchObject([{ change: { sizePt: 13 } }, { change: { sizePt: 14 } }]);
  });

  it('leaves the order’s buttons off while it runs, and is off while the order changes', async () => {
    const [step, read] = [gate(), gate()];
    let reads = 0;
    const { click, button, ready, off, edits, getByRole } = await open(undefined, (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        if (args[1].kind !== 'restackContent') return engine.applyEdit(...args);
        const answer = await engine.applyEdit(...args);
        return { ...answer, paintRevision: 50, restackedMembers: args[1].members };
      },
      // What the order offers after its own step comes late.
      restackOffer: async () => {
        if (++reads > 1) await read.wait();
        return null;
      },
    }));
    const forward = () => within(getByRole('group', { name: 'Order' })).getByRole('button', { name: 'Bring forward' });
    const isOff = () => forward().getAttribute('aria-disabled') === 'true';
    click(140, 225);
    await ready();
    await waitFor(() => expect(isOff()).toBe(false));
    await act(async () => void fireEvent.click(forward()));
    expect([isOff(), off().length]).toEqual([false, 5]);
    await step.land();
    await ready();
    await act(async () => void fireEvent.click(button('left')));
    expect([isOff(), off().length]).toEqual([true, 1]);
    await act(async () => void fireEvent.click(forward()));
    await step.land();
    expect(edits.map(({ kind }) => kind)).toEqual(['restackContent', 'transformContent']);
  });

  it('is off while text is being typed, and goes with the mode', async () => {
    const { click, card, button, getByRole } = await open();
    click(110, 105);
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Edit text' })));
    await waitFor(() => expect(button('left').title).toBe('Rotate 90° left: Finish typing to mirror or rotate.'));
    fireEvent.click(getByRole('button', { name: 'Done' }));
    expect(card()).toBeNull();
  });

  it('gives the keyboard back to the pages when an undo lets the selection go', async () => {
    const { click, press, ready, card, scroller } = await open();
    click(330, 230);
    await ready();
    await press('left');
    await ready();
    await act(async () => void fireEvent.keyDown(document.activeElement!, { key: 'z', ctrlKey: true }));
    await waitFor(() => expect(card()).toBeNull());
    expect(document.activeElement).toBe(scroller());
  });
});

describe('the angle of the selected content', () => {
  it('is where one image is, and typed is where it goes', async () => {
    const { click, field, type, key, press, ready, asked, button } = await open([{ ...photo, angle: -12.5 }, square], undefined, 'es');
    click(140, 225);
    await ready();
    expect(field().value).toBe('-12,5');
    expect(field().getAttribute('aria-label')).toBe('Ángulo de la imagen, en grados hacia la derecha');
    field().focus();
    type('30');
    await key('Enter');
    await ready();
    expect(field().value).toBe('30');
    expect(document.activeElement).toBe(field());
    type('45,5°');
    await press('apply');
    await ready();
    expect(field().value).toBe('45,5');
    expect(document.activeElement).toBe(button('apply'));
    // Where it already is, however written, is no step.
    for (const same of ['45,5', '405.5', '-314.5']) {
      type(same);
      await key('Enter');
      expect(field().value).toBe('45,5');
    }
    expect(asked).toEqual(['photo 42.5', 'photo 15.5']);
  });

  it('turns a shape by what is typed, and by none does nothing', async () => {
    const { click, field, type, key, ready, asked } = await open();
    click(330, 230);
    await ready();
    expect(field().value).toBe('0');
    await key('Enter');
    type('360');
    await key('Enter');
    expect(field().value).toBe('0');
    type('30');
    await key('Enter');
    await ready();
    expect(field().value).toBe('0');
    expect(asked).toEqual(['square 30']);
  });

  it('shows what was typed until the step is in, and takes nothing else meanwhile', async () => {
    const step = gate();
    const { click, field, type, key, ready, asked, press } = await open(undefined, (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        return engine.applyEdit(...args);
      },
    }));
    click(140, 225);
    await ready();
    type('30');
    await key('Enter');
    expect([field().value, field().readOnly]).toEqual(['30', true]);
    await key('Enter');
    await press('apply');
    await step.land();
    await ready();
    expect(field().value).toBe('30');
    expect(asked).toEqual(['photo 30']);
  });

  it('is put back by Escape and by what is no angle, which says so', async () => {
    const { click, field, type, key, ready, edits, status } = await open();
    click(140, 225);
    await ready();
    type('12');
    await key('Escape');
    expect(field().value).toBe('0');
    type('a lot');
    await key('Enter');
    expect(field().value).toBe('0');
    expect(status()).toBe('That is not an angle. Type degrees, such as 45 or -12.5. The field was put back.');
    expect(edits).toEqual([]);
  });

  it('is not asked for by leaving the field, nor kept for another item', async () => {
    const { click, field, type, ready, edits } = await open();
    click(140, 225);
    await ready();
    act(() => field().focus());
    type('12');
    act(() => field().blur());
    expect(field().value).toBe('12');
    click(330, 230);
    await ready();
    expect(field().value).toBe('0');
    // Nor for the same one, selected again.
    click(140, 225);
    await ready();
    expect(field().value).toBe('0');
    expect(edits).toEqual([]);
  });

  it('names the field by its label, in Spanish too', async () => {
    const { click, field, ready, getByText } = await open(undefined, undefined, 'es');
    for (const [x, y, label] of [[140, 225, 'Ángulo'], [330, 230, 'Girar']] as const) {
      click(x, y);
      await ready();
      expect(getByText(label, { selector: 'label' })).toBeTruthy();
      expect(field().getAttribute('aria-label')!.startsWith(label)).toBe(true);
    }
  });
});

describe('resizing an image that leans', () => {
  const drag = async (handle: Element, dx: number, dy: number, shiftKey: boolean) => {
    const point = (x: number, y: number) => ({ pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX: x, clientY: y, shiftKey });
    fireEvent.pointerDown(handle, point(0, 0));
    fireEvent.pointerMove(handle, point(dx, dy));
    await act(async () => void fireEvent.pointerUp(handle, point(dx, dy)));
  };

  it('has only corners, which keep its proportions even with Shift, and says why', async () => {
    const { click, card, ready, handles, edits, getByRole, type, key } = await open();
    click(140, 225);
    await ready();
    expect(handles()).toBe(8);
    type('30');
    await key('Enter');
    await ready();
    expect(handles()).toBe(4);
    expect(card()!.textContent).toContain('so it always keeps its proportions');
    await drag(getByRole('button', { name: /bottom-right/ }), 100 * SCALE, 0, true);
    expect(edits.at(-1)).toMatchObject({ kind: 'resizeImage', rect: { left: 90, top: 200, width: 200, height: 100 } });
  });

  it('stretches none before it is known whether it leans', async () => {
    const read = gate();
    const { click, edits, getByRole } = await open(undefined, (engine) => ({
      transformOffer: async (...args) => {
        await read.wait();
        return engine.transformOffer(...args);
      },
    }));
    click(140, 225);
    await drag(getByRole('button', { name: /the right side/ }), 50 * SCALE, 0, false);
    expect(edits).toEqual([]);
    await read.land();
    await drag(getByRole('button', { name: /the right side/ }), 50 * SCALE, 0, false);
    expect(edits).toMatchObject([{ kind: 'resizeImage', rect: { left: 90, top: 200, width: 150, height: 50 } }]);
  });

  it('ends the drag of a handle that goes, and leaves the toolbar there', async () => {
    const read = gate();
    const { click, edits, handles, getByRole } = await open([{ ...photo, angle: 30 }], (engine) => ({
      transformOffer: async (...args) => {
        await read.wait();
        return engine.transformOffer(...args);
      },
    }));
    click(140, 225);
    const side = getByRole('button', { name: /the right side/ });
    const point = (clientX: number) => ({ pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX, clientY: 0 });
    fireEvent.pointerDown(side, point(0));
    fireEvent.pointerMove(side, point(50));
    await read.land();
    expect(handles()).toBe(4);
    expect(getByRole('button', { name: 'Delete image' })).toBeTruthy();
    // Over a corner with nothing pressed since: not a drag of it.
    const corner = getByRole('button', { name: /bottom-right/ });
    fireEvent.pointerMove(corner, point(90));
    await act(async () => void fireEvent.pointerUp(corner, point(90)));
    expect(edits).toEqual([]);
  });

  it('forgets a drag cut short: another image selected has its own toolbar and no box of the first', async () => {
    const read = gate();
    const other: Named = { ...photo, name: 'other', id: 9, rect: { left: 300, top: 300, width: 100, height: 50 } };
    const { click, container, handles, queryByRole, getByRole } = await open([{ ...photo, angle: 30 }, other], (engine) => ({
      transformOffer: async (...args) => {
        await read.wait();
        return engine.transformOffer(...args);
      },
    }));
    click(140, 225);
    const point = (clientX: number) => ({ pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX, clientY: 0 });
    const side = getByRole('button', { name: /the right side/ });
    fireEvent.pointerDown(side, point(0));
    fireEvent.pointerMove(side, point(50));
    expect(container.querySelector('.image-edit__preview')).toBeTruthy();
    await read.land();
    expect(handles()).toBe(4);
    click(350, 325);
    await read.land();
    expect(handles()).toBe(8);
    expect(container.querySelector('.image-edit__preview')).toBeNull();
    expect(queryByRole('button', { name: 'Delete image' })).toBeTruthy();
  });

  it('ends a drag when another image is selected under it', async () => {
    const other: Named = { ...photo, name: 'other', id: 9, rect: { left: 300, top: 300, width: 100, height: 50 } };
    const { click, container, ready, edits, getByRole, queryByRole } = await open([photo, other]);
    click(140, 225);
    await ready();
    const point = (clientX: number) => ({ pointerId: 1, button: 0, buttons: 1, isPrimary: true, clientX, clientY: 0 });
    const corner = () => getByRole('button', { name: /bottom-right/ });
    fireEvent.pointerDown(corner(), point(0));
    fireEvent.pointerMove(corner(), point(50));
    click(350, 325);
    await ready();
    expect(container.querySelector('.image-edit__preview')).toBeNull();
    expect(queryByRole('button', { name: 'Delete image' })).toBeTruthy();
    await act(async () => void fireEvent.pointerUp(corner(), point(90)));
    expect(edits).toEqual([]);
  });
});
