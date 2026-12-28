// What was asked of the format painter and waits for its turn ("Edit
// content"): it is for one text, or one place of one page, and is dropped,
// never given to another, once that is gone. A save never waits for what was
// dropped.

import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { Engine } from '@vitela/core';
import type { OpenDocument } from '../document/useDocument';
import { first, hello, info, open, other, RED, second, settle, stylingEngine, text, withPages, type Styled } from '../../test/textLookHarness';

withPages();

const FORMAT = { sizePt: 20, letterSpacingPt: 0, color: RED, bold: false };
const button = () => screen.getByRole('button', { name: 'Copy format' });
const isArmed = () => button().getAttribute('aria-pressed') === 'true';
const status = () => document.querySelector('.content-status__text')!.textContent;
const scroller = () => document.querySelector<HTMLElement>('.viewer__scroller')!;
const says = (words: string | RegExp) => waitFor(() => (typeof words === 'string' ? expect(status()).toBe(words) : expect(status()).toMatch(words)));
const press = (key: string) => fireEvent.keyDown(scroller(), { key });
const keys = (key: 'c' | 'v') => fireEvent.keyDown(document.body, { key, code: `Key${key.toUpperCase()}`, ctrlKey: true, altKey: true });
const quiet = () => act(async () => void (await new Promise((resolve) => setTimeout(resolve, 60))));
const scrollTo = async (top: number) => {
  scroller().scrollTop = top;
  fireEvent.scroll(scroller());
  await quiet();
};
/** Holds every answer asked for while it is shut. */
function gate() {
  let waiting: (() => void)[] = [];
  let isShut = false;
  return {
    shut: () => void (isShut = true),
    wait: () => (isShut ? new Promise<void>((resolve) => void waiting.push(resolve)) : Promise.resolve()),
    open: () =>
      act(async () => {
        isShut = false;
        for (const resolve of waiting) resolve();
        waiting = [];
      }),
  };
}
const pagesOf = (count: number, more: Partial<OpenDocument> = {}) => ({
  info: { ...info, pageCount: count, pages: Array.from({ length: count }, () => info.pages[0]!), pageIds: Array.from({ length: count }, (_, page) => page) },
  ...more,
});
/** Whether a save asked for now goes on. */
function save() {
  const result = { done: false };
  void settle().then(() => (result.done = true));
  return result;
}

type View = Awaited<ReturnType<typeof open>>;
async function arm({ click, shows }: View) {
  click(110, 155);
  await shows('20');
  fireEvent.click(button());
  await waitFor(() => expect(isArmed()).toBe(true));
}
/** The items, the pages past the first read only once `slow` lets them. */
function slowPages(items: readonly Styled[], slow: ReturnType<typeof gate>): Partial<Engine> {
  const { engine } = stylingEngine(items);
  slow.shut();
  return {
    readPageContent: async (handle, page) => {
      if (page > 0) await slow.wait();
      return engine.readPageContent(handle, page);
    },
  };
}

describe('a press held for the format', () => {
  it('is dropped with its page scrolled away: a save goes on, and nothing is given on the way back', async () => {
    const slow = gate();
    const items = [other, { ...hello, pageIndex: 1 }];
    const view = await open(items, slowPages(items, slow), { initial: pagesOf(9) });
    await arm(view);
    view.click(110, 105, {}, 1);
    const saved = save();
    await quiet();
    expect(saved.done).toBe(false);
    await scrollTo(7000);
    expect(saved.done).toBe(true);
    await slow.open();
    await scrollTo(0);
    expect(view.given()).toEqual([]);
    expect(isArmed()).toBe(true);
  });

  it('is given once its page is read, while that is in reach', async () => {
    const slow = gate();
    const items = [other, { ...hello, pageIndex: 1 }];
    const view = await open(items, slowPages(items, slow), { initial: pagesOf(9) });
    await arm(view);
    view.click(110, 105, {}, 1);
    await slow.open();
    await waitFor(() => expect(view.given()).toEqual([{ page: 1, runs: [1], format: FORMAT }]));
  });

  it('is not given to the page an undo puts in its place', async () => {
    const undoing = gate();
    let isUndone = false;
    const items = [other, hello, { ...text(8, 'Another', 100), pageIndex: 1 }];
    const { engine } = stylingEngine(items);
    const start = pagesOf(2, { canUndo: true });
    const view = await open(
      items,
      {
        readPageContent: async (handle, page) => engine.readPageContent(handle, isUndone ? 1 - page! : page),
        undo: async () => {
          await undoing.wait();
          isUndone = true;
          return { info: { ...start.info, pageIds: [1, 0] }, canUndo: false, canRedo: true, annotations: [], addedAnnotationId: null, formFields: [] };
        },
      },
      { initial: start },
    );
    await arm(view);
    undoing.shut();
    fireEvent.click(screen.getByRole('button', { name: 'Undo' }));
    await quiet();
    view.click(110, 105);
    await undoing.open();
    await quiet();
    expect(view.given()).toEqual([]);
    expect(isArmed()).toBe(true);
    expect(await Promise.race([settle().then(() => 'saved'), new Promise((resolve) => setTimeout(resolve, 100, 'hangs'))])).toBe('saved');
  });

  it('goes with Escape', async () => {
    const slow = gate();
    const items = [other, { ...hello, pageIndex: 1 }];
    const view = await open(items, slowPages(items, slow), { initial: pagesOf(2) });
    await arm(view);
    view.click(110, 105, {}, 1);
    const saved = save();
    press('Escape');
    await quiet();
    expect(saved.done).toBe(true);
    await slow.open();
    await quiet();
    expect(view.given()).toEqual([]);
  });

  it('says so of a page that could not be read, then and later', async () => {
    const slow = gate();
    const items = [other, { ...hello, pageIndex: 1 }];
    const view = await open(
      items,
      {
        readPageContent: async (handle, page) => {
          if (page !== 1) return stylingEngine(items).engine.readPageContent(handle, page);
          await slow.wait();
          throw new Error('the page is broken');
        },
      },
      { initial: pagesOf(2) },
    );
    slow.shut();
    await arm(view);
    view.click(110, 105, {}, 1);
    await slow.open();
    await says(/^Could not read the content of page 2: The page is broken/);
    view.click(500, 500);
    await says('There is no text there to edit.');
    view.click(110, 105, {}, 1);
    await says(/^Could not read the content of page 2: The page is broken/);
    expect(isArmed()).toBe(true);
  });
});

describe('Ctrl+Alt+V held behind a step', () => {
  async function held() {
    const steps = gate();
    const fake = stylingEngine([hello, other, first]);
    const view = await open([hello, other, first], {
      applyEdit: async (handle, edit) => {
        await steps.wait();
        return fake.engine.applyEdit(handle, edit);
      },
      readPageContent: fake.engine.readPageContent,
      textOffer: fake.engine.textOffer,
      readParagraphBlocks: fake.engine.readParagraphBlocks,
      undo: fake.engine.undo,
    });
    view.click(110, 155);
    await view.shows('20');
    keys('c');
    await says(/^Format copied/);
    view.click(110, 105);
    await view.shows('12');
    steps.shut();
    view.type('14');
    keys('v');
    await quiet();
    return { view, steps, given: fake.given, styles: fake.styles };
  }

  it('is given to the text it was pressed for, by the names that has then', async () => {
    const { steps, given } = await held();
    await steps.open();
    await waitFor(() => expect(given()).toEqual([{ page: 0, runs: [11], format: FORMAT }]));
  });

  it.each([
    ['a press', (view: View) => view.click(110, 155)],
    ['a SHIFT press', (view: View) => view.click(110, 155, { shiftKey: true })],
    ['a marquee', (view: View) => view.marquee([400, 400], [90, 140])],
  ])('is dropped by %s that selects another', async (_name, select) => {
    const { view, steps, given, styles } = await held();
    await select(view);
    await steps.open();
    await quiet();
    expect(styles()).toHaveLength(1);
    expect(given()).toEqual([]);
  });

  it('is dropped by the end of the mode', async () => {
    const { steps, given } = await held();
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    await steps.open();
    await quiet();
    expect(given()).toEqual([]);
  });
});

describe('the arrows, pressed quicker than the pages are read', () => {
  /** Hello, Other (the source), First and Last, their blocks read once `slow` lets them. */
  async function walking() {
    const slow = gate();
    const items = [hello, other, text(3, 'First', 300), text(4, 'Last', 400)];
    const { engine } = stylingEngine(items);
    const view = await open(items, {
      readParagraphBlocks: async (handle, page) => {
        await slow.wait();
        return engine.readParagraphBlocks(handle, page);
      },
    });
    await arm(view);
    await quiet();
    slow.shut();
    return { view, slow };
  }

  it('have Enter wait for where they go', async () => {
    const { view, slow } = await walking();
    press('ArrowDown');
    press('Enter');
    const saved = save();
    await quiet();
    expect(view.given()).toEqual([]);
    expect(saved.done).toBe(false);
    await slow.open();
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [3], format: FORMAT }]));
    await waitFor(() => expect(saved.done).toBe(true));
  });

  it('add up, and come to nothing when they do', async () => {
    const { view, slow } = await walking();
    press('ArrowDown');
    await quiet();
    press('ArrowUp');
    await slow.open();
    await quiet();
    expect(view.chosen()).toEqual(['Other']);
    slow.shut();
    for (const key of ['ArrowDown', 'ArrowDown', 'ArrowDown', 'ArrowUp', 'ArrowUp']) press(key);
    await slow.open();
    await says(/^Text “First” selected/);
  });

  it('stop at the last text, which Enter is for then', async () => {
    const { view, slow } = await walking();
    for (let count = 0; count < 5; count++) press('ArrowDown');
    await slow.open();
    await says(/^Text “Last” selected/);
    slow.shut();
    press('ArrowDown');
    press('Enter');
    await slow.open();
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [4], format: FORMAT }]));
  });

  it('leave Enter to the whole paragraph that is ticked, with no text after it', async () => {
    const view = await open([other, first, second]);
    await view.pickParagraph();
    fireEvent.click(button());
    await waitFor(() => expect(isArmed()).toBe(true));
    press('ArrowDown');
    press('Enter');
    await waitFor(() => expect(view.given().map(({ runs }) => runs)).toEqual([[3, 4]]));
    await says('The text already has that format.');
  });

  it('go on from the text they came to while its page is still being read', async () => {
    const slow = gate();
    const items = [other, { ...text(7, 'Upper', 100), pageIndex: 1 }, { ...text(8, 'Lower', 200), pageIndex: 1 }];
    const view = await open(items, slowPages(items, slow), { initial: pagesOf(2) });
    await arm(view);
    press('ArrowDown');
    await quiet();
    press('ArrowDown');
    await quiet();
    fireEvent.scroll(scroller());
    await slow.open();
    await says(/^Text “Lower” selected on page 2/);
    expect(view.chosen()).toEqual(['Lower']);
  });

  it('are dropped with the page they came to scrolled away, and a save goes on', async () => {
    const slow = gate();
    const items = [other, { ...hello, pageIndex: 3 }];
    const view = await open(items, slowPages(items, slow), { initial: pagesOf(9) });
    await arm(view);
    press('ArrowDown');
    press('Enter');
    await waitFor(() => expect(scroller().scrollTop).toBeGreaterThan(0));
    await scrollTo(scroller().scrollTop);
    const saved = save();
    await scrollTo(8000);
    expect(saved.done).toBe(true);
    await slow.open();
    await quiet();
    expect(view.given()).toEqual([]);
  });
});

it('lets a save go on that is asked for as the format goes to the core', async () => {
  let saved = { done: false };
  const fake = stylingEngine([hello, other]);
  const view = await open([hello, other], {
    applyEdit: async (handle, edit) => {
      if (edit.kind === 'giveTextFormat') saved = save();
      return fake.engine.applyEdit(handle, edit);
    },
    readPageContent: fake.engine.readPageContent,
    textOffer: fake.engine.textOffer,
  });
  await arm(view);
  view.click(110, 105);
  await waitFor(() => expect(fake.given()).toHaveLength(1));
  await waitFor(() => expect(saved.done).toBe(true));
});

describe('a press begun while the format waits', () => {
  it.each([
    ['the mouse', {}],
    ['a finger', { pointerType: 'touch' }],
  ])('of %s does nothing else once that is let go of', async (_name, more) => {
    const view = await open([hello, other, first, second]);
    await arm(view);
    const at = (x: number, y: number) => ({ pointerId: 1, button: 0, isPrimary: true, clientX: x, clientY: y, ...more });
    fireEvent.pointerDown(view.layer(), at(147, 207));
    press('Escape');
    fireEvent.pointerMove(view.layer(), at(247, 307));
    fireEvent.pointerUp(view.layer(), at(247, 307));
    await quiet();
    await arm(view);
    fireEvent.pointerDown(view.layer(), at(147, 140));
    press('Escape');
    fireEvent.pointerUp(view.layer(), at(147, 140));
    await quiet();
    expect(view.edits).toEqual([]);
    expect(view.chosen()).toEqual(['Other']);
  });
});

describe('the Copy format button', () => {
  it('gives the focus to the pages when it goes with what it let go of', async () => {
    const view = await open([hello, other]);
    view.click(110, 105);
    await view.shows('12');
    view.type('30');
    fireEvent.click(button());
    await waitFor(() => expect(isArmed()).toBe(true));
    fireEvent.click(screen.getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(view.chosen()).toEqual([]));
    await quiet();
    act(() => button().focus());
    fireEvent.click(button());
    expect(screen.queryByRole('button', { name: 'Copy format' })).toBeNull();
    expect(document.activeElement).toBe(scroller());
  });

  it('names the keys where they are read, and none as its own', async () => {
    const view = await open([hello, other]);
    view.click(110, 105);
    await view.shows('12');
    expect(button().getAttribute('aria-keyshortcuts')).toBeNull();
    expect(button().title).toMatch(/Ctrl\+Alt\+C.*Ctrl\+Alt\+V/);
  });
});
