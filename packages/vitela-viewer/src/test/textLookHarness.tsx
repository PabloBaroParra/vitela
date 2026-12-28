// What the tests of the look of the text selected in "Edit content" share:
// the viewer over a small in-memory engine that stands in for the core, and
// how a page and the tools panel's card are used.

import { act, cleanup, fireEvent, render, waitFor, within } from '@testing-library/react';
import { useState } from 'react';
import { afterEach, beforeEach, expect, vi } from 'vitest';
import type { ContentImage, ContentMembers, ContentRun, Edit, EditedDocument, Engine, PageContent, ParagraphOffer, Rgb, TextBlock, TextRunOffer, TextStyleChange, TextStyleEdit } from '@vitela/core';
import { EngineError } from '@vitela/core';
import { fakeEngine } from './fakeEngine';
import { LocaleProvider } from '../i18n/LocaleContext';
import type { OpenDocument } from '../features/document/useDocument';
import { MarkDirtyContext, SaveWaitsForEditsContext } from '../features/save/MarkDirtyContext';
import { DocumentViewer } from '../features/viewer/DocumentViewer';

export const SCALE = 96 / 72;
export const BLACK: Rgb = { r: 0, g: 0, b: 0 };
export const RED: Rgb = { r: 220, g: 40, b: 40 };
export type Styled = ContentRun & { readonly offer: TextRunOffer };
const at = (left: number, top: number, width: number, height: number) => ({ pageIndex: 0, pending: false, rect: { left, top, width, height } });
export const text = (id: number, words: string, top: number, offer: Partial<TextRunOffer> = {}): Styled => ({
  kind: 'run',
  id,
  ...at(100, top, 60, 12),
  fontName: 'F1',
  fontKind: 'standard14',
  text: words,
  editable: true,
  offer: { sizePt: 12, letterSpacingPt: 0, color: BLACK, sizeRefusal: null, colorRefusal: null, ...offer },
});
export const hello = text(1, 'Hello', 100);
export const other = text(2, 'Other', 150, { sizePt: 20, color: RED });
export const first = text(3, 'First line', 300);
export const second = text(4, 'Second line', 314);
export const hidden = text(5, 'Hidden', 400, { sizeRefusal: 'invisible', colorRefusal: 'invisible' });
export const photo: ContentImage = { kind: 'image', id: 6, ...at(100, 200, 100, 50), inline: false };

export const info: OpenDocument['info'] = {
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

const LINES: ParagraphOffer = { alignedAs: ['left'], leadingPt: 14, evenlySpaced: true, refusal: null, spacingRefusal: null, justifyRefusal: null, edgeRefusal: null };

/** A failure as the client gives it: the core's words, and its name for why. */
export const refusal = (reason: string) => new EngineError('UnsupportedOperation', `the core's words for ${reason}`, reason);

/**
 * Changes looks as the core does: the text grows (and moves), and a change
 * may give every item another id. The runs that end in "line" are one
 * paragraph, arranged as `lines` says; `resized` is what else becomes of them
 * in another size, where lines nearly as wide as each other may part. A line
 * of it with other letters than the rest is not justified with them any more.
 */
export function stylingEngine(initial: readonly (Styled | ContentImage)[], { renames = true, lines = {}, resized = {} }: { renames?: boolean; lines?: Partial<ParagraphOffer>; resized?: Partial<ParagraphOffer> } = {}) {
  let history: (readonly (Styled | ContentImage)[])[] = [initial];
  let arranged: ParagraphOffer[] = [{ ...LINES, ...lines }];
  let revision = 0;
  const edits: Edit[] = [];
  const offers: (readonly number[])[] = [];
  const now = () => history.at(-1)!;
  const paragraph = () => now().filter((item): item is Styled => item.kind === 'run' && item.text.endsWith('line'));
  const isParagraph = (ids: readonly number[]) => paragraph().length > 1 && paragraph().every(({ id }) => ids.includes(id)) && ids.length === paragraph().length;
  /** The lines of the paragraph once `change` is made; throws what the core refuses. */
  const arrange = ({ sizePt, alignment, leadingPt }: TextStyleChange): ParagraphOffer => {
    const was = arranged.at(-1)!;
    const size = paragraph()[0]!.offer.sizePt;
    if (leadingPt !== undefined && (leadingPt < 0.9 * size || leadingPt > 2.4 * size)) throw refusal('spacingOutOfRange');
    const scaled = sizePt === undefined ? was.leadingPt : (was.leadingPt * sizePt) / size;
    return {
      ...was,
      ...(sizePt === undefined ? {} : resized),
      alignedAs: alignment ? [alignment] : ((sizePt !== undefined && resized.alignedAs) || was.alignedAs),
      leadingPt: leadingPt ?? scaled,
      evenlySpaced: was.evenlySpaced || leadingPt !== undefined,
    };
  };
  const answer = (more: Partial<EditedDocument> = {}): EditedDocument =>
    ({ info, canUndo: history.length > 1, canRedo: false, annotations: [], addedAnnotationId: null, formFields: [], paintRevision: ++revision, ...more }) as EditedDocument;
  const style = ({ members, change }: TextStyleEdit): EditedDocument => {
    const rename = (id: number) => (renames ? id + 10 : id);
    for (const id of members.runIds) if (!now().some((item) => item.kind === 'run' && item.id === id)) throw new Error('the page has no text run with that id now');
    if ((change.alignment || change.leadingPt !== undefined) && !isParagraph(members.runIds)) throw refusal('notOneParagraph');
    const { letterSpacingPt } = change;
    const styled = now().filter((item): item is Styled => item.kind === 'run' && members.runIds.includes(item.id));
    const fits = ({ offer }: Styled) => letterSpacingPt === undefined || (letterSpacingPt >= -0.2 * (change.sizePt ?? offer.sizePt) && letterSpacingPt <= (change.sizePt ?? offer.sizePt));
    if (!styled.every(fits)) throw refusal('letterSpacingOutOfRange');
    const was = arranged.at(-1)!;
    const breaks = letterSpacingPt !== undefined && was.alignedAs.includes('justified') && paragraph().some(({ id }) => members.runIds.includes(id));
    arranged = [...arranged, isParagraph(members.runIds) ? arrange(change) : breaks ? { ...was, alignedAs: ['left'] } : was];
    history = [
      ...history,
      now().map((item) => {
        if (item.kind !== 'run' || !members.runIds.includes(item.id)) return { ...item, id: rename(item.id) };
        const sizePt = change.sizePt ?? item.offer.sizePt;
        // It grows over its neighbours: where it was finds nothing for sure.
        const rect = { ...item.rect, top: item.rect.top - (sizePt - item.offer.sizePt) * 5, height: sizePt };
        return { ...item, id: rename(item.id), rect, offer: { ...item.offer, sizePt, letterSpacingPt: letterSpacingPt ?? item.offer.letterSpacingPt, color: change.color ?? item.offer.color } };
      }),
    ];
    const renamed = (ids: readonly number[]) => ids.map(rename);
    const styledMembers: ContentMembers = { runIds: renamed(members.runIds), imageIds: renamed(members.imageIds), pathIds: [] };
    return answer({ styledMembers });
  };
  const engine = {
    renderPage: async () => ({ width: 1, height: 1, rgba: new Uint8ClampedArray(4) }),
    readPageContent: async (): Promise<PageContent> => ({
      runs: now().filter((item) => item.kind === 'run'),
      images: now().filter((item) => item.kind === 'image'),
      paths: [],
    }),
    readParagraphBlocks: async (): Promise<TextBlock[]> => {
      const lines = paragraph();
      if (lines.length === 0) return [];
      const [rect, runIds] = [lines[0]!.rect, lines.map(({ id }) => id)];
      return [
        { pageIndex: 0, runIds, rect, text: lines.map((line) => line.text).join('\n'), lines: lines.map((line) => ({ runIds: [line.id], rect: line.rect, text: line.text })), leadingPt: 14, alignment: 'left' } as unknown as TextBlock,
      ];
    },
    textRunLook: async () => null,
    textRunStyle: async () => null,
    textRunFontProgram: async () => null,
    checkImageReplacement: async () => {},
    textOffer: async (_handle: number, _page: number, runIds: readonly number[]) => {
      offers.push(runIds);
      return { runs: runIds.map((id) => (now().find((item) => item.kind === 'run' && item.id === id) as Styled).offer), paragraph: isParagraph(runIds) ? arranged.at(-1)! : null };
    },
    applyEdit: async (_handle: number, edit: Edit) => {
      edits.push(edit);
      if (edit.kind === 'setTextStyle') return style(edit);
      if (edit.kind === 'moveTextRun' || edit.kind === 'moveContentSelection') {
        const ids = edit.kind === 'moveTextRun' ? [edit.runId] : [...edit.members.runIds, ...edit.members.imageIds];
        for (const id of ids) if (!now().some((item) => item.id === id)) throw new Error('the page has nothing with that id now');
        const { dx, dy } = edit;
        history = [...history, now().map((item) => (ids.includes(item.id) ? { ...item, rect: { ...item.rect, left: item.rect.left + dx, top: item.rect.top + dy } } : item))];
      }
      if (edit.kind === 'retypeTextRun') history = [...history, now().map((item) => (item.kind === 'run' && item.id === edit.runId ? { ...item, text: edit.text } : item))];
      return answer();
    },
    undo: async () => {
      history = history.slice(0, -1);
      if (arranged.length > history.length) arranged = arranged.slice(0, -1);
      return answer();
    },
  } satisfies Partial<Engine>;
  const styles = () => edits.filter((edit) => edit.kind === 'setTextStyle').map(({ members, change }) => ({ runs: members.runIds, ...change }));
  return { engine, edits, styles, offers, now, lines: () => arranged.at(-1)! };
}

let settled: () => Promise<unknown> = async () => {};
/** What a save waits for before it writes. */
export const settle = () => settled();
const waitForEdits = (wait: () => Promise<unknown>) => {
  settled = wait;
  return () => {};
};

function Host({ engine, initial = {} }: { engine: Engine; initial?: Partial<OpenDocument> }) {
  const [contentEditing, setContentEditing] = useState(true);
  const [document, setDocument] = useState<OpenDocument>({ name: 'a.pdf', info, handle: 1, generation: 1, annotations: [], canUndo: false, canRedo: false, ...initial });
  return (
    <MarkDirtyContext.Provider value={() => {}}>
      <SaveWaitsForEditsContext.Provider value={waitForEdits}>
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

export async function open(items: readonly (Styled | ContentImage)[], overrides: Partial<Engine> = {}, options: { renames?: boolean; lines?: Partial<ParagraphOffer>; resized?: Partial<ParagraphOffer>; locale?: 'en' | 'es'; initial?: Partial<OpenDocument> } = {}) {
  const fake = stylingEngine(items, options);
  const view = render(
    <LocaleProvider locale={options.locale ?? 'en'}>
      <Host engine={fakeEngine({ ...fake.engine, ...overrides })} initial={options.initial} />
    </LocaleProvider>,
  );
  const layer = () => view.container.querySelector<HTMLElement>('.content-layer')!;
  await waitFor(() => expect(layer().dataset.state).toBe('ready'));
  const point = (x: number, y: number, buttons: number, more = {}) => ({ pointerId: 1, button: 0, buttons, isPrimary: true, clientX: x * SCALE, clientY: y * SCALE, ...more });
  /** Drags what is selected from one point to another. */
  const pull = (from: readonly [number, number], to: readonly [number, number]) => {
    fireEvent.pointerDown(layer(), point(...from, 1));
    fireEvent.pointerMove(layer(), point(...to, 1));
    fireEvent.pointerUp(layer(), point(...to, 0));
  };
  const click = (x: number, y: number, more = {}) => {
    fireEvent.pointerDown(layer(), point(x, y, 1, more));
    fireEvent.pointerUp(layer(), point(x, y, 0, more));
  };
  /** Drags a marquee from one point to another; `middle` runs between the press and the rest. */
  const marquee = async (from: readonly [number, number], to: readonly [number, number], more = {}, middle: () => Promise<void> = async () => {}) => {
    fireEvent.pointerDown(layer(), point(...from, 1, more));
    await middle();
    fireEvent.pointerMove(layer(), point(...to, 1, more));
    fireEvent.pointerUp(layer(), point(...to, 0, more));
  };
  /** The words of the selected runs, and how many other items are selected. */
  const chosen = () =>
    [...view.container.querySelectorAll<HTMLElement>('.content-outline[data-state="selected"]')].map(({ style }) => {
      const [left, top] = [parseFloat(style.left) / SCALE, parseFloat(style.top) / SCALE];
      const item = fake.now().find(({ rect }) => Math.abs(rect.left - left) < 0.5 && Math.abs(rect.top - top) < 0.5);
      return item?.kind === 'run' ? item.text : item?.kind;
    });
  const card = () => view.container.querySelector<HTMLElement>('.text-look');
  const size = () => card()!.querySelector<HTMLInputElement>('.text-look__size input')!;
  const picker = () => card()!.querySelector<HTMLInputElement>('input[type="color"]')!;
  const colour = () => card()!.querySelector('.text-look__value')!.textContent;
  const swatch = (name: string) => within(card()!).getByRole('button', { name });
  /** Waits until the card shows `value` as the size of what is selected, ready to change. */
  const shows = (value: string) =>
    waitFor(() => {
      expect(size().value).toBe(value);
      expect(size().readOnly).toBe(false);
    });
  const type = (value: string) => {
    act(() => size().focus());
    fireEvent.change(size(), { target: { value } });
  };
  const enter = () => fireEvent.keyDown(size(), { key: 'Enter' });
  // The space between the letters.
  const letters = () => card()!.querySelector<HTMLInputElement>('.text-look__letters input')!;
  /** Waits until the card shows `value` as the letter spacing, ready to change. */
  const lettered = (value: string) =>
    waitFor(() => {
      expect(letters().value).toBe(value);
      expect(letters().readOnly).toBe(false);
    });
  const typeLetters = (value: string) => {
    act(() => letters().focus());
    fireEvent.change(letters(), { target: { value } });
  };
  const enterLetters = () => fireEvent.keyDown(letters(), { key: 'Enter' });
  // How the lines of a paragraph are arranged.
  const spacing = () => card()!.querySelector<HTMLInputElement>('.text-look__spacing input')!;
  const aligned = () => [...card()!.querySelectorAll('.text-look__align [aria-pressed="true"]')].map((button) => button.getAttribute('aria-label'));
  /** Selects the paragraph's second line and ticks its whole paragraph. */
  const pickParagraph = async () => {
    click(110, 318);
    await shows('12');
    fireEvent.click(await within(card()!).findByRole('checkbox', { name: options.locale === 'es' ? 'Todo el párrafo' : 'Whole paragraph' }));
    await waitFor(() => expect(spacing().value).not.toBe(''));
  };
  /** Waits until the card shows `value` as the line spacing, ready to change. */
  const spaced = (value: string) =>
    waitFor(() => {
      expect(spacing().value).toBe(value);
      expect(spacing().readOnly).toBe(false);
    });
  const typeSpacing = (value: string) => {
    act(() => spacing().focus());
    fireEvent.change(spacing(), { target: { value } });
  };
  const enterSpacing = () => fireEvent.keyDown(spacing(), { key: 'Enter' });
  const selected = () => view.container.querySelectorAll('.content-outline[data-state="selected"]').length;
  /** What picking `hex` in the browser's own picker does: input events while dragging, one change at the end. */
  const drag = (...hexes: string[]) => {
    for (const hex of hexes) fireEvent.input(picker(), { target: { value: hex } });
  };
  const letGo = () => fireEvent(picker(), new Event('change', { bubbles: true }));
  return { ...view, ...fake, layer, click, pull, marquee, chosen, card, size, picker, colour, swatch, shows, type, enter, letters, lettered, typeLetters, enterLetters, spacing, aligned, pickParagraph, spaced, typeSpacing, enterSpacing, selected, drag, letGo };
}

/** Gives the pages a size and a canvas in every test of the file that calls it. */
export function withPages() {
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
}
