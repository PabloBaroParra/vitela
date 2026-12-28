import { act, cleanup, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import type { Engine, PageContent } from '@vitela/core';
import { en } from '../../i18n/messages/content';
import { fakeEngine } from '../../test/fakeEngine';
import { ContentStatus } from './ContentStatus';
import { useContentGroup } from './useContentGroup';
import { useGroupEditing } from './useGroupEditing';
import { useContentGate, useContentMode } from './useContentMode';

afterEach(cleanup);

/** One run "Page N" at the top-left of every page, and an image below it. */
const contentOf = (pageIndex: number): PageContent => ({
  runs: [
    {
      kind: 'run',
      id: 0,
      pageIndex,
      rect: { left: 72, top: 72, width: 100, height: 14 },
      fontName: 'F1',
      fontKind: 'standard14',
      text: `Page ${pageIndex + 1}`,
      editable: true,
      pending: false,
    },
  ],
  images: [{ kind: 'image', id: 0, pageIndex, rect: { left: 72, top: 300, width: 200, height: 100 }, inline: false, pending: false }],
  paths: [],
});

function engineWith(refusal: string | null = null) {
  const reads: number[] = [];
  const asked: number[] = [];
  const engine: Engine = fakeEngine({
    contentEditingRefusal: async (document) => (asked.push(document), refusal),
    readPageContent: async (_document, pageIndex) => {
      reads.push(pageIndex);
      return contentOf(pageIndex);
    },
  });
  return { engine, reads, asked };
}

const IDS = Array.from({ length: 1619 }, (_, index) => 1000 + index);

interface Props {
  readonly active?: boolean;
  readonly visible: { first: number; last: number } | null;
  readonly paintRevision?: number;
  readonly baseGeneration?: number;
  readonly pageIds?: readonly number[];
  readonly rotations?: readonly number[];
  readonly paused?: boolean;
}

const UPRIGHT: readonly number[] = [];

function mode(engine: Engine, initial: Props) {
  return renderHook(
    ({ active = true, visible, paintRevision = 0, baseGeneration = 0, pageIds = IDS, rotations = UPRIGHT, paused = false }: Props) =>
      useContentMode({ engine, handle: 1, active, pageIds, rotations, paused, paintRevision, baseGeneration, visible }),
    { initialProps: initial },
  );
}

/** An engine whose reads answer only when the test says so, in any order. */
function deferredEngine() {
  const reads: number[] = [];
  const answers: (() => void)[] = [];
  const engine: Engine = fakeEngine({
    readPageContent: (_document, pageIndex) =>
      new Promise((resolve) => {
        reads.push(pageIndex);
        answers.push(() => resolve(contentOf(pageIndex)));
      }),
  });
  /** Answers the read asked `n`-th (0-based). */
  const answer = async (n: number) => {
    await act(async () => answers[n]!());
  };
  return { engine, reads, answer };
}

describe('useContentGate', () => {
  it("asks once per document, and words a refusal as the core's sentence", async () => {
    const { engine, asked } = engineWith('content editing is not permitted');
    const { result, rerender } = renderHook(({ handle }: { handle: number | null }) => useContentGate(engine, handle), {
      initialProps: { handle: null as number | null },
    });
    expect(result.current).toEqual({ status: 'checking' });
    expect(asked).toEqual([]);
    rerender({ handle: 3 });
    expect(result.current).toEqual({ status: 'checking' });
    await waitFor(() => expect(result.current).toEqual({ status: 'refused', reason: 'Content editing is not permitted.' }));
    rerender({ handle: 3 });
    expect(asked).toEqual([3]);
  });

  it('allows a document the core allows, and refuses one it could not ask about', async () => {
    const allowed = engineWith(null);
    const { result } = renderHook(() => useContentGate(allowed.engine, 1));
    await waitFor(() => expect(result.current).toEqual({ status: 'allowed' }));

    const broken = fakeEngine({
      contentEditingRefusal: async () => {
        throw new Error('no open document with id 1');
      },
    });
    const failed = renderHook(() => useContentGate(broken, 1));
    await waitFor(() => expect(failed.result.current).toEqual({ status: 'refused', reason: 'No open document with id 1.' }));
  });
});

describe('useContentMode', () => {
  it('parses nothing while off', async () => {
    const { engine, reads } = engineWith();
    const { result } = mode(engine, { active: false, visible: { first: 0, last: 0 } });
    expect(result.current.status).toBeNull();
    await act(async () => {});
    expect(reads).toEqual([]);
  });

  it('parses only the pages in view and one on each side of a long document', async () => {
    const { engine, reads } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 800, last: 801 } });
    await waitFor(() => expect(result.current.stateAt(801)?.status).toBe('ready'));
    expect([...reads].sort((a, b) => a - b)).toEqual([799, 800, 801, 802]);
    expect(result.current.stateAt(0)).toBeUndefined();
    expect(result.current.status).toBe(en['content.hint']);

    // Scrolling on parses the newly near pages and lets the far ones go.
    rerender({ visible: { first: 802, last: 802 } });
    await waitFor(() => expect(result.current.stateAt(803)?.status).toBe('ready'));
    expect(reads.slice(4)).toEqual([803]);
    expect(result.current.stateAt(799)).toBeUndefined();
    expect(result.current.stateAt(801)?.status).toBe('ready');
  });

  it('parses a page again when an edit repaints it or the core swaps its base', async () => {
    const { engine, reads } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 0, last: 0 } });
    await waitFor(() => expect(result.current.stateAt(1)?.status).toBe('ready'));
    expect(reads).toEqual([0, 1]);

    rerender({ visible: { first: 0, last: 0 }, paintRevision: 1 });
    await waitFor(() => expect(reads).toHaveLength(4));
    rerender({ visible: { first: 0, last: 0 }, paintRevision: 1, baseGeneration: 1 });
    await waitFor(() => expect(reads).toHaveLength(6));
    rerender({ visible: { first: 0, last: 0 }, paintRevision: 1, baseGeneration: 1 });
    expect(reads).toHaveLength(6);
  });

  it('parses a page again when it is turned under the same id and revision', async () => {
    const { engine, reads } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 0, last: 0 } });
    await waitFor(() => expect(result.current.stateAt(1)?.status).toBe('ready'));
    expect(reads).toEqual([0, 1]);
    // An undo of a rotation made in the mode: page 0 turns, nothing else.
    rerender({ visible: { first: 0, last: 0 }, rotations: [90] });
    expect(result.current.stateAt(0)?.status).not.toBe('ready');
    await waitFor(() => expect(result.current.stateAt(0)?.status).toBe('ready'));
    expect(reads).toEqual([0, 1, 0]);
  });

  it('asks nothing while an edit is pending, then reads the pages as they are', async () => {
    const { engine, reads } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 0, last: 0 }, paused: true });
    await act(async () => {});
    expect(reads).toEqual([]);
    rerender({ visible: { first: 0, last: 0 }, paused: false });
    await waitFor(() => expect(result.current.stateAt(1)?.status).toBe('ready'));
    expect(reads).toEqual([0, 1]);
  });

  it('while an edit is pending, no page is ready and a press picks nothing from a parse it may be about to replace', async () => {
    const { engine } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 0, last: 0 } });
    await waitFor(() => expect(result.current.stateAt(0)?.status).toBe('ready'));
    // An undo starts: the parse held for page 1 may name what it is about to take back.
    rerender({ visible: { first: 0, last: 0 }, paused: true });
    expect(result.current.stateAt(0)).toBeUndefined();
    act(() => result.current.select(0, { x: 80, y: 78 }));
    act(() => result.current.hover(0, { x: 80, y: 78 }));
    expect(result.current.selected).toBeNull();
    expect(result.current.hovered).toBeNull();
    // It lands without changing the page: the same parse is ready and found again.
    rerender({ visible: { first: 0, last: 0 }, paused: false });
    expect(result.current.stateAt(0)?.status).toBe('ready');
    act(() => result.current.select(0, { x: 80, y: 78 }));
    expect(result.current.selected?.item).toMatchObject({ kind: 'run', text: 'Page 1' });
  });

  it("drops an answer whose position holds another page by the time it lands, and reads that page where it is", async () => {
    const { engine, reads, answer } = deferredEngine();
    const { result, rerender } = mode(engine, { visible: { first: 0, last: 0 }, pageIds: [10, 11] });
    await act(async () => {});
    expect(reads).toEqual([0, 1]);
    // The two pages swap places (an Organize move landing) before either read answers.
    rerender({ visible: { first: 0, last: 0 }, pageIds: [11, 10] });
    await answer(0);
    await answer(1);
    // Both answers were for positions that now hold the other page: read again.
    await act(async () => {});
    expect(reads).toHaveLength(4);
    expect([...reads.slice(2)].sort()).toEqual([0, 1]);
    await answer(2);
    await answer(3);
    expect(result.current.stateAt(0)).toMatchObject({ status: 'ready', content: { runs: [{ text: 'Page 1' }] } });
  });

  it('reads a few pages at a time, never one already in flight, and skips the pages a fast scroll passed', async () => {
    const { engine, reads, answer } = deferredEngine();
    const { rerender } = mode(engine, { visible: { first: 0, last: 0 } });
    await act(async () => {});
    expect(reads).toEqual([0, 1]);
    // Scrolled far and back before either read answered: nothing asked twice.
    rerender({ visible: { first: 500, last: 500 } });
    rerender({ visible: { first: 0, last: 0 } });
    await act(async () => {});
    expect(reads).toEqual([0, 1]);
    // Then on, past pages 100 and 200: only where the scroll ends is read.
    rerender({ visible: { first: 100, last: 100 } });
    rerender({ visible: { first: 200, last: 200 } });
    await answer(0);
    await answer(1);
    expect(reads).toEqual([0, 1, 199, 200]);
    await answer(2);
    expect(reads).toEqual([0, 1, 199, 200, 201]);
  });

  it('outlines what is under the pointer, selects on a press, and lets go on clear, an edit or leaving', async () => {
    const { engine } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 2 } });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));

    act(() => result.current.hover(2, { x: 80, y: 80 }));
    expect(result.current.hovered).toMatchObject({ pageIndex: 2, item: { kind: 'run', text: 'Page 3' } });
    act(() => result.current.hover(2, { x: 100, y: 350 }));
    expect(result.current.hovered?.item.kind).toBe('image');
    act(() => result.current.hover(2, null));
    expect(result.current.hovered).toBeNull();

    act(() => result.current.select(2, { x: 80, y: 80 }));
    expect(result.current.status).toBe('Text “Page 3” selected on page 3.');
    act(() => result.current.clear());
    expect(result.current.status).toBe(en['content.hint']);

    act(() => result.current.select(2, { x: 100, y: 350 }));
    expect(result.current.status).toBe('Image selected on page 3.');
    // A press on nothing lets it go.
    act(() => result.current.select(2, { x: 500, y: 700 }));
    expect(result.current.selected).toBeNull();

    // An edit that repaints the page makes the selection name something else.
    act(() => result.current.select(2, { x: 80, y: 80 }));
    rerender({ visible: { first: 2, last: 2 }, paintRevision: 4 });
    expect(result.current.selected).toBeNull();

    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 80, y: 80 }));
    rerender({ active: false, visible: { first: 2, last: 2 }, paintRevision: 4 });
    expect(result.current.selected).toBeNull();
    expect(result.current.status).toBeNull();
    // Back on, nothing is selected from before.
    rerender({ active: true, visible: { first: 2, last: 2 }, paintRevision: 4 });
    expect(result.current.selected).toBeNull();
  });

  it('selects the edited run again once its page is read after the edit', async () => {
    const { engine } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 2 } });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 80, y: 80 }));
    const run = result.current.selected!.item;

    // The edit is asked for, then lands: the page repaints and is read again.
    act(() => result.current.follow(2, run.rect, 'Page 3'));
    rerender({ visible: { first: 2, last: 2 }, paused: true });
    expect(result.current.selected?.item).toBe(run);
    rerender({ visible: { first: 2, last: 2 }, paused: false, paintRevision: 1 });
    expect(result.current.selected).toBeNull();
    await waitFor(() => expect(result.current.selected?.item).toMatchObject({ kind: 'run', text: 'Page 3' }));
    // Found in the read after the edit (paint revision 1).
    expect(result.current.selected!.key).toMatch(/\/1\/0$/);
  });

  it('forgets what to follow when the edit changed nothing, and lets the selection go on a later repaint', async () => {
    const { engine } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 2 } });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 80, y: 80 }));
    act(() => result.current.follow(2, result.current.selected!.item.rect, 'Page 3'));
    rerender({ visible: { first: 2, last: 2 }, paused: true });
    rerender({ visible: { first: 2, last: 2 }, paused: false });
    expect(result.current.selected?.item.kind).toBe('run');
    // An undo elsewhere: nothing follows.
    rerender({ visible: { first: 2, last: 2 }, paintRevision: 7 });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    expect(result.current.selected).toBeNull();
  });

  it('lets a selection made after an edit was asked for win over selecting the edited run again', async () => {
    // Page 3 holds two runs: "Page 3" and "Second" below it.
    const engine: Engine = fakeEngine({
      readPageContent: async (_document, pageIndex) => {
        const content = contentOf(pageIndex);
        const second = { ...content.runs[0]!, id: 1, rect: { left: 72, top: 120, width: 100, height: 14 }, text: 'Second' };
        return { ...content, runs: [...content.runs, second] };
      },
    });
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 3 } });
    await waitFor(() => expect(result.current.stateAt(3)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 80, y: 80 }));
    const edited = result.current.selected!.item;

    // A press on another run of the same page commits the edit, then selects it.
    act(() => {
      result.current.follow(2, edited.rect, 'Edited');
      result.current.select(2, { x: 80, y: 125 });
    });
    rerender({ visible: { first: 2, last: 3 }, paused: true });
    rerender({ visible: { first: 2, last: 3 }, paused: false, paintRevision: 1 });
    await waitFor(() => expect(result.current.selected?.item).toMatchObject({ kind: 'run', text: 'Second' }));
    expect(result.current.following).toBe(false);

    // A press on another page: that run is selected again once the pages are read after the edit.
    act(() => {
      result.current.follow(2, result.current.selected!.item.rect, 'Second!');
      result.current.select(3, { x: 80, y: 80 });
    });
    rerender({ visible: { first: 2, last: 3 }, paused: true, paintRevision: 1 });
    rerender({ visible: { first: 2, last: 3 }, paused: false, paintRevision: 2 });
    await waitFor(() => expect(result.current.selected).toMatchObject({ pageIndex: 3, item: { text: 'Page 4' } }));
    expect(result.current.selected!.key).toMatch(/\/2\/0$/);
    expect(result.current.following).toBe(false);

    // A press on nothing: nothing is selected again.
    act(() => {
      result.current.follow(3, result.current.selected!.item.rect, 'Page 4!');
      result.current.select(3, { x: 500, y: 700 });
    });
    expect(result.current.following).toBe(false);
    expect(result.current.selected).toBeNull();
  });

  it('selects the edited image again by its new box once its page is read after the edit', async () => {
    let moved = false;
    const engine: Engine = fakeEngine({
      readPageContent: async (_document, pageIndex) => {
        const content = contentOf(pageIndex);
        const [image] = content.images;
        return moved ? { ...content, images: [{ ...image!, id: 5, rect: { ...image!.rect, left: 92 } }] } : content;
      },
    });
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 2 } });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 100, y: 350 }));
    const image = result.current.selected!.item;
    expect(image.kind).toBe('image');

    act(() => result.current.followImage(2, { ...image.rect, left: 92 }));
    expect(result.current.following).toBe(true);
    expect(result.current.followingKind).toBe('image');
    moved = true;
    rerender({ visible: { first: 2, last: 2 }, paused: true });
    rerender({ visible: { first: 2, last: 2 }, paused: false, paintRevision: 1 });
    await waitFor(() => expect(result.current.selected?.item).toMatchObject({ kind: 'image', id: 5 }));
    expect(result.current.following).toBe(false);

    // A removed image selects nothing.
    act(() => result.current.followImage(2, null));
    rerender({ visible: { first: 2, last: 2 }, paused: false, paintRevision: 2 });
    await waitFor(() => expect(result.current.following).toBe(false));
    expect(result.current.selected).toBeNull();
  });

  it('an image moved right onto another of its size is selected again, never the other; written anew, neither is', async () => {
    const box = { left: 300, top: 600, width: 80, height: 40 };
    let step = 0;
    const engine: Engine = fakeEngine({
      readPageContent: async (_document, pageIndex) => {
        const content = contentOf(pageIndex);
        const [image] = content.images;
        return { ...content, images: [{ ...image!, id: 8, rect: box }, { ...image!, id: 9, rect: step ? box : { ...box, top: 100 } }] };
      },
    });
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 2 } });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 340, y: 120 }));
    expect(result.current.selected?.item.id).toBe(9);
    act(() => result.current.followImage(2, box, 9));
    step = 1;
    rerender({ visible: { first: 2, last: 2 }, paused: true });
    rerender({ visible: { first: 2, last: 2 }, paused: false, paintRevision: 1 });
    await waitFor(() => expect(result.current.selected?.item).toMatchObject({ kind: 'image', id: 9 }));

    act(() => result.current.followImage(2, box, 9));
    rerender({ visible: { first: 2, last: 2 }, paused: true, paintRevision: 1 });
    rerender({ visible: { first: 2, last: 2 }, paused: false, paintRevision: 2, baseGeneration: 1 });
    await waitFor(() => expect(result.current.following).toBe(false));
    expect(result.current.selected).toBeNull();
  });

  it('selects the edited path again by its new box once its page is read after the edit, a rule of no height included', async () => {
    let moved = false;
    const rule = { kind: 'path', id: 0, pageIndex: 2, rect: { left: 72, top: 500, width: 200, height: 0 }, paint: 'stroke', pending: false } as const;
    const engine: Engine = fakeEngine({
      readPageContent: async (_document, pageIndex) => ({
        ...contentOf(pageIndex),
        paths: [moved ? { ...rule, id: 7, rect: { ...rule.rect, top: 520 } } : rule],
      }),
    });
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 2 } });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 150, y: 501 }));
    expect(result.current.selected?.item.kind).toBe('path');
    expect(result.current.status).toBe('Shape selected on page 3.');

    act(() => result.current.followPath(2, { ...rule.rect, top: 520 }));
    expect(result.current.followingKind).toBe('path');
    moved = true;
    rerender({ visible: { first: 2, last: 2 }, paused: true });
    rerender({ visible: { first: 2, last: 2 }, paused: false, paintRevision: 1 });
    await waitFor(() => expect(result.current.selected?.item).toMatchObject({ kind: 'path', id: 7 }));
    expect(result.current.following).toBe(false);
  });

  it('follows an image pressed while a run edit lands', async () => {
    const { engine } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 2 } });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 80, y: 80 }));
    act(() => {
      result.current.follow(2, result.current.selected!.item.rect, 'Page 3');
      result.current.select(2, { x: 100, y: 350 });
    });
    expect(result.current.followingKind).toBe('image');
    rerender({ visible: { first: 2, last: 2 }, paused: false, paintRevision: 1 });
    await waitFor(() => expect(result.current.selected?.item.kind).toBe('image'));
    expect(result.current.selected!.key).toMatch(/\/1\/0$/);
  });

  it('drops the follow of a run whose page scrolled out of the parse window, so edits are not held up', async () => {
    const { engine, reads } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 2 } });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 80, y: 80 }));
    const run = result.current.selected!.item;

    // The editor's page scrolled far away and the commit that caused asks to follow it.
    rerender({ visible: { first: 40, last: 40 } });
    act(() => result.current.follow(2, run.rect, 'Page 3!'));
    rerender({ visible: { first: 40, last: 40 }, paused: true });
    rerender({ visible: { first: 40, last: 40 }, paused: false, paintRevision: 1 });
    // Page 3 is never read again (it is not wanted), and nothing waits for it.
    await waitFor(() => expect(result.current.stateAt(40)?.status).toBe('ready'));
    expect(result.current.following).toBe(false);
    expect(reads.filter((page) => page === 2)).toHaveLength(1);

    // Coming back reads it, and selects nothing the user did not pick.
    rerender({ visible: { first: 2, last: 2 }, paintRevision: 1 });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    expect(result.current.selected).toBeNull();
  });

  it('keeps a follow while the parse window is not known (a zoom relayout), and finds the run once it is', async () => {
    const { engine } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 2 } });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 80, y: 80 }));
    const run = result.current.selected!.item;
    act(() => result.current.follow(2, run.rect, 'Page 3'));
    // The layout has no window for a moment: nothing is wanted.
    rerender({ visible: null, paused: true });
    rerender({ visible: null, paused: false, paintRevision: 1 });
    expect(result.current.following).toBe(true);
    rerender({ visible: { first: 2, last: 2 }, paintRevision: 1 });
    await waitFor(() => expect(result.current.selected?.item.kind).toBe('run'));
    expect(result.current.selected!.key).toMatch(/\/1\/0$/);
    expect(result.current.following).toBe(false);
  });

  it('follows nothing for a removed run', async () => {
    const { engine } = engineWith();
    const { result, rerender } = mode(engine, { visible: { first: 2, last: 2 } });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    act(() => result.current.select(2, { x: 80, y: 80 }));
    act(() => result.current.follow(2, result.current.selected!.item.rect, null));
    rerender({ visible: { first: 2, last: 2 }, paintRevision: 1 });
    await waitFor(() => expect(result.current.stateAt(2)?.status).toBe('ready'));
    expect(result.current.selected).toBeNull();
  });

  it('says which page could not be read', async () => {
    const engine = fakeEngine({
      readPageContent: async () => {
        throw Object.assign(new Error('text extraction is not permitted'), { name: 'TextExtractionDenied' });
      },
    });
    const { result } = renderHook(() =>
      useContentMode({
        engine,
        handle: 1,
        active: true,
        pageIds: [5],
        rotations: [0],
        paused: false,
        paintRevision: 0,
        baseGeneration: 0,
        visible: { first: 0, last: 0 },
      }),
    );
    await waitFor(() =>
      expect(result.current.status).toBe('Could not read the content of page 1: Text extraction is not permitted.'),
    );
  });
});

describe('useContentMode: a press while its page is read', () => {
  /** An engine whose reads answer (or fail) only when the test says so. */
  function heldEngine() {
    const reads: number[] = [];
    const settle: { resolve: () => void; reject: () => void }[] = [];
    const engine: Engine = fakeEngine({
      readPageContent: (_document, pageIndex) =>
        new Promise((resolve, reject) => {
          reads.push(pageIndex);
          settle.push({ resolve: () => resolve(contentOf(pageIndex)), reject: () => reject(new Error('broken page')) });
        }),
    });
    const answer = async (n: number) => act(async () => settle[n]!.resolve());
    const fail = async (n: number) => act(async () => settle[n]!.reject());
    return { engine, reads, answer, fail };
  }
  const ON_RUN = { x: 80, y: 78 };
  const ON_IMAGE = { x: 100, y: 350 };

  it('selects what is under the press once the page is read', async () => {
    const { engine, reads, answer } = heldEngine();
    const { result } = mode(engine, { visible: { first: 0, last: 0 } });
    await act(async () => {});
    expect(reads).toEqual([0, 1]);
    act(() => result.current.select(0, ON_RUN));
    expect(result.current.selected).toBeNull();
    await answer(0);
    expect(result.current.selected?.item).toMatchObject({ kind: 'run', text: 'Page 1' });
  });

  it('keeps only the newest press', async () => {
    const { engine, answer } = heldEngine();
    const { result } = mode(engine, { visible: { first: 0, last: 0 } });
    await act(async () => {});
    act(() => result.current.select(0, ON_RUN));
    act(() => result.current.select(0, ON_IMAGE));
    await answer(0);
    expect(result.current.selected?.item).toMatchObject({ kind: 'image' });
  });

  it('forgets the press on Escape, a later choice, or when the mode is left', async () => {
    const { engine, answer } = heldEngine();
    const { result, rerender } = mode(engine, { visible: { first: 0, last: 0 } });
    await act(async () => {});
    act(() => result.current.select(0, ON_RUN));
    act(() => result.current.clear());
    await answer(0);
    expect(result.current.selected).toBeNull();

    // Page 1 is still being read: a press there, then a choice elsewhere.
    act(() => result.current.select(1, ON_RUN));
    act(() => result.current.choose(null));
    await answer(1);
    expect(result.current.selected).toBeNull();

    rerender({ visible: { first: 0, last: 0 }, paintRevision: 1 });
    await act(async () => {});
    act(() => result.current.select(0, ON_RUN));
    rerender({ visible: { first: 0, last: 0 }, paintRevision: 1, active: false });
    rerender({ visible: { first: 0, last: 0 }, paintRevision: 1, active: true });
    await answer(2);
    expect(result.current.selected).toBeNull();
  });

  it('drops the press when its page changes or its read fails', async () => {
    const { engine, answer, fail } = heldEngine();
    const { result, rerender } = mode(engine, { visible: { first: 0, last: 0 } });
    await act(async () => {});
    act(() => result.current.select(0, ON_RUN));
    // An edit repaints page 1 before its first read lands: the press named the old one.
    rerender({ visible: { first: 0, last: 0 }, paintRevision: 1 });
    await answer(0);
    await answer(1);
    await act(async () => {});
    expect(result.current.selected).toBeNull();

    act(() => result.current.select(0, ON_RUN));
    await fail(2);
    expect(result.current.stateAt(0)?.status).toBe('failed');
    expect(result.current.selected).toBeNull();
  });
});

describe('useContentMode: a SHIFT/CTRL press while its page is read', () => {
  /** An engine whose reads answer (or fail) only when the test says so. */
  function heldEngine() {
    const settle: { resolve: () => void; reject: () => void }[] = [];
    const engine: Engine = fakeEngine({
      readPageContent: (_document, pageIndex) =>
        new Promise((resolve, reject) => {
          settle.push({ resolve: () => resolve(contentOf(pageIndex)), reject: () => reject(new Error('broken page')) });
        }),
    });
    const answer = async (n: number) => act(async () => settle[n]!.resolve());
    const fail = async (n: number) => act(async () => settle[n]!.reject());
    return { engine, answer, fail };
  }
  /** The mode with its several-item selection, as the viewer wires them. */
  function editing(engine: Engine, initial: Props) {
    return renderHook(
      ({ active = true, visible, paintRevision = 0, paused = false }: Props) => {
        const content = useContentMode({ engine, handle: 1, active, pageIds: IDS, rotations: UPRIGHT, paused, paintRevision, baseGeneration: 0, visible });
        const group = useContentGroup({ content, paused });
        const groupEdits = useGroupEditing({ info: GROUP_INFO, group, queue: { apply: async () => {}, notify: () => {}, pending: paused }, clipping: false });
        return { content, group, groupEdits };
      },
      { initialProps: initial },
    );
  }
  const GROUP_INFO = { pages: [{ widthPt: 612, heightPt: 792, rotationDegrees: 0 }], pageIds: [IDS[0]!] };
  const ON_RUN = { x: 80, y: 78 };
  const ON_IMAGE = { x: 100, y: 350 };
  const ON_NOTHING = { x: 500, y: 700 };
  const VIEW = { visible: { first: 0, last: 0 } };

  it('toggles what is under the press once the page is read, as a press on a read page would', async () => {
    const { engine, answer } = heldEngine();
    const { result } = editing(engine, VIEW);
    await act(async () => {});
    // Page 1 is read and its run selected; page 2 is still being read.
    await answer(0);
    act(() => result.current.content.select(0, ON_RUN));
    act(() => result.current.group.toggle(1, ON_IMAGE));
    expect(result.current.content.selected?.item).toMatchObject({ kind: 'run', text: 'Page 1' });
    await answer(1);
    expect(result.current.content.selected).toMatchObject({ pageIndex: 1, item: { kind: 'image' } });
    // Toggled once: it stays selected, and the same toggle again takes it out.
    await act(async () => {});
    expect(result.current.content.selected).toMatchObject({ pageIndex: 1, item: { kind: 'image' } });
  });

  it('over nothing it leaves the selection as it is', async () => {
    const { engine, answer } = heldEngine();
    const { result } = editing(engine, VIEW);
    await act(async () => {});
    await answer(0);
    act(() => result.current.content.select(0, ON_RUN));
    act(() => result.current.group.toggle(1, ON_NOTHING));
    await answer(1);
    expect(result.current.content.selected).toMatchObject({ pageIndex: 0, item: { kind: 'run' } });
  });

  it('keeps only the newest press, plain or additive', async () => {
    const { engine, answer } = heldEngine();
    const { result } = editing(engine, VIEW);
    await act(async () => {});
    act(() => result.current.content.select(0, ON_RUN));
    act(() => result.current.group.toggle(0, ON_IMAGE));
    act(() => result.current.group.toggle(0, ON_RUN));
    await answer(0);
    expect(result.current.content.selected?.item).toMatchObject({ kind: 'run' });
    expect(result.current.group.group).toBeNull();

    // A plain press after it wins over it.
    act(() => result.current.group.toggle(1, ON_RUN));
    act(() => result.current.content.select(1, ON_IMAGE));
    await answer(1);
    expect(result.current.content.selected).toMatchObject({ pageIndex: 1, item: { kind: 'image' } });
  });

  it('waits while an edit runs, and toggles once it has landed', async () => {
    const { engine, answer } = heldEngine();
    const { result, rerender } = editing(engine, VIEW);
    await act(async () => {});
    act(() => result.current.group.toggle(0, ON_RUN));
    rerender({ ...VIEW, paused: true });
    await answer(0);
    expect(result.current.content.selected).toBeNull();
    rerender({ ...VIEW, paused: false });
    await act(async () => {});
    expect(result.current.content.selected?.item).toMatchObject({ kind: 'run', text: 'Page 1' });
  });

  it('forgets the press on Escape, another choice, a marquee or an insert, or when the mode is left', async () => {
    const { engine, answer } = heldEngine();
    const { result, rerender } = editing(engine, VIEW);
    await act(async () => {});
    act(() => result.current.group.toggle(0, ON_RUN));
    act(() => result.current.content.clear());
    await answer(0);
    expect(result.current.content.selected).toBeNull();

    act(() => result.current.group.toggle(1, ON_RUN));
    act(() => result.current.content.choose(null));
    await answer(1);
    expect(result.current.content.selected).toBeNull();

    rerender({ ...VIEW, paintRevision: 1 });
    await act(async () => {});
    act(() => result.current.group.toggle(0, ON_RUN));
    // What a marquee or an armed insert does with a later press.
    act(() => result.current.content.dropPress());
    await answer(2);
    expect(result.current.content.selected).toBeNull();

    rerender({ ...VIEW, paintRevision: 2 });
    await act(async () => {});
    act(() => result.current.group.toggle(0, ON_RUN));
    rerender({ ...VIEW, paintRevision: 2, active: false });
    rerender({ ...VIEW, paintRevision: 2, active: true });
    await answer(4);
    await answer(5);
    expect(result.current.content.selected).toBeNull();
  });

  it('forgets the press on Escape while a group is shown', async () => {
    const { engine, answer } = heldEngine();
    const { result } = editing(engine, VIEW);
    await act(async () => {});
    await answer(0);
    // Page 1's run and image are a group; page 2 is still being read.
    act(() => result.current.group.gather(0, { left: 60, top: 60, width: 300, height: 400 }, false));
    expect(result.current.group.group?.items).toHaveLength(2);
    act(() => result.current.group.toggle(1, ON_RUN));
    act(() => void result.current.groupEdits.onKey('Escape', false));
    expect(result.current.group.group).toBeNull();
    await answer(1);
    await act(async () => {});
    expect(result.current.content.selected).toBeNull();
    expect(result.current.group.group).toBeNull();
  });

  it('drops the press when its page changes, leaves the pages read, or its read fails', async () => {
    const { engine, answer, fail } = heldEngine();
    const { result, rerender } = editing(engine, VIEW);
    await act(async () => {});
    act(() => result.current.group.toggle(0, ON_RUN));
    rerender({ ...VIEW, paintRevision: 1 });
    await answer(0);
    await answer(1);
    await act(async () => {});
    expect(result.current.content.selected).toBeNull();

    act(() => result.current.group.toggle(0, ON_RUN));
    await fail(2);
    expect(result.current.content.selected).toBeNull();

    // Page 2 is still being read: the view moves far away from it.
    act(() => result.current.group.toggle(1, ON_RUN));
    rerender({ visible: { first: 900, last: 900 }, paintRevision: 1 });
    await answer(3);
    rerender({ ...VIEW, paintRevision: 1 });
    await act(async () => {});
    expect(result.current.content.selected).toBeNull();
  });
});

describe('ContentStatus', () => {
  it('shows nothing while the mode is off', () => {
    render(<ContentStatus status={null} onDone={() => {}} />);
    expect(screen.queryByRole('status')).toBeNull();
    expect(screen.queryByRole('button', { name: 'Done' })).toBeNull();
  });

  it('says what is selected in a polite live region, with Done', () => {
    let done = 0;
    render(<ContentStatus status="Image selected on page 1." onDone={() => done++} />);
    const status = screen.getByRole('status');
    expect(status.textContent).toBe('Image selected on page 1.');
    expect(status.getAttribute('aria-live')).toBe('polite');
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(done).toBe(1);
  });

  it('offers Insert image, pressed while an insert waits for a click', () => {
    let asked = 0;
    const { rerender } = render(<ContentStatus status="x" onDone={() => {}} onInsertImage={() => asked++} />);
    const insert = screen.getByRole('button', { name: 'Insert image' });
    expect(insert.getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(insert);
    expect(asked).toBe(1);
    rerender(<ContentStatus status="x" onDone={() => {}} onInsertImage={() => asked++} inserting />);
    expect(screen.getByRole('button', { name: 'Insert image' }).getAttribute('aria-pressed')).toBe('true');
  });
});
