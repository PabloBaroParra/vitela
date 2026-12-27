// Bringing what is selected in "Edit content" forward and sending it back:
// what the tools panel offers and why not, what is asked of the engine, and
// what is still selected, said and focused afterwards. A small in-memory
// engine stands in for the core.

import { act, cleanup, createEvent, fireEvent, render, waitFor, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  EngineError,
  type ContentClip,
  type ContentImage,
  type ContentMembers,
  type ContentPath,
  type ContentRun,
  type Edit,
  type EditedDocument,
  type Engine,
  type PageContent,
  type RestackOffer,
  type RestackTo,
  type TextBlock,
} from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { LocaleProvider } from '../../i18n/LocaleContext';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext, SaveWaitsForEditsContext } from '../save/MarkDirtyContext';
import { DocumentViewer } from './DocumentViewer';

const SCALE = 96 / 72;
/** An item with a name of its own: ids change, and places are shared. */
type Named = (ContentRun | ContentImage | ContentPath) & { readonly name: string };
const at = (left: number, top: number, width: number, height: number) => ({ pageIndex: 0, pending: false, rect: { left, top, width, height } });
const hello: Named = { name: 'hello', kind: 'run', id: 1, ...at(100, 100, 40, 12), fontName: 'F1', fontKind: 'standard14', text: 'Hello', editable: true };
const photo: Named = { name: 'photo', kind: 'image', id: 2, ...at(90, 90, 100, 50), inline: false };
/** Two shapes in the very same place, and a third over a corner of them. */
const red: Named = { name: 'red', kind: 'path', id: 3, ...at(300, 200, 60, 40), paint: 'fill' };
const blue: Named = { name: 'blue', kind: 'path', id: 4, ...at(300, 200, 60, 40), paint: 'fill' };
const green: Named = { name: 'green', kind: 'path', id: 5, ...at(340, 220, 100, 100), paint: 'fill' };
const ALL = [hello, photo, red, blue, green];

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

/** Sends items to the ends or one place on, each time under other ids, as a checkpoint would leave them. */
function stackingEngine(initial: readonly Named[]) {
  let states: { readonly items: readonly Named[]; readonly revision: number }[] = [{ items: initial, revision: 0 }];
  let undone: typeof states = [];
  let revision = 0;
  const now = () => states.at(-1)!.items;
  const edits: Edit[] = [];
  /** The names of the items each change of order was asked for, and where to. */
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
      canRedo: undone.length > 0,
      annotations: [],
      addedAnnotationId: null,
      formFields: [],
      paintRevision: states.at(-1)!.revision,
      ...more,
    }) as EditedDocument;
  /** The page as `items`, all under new ids; answers what `members` are called then. */
  const record = (items: readonly Named[], members: ContentMembers): ContentMembers => {
    states = [...states, { items: items.map((item) => ({ ...item, id: item.id + 10 })), revision: ++revision }];
    undone = [];
    const renamed = (ids: readonly number[]) => ids.map((id) => id + 10);
    return { runIds: renamed(members.runIds), imageIds: renamed(members.imageIds), pathIds: renamed(members.pathIds) };
  };
  const refusalOf = (chosen: readonly Named[], to: RestackTo) => {
    const rest = now().filter((item) => !chosen.includes(item));
    const [low, high] = [now().indexOf(chosen[0]!), now().indexOf(chosen.at(-1)!)];
    const top = rest.every((item) => now().indexOf(item) < low);
    const bottom = rest.every((item) => now().indexOf(item) > high);
    if (to === 'forward') return top ? 'RestackNothingAbove' : null;
    if (to === 'backward') return bottom ? 'RestackNothingBelow' : null;
    return to === 'toFront' ? (top ? 'RestackAlreadyFront' : null) : bottom ? 'RestackAlreadyBack' : null;
  };
  const inOrder = (members: ContentMembers) => named(members).sort((a, b) => now().indexOf(a) - now().indexOf(b));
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
    textOffer: async () => ({ runs: [{ sizePt: 12, letterSpacingPt: 0, color: { r: 0, g: 0, b: 0 }, sizeRefusal: null, colorRefusal: null }], paragraph: null }),
    restackOffer: async (_handle: number, _page: number, members: ContentMembers): Promise<RestackOffer | null> => {
      const chosen = inOrder(members);
      return { forward: refusalOf(chosen, 'forward'), backward: refusalOf(chosen, 'backward'), toFront: refusalOf(chosen, 'toFront'), toBack: refusalOf(chosen, 'toBack') };
    },
    copyContentSelection: async (): Promise<ContentClip> => ({ pdf: new Uint8Array(), bbox: [0, 0, 1, 1], rect: { left: 0, top: 0, width: 1, height: 1 }, fromEncrypted: false }),
    applyEdit: async (_handle: number, edit: Edit) => {
      edits.push(edit);
      if (edit.kind === 'setTextStyle') return answer({ styledMembers: record(now(), edit.members) });
      if (edit.kind !== 'restackContent') return answer();
      const chosen = inOrder(edit.members);
      asked.push(`${chosen.map(({ name }) => name).join('+')} ${edit.to}`);
      const refusal = refusalOf(chosen, edit.to);
      if (refusal) throw new EngineError(refusal, 'the core says why');
      const rest = now().filter((item) => !chosen.includes(item));
      const under = rest.filter((item) => now().indexOf(item) < now().indexOf(chosen[0]!)).length;
      const place = { forward: under + 1, backward: under - 1, toFront: rest.length, toBack: 0 }[edit.to];
      return answer({ restackedMembers: record([...rest.slice(0, place), ...chosen, ...rest.slice(place)], edit.members) });
    },
    undo: async () => {
      undone = [...undone, states.at(-1)!];
      states = states.slice(0, -1);
      return answer();
    },
  } satisfies Partial<Engine>;
  return { engine, edits, asked, order: () => now().map(({ name }) => name) };
}

function Host({ engine }: { readonly engine: Engine }) {
  const [contentEditing, setContentEditing] = useState(true);
  const [document, setDocument] = useState<OpenDocument>({ name: 'a.pdf', info, handle: 1, generation: 1, annotations: [], canUndo: false, canRedo: false });
  return (
    <MarkDirtyContext.Provider value={() => {}}>
      <SaveWaitsForEditsContext.Provider value={() => () => {}}>
        <input aria-label="Beside the editor" />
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
  en: { mode: 'Edit content', order: 'Order', toFront: 'Bring to front', forward: 'Bring forward', backward: 'Send backward', toBack: 'Send to back' },
  es: { mode: 'Editar contenido', order: 'Orden', toFront: 'Traer al frente', forward: 'Traer adelante', backward: 'Enviar atrás', toBack: 'Enviar al fondo' },
} as const;

async function open(items: readonly Named[] = ALL, overrides: (fake: ReturnType<typeof stackingEngine>['engine']) => Partial<Engine> = () => ({}), locale: 'en' | 'es' = 'en') {
  const fake = stackingEngine(items);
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
  const card = () => view.queryByRole('group', { name: names.order });
  const button = (to: RestackTo) => within(card()!).getByRole('button', { name: names[to] });
  const off = (to: RestackTo) => button(to).getAttribute('aria-disabled') === 'true';
  /** The ways offered now. */
  const ways = () => (['toFront', 'forward', 'backward', 'toBack'] as const).filter((to) => !off(to));
  const press = async (to: RestackTo) => {
    fireEvent.mouseDown(button(to));
    await act(async () => void fireEvent.click(button(to)));
  };
  const status = () => within(view.getByRole('group', { name: names.mode })).getByRole('status').textContent;
  const selected = () => view.container.querySelectorAll('.content-outline[data-state="selected"]').length;
  const scroller = () => view.container.querySelector<HTMLElement>('[tabindex="0"].viewer__pages, .viewer__scroller') ?? view.getByLabelText(/Pages|Páginas/);
  return { ...view, ...fake, down, click, card, button, off, ways, press, status, selected, scroller };
}

/** Presses `key` with Ctrl on `element`; whether the browser's own use of it was prevented. */
async function ctrl(element: Element, key: string, init: object = {}): Promise<boolean> {
  const event = createEvent.keyDown(element, { key, ctrlKey: true, ...init });
  await act(async () => void fireEvent(element, event));
  return event.defaultPrevented;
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

describe('the order of the selected content', () => {
  it.each([
    ['a text run', 110, 105, 'hello'],
    ['an image', 170, 130, 'photo'],
    ['a shape', 400, 300, 'green'],
  ])('is offered for %s, one step each', async (_kind, x, y, name) => {
    const { click, card, press, ways, asked, edits, selected } = await open();
    expect(card()).toBeNull();
    click(x, y);
    await waitFor(() => expect(ways().length).toBeGreaterThan(0));
    const [to] = ways();
    await press(to!);
    expect(asked).toEqual([`${name} ${to}`]);
    expect(edits).toHaveLength(1);
    await waitFor(() => expect(selected()).toBe(1));
  });

  it('is said, keeps the focus on the button and the same item selected, though another is in its place', async () => {
    const { click, press, button, ways, asked, status, order } = await open([red, blue, green]);
    click(310, 205);
    // The one of the two under the pointer that the page lists first.
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    await press('forward');
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward', 'backward', 'toBack']));
    expect(status()).toBe('Brought forward.');
    expect(document.activeElement).toBe(button('forward'));
    expect(order()).toEqual(['blue', 'red', 'green']);
    await press('toFront');
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
    expect(status()).toBe('Brought to front.');
    await press('backward');
    await waitFor(() => expect(ways()).toHaveLength(4));
    expect(status()).toBe('Sent backward.');
    await press('toBack');
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    expect(status()).toBe('Sent to back.');
    expect(asked).toEqual(['red forward', 'red toFront', 'red backward', 'red toBack']);
  });

  it('is off at the ends, says why, and asks nothing', async () => {
    const { click, press, button, ways, edits, status } = await open([red, green]);
    click(400, 300);
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
    expect(button('forward').title).toBe('Bring forward: Nothing above it overlaps it.');
    expect(button('toFront').title).toBe('Bring to front: It is already in front.');
    expect(button('backward').title).toBe('Send backward');
    await press('forward');
    expect(status()).toBe('Nothing above it overlaps it.');
    await press('toFront');
    expect(status()).toBe('It is already in front.');
    expect(edits).toEqual([]);
  });

  it('says once under the buttons why an item cannot go anywhere', async () => {
    const reason = 'RestackMarkedContent';
    const refused: RestackOffer = { forward: reason, backward: reason, toFront: reason, toBack: reason };
    const { click, card, ways } = await open(ALL, () => ({ restackOffer: async () => refused }), 'es');
    click(110, 105);
    await waitFor(() => expect(card()!.textContent).toContain('Lo que está dentro de contenido etiquetado (marcado) aún no puede cambiar de orden.'));
    expect(ways()).toEqual([]);
  });

  it('sends several items together and keeps them selected together', async () => {
    const { click, press, ways, asked, selected, order, status } = await open([red, green, hello, photo]);
    click(400, 300);
    click(110, 105, { shiftKey: true });
    await waitFor(() => expect(ways()).toHaveLength(4));
    await press('toFront');
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
    expect(order()).toEqual(['red', 'photo', 'green', 'hello']);
    expect(selected()).toBe(2);
    expect(status()).toBe('Brought to front.');
    await press('toBack');
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    expect(asked).toEqual(['green+hello toFront', 'green+hello toBack']);
    expect(selected()).toBe(2);
  });

  it('makes a step for each of two quick presses, both on the same item, and an undo takes back the last', async () => {
    const step = gate();
    const { click, button, ways, asked, order, scroller } = await open([red, blue, green], (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        return engine.applyEdit(...args);
      },
    }));
    click(310, 205);
    await waitFor(() => expect(ways()).toHaveLength(2));
    await act(async () => {
      fireEvent.click(button('forward'));
      fireEvent.click(button('forward'));
    });
    await ctrl(scroller(), 'z');
    await step.land();
    await step.land();
    expect(asked).toEqual(['red forward', 'red forward']);
    await waitFor(() => expect(order()).toEqual(['blue', 'red', 'green']));
  });

  it('says what a quick press found: nothing left to pass', async () => {
    const { click, button, ways, asked, order, status, selected } = await open([red, green]);
    click(310, 205);
    await waitFor(() => expect(ways()).toHaveLength(2));
    await act(async () => {
      fireEvent.click(button('forward'));
      fireEvent.click(button('forward'));
    });
    await waitFor(() => expect(status()).toBe('Nothing above it overlaps it.'));
    expect(asked).toEqual(['red forward', 'red forward']);
    expect(order()).toEqual(['green', 'red']);
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
    expect(selected()).toBe(1);
  });

  it('refuses a press made behind an undo: the item has other names by then', async () => {
    const step = gate();
    const { click, button, ways, asked, order, scroller, findByText } = await open([red, blue, green], (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        return engine.applyEdit(...args);
      },
    }));
    click(310, 205);
    await waitFor(() => expect(ways()).toHaveLength(2));
    await act(async () => void fireEvent.click(button('forward')));
    await ctrl(scroller(), 'z');
    await act(async () => void fireEvent.click(button('toFront')));
    await step.land();
    expect(await findByText('The page changed before the order could be changed. Nothing was changed.')).toBeTruthy();
    expect(asked).toEqual(['red forward']);
    expect(order()).toEqual(['red', 'blue', 'green']);
  });

  it('asks nothing while an arrow pressed behind a step moves the item, and says nothing went wrong', async () => {
    const [step, read] = [gate(), gate()];
    let reads = 0;
    const { click, button, ways, asked, edits, scroller, queryByText } = await open([red, blue, green], (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        const answer = await engine.applyEdit(...args);
        return args[1].kind === 'restackContent' ? answer : { ...answer, paintRevision: 99 };
      },
      // What the second read offers is not known while the move runs.
      restackOffer: async (...args) => {
        if (++reads > 1) await read.wait();
        return engine.restackOffer(...args);
      },
    }));
    click(310, 205);
    await waitFor(() => expect(ways()).toHaveLength(2));
    await act(async () => void fireEvent.click(button('forward')));
    await act(async () => void fireEvent.keyDown(scroller(), { key: 'ArrowRight' }));
    await step.land();
    await waitFor(() => expect(step.waiting()).toBe(1));
    await act(async () => void fireEvent.click(button('toFront')));
    await step.land();
    if (step.waiting()) await step.land();
    expect(edits.map(({ kind }) => kind)).toEqual(['restackContent', 'movePath']);
    expect(asked).toEqual(['red forward']);
    expect(queryByText(/The page changed before/)).toBeNull();
  });

  it('asks nothing for an item pressed while the step before runs', async () => {
    const step = gate();
    const { click, button, ways, asked, status } = await open([red, green, hello], (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        return engine.applyEdit(...args);
      },
    }));
    click(400, 300);
    await waitFor(() => expect(ways()).toHaveLength(4));
    await act(async () => void fireEvent.click(button('toBack')));
    click(110, 105);
    await act(async () => void fireEvent.click(button('toFront')));
    await step.land();
    expect(asked).toEqual(['green toBack']);
    // Said of what is no longer selected, it would mislead.
    expect(status()).not.toBe('Sent to back.');
  });

  it('asks nothing while a copy is read or something is dragged', async () => {
    const copy = gate();
    const { click, down, press, button, ways, edits, scroller, getByRole } = await open([red, green], (engine) => ({
      copyContentSelection: async () => {
        await copy.wait();
        return engine.copyContentSelection();
      },
    }));
    click(310, 205);
    await waitFor(() => expect(ways()).toHaveLength(2));
    await act(async () => void fireEvent.click(within(getByRole('group', { name: 'Clipboard' })).getByRole('button', { name: 'Copy' })));
    expect(button('forward').getAttribute('aria-disabled')).toBe('true');
    await press('forward');
    expect(await ctrl(scroller(), ']')).toBe(true);
    await copy.land();
    expect(edits).toEqual([]);
    await waitFor(() => expect(ways()).toHaveLength(2));
    down(310, 205);
    await ctrl(scroller(), ']');
    expect(edits).toEqual([]);
  });

  it('lets a size still being typed go in first, and then sends that same text', async () => {
    const { click, press, button, ways, edits, asked, container } = await open([hello, photo]);
    click(110, 105);
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    const size = container.querySelector<HTMLInputElement>('.text-look input[inputmode="decimal"]')!;
    await waitFor(() => expect(size.readOnly).toBe(false));
    act(() => size.focus());
    fireEvent.change(size, { target: { value: '18' } });
    // The press leaves the field alone until it is a click: leaving it would start the change first.
    expect(fireEvent.mouseDown(button('toFront'))).toBe(false);
    await press('toFront');
    await waitFor(() => expect(asked).toEqual(['hello toFront']));
    expect(edits.map(({ kind }) => kind)).toEqual(['setTextStyle', 'restackContent']);
    expect(document.activeElement).toBe(button('toFront'));
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
  });

  it('says again why a value still being typed was refused, which the step would hide', async () => {
    const { click, press, button, ways, asked, status, edits, container, findByText, queryByText } = await open([hello, photo]);
    click(110, 105);
    const size = container.querySelector<HTMLInputElement>('.text-look input[inputmode="decimal"]')!;
    await waitFor(() => expect(size.readOnly).toBe(false));
    act(() => size.focus());
    fireEvent.change(size, { target: { value: 'big' } });
    await press('toFront');
    await waitFor(() => expect(asked).toEqual(['hello toFront']));
    expect(edits.map(({ kind }) => kind)).toEqual(['restackContent']);
    expect(status()).toBe('Brought to front.');
    expect(await findByText(/The field was put back/)).toBeTruthy();
    expect(document.activeElement).toBe(button('toFront'));
    // Once: the next step has nothing to do with it.
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
    await press('toBack');
    await waitFor(() => expect(status()).toBe('Sent to back.'));
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    expect(queryByText(/The field was put back/)).toBeNull();
  });

  /** The letter spacing's field, once it may be typed in. */
  const lettersOf = async (container: HTMLElement) => {
    const letters = await waitFor(() => container.querySelector<HTMLInputElement>('.text-look__letters input')!);
    await waitFor(() => expect(letters.readOnly).toBe(false));
    return letters;
  };

  it('lets a letter spacing still being typed go in first, and then sends that same text', async () => {
    const { click, press, ways, edits, asked, container } = await open([hello, photo]);
    click(110, 105);
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    const letters = await lettersOf(container);
    act(() => letters.focus());
    fireEvent.change(letters, { target: { value: '0.5' } });
    await press('toFront');
    await waitFor(() => expect(asked).toEqual(['hello toFront']));
    expect(edits).toMatchObject([{ kind: 'setTextStyle', change: { letterSpacingPt: 0.5 } }, { kind: 'restackContent' }]);
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
  });

  it.each(['still typed', 'just entered'])('says again why the core refused a letter spacing %s', async (how) => {
    const { click, press, ways, asked, status, container, findByText } = await open([hello, photo], (engine) => ({
      applyEdit: async (handle, edit) => {
        if (edit.kind === 'setTextStyle') throw new EngineError('UnsupportedOperation', 'the core says why', 'letterSpacingOutOfRange');
        return engine.applyEdit(handle, edit);
      },
    }));
    click(110, 105);
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    const letters = await lettersOf(container);
    act(() => letters.focus());
    fireEvent.change(letters, { target: { value: '50' } });
    const reason = /Letter spacing is a number/;
    if (how === 'just entered') {
      fireEvent.keyDown(letters, { key: 'Enter' });
      await findByText(reason);
      await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    }
    await press('toFront');
    await waitFor(() => expect(status()).toBe('Brought to front.'));
    expect(asked).toEqual(['hello toFront']);
    expect(await findByText(reason)).toBeTruthy();
  });

  it('is off while a letter spacing goes in, and the steps held behind that go in before it', async () => {
    const step = gate();
    const { click, press, button, ways, edits, asked, container, getByRole } = await open([hello, photo], (engine) => ({
      applyEdit: async (...args) => {
        if (args[1].kind === 'setTextStyle') await step.wait();
        return engine.applyEdit(...args);
      },
    }));
    click(110, 105);
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    await lettersOf(container);
    const apart = getByRole('button', { name: 'Letters further apart' });
    for (let press = 0; press < 3; press++) fireEvent.click(apart);
    await waitFor(() => expect(step.waiting()).toBe(1));
    expect(ways()).toEqual([]);
    await press('toFront');
    await step.land();
    await waitFor(() => expect(step.waiting()).toBe(1));
    expect(ways()).toEqual([]);
    await step.land();
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    expect(asked).toEqual([]);
    expect(edits).toMatchObject([{ change: { letterSpacingPt: 0.1 } }, { change: { letterSpacingPt: 0.3 } }]);
    await press('toFront');
    await waitFor(() => expect(asked).toEqual(['hello toFront']));
    expect(button('toFront')).toBeTruthy();
  });

  it('leaves the look to its own steps once its step is in, though what the item can do now is not read yet', async () => {
    const step = gate();
    let offers = 0;
    const { click, press, ways, edits, asked, container, getByRole } = await open([hello, photo], (engine) => ({
      restackOffer: (...args) => (++offers === 2 ? new Promise(() => {}) : engine.restackOffer(...args)),
      applyEdit: async (...args) => {
        if (args[1].kind === 'setTextStyle') await step.wait();
        return engine.applyEdit(...args);
      },
    }));
    click(110, 105);
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    await lettersOf(container);
    await press('toFront');
    await waitFor(() => expect(offers).toBe(2));
    await lettersOf(container);
    const apart = getByRole('button', { name: 'Letters further apart' });
    fireEvent.click(apart);
    await waitFor(() => expect(step.waiting()).toBe(1));
    expect(apart.getAttribute('aria-disabled')).toBeNull();
    expect(ways()).toEqual([]);
    fireEvent.click(apart);
    await step.land();
    await waitFor(() => expect(step.waiting()).toBe(1));
    await step.land();
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
    expect(asked).toEqual(['hello toFront']);
    expect(edits.slice(1)).toMatchObject([{ change: { letterSpacingPt: 0.1 } }, { change: { letterSpacingPt: 0.2 } }]);
  });

  it('keeps its buttons where they are while a line of a paragraph is sent, for the next quick press', async () => {
    const step = gate();
    const under: Named = { ...hello, name: 'under', id: 6, ...at(100, 114, 40, 12), text: 'World' };
    const { click, button, ways, asked, container, getByRole, getByText } = await open([hello, under, photo], (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        return engine.applyEdit(...args);
      },
      readParagraphBlocks: async () => {
        const { runs } = await engine.readPageContent();
        const lines = [...runs].sort((a, b) => a.rect.top - b.rect.top).map(({ id, rect, text }) => ({ runIds: [id], rect, text }));
        return [{ pageIndex: 0, runIds: lines.flatMap(({ runIds }) => runIds), rect: lines[0]!.rect, text: 'Hello\nWorld', lines, leadingPt: 14, alignment: 'left' } as unknown as TextBlock];
      },
    }));
    click(110, 105);
    await waitFor(() => expect(getByRole('checkbox', { name: 'Whole paragraph' })).toBeTruthy());
    await waitFor(() => expect(ways()).toContain('toFront'));
    /** What stands over the buttons, by its rows. */
    const over = () => [...container.querySelectorAll('.text-look > *, .text-look__why')].map(({ className, textContent }) => (className === 'text-look__why' ? textContent : className));
    const box = () => getByRole('checkbox', { name: 'Whole paragraph' }) as HTMLInputElement;
    const hint = () => getByText(/^Tick “Whole paragraph”/).style.visibility;
    expect(box().getAttribute('aria-disabled')).toBeNull();
    const before = over();
    const seen = new Set([before.join('|')]);
    const watch = new MutationObserver(() => seen.add(over().join('|')));
    watch.observe(container, { subtree: true, childList: true, characterData: true });
    await act(async () => void fireEvent.click(button('forward')));
    await waitFor(() => expect(step.waiting()).toBe(1));
    expect(over()).toEqual(before);
    // The box does nothing meanwhile: it says so, and nobody is told to tick it.
    expect(box().getAttribute('aria-disabled')).toBe('true');
    expect(hint()).toBe('hidden');
    fireEvent.click(box());
    expect(box().checked).toBe(false);
    await step.land();
    await waitFor(() => expect(asked).toHaveLength(1));
    await waitFor(() => expect(ways()).toContain('backward'));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    watch.disconnect();
    expect(box().getAttribute('aria-disabled')).toBeNull();
    expect(hint()).toBe('');
    expect([...seen]).toEqual([before.join('|')]);
  });

  it('asks for no size or colour from the press until its step is in, and keeps the text selected', async () => {
    const step = gate();
    const { click, button, ways, edits, asked, selected, container, getByRole, queryByText } = await open([hello, photo], (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        return engine.applyEdit(...args);
      },
    }));
    click(110, 105);
    const size = container.querySelector<HTMLInputElement>('.text-look input[inputmode="decimal"]')!;
    await waitFor(() => expect(size.readOnly).toBe(false));
    fireEvent.change(size, { target: { value: '18' } });
    await act(async () => void fireEvent.click(button('toFront')));
    const larger = getByRole('button', { name: 'Larger text' });
    const red = getByRole('button', { name: 'Red' });
    // Behind the size, and then while the order itself changes.
    for (const _ of ['size', 'order']) {
      expect(size.readOnly).toBe(true);
      expect(red.getAttribute('aria-disabled')).toBe('true');
      await act(async () => void fireEvent.click(larger));
      await act(async () => void fireEvent.click(red));
      expect(step.waiting()).toBe(1);
      await step.land();
    }
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
    expect(edits.map(({ kind }) => kind)).toEqual(['setTextStyle', 'restackContent']);
    expect(asked).toEqual(['hello toFront']);
    expect(selected()).toBe(1);
    expect(queryByText(/The page changed before/)).toBeNull();
    // And then again.
    await waitFor(() => expect(size.readOnly).toBe(false));
    expect(red.getAttribute('aria-disabled')).toBeNull();
  });

  it('never shows what another selection could do', async () => {
    const [step, read] = [gate(), gate()];
    let reads = 0;
    const { click, card, button, ways, asked } = await open([red, green, hello], (engine) => ({
      applyEdit: async (...args) => {
        await step.wait();
        return engine.applyEdit(...args);
      },
      restackOffer: async (...args) => {
        if (++reads > 1) await read.wait();
        return engine.restackOffer(...args);
      },
    }));
    const nothingKnown = () => {
      expect(ways()).toEqual([]);
      expect(button('backward').title).toBe('Send backward');
    };
    // At the back: two ways are off, each with its reason.
    click(310, 205);
    await waitFor(() => expect(ways()).toEqual(['toFront', 'forward']));
    // Pressed for the next one before what that can do is known.
    click(400, 300);
    nothingKnown();
    await act(async () => void fireEvent.click(button('forward')));
    nothingKnown();
    await step.land();
    nothingKnown();
    expect(asked).toEqual(['green forward']);
    // The first of the two reads was for the page before the step.
    await waitFor(() => expect(read.waiting()).toBe(2));
    await read.land();
    nothingKnown();
    await read.land();
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
    // Another one pressed while a step of this one runs.
    await act(async () => void fireEvent.click(button('toBack')));
    expect(ways()).toEqual(['backward', 'toBack']);
    click(110, 105);
    nothingKnown();
    await step.land();
    // The step repainted the page, which lets that press go; pressed again it is asked about anew.
    await waitFor(() => expect(card()).toBeNull());
    click(110, 105);
    await waitFor(() => expect(read.waiting()).toBe(1));
    nothingKnown();
    await read.land();
    // In front of the other two.
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
  });

  it('ignores an answer that comes for what was selected before', async () => {
    const read = gate();
    const { click, ways } = await open([red, green, hello], (engine) => ({
      restackOffer: async (...args) => {
        await read.wait();
        return engine.restackOffer(...args);
      },
    }));
    click(110, 105);
    click(400, 300);
    await waitFor(() => expect(read.waiting()).toBe(2));
    await read.land();
    expect(ways()).toEqual([]);
    await read.land();
    await waitFor(() => expect(ways()).toHaveLength(4));
  });

  it('offers every way where the page cannot say, and words what the core then refuses', async () => {
    const { click, press, ways, status } = await open([red, green], () => ({ restackOffer: async () => null }), 'es');
    click(400, 300);
    await waitFor(() => expect(ways()).toHaveLength(4));
    await press('toFront');
    await waitFor(() => expect(status()).toBe('Ya está al frente.'));
    await press('toBack');
    await waitFor(() => expect(status()).toBe('Se envió al fondo.'));
  });

  it('says to save and open the saved file when only that would tell the item from another', async () => {
    const { click, press, ways, findByText } = await open([red, green], () => ({
      applyEdit: async () => {
        throw new EngineError('SaveFirst', 'There is already an unsaved edit here');
      },
    }), 'es');
    click(400, 300);
    await waitFor(() => expect(ways()).toHaveLength(2));
    await press('toBack');
    expect(await findByText('Tiene cambios sin guardar: guarda el documento y abre el archivo guardado para cambiar su orden.')).toBeTruthy();
  });

  it('goes with the mode, and is off while text is being typed', async () => {
    const { click, card, ways, button, getByRole } = await open([hello, photo]);
    click(110, 105);
    await waitFor(() => expect(ways()).toHaveLength(2));
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Edit text' })));
    await waitFor(() => expect(ways()).toEqual([]));
    expect(button('toFront').title).toBe('Bring to front: Finish typing to change the order.');
    fireEvent.click(getByRole('button', { name: 'Done' }));
    expect(card()).toBeNull();
  });

  it('gives the keyboard back to the pages when an undo lets the selection go', async () => {
    const { click, press, ways, card, scroller } = await open([red, green]);
    click(310, 205);
    await waitFor(() => expect(ways()).toHaveLength(2));
    await press('forward');
    await waitFor(() => expect(ways()).toEqual(['backward', 'toBack']));
    await ctrl(document.activeElement!, 'z');
    await waitFor(() => expect(card()).toBeNull());
    expect(document.activeElement).toBe(scroller());
  });
});

describe('the keys that change the order', () => {
  it('are the Linux shell’s, from the pages', async () => {
    const { click, scroller, ways, asked } = await open([red, blue, green]);
    click(310, 205);
    for (const [key, shiftKey, offered] of [
      [']', false, 4],
      ['}', true, 2],
      ['[', false, 4],
      ['{', true, 2],
    ] as const) {
      expect(await ctrl(scroller(), key, { shiftKey })).toBe(true);
      await waitFor(() => expect(ways()).toHaveLength(offered));
    }
    expect(asked).toEqual(['red forward', 'red toFront', 'red backward', 'red toBack']);
  });

  it('say why they do nothing, and never leave the browser to go back meanwhile', async () => {
    const { click, scroller, ways, status, edits } = await open([red, green]);
    click(310, 205);
    await waitFor(() => expect(ways()).toHaveLength(2));
    expect(await ctrl(scroller(), '[')).toBe(true);
    expect(status()).toBe('Nothing below it overlaps it.');
    // Held down, it is one step.
    expect(await ctrl(scroller(), ']', { repeat: true })).toBe(true);
    expect(edits).toEqual([]);
  });

  it('are the browser’s with nothing selected, where text is typed, and with ⌘', async () => {
    const { click, scroller, ways, edits, container, getByLabelText } = await open([hello, photo]);
    expect(await ctrl(scroller(), ']')).toBe(false);
    click(110, 105);
    await waitFor(() => expect(ways()).toHaveLength(2));
    const size = container.querySelector('.text-look input[inputmode="decimal"]')!;
    expect(await ctrl(size, ']')).toBe(false);
    expect(await ctrl(getByLabelText('Beside the editor'), ']')).toBe(false);
    expect(await ctrl(scroller(), ']', { ctrlKey: false, metaKey: true })).toBe(false);
    expect(edits).toEqual([]);
  });
});
