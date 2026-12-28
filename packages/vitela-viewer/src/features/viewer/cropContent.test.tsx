// Cropping the selected image in "Edit content": the button, the fields and
// the handles, what is asked of the engine and when, what ends a crop with
// nothing written, and what is said and focused. A small in-memory engine
// stands in for the core.

import { act, cleanup, fireEvent, render, waitFor, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { EngineError, type ContentClip, type ContentImage, type ContentRun, type CropOffer, type CropSides, type Edit, type EditedDocument, type Engine, type PageContent, type TextFormat } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import { LocaleProvider } from '../../i18n/LocaleContext';
import type { OpenDocument } from '../document/useDocument';
import { MarkDirtyContext, SaveWaitsForEditsContext } from '../save/MarkDirtyContext';
import { DocumentViewer } from './DocumentViewer';

const SCALE = 96 / 72;
const NONE: CropSides = { left: 0, top: 0, right: 0, bottom: 0 };
/** The whole image, wherever its crop leaves it. */
interface Photo {
  readonly name: string;
  readonly id: number;
  readonly left: number;
  readonly top: number;
  readonly inline: boolean;
  readonly hidden: CropSides;
  readonly pending?: boolean;
}
const WIDTH = 200;
const HEIGHT = 100;
const photo: Photo = { name: 'photo', id: 2, left: 90, top: 200, inline: false, hidden: NONE };
const other: Photo = { ...photo, name: 'other', id: 3, top: 400 };
const hello: ContentRun = { kind: 'run', id: 1, pageIndex: 0, pending: false, rect: { left: 100, top: 100, width: 40, height: 12 }, fontName: 'F1', fontKind: 'standard14', text: 'Hello', editable: true };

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

/** Crops its images, each time under other ids, as a checkpoint would leave them. */
function croppingEngine(initial: readonly Photo[]) {
  let states: { readonly photos: readonly Photo[]; readonly revision: number }[] = [{ photos: initial, revision: 0 }];
  let revision = 0;
  const now = () => states.at(-1)!.photos;
  const edits: Edit[] = [];
  const asked: string[] = [];
  const wholes: number[] = [];
  const named = (id: number) => {
    const found = now().find((photo) => photo.id === id);
    if (!found) throw new EngineError('UnsupportedOperation', 'the page has no item with that id now');
    return found;
  };
  const answer = (more: Partial<EditedDocument> = {}): EditedDocument =>
    ({ info, canUndo: states.length > 1, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [], paintRevision: states.at(-1)!.revision, ...more }) as EditedDocument;
  const push = (photos: readonly Photo[]) => {
    states = [...states, { photos, revision: ++revision }];
  };
  const imageOf = ({ id, left, top, inline, hidden, pending = false }: Photo): ContentImage => ({
    kind: 'image',
    id,
    pageIndex: 0,
    pending,
    inline,
    rect: { left: left + hidden.left, top: top + hidden.top, width: WIDTH - hidden.left - hidden.right, height: HEIGHT - hidden.top - hidden.bottom },
  });
  const engine = {
    renderPage: async () => ({ width: 1, height: 1, rgba: new Uint8ClampedArray(4) }),
    renderUncropped: async (_handle: number, _page: number, imageId: number) => {
      wholes.push(imageId);
      return { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };
    },
    readPageContent: async (): Promise<PageContent> => ({ runs: [hello], images: now().map(imageOf), paths: [] }),
    readParagraphBlocks: async () => [],
    textRunLook: async () => null,
    textRunStyle: async () => null,
    textRunFontProgram: async () => null,
    checkImageReplacement: async () => {},
    copyContentSelection: async (): Promise<ContentClip> => ({ pdf: new Uint8Array(), bbox: [0, 0, WIDTH, HEIGHT], rect: { left: 90, top: 550, width: WIDTH, height: HEIGHT }, fromEncrypted: false }),
    copyTextFormat: async (): Promise<TextFormat> => ({ sizePt: 12 }),
    textOffer: async () => ({ runs: [{ sizePt: 12, color: { r: 0, g: 0, b: 0 }, letterSpacingPt: 0, sizeRefusal: null, colorRefusal: null }], paragraph: null }),
    restackOffer: async () => null,
    transformOffer: async () => ({ refusal: null, angle: 0, oblique: false }),
    cropOffer: async (_handle: number, _page: number, id: number): Promise<CropOffer> => {
      const { left, top, inline, hidden } = named(id);
      const corners = [[0, 0], [WIDTH, 0], [WIDTH, HEIGHT], [0, HEIGHT]].map(([x, y]) => ({ x: left + x!, y: top + y! }));
      return { refusal: inline ? 'CropInline' : null, hidden, corners: inline ? null : (corners as unknown as CropOffer['corners']), least: 0.01 };
    },
    applyEdit: async (_handle: number, edit: Edit) => {
      edits.push(edit);
      if (edit.kind === 'pasteContent') {
        push([...now(), { ...photo, name: 'pasted', id: 9, left: edit.at.x, top: edit.at.y, pending: true }]);
        return answer();
      }
      if (edit.kind === 'transformContent') {
        push(now().map((photo) => ({ ...photo, id: photo.id + 10 })));
        return answer({ transformedMembers: { ...edit.members, imageIds: edit.members.imageIds.map((id) => id + 10) } });
      }
      if (edit.kind !== 'cropImage') return answer();
      const { imageId, hidden } = edit;
      const chosen = named(imageId);
      asked.push(`${chosen.name} ${[hidden.left, hidden.top, hidden.right, hidden.bottom].map((side) => Math.round(side * 100) / 100).join(' ')}`);
      push(now().map((photo) => ({ ...photo, id: photo.id + 10, hidden: photo === chosen ? hidden : photo.hidden })));
      return answer({ croppedMembers: { runIds: [], imageIds: [imageId + 10], pathIds: [] } });
    },
    undo: async () => {
      states = states.slice(0, -1);
      return answer();
    },
  } satisfies Partial<Engine>;
  return { engine, edits, asked, wholes };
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
  en: { mode: 'Edit content', card: 'Crop the image', crop: 'Crop', apply: 'Apply crop', cancel: 'Cancel', remove: 'Remove crop' },
  es: { mode: 'Editar contenido', card: 'Recortar la imagen', crop: 'Recortar', apply: 'Aplicar recorte', cancel: 'Cancelar', remove: 'Quitar el recorte' },
} as const;
type Button = 'crop' | 'apply' | 'cancel' | 'remove';
type Side = 'left' | 'top' | 'right' | 'bottom';
const ORDER: readonly Side[] = ['left', 'top', 'right', 'bottom'];

async function open(photos: readonly Photo[] = [photo, other], overrides: (fake: ReturnType<typeof croppingEngine>['engine']) => Partial<Engine> = () => ({}), locale: 'en' | 'es' = 'en') {
  const fake = croppingEngine(photos);
  const names = NAMES[locale];
  const view = render(
    <LocaleProvider locale={locale}>
      <Host engine={fakeEngine({ ...fake.engine, ...overrides(fake.engine) })} />
    </LocaleProvider>,
  );
  const layer = () => view.container.querySelector<HTMLElement>('.content-layer')!;
  await waitFor(() => expect(layer().dataset.state).toBe('ready'));
  const point = (x: number, y: number, buttons: number, more = {}) => ({ pointerId: 1, button: 0, buttons, isPrimary: true, clientX: x * SCALE, clientY: y * SCALE, ...more });
  const click = (x: number, y: number, more = {}) => {
    fireEvent.pointerDown(layer(), point(x, y, 1, more));
    fireEvent.pointerUp(layer(), point(x, y, 0, more));
  };
  const card = () => view.queryByRole('group', { name: names.card });
  const button = (which: Button) => within(card()!).getByRole('button', { name: names[which] });
  const press = async (which: Button) => {
    fireEvent.mouseDown(button(which));
    await act(async () => void fireEvent.click(button(which)));
  };
  const ready = () => waitFor(() => expect(button('crop').getAttribute('aria-disabled')).toBeNull());
  /** Selects the photo and starts cropping it. */
  const start = async (y = 250) => {
    click(190, y);
    await ready();
    await press('crop');
    expect(cropping()).toBe(true);
  };
  const cropping = () => view.container.querySelector('.crop-shade') !== null;
  const fields = () => within(card()!).queryAllByRole<HTMLInputElement>('textbox');
  const values = () => fields().map(({ value }) => value);
  const field = (side: Side) => fields()[ORDER.indexOf(side)]!;
  const type = (side: Side, text: string) => {
    act(() => field(side).focus());
    fireEvent.change(field(side), { target: { value: text } });
  };
  const key = async (target: Element, name: string, more = {}) => act(async () => void fireEvent.keyDown(target, { key: name, ...more }));
  const handle = (name: string) => view.getByRole('button', { name });
  const pull = (name: string, dx: number, dy: number, more = {}) => {
    fireEvent.pointerDown(handle(name), point(0, 0, 1, more));
    fireEvent.pointerMove(handle(name), point(dx, dy, 1, more));
  };
  const drop = (name: string, dx: number, dy: number) => fireEvent.pointerUp(handle(name), point(dx, dy, 0));
  const status = () => within(view.getByRole('group', { name: names.mode })).getByRole('status').textContent;
  const selected = () => view.container.querySelectorAll('.content-outline[data-state="selected"]').length;
  const scroller = () => view.getByLabelText(/^(Pages|Páginas)/);
  return { ...view, ...fake, layer, point, click, card, button, press, ready, start, cropping, fields, values, field, type, key, handle, pull, drop, status, selected, scroller };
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

const painted: unknown[] = [];
beforeEach(() => {
  painted.length = 0;
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(1000);
  vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(600);
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockImplementation(function (this: HTMLCanvasElement) {
    return { putImageData: () => void (this.className === 'crop-whole' && painted.push(this)) } as unknown as CanvasRenderingContext2D;
  } as never);
  vi.stubGlobal('ImageData', class {});
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});

describe('cropping the selected image', () => {
  it('writes nothing until Apply, then one step, said, on the same image, with the focus where it was', async () => {
    const { start, button, press, type, values, cropping, ready, asked, edits, status, selected } = await open();
    await start();
    expect(document.activeElement).toBe(button('apply'));
    expect(status()).toContain('Drag');
    expect(values()).toEqual(['0', '0', '0', '0']);
    type('left', '20');
    type('bottom', '10,5');
    expect(edits).toEqual([]);
    await press('apply');
    await ready();
    expect(asked).toEqual(['photo 20 0 0 10.5']);
    expect(cropping()).toBe(false);
    expect(status()).toBe('Image cropped.');
    expect(document.activeElement).toBe(button('crop'));
    expect(selected()).toBe(1);
  });

  it('drags the sides and the corners, what is hidden shown as it goes', async () => {
    const { start, pull, drop, values, press, ready, asked, container } = await open();
    await start();
    const before = container.querySelector('.crop-shade')!.getAttribute('d');
    pull('Crop the left side', 30, 9);
    expect(values()).toEqual(['30', '0', '0', '0']);
    expect(container.querySelector('.crop-shade')!.getAttribute('d')).not.toBe(before);
    drop('Crop the left side', 30, 9);
    pull('Crop the bottom right corner', -15, -5, { pointerType: 'touch' });
    drop('Crop the bottom right corner', -15, -5);
    expect(values()).toEqual(['30', '0', '15', '5']);
    await press('apply');
    await ready();
    expect(asked).toEqual(['photo 30 0 15 5']);
  });

  it('puts the side back when the browser takes the drag, and moves nothing for a tap on a handle', async () => {
    const { start, pull, drop, handle, values, layer, point, edits } = await open();
    await start();
    pull('Crop the top side', 0, 20);
    expect(values()[1]).toBe('20');
    fireEvent.pointerCancel(handle('Crop the top side'), point(0, 20, 0));
    expect(values()[1]).toBe('0');
    pull('Crop the top side', 0, 1);
    drop('Crop the top side', 0, 1);
    expect(values()[1]).toBe('0');
    expect(layer().querySelectorAll('.image-edit__handle')).toHaveLength(0);
    expect(edits).toEqual([]);
  });

  it('starts from the crop it has, shows the hidden part and takes it away as a step', async () => {
    const hidden = { left: 40, top: 0, right: 0, bottom: 10 };
    const { start, values, press, button, key, field, ready, asked, wholes, status, cropping } = await open([{ ...photo, hidden }]);
    await start();
    expect(values()).toEqual(['40', '0', '0', '10']);
    await waitFor(() => expect(painted.length).toBeGreaterThan(0));
    expect(wholes).toEqual([2]);
    await key(field('left'), 'Escape');
    expect(cropping()).toBe(false);
    expect(asked).toEqual([]);
    await press('remove');
    await ready();
    expect(asked).toEqual(['photo 0 0 0 0']);
    expect(status()).toBe('The whole image is visible again.');
    expect(button('remove').getAttribute('aria-disabled')).toBe('true');
    await press('remove');
    expect(status()).toBe('This image is not cropped.');
    expect(asked).toHaveLength(1);
  });

  it('asks for no picture of what is whole, and does without one that cannot be drawn', async () => {
    const whole = await open();
    await whole.start();
    expect(whole.wholes).toEqual([]);
    cleanup();
    const { start, type, press, ready, asked, status } = await open([{ ...photo, hidden: { ...NONE, left: 40 } }], () => ({
      renderUncropped: async () => {
        throw new EngineError('SaveFirst', 'only the saved file tells');
      },
    }));
    await start();
    expect(painted).toEqual([]);
    type('left', '10');
    await press('apply');
    await ready();
    expect(asked).toEqual(['photo 10 0 0 0']);
    expect(status()).toBe('Image cropped.');
  });

  it('paints no late picture of an image it no longer crops', async () => {
    const whole = gate();
    const { start, press, container } = await open([{ ...photo, hidden: { ...NONE, left: 40 } }], () => ({
      renderUncropped: async () => {
        await whole.wait();
        return { width: 1, height: 1, rgba: new Uint8ClampedArray(4) };
      },
    }));
    await start();
    await press('cancel');
    await whole.land();
    expect(painted).toEqual([]);
    expect(container.querySelector('.crop-whole')).toBeNull();
  });

  it('puts back what is no length or would hide it all, says so and goes on', async () => {
    const { start, type, field, press, key, values, status, cropping, edits } = await open();
    await start();
    type('left', '30');
    type('top', 'big');
    await press('apply');
    expect(values()).toEqual(['30', '0', '0', '0']);
    expect(status()).toBe('Type how much to hide, as 0 or more. The field was put back.');
    type('right', '169');
    await key(field('right'), 'Enter');
    expect(values()).toEqual(['30', '0', '0', '0']);
    expect(status()).toBe('That would hide the whole image, or almost all of it. The field was put back.');
    expect(cropping()).toBe(true);
    expect(edits).toEqual([]);
  });

  it('is applied by Enter and left by Escape from the pages, which take the other keys', async () => {
    const { start, type, key, scroller, cropping, ready, asked, edits, selected, status } = await open();
    await start();
    type('left', '12');
    act(() => scroller().focus());
    for (const name of ['ArrowLeft', 'Delete', 'Backspace']) await key(scroller(), name);
    expect(edits).toEqual([]);
    expect(cropping()).toBe(true);
    await key(scroller(), 'Escape');
    expect(cropping()).toBe(false);
    expect(status()).toBe('The crop was cancelled. Nothing was changed.');
    expect(selected()).toBe(1);
    await start();
    type('left', '12');
    act(() => scroller().focus());
    await key(scroller(), 'Enter');
    await ready();
    expect(asked).toEqual(['photo 12 0 0 0']);
  });

  it('keeps the crop when Apply comes while a pointer is down on the page', async () => {
    const { start, type, container, point, press, key, scroller, cropping, values, ready, edits, asked } = await open();
    await start();
    type('left', '12');
    // Held on the image while another hand has the keyboard.
    const cover = container.querySelector('.crop-cover')!;
    fireEvent.pointerDown(cover, point(190, 250, 1));
    await press('apply');
    await key(scroller(), 'Enter');
    expect(cropping()).toBe(true);
    expect(values()).toEqual(['12', '0', '0', '0']);
    expect(edits).toEqual([]);
    fireEvent.pointerUp(cover, point(190, 250, 0));
    await press('apply');
    await ready();
    expect(asked).toEqual(['photo 12 0 0 0']);
  });

  it('is not ended by the Enter that began it, held down', async () => {
    const { click, ready, getByRole, key, scroller, cropping, type, edits } = await open();
    click(190, 250);
    await ready();
    await act(async () => void fireEvent.click(within(getByRole('toolbar', { name: /image/i })).getByRole('button', { name: 'Crop' })));
    await key(scroller(), 'Enter', { repeat: true });
    expect(cropping()).toBe(true);
    type('left', '12');
    await key(scroller(), 'Enter', { repeat: true });
    expect(cropping()).toBe(true);
    expect(edits).toEqual([]);
  });

  it('says a bad length was put back wherever the focus goes', async () => {
    const { start, type, values, status, getByRole, cropping } = await open();
    await start();
    type('top', 'big');
    act(() => getByRole('button', { name: 'Done' }).focus());
    expect(values()[1]).toBe('0');
    expect(status()).toBe('Type how much to hide, as 0 or more. The field was put back.');
    expect(cropping()).toBe(true);
  });

  it('applies nothing from beside the image either when a length is put back', async () => {
    const { start, type, getByRole, values, status, cropping, edits } = await open();
    await start();
    type('left', '30');
    type('top', 'big');
    const apply = within(getByRole('toolbar', { name: /image/i })).getByRole('button', { name: 'Apply crop' });
    // A press that is let through takes the focus from the field.
    if (fireEvent.mouseDown(apply)) act(() => apply.focus());
    await act(async () => void fireEvent.click(apply));
    expect(cropping()).toBe(true);
    expect(values()).toEqual(['30', '0', '0', '0']);
    expect(status()).toContain('The field was put back.');
    expect(edits).toEqual([]);
  });

  it('records nothing when nothing changed', async () => {
    const { start, press, cropping, edits } = await open([{ ...photo, hidden: { ...NONE, left: 40.02 } }]);
    await start();
    await press('apply');
    expect(cropping()).toBe(false);
    expect(edits).toEqual([]);
  });

  it('starts and ends beside the image too, with the pages keeping the keyboard', async () => {
    const { click, ready, getByRole, cropping, scroller, pull, drop, asked } = await open();
    click(190, 250);
    await ready();
    const bar = () => within(getByRole('toolbar', { name: /image/i }));
    await act(async () => void fireEvent.click(bar().getByRole('button', { name: 'Crop' })));
    expect(cropping()).toBe(true);
    expect(document.activeElement).toBe(scroller());
    await act(async () => void fireEvent.click(bar().getByRole('button', { name: 'Cancel' })));
    expect(cropping()).toBe(false);
    await act(async () => void fireEvent.click(bar().getByRole('button', { name: 'Crop' })));
    pull('Crop the right side', -25, 0);
    drop('Crop the right side', -25, 0);
    await act(async () => void fireEvent.click(bar().getByRole('button', { name: 'Apply crop' })));
    await ready();
    expect(asked).toEqual(['photo 0 0 25 0']);
  });
});

describe('what ends a crop with nothing written', () => {
  it('another image: a crop is never of any but the one it was started on', async () => {
    const { start, type, click, ready, cropping, press, values, asked, edits } = await open();
    await start();
    type('left', '30');
    click(190, 450);
    await ready();
    expect(cropping()).toBe(false);
    await press('crop');
    expect(values()).toEqual(['0', '0', '0', '0']);
    await press('cancel');
    click(190, 250);
    await ready();
    expect(cropping()).toBe(false);
    expect(edits).toEqual([]);
    expect(asked).toEqual([]);
  });

  it('a press on the image, where the crop is, ends nothing', async () => {
    const { start, type, container, point, cropping, values, edits } = await open();
    await start();
    type('left', '30');
    const cover = container.querySelector('.crop-cover')!;
    fireEvent.pointerDown(cover, point(190, 250, 1));
    fireEvent.pointerMove(cover, point(250, 300, 1));
    fireEvent.pointerUp(cover, point(250, 300, 0));
    fireEvent.doubleClick(cover);
    expect(cropping()).toBe(true);
    expect(values()[0]).toBe('30');
    expect(edits).toEqual([]);
  });

  it('an undo, and another step on the same image', async () => {
    const { start, type, press, ready, cropping, key, scroller, asked, getByRole } = await open();
    await start();
    type('left', '30');
    await press('apply');
    await ready();
    await press('crop');
    type('left', '60');
    await key(scroller(), 'z', { ctrlKey: true });
    await waitFor(() => expect(cropping()).toBe(false));
    await start(250);
    type('left', '60');
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Rotate 90° left' })));
    await ready();
    expect(cropping()).toBe(false);
    expect(asked).toEqual(['photo 30 0 0 0']);
  });

  it('an insert being armed, which beginning a crop disarms', async () => {
    const { start, type, press, cropping, status, getByRole, key, scroller, selected, edits, container } = await open();
    const insertText = () => getByRole('button', { name: 'Insert text' });
    await start();
    type('left', '30');
    await act(async () => void fireEvent.click(insertText()));
    expect(cropping()).toBe(false);
    expect(status()).toContain('Click the page where the text goes');
    // Escape is the insert's, and then nothing is left of the crop.
    await key(scroller(), 'Escape');
    expect(insertText().getAttribute('aria-pressed')).toBe('false');
    expect(cropping()).toBe(false);
    expect(selected()).toBe(1);

    await act(async () => void fireEvent.click(insertText()));
    await press('crop');
    expect(cropping()).toBe(true);
    expect(insertText().getAttribute('aria-pressed')).toBe('false');
    expect(status()).toContain('Drag');

    const file = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])], 'a.png', { type: 'image/png' });
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Insert image' })));
    expect(cropping()).toBe(true);
    await act(async () => void fireEvent.change(container.querySelector('.viewer__image-file')!, { target: { files: [file] } }));
    await waitFor(() => expect(getByRole('button', { name: 'Insert image' }).getAttribute('aria-pressed')).toBe('true'));
    expect(cropping()).toBe(false);
    await press('crop');
    expect(cropping()).toBe(true);
    expect(getByRole('button', { name: 'Insert image' }).getAttribute('aria-pressed')).toBe('false');
    expect(edits).toEqual([]);
  });

  it('a format copied and waiting for a text, which beginning a crop disarms', async () => {
    const { start, click, press, ready, card, cropping, status, getByRole, queryByRole, getAllByRole, key, type, scroller, selected, edits, asked, layer } = await open();
    const format = () => queryByRole('button', { name: 'Copy format' });
    const isArmed = () => format()?.getAttribute('aria-pressed') === 'true';
    const arm = async () => {
      await waitFor(() => expect(format()).not.toBeNull());
      await act(async () => void fireEvent.click(format()!));
      await waitFor(() => expect(isArmed()).toBe(true));
    };
    await start();
    // Of an image there is no format to copy; the press on the text ends the crop.
    expect(format()).toBeNull();
    type('left', '30');
    click(110, 106);
    await waitFor(() => expect(status()).toBe('Text “Hello” selected on page 1.'));
    expect(cropping()).toBe(false);
    await arm();
    // The image is no text: nothing is selected, and no crop comes back.
    click(190, 250);
    await waitFor(() => expect(status()).toBe('There is no text there to edit.'));
    expect(isArmed()).toBe(true);
    // Escape and Enter are the format's.
    await key(scroller(), 'Escape');
    expect(isArmed()).toBe(false);
    click(190, 270);
    await ready();
    expect(cropping()).toBe(false);

    // An image can be the one selected while it waits: a pasted one.
    await act(async () => void fireEvent.click(getAllByRole('button', { name: 'Copy' }).at(-1)!));
    click(110, 106);
    await arm();
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Paste' })));
    await waitFor(() => expect(card()).not.toBeNull());
    await ready();
    expect(isArmed()).toBe(true);
    await press('crop');
    expect(cropping()).toBe(true);
    expect(isArmed()).toBe(false);
    expect(layer().dataset.armed).toBeUndefined();
    expect(status()).toContain('Drag');
    // Now they are the crop's.
    await key(scroller(), 'Escape');
    expect(cropping()).toBe(false);
    expect(selected()).toBe(1);
    await press('crop');
    type('left', '20');
    await key(scroller(), 'Enter');
    await waitFor(() => expect(asked).toEqual(['pasted 20 0 0 0']));
    expect(edits.map(({ kind }) => kind)).toEqual(['pasteContent', 'cropImage']);
  });

  it('a format waiting stays over a turn and a mirror, and an image picked for the page lets it go', async () => {
    const { click, ready, card, getByRole, getAllByRole, queryByRole, edits, container } = await open();
    const format = () => queryByRole('button', { name: 'Copy format' })?.getAttribute('aria-pressed');
    click(190, 250);
    await ready();
    await act(async () => void fireEvent.click(getAllByRole('button', { name: 'Copy' }).at(-1)!));
    click(110, 106);
    await waitFor(() => expect(format()).toBe('false'));
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Copy format' })));
    await waitFor(() => expect(format()).toBe('true'));
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Paste' })));
    await waitFor(() => expect(card()).not.toBeNull());
    for (const name of ['Rotate 90° left', 'Mirror horizontally']) {
      await ready();
      await act(async () => void fireEvent.click(getByRole('button', { name })));
      await waitFor(() => expect(edits.at(-1)?.kind).toBe('transformContent'));
      expect(format()).toBe('true');
    }
    expect(edits).toHaveLength(3);
    const file = new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])], 'a.png', { type: 'image/png' });
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Insert image' })));
    expect(format()).not.toBe('true');
    // Copied again before the file is chosen: that is the newer then.
    click(110, 106);
    await waitFor(() => expect(format()).toBe('false'));
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Copy format' })));
    await waitFor(() => expect(format()).toBe('true'));
    await act(async () => void fireEvent.change(container.querySelector('.viewer__image-file')!, { target: { files: [file] } }));
    await waitFor(() => expect(getByRole('button', { name: 'Insert image' }).getAttribute('aria-pressed')).toBe('true'));
    expect(format()).not.toBe('true');
  });

  it('nothing of a format that was still being copied when it was begun', async () => {
    const copy = gate();
    const { click, press, ready, card, cropping, getByRole, getAllByRole, queryByRole } = await open(undefined, () => ({
      copyTextFormat: async () => {
        await copy.wait();
        return { sizePt: 12 };
      },
    }));
    click(190, 250);
    await ready();
    await act(async () => void fireEvent.click(getAllByRole('button', { name: 'Copy' }).at(-1)!));
    click(110, 106);
    await waitFor(() => expect(queryByRole('button', { name: 'Copy format' })).not.toBeNull());
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Copy format' })));
    await waitFor(() => expect(copy.waiting()).toBe(1));
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Paste' })));
    await waitFor(() => expect(card()).not.toBeNull());
    await ready();
    await press('crop');
    await copy.land();
    expect(cropping()).toBe(true);
    expect(queryByRole('button', { name: 'Copy format' })).toBeNull();
  });

  it('a press elsewhere, which says what it selects and not that a field was put back', async () => {
    const { start, type, click, cropping, status } = await open();
    await start();
    type('left', 'big');
    click(190, 450);
    await waitFor(() => expect(cropping()).toBe(false));
    expect(status()).toBe('Image selected on page 1.');
  });

  it('the end of the mode', async () => {
    const { start, type, getByRole, cropping, edits, card } = await open();
    await start();
    type('left', '30');
    await act(async () => void fireEvent.click(getByRole('button', { name: 'Done' })));
    expect(cropping()).toBe(false);
    expect(card()).toBeNull();
    expect(edits).toEqual([]);
  });

  it('keeps the handle held though a smaller zoom leaves it no room', async () => {
    const { start, pull, drop, getByRole, queryByRole, press, ready, asked } = await open([{ ...photo, hidden: { ...NONE, top: 20 } }]);
    await start();
    pull('Crop the left side', 30, 0);
    for (let step = 0; step < 6; step++) await act(async () => void fireEvent.click(getByRole('button', { name: 'Zoom out' })));
    expect(queryByRole('button', { name: 'Crop the right side' })).toBeNull();
    drop('Crop the left side', 30, 0);
    await press('apply');
    await ready();
    expect(asked).toHaveLength(1);
  });

  it('drops a drag with the crop it was of', async () => {
    const { start, pull, handle, key, scroller, cropping, press, values, point } = await open();
    await start();
    pull('Crop the left side', 30, 0);
    // Applied under the finger it would be half a drag.
    await key(scroller(), 'Enter');
    expect(cropping()).toBe(true);
    await key(scroller(), 'Escape');
    expect(cropping()).toBe(false);
    await press('crop');
    fireEvent.pointerMove(handle('Crop the left side'), point(50, 0, 1));
    expect(values()[0]).toBe('0');
  });
});

describe('what cannot be cropped', () => {
  it('says why, in the panel and when pressed, and asks nothing', async () => {
    const { click, card, press, button, status, cropping, edits } = await open([{ ...photo, inline: true }], undefined, 'es');
    click(190, 250);
    const why = 'Esta imagen está guardada dentro del contenido de la página y no se puede recortar.';
    await waitFor(() => expect(card()!.textContent).toContain(why));
    expect(button('crop').getAttribute('aria-disabled')).toBe('true');
    await press('crop');
    expect(status()).toBe(why);
    expect(cropping()).toBe(false);
    expect(edits).toEqual([]);
  });

  it('does not blame the position for a question that failed', async () => {
    const { click, card, button } = await open(undefined, () => ({
      cropOffer: async () => {
        throw new EngineError('WorkerFailed', 'gone');
      },
    }));
    click(190, 250);
    await waitFor(() => expect(card()!.textContent).toContain('could not be read'));
    expect(card()!.textContent).not.toContain('position');
    expect(button('crop').getAttribute('aria-disabled')).toBe('true');
  });

  it('is not offered for text or for several items', async () => {
    const { click, card, ready, container } = await open();
    click(110, 105);
    expect(card()).toBeNull();
    click(190, 250);
    await ready();
    click(190, 450, { shiftKey: true });
    await waitFor(() => expect(container.querySelector('.content-group')).not.toBeNull());
    expect(card()).toBeNull();
  });

  it('words what the core refuses at the step', async () => {
    let kind = 'CropInForm';
    const { start, type, press, ready, status, findByText } = await open(undefined, () => ({
      applyEdit: async () => {
        throw new EngineError(kind, 'the core says why');
      },
    }));
    await start();
    type('left', '30');
    await press('apply');
    await waitFor(() => expect(status()).toContain('part of a group of drawings'));
    await ready();
    kind = 'SaveFirst';
    await start();
    type('left', '30');
    await press('apply');
    expect(await findByText('It has unsaved changes: save the document and open the saved file to crop it.')).toBeTruthy();
  });
});
