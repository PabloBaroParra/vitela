// The "Edit content" mode when an undo or a redo moves, adds or takes away a
// page under it (a step made in Organize, undone from the viewer). Every page
// here holds a line, an image and a shape with the same ids, so an edit sent
// to another page than the one selected would find something there to change.

import { act, cleanup, renderHook, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { ContentClip, Edit, PageContent } from '@vitela/core';
import { fakeEngine } from '../../test/fakeEngine';
import type { Session } from '../annotations/useAnnotationEdits';
import type { OpenDocument } from '../document/useDocument';
import { useContentEditing } from './ContentEditing';

afterEach(cleanup);

/** The pages, by id. */
const A = 10;
const B = 20;
const C = 30;
const TEXT = { x: 100, y: 105 };
const IMAGE = { x: 150, y: 330 };
const SHAPE = { x: 350, y: 460 };
const LOOK = { bold: false, italic: false, underline: false, strike: false, canRemoveBold: true, canRemoveItalic: true };

const contentOf = (pageIndex: number, id: number): PageContent => ({
  runs: [
    { kind: 'run', id: 0, pageIndex, rect: { left: 72, top: 100, width: 100, height: 14 }, fontName: 'F1', fontKind: 'standard14', text: `Page ${id}`, editable: true, pending: false },
  ],
  images: [{ kind: 'image', id: 0, pageIndex, rect: { left: 100, top: 300, width: 100, height: 60 }, inline: false, pending: false }],
  paths: [{ kind: 'path', id: 0, pageIndex, rect: { left: 300, top: 442, width: 100, height: 50 }, paint: 'fill', pending: false }],
});

interface Shown {
  readonly pageIds: readonly number[];
  readonly paintRevision?: number;
  readonly pending?: boolean;
}

/** The mode over a document whose pages the test rearranges as an undo does; every page is in view. */
function setup(initial: readonly number[]) {
  let order = initial;
  const applied: Edit[] = [];
  /** What was asked about a page, by the id of the page asked. */
  const asked: [method: string, pageId: number | undefined][] = [];
  const notices: string[] = [];
  const ask = (method: string, pageIndex: number) => void asked.push([method, order[pageIndex]]);
  const clip: ContentClip = { pdf: new Uint8Array([37]), bbox: [0, 0, 10, 10], rect: { left: 72, top: 100, width: 10, height: 10 }, fromEncrypted: false };
  const engine = fakeEngine({
    readPageContent: async (_document, pageIndex) => contentOf(pageIndex, order[pageIndex]!),
    textRunLook: async (_document, pageIndex) => (ask('look', pageIndex), LOOK),
    textRunStyle: async (_document, pageIndex) => (ask('style', pageIndex), Promise.reject(new Error('no style'))),
    textOffer: async (_document, pageIndex) => (ask('offer', pageIndex), null),
    readParagraphBlocks: async (_document, pageIndex) => (ask('paragraphs', pageIndex), []),
    checkImageReplacement: async (_document, pageIndex) => ask('replaceable', pageIndex),
    copyContentSelection: async (_document, pageIndex) => (ask('copy', pageIndex), clip),
  });
  const infoOf = (pageIds: readonly number[]) => ({
    pageCount: pageIds.length,
    pages: pageIds.map(() => ({ widthPt: 612, heightPt: 792, rotationDegrees: 0 })),
    pageIds,
    textExtractionAllowed: true,
  });
  const documentOf = ({ pageIds, paintRevision = 0 }: Shown) =>
    ({ name: 'pages.pdf', info: infoOf(pageIds), handle: 1, generation: 1, paintRevision }) as unknown as OpenDocument;
  const apply = async (build: (session: Session) => Edit | null) => {
    try {
      const edit = build({ info: infoOf(order), annotations: [] } as unknown as Session);
      if (edit) applied.push(edit);
      return { status: 'changed' };
    } catch (error) {
      notices.push((error as Error).message);
      return { status: 'failed' };
    }
  };
  const queueOf = (pending: boolean) => ({ pending, apply, notify: (message: string) => void notices.push(message), settled: async () => {} });
  const still = { document: documentOf({ pageIds: initial }), queue: queueOf(false), last: initial.length - 1 };
  const hook = renderHook(
    ({ document, queue, last }: typeof still) =>
      useContentEditing({ engine, handle: 1, document, active: true, queue, visible: { first: 0, last }, reveal: () => {}, focusPages: () => {} }),
    { initialProps: still },
  );
  const show = (shown: Shown) => {
    order = shown.pageIds;
    hook.rerender({ document: documentOf(shown), queue: queueOf(shown.pending ?? false), last: shown.pageIds.length - 1 });
  };
  const ready = () =>
    waitFor(() => {
      for (const index of order.keys()) expect(hook.result.current.content.stateAt(index)?.status).toBe('ready');
    });
  /** An undo or a redo that leaves the pages as `pageIds`, their content as it was. */
  const undoTo = async (pageIds: readonly number[]) => {
    show({ pageIds: order, pending: true });
    show({ pageIds });
    await ready();
  };
  return { hook, show, ready, undoTo, applied, asked, notices };
}

type Editing = ReturnType<typeof useContentEditing>;

/** Each action on one item: what is pressed first, what is asked, and the edit it sends (`page`: where the item is). */
const ACTIONS: readonly [name: string, point: typeof TEXT, act: (editing: Editing) => void, edit: object][] = [
  ['moves text', TEXT, (editing) => void editing.onKey('ArrowRight', false), { kind: 'moveTextRun', runId: 0, dx: 1 }],
  ['deletes text', TEXT, (editing) => void editing.onKey('Delete', false), { kind: 'removeTextRun', runId: 0 }],
  ['makes text bold', TEXT, (editing) => editing.textRuns.toggle('bold'), { kind: 'restyleTextRuns', runIds: [0] }],
  ['moves an image', IMAGE, (editing) => editing.input!.onDrag(0, 5, 0), { kind: 'moveImage', imageId: 0, dx: 5 }],
  ['resizes an image', IMAGE, (editing) => editing.images.resize({ left: 100, top: 300, width: 50, height: 30 }), { kind: 'resizeImage', imageId: 0 }],
  ['deletes an image', IMAGE, (editing) => void editing.onKey('Delete', false), { kind: 'removeImage', imageId: 0 }],
  ['moves a shape', SHAPE, (editing) => void editing.onKey('ArrowDown', false), { kind: 'movePath', pathId: 0, dy: 1 }],
  ['resizes a shape', SHAPE, (editing) => editing.paths.resize({ left: 300, top: 442, width: 50, height: 30 }), { kind: 'resizePath', pathId: 0 }],
  ['deletes a shape', SHAPE, (editing) => void editing.onKey('Delete', false), { kind: 'removePath', pathId: 0 }],
  ['cuts', SHAPE, (editing) => editing.clipboard.cut(), { kind: 'removeContentSelection', members: { runIds: [], imageIds: [], pathIds: [0] } }],
  ['duplicates', SHAPE, (editing) => editing.duplicate.duplicate(), { kind: 'pasteContent' }],
];

/** How the pages were when they were read, and after the undo: page A is elsewhere. */
const STEPS: readonly [name: string, before: readonly number[], after: readonly number[]][] = [
  ['a reorder', [B, A], [A, B]],
  ['an inserted page', [C, A, B], [A, B]],
  ['a deleted page', [A, B], [C, A, B]],
];

describe.each(STEPS)('Edit content after %s is undone', (_step, before, after) => {
  const page = after.indexOf(A);

  it.each(ACTIONS)('%s on the page it is selected on', async (_name, point, action, edit) => {
    const { hook, ready, undoTo, applied, asked, notices } = setup(before);
    await ready();
    await undoTo(after);
    act(() => hook.result.current.input!.onSelect(page, point));
    // Its handles and toolbar are drawn over the page the item names.
    expect(hook.result.current.content.selected).toMatchObject({ pageIndex: page, item: { pageIndex: page } });
    await act(async () => {});
    await act(async () => action(hook.result.current));
    expect(notices).toEqual([]);
    expect(applied).toEqual([expect.objectContaining({ ...edit, page })]);
    // Nothing was asked of another page meanwhile.
    expect(asked.filter(([, id]) => id !== A)).toEqual([]);
  });

  it('retypes the text pressed', async () => {
    const { hook, ready, undoTo, applied, notices } = setup(before);
    await ready();
    await undoTo(after);
    act(() => hook.result.current.input!.onSelect(page, TEXT));
    act(() => hook.result.current.textRuns.open());
    act(() => hook.result.current.textRuns.typing('Typed'));
    await act(async () => hook.result.current.textRuns.commit(false));
    expect(notices).toEqual([]);
    expect(applied).toEqual([{ kind: 'retypeTextRun', page, runId: 0, text: 'Typed' }]);
  });

  it('replaces the image pressed', async () => {
    const { hook, ready, undoTo, applied, notices } = setup(before);
    await ready();
    await undoTo(after);
    act(() => hook.result.current.input!.onSelect(page, IMAGE));
    await waitFor(() => expect(hook.result.current.images.replaceable).toBe(true));
    act(() => hook.result.current.images.replace(() => {}));
    const png = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
    await act(async () => hook.result.current.images.picked(new File([png], 'new.png', { type: 'image/png' })));
    expect(notices).toEqual([]);
    expect(applied).toEqual([expect.objectContaining({ kind: 'replaceImage', page, imageId: 0 })]);
  });

  it('moves and deletes a group', async () => {
    const { hook, ready, undoTo, applied, notices } = setup(before);
    await ready();
    await undoTo(after);
    const members = { runIds: [0], imageIds: [0], pathIds: [] };
    const gather = () => act(() => hook.result.current.input!.onGather(page, { left: 60, top: 90, width: 100, height: 230 }, false));
    gather();
    expect(hook.result.current.group.group?.items.map((item) => item.pageIndex)).toEqual([page, page]);
    await act(async () => void hook.result.current.onKey('Delete', false));
    gather();
    await act(async () => void hook.result.current.onKey('ArrowRight', false));
    expect(notices).toEqual([]);
    expect(applied).toEqual([
      { kind: 'removeContentSelection', page, members },
      { kind: 'moveContentSelection', page, members, dx: 1, dy: 0 },
    ]);
  });

  it('lets go of an item or a group selected before it', async () => {
    const { hook, ready, undoTo, applied, notices } = setup(before);
    const was = before.indexOf(A);
    await ready();
    act(() => hook.result.current.input!.onSelect(was, IMAGE));
    await undoTo(after);
    expect(hook.result.current.content.selected).toBeNull();
    await act(async () => void hook.result.current.onKey('Delete', false));
    await undoTo(before);
    act(() => hook.result.current.input!.onGather(was, { left: 60, top: 90, width: 100, height: 230 }, false));
    expect(hook.result.current.group.group).not.toBeNull();
    await undoTo(after);
    expect(hook.result.current.group.group).toBeNull();
    await act(async () => void hook.result.current.onKey('Delete', false));
    expect(applied).toEqual([]);
    expect(notices).toEqual([]);
  });
});

describe('Edit content, an edit and a reorder undone in a row', () => {
  /** An edit of what is selected on page B, taken back together with the reorder before anything is read again. */
  async function undoBoth({ hook, show, ready }: ReturnType<typeof setup>) {
    await act(async () => void hook.result.current.onKey('ArrowRight', false));
    show({ pageIds: [B, A], pending: true });
    show({ pageIds: [B, A], paintRevision: 1, pending: true });
    // One more arrow, held for the item while the undos run.
    await act(async () => void hook.result.current.onKey('ArrowRight', false));
    show({ pageIds: [A, B] });
    await ready();
    await act(async () => {});
  }

  it('selects and moves nothing on the page now in its place: one item', async () => {
    const mode = setup([B, A]);
    await mode.ready();
    act(() => mode.hook.result.current.input!.onSelect(0, IMAGE));
    await undoBoth(mode);
    expect(mode.hook.result.current.content.selected).toBeNull();
    expect(mode.applied).toEqual([expect.objectContaining({ kind: 'moveImage', page: 0 })]);
  });

  it('selects and moves nothing on the page now in its place: a group', async () => {
    const mode = setup([B, A]);
    await mode.ready();
    act(() => mode.hook.result.current.input!.onGather(0, { left: 60, top: 290, width: 300, height: 170 }, false));
    expect(mode.hook.result.current.group.group?.items).toHaveLength(2);
    await undoBoth(mode);
    expect(mode.hook.result.current.group.group).toBeNull();
    expect(mode.applied).toEqual([expect.objectContaining({ kind: 'moveContentSelection', page: 0 })]);
  });
});
