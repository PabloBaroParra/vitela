// The format of one text given to another in "Edit content": the button that
// waits for the text to give it to, the keys that copy and give, and choosing
// that text by the arrows. The sequences are the Linux shell's
// (`content_edit/format_painter/tests.rs`).

import { act, fireEvent, screen, waitFor } from '@testing-library/react';
import { useState, type ReactNode } from 'react';
import { describe, expect, it, vi } from 'vitest';
import type { Engine } from '@vitela/core';
import { TextFormatContext, useFormatStore, type FormatStore } from '../content/formatStore';
import { WorkspaceActiveContext } from '../document/workspaceActive';
import { BLACK, first, hello, info, open, other, photo, RED, second, settle, stylingEngine, text, withPages } from '../../test/textLookHarness';

withPages();

const ARMED = 'Format copied: click a text to give it that format, or choose one with the arrow keys and press Enter. Press Escape to cancel.';
const FORMAT = { sizePt: 20, letterSpacingPt: 0, color: RED, bold: false };
const button = (name = 'Copy format') => screen.queryByRole('button', { name });
const isArmed = () => button()?.getAttribute('aria-pressed') === 'true';
const status = () => document.querySelector('.content-status__text')!.textContent;
const scroller = () => document.querySelector<HTMLElement>('.viewer__scroller')!;
const says = (words: string | RegExp) => waitFor(() => (typeof words === 'string' ? expect(status()).toBe(words) : expect(status()).toMatch(words)));
const press = (key: string, target: Element = scroller()) => fireEvent.keyDown(target, { key });
const keys = (key: 'c' | 'v', target: Element = document.body) => fireEvent.keyDown(target, { key, code: `Key${key.toUpperCase()}`, ctrlKey: true, altKey: true });
/** Holds an answer until it is let go. */
function gate() {
  let open = () => {};
  const passed = new Promise<void>((resolve) => (open = resolve));
  return { wait: () => passed, open: () => act(async () => open()) };
}

type View = Awaited<ReturnType<typeof open>>;
/** Selects the red text of 20 points and copies its format. */
async function arm({ click, shows }: View): Promise<void> {
  click(110, 155);
  await shows('20');
  fireEvent.click(button()!);
  await waitFor(() => expect(isArmed()).toBe(true));
}

describe('Copy format', () => {
  it('is there with a selected text, and says what to press next', async () => {
    const view = await open([hello, other, photo]);
    expect(button()).toBeNull();
    view.click(150, 225);
    await says(/^Image/);
    expect(button()).toBeNull();
    await arm(view);
    expect(status()).toBe(ARMED);
    expect(document.activeElement).toBe(scroller());
    expect(view.layer().dataset.armed).toBe('true');
    // What was copied stays in sight, without what a press would use.
    expect(view.chosen()).toEqual(['Other']);
    expect(view.container.querySelector('.item-toolbar')).toBeNull();
    expect(view.container.querySelector('.content-grab')).toBeNull();
  });

  it('gives the format to the next text pressed, once, as one step, and leaves it selected', async () => {
    const view = await open([hello, other]);
    await arm(view);
    view.click(110, 105);
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [1], format: FORMAT }]));
    await view.shows('20');
    await says('Format applied.');
    await waitFor(() => expect(view.chosen()).toEqual(['Hello']));
    expect(isArmed()).toBe(false);
    expect(view.edits).toHaveLength(1);
    // The next press is any press.
    view.click(110, 155);
    await waitFor(() => expect(view.chosen()).toEqual(['Other']));
    expect(view.edits).toHaveLength(1);
  });

  it('goes to a whole paragraph, by any line of it', async () => {
    const view = await open([other, first, second]);
    await arm(view);
    view.click(110, 318);
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [3, 4], format: FORMAT }]));
    await view.shows('20');
    expect(view.chosen()).toEqual(['First line', 'Second line']);
  });

  it('copies from the whole paragraph when that is what the controls are for', async () => {
    const view = await open([hello, first, text(4, 'Second line', 314, { sizePt: 10 })]);
    view.click(110, 304);
    await view.shows('12');
    fireEvent.click(await screen.findByRole('checkbox', { name: 'Whole paragraph' }));
    await waitFor(() => expect(view.size().placeholder).toBe('Mixed'));
    fireEvent.click(button()!);
    await says(ARMED);
    view.click(110, 105);
    // What differs along it is no part of it.
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [1], format: { letterSpacingPt: 0, color: BLACK, bold: false } }]));
    await says('The text already has that format.');
  });

  it('goes to a text on another page', async () => {
    const pages = { info: { ...info, pageCount: 2, pages: [info.pages[0]!, info.pages[0]!], pageIds: [0, 1] } };
    const view = await open([other, { ...hello, pageIndex: 1 }], {}, { initial: pages });
    await arm(view);
    view.click(110, 105, {}, 1);
    await waitFor(() => expect(view.given()).toEqual([{ page: 1, runs: [1], format: FORMAT }]));
  });

  it('stays armed over a press where no text is, says so, and leaves the selection', async () => {
    const view = await open([hello, other, photo]);
    await arm(view);
    for (const [x, y] of [[500, 500], [150, 225]] as const) {
      view.click(x, y);
      await says('There is no text there to edit.');
      expect(isArmed()).toBe(true);
      expect(view.chosen()).toEqual(['Other']);
    }
    view.click(110, 105);
    await says('Format applied.');
    expect(view.edits).toHaveLength(1);
  });

  it('is no step for a text that has the format already', async () => {
    const twin = text(7, 'Twin', 180, { sizePt: 20, color: RED });
    const view = await open([hello, other, twin]);
    await arm(view);
    view.click(110, 185);
    await says('The text already has that format.');
    expect(isArmed()).toBe(false);
    expect(view.chosen()).toEqual(['Twin']);
    await view.shows('20');
    expect(screen.getByRole('button', { name: 'Undo' }).getAttribute('aria-disabled')).toBe('true');
  });

  it('says why a text does not take it, leaves that one selected and stays armed', async () => {
    const heavy = { ...text(7, 'Heavy', 180), bold: true };
    const view = await open([hello, other, heavy]);
    await arm(view);
    view.click(110, 185);
    await screen.findByText("This text's font is bold and the page has no regular version of it, so it cannot be made regular.");
    expect(isArmed()).toBe(true);
    await waitFor(() => expect(view.chosen()).toEqual(['Heavy']));
    view.click(110, 105);
    await says('Format applied.');
    await waitFor(() => expect(view.chosen()).toEqual(['Hello']));
  });

  it('says it of the size and of the letters without speaking of a field', async () => {
    const view = await open([text(1, 'Hello', 100, { sizePt: 40, letterSpacingPt: 30 }), text(2, 'Small', 200)], {
      copyTextFormat: async () => ({ letterSpacingPt: 30 }),
    });
    view.click(110, 105);
    await view.shows('40');
    fireEvent.click(button()!);
    await says(ARMED);
    view.click(110, 205);
    await screen.findByText('The copied letter spacing is too wide or too tight for text of this size.');
  });

  it('copies nothing from texts with nothing in common, and says so', async () => {
    const view = await open([hello, other], { copyTextFormat: (...args) => stylingEngine([text(1, 'A', 1, { color: null }), { ...text(2, 'B', 2, { sizePt: 3, letterSpacingPt: 1 }), bold: true }]).engine.copyTextFormat(args[0], args[1], [1, 2]) });
    view.click(110, 105);
    await view.shows('12');
    fireEvent.click(button()!);
    await says('The selected texts have no format in common.');
    expect(isArmed()).toBe(false);
  });

  it('is let go of by pressing it again and by Escape, from the pages and from the tools', async () => {
    const view = await open([hello, other]);
    for (const letGo of [() => fireEvent.click(button()!), () => press('Escape'), () => press('Escape', button()!), () => press('Escape', document.body)]) {
      await arm(view);
      letGo();
      expect(isArmed()).toBe(false);
      expect(view.chosen()).toEqual(['Other']);
      expect(status()).toBe('Text “Other” selected on page 1.');
    }
    view.click(110, 105);
    await waitFor(() => expect(view.chosen()).toEqual(['Hello']));
    expect(view.edits).toEqual([]);
  });

  it('is let go of by an insert, which it takes the place of too, and by leaving the mode', async () => {
    const view = await open([hello, other]);
    await arm(view);
    const insert = screen.getByRole('button', { name: 'Insert text' });
    fireEvent.click(insert);
    expect(isArmed()).toBe(false);
    expect(insert.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(button()!);
    await waitFor(() => expect(isArmed()).toBe(true));
    expect(insert.getAttribute('aria-pressed')).toBe('false');
    fireEvent.click(screen.getByRole('button', { name: 'Done' }));
    expect(button()).toBeNull();
    expect(document.querySelector('.content-layer')).toBeNull();
  });

  it('drags, gathers, adds and opens nothing while armed', async () => {
    const view = await open([hello, other]);
    await arm(view);
    view.pull([135, 155], [200, 300]);
    // A slip counts for the text the press began on.
    await says('The text already has that format.');
    expect(view.edits.filter((edit) => edit.kind !== 'giveTextFormat')).toEqual([]);
    await arm(view);
    await view.marquee([400, 400], [90, 90]);
    await says('There is no text there to edit.');
    expect(view.chosen()).toEqual(['Other']);
    view.click(110, 105, { shiftKey: true });
    await says('Format applied.');
    // Selected again once the page has been read again.
    await waitFor(() => expect(view.chosen()).toEqual(['Hello']));
  });

  it('takes a double click as one press', async () => {
    const view = await open([hello, other]);
    await arm(view);
    view.click(110, 105);
    view.click(110, 105);
    fireEvent.doubleClick(view.layer(), { clientX: 147, clientY: 140 });
    await says('Format applied.');
    await view.shows('20');
    expect(view.given()).toHaveLength(1);
    expect(view.container.querySelector('.content-layer input, .content-layer textarea')).toBeNull();
    expect(view.chosen()).toEqual(['Hello']);
  });

  it('waits for a finger to be lifted, and does nothing when the page scrolls under it', async () => {
    const view = await open([hello, other]);
    await arm(view);
    const at = { pointerId: 1, button: 0, isPrimary: true, clientX: 147, clientY: 140, pointerType: 'touch' };
    fireEvent.pointerDown(view.layer(), at);
    fireEvent.pointerCancel(view.layer(), at);
    await act(() => settle());
    expect(view.edits).toEqual([]);
    expect(isArmed()).toBe(true);
    view.click(110, 105, { pointerType: 'touch' });
    await says('Format applied.');
  });

  it('counts what is still typed for the source, and copies nothing when that is no value', async () => {
    const view = await open([hello, other]);
    view.click(110, 105);
    await view.shows('12');
    view.type('30');
    fireEvent.click(button()!);
    await says(ARMED);
    expect(view.styles()).toEqual([{ runs: [1], sizePt: 30 }]);
    view.click(110, 155);
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [12], format: { sizePt: 30, letterSpacingPt: 0, color: BLACK, bold: false } }]));
    await view.shows('30');
    view.type('huge');
    fireEvent.click(button()!);
    await screen.findByText('Text size is a number of points from 1 to 1000. The field was put back.');
    expect(isArmed()).toBe(false);
  });

  it('goes to the text that was under the press, though what is typed for the source moves it', async () => {
    // The source grows over the text pressed.
    const low = text(1, 'Low', 180);
    const view = await open([hello, { ...low, id: 8 }]);
    view.click(110, 185);
    await view.shows('12');
    fireEvent.click(button()!);
    await says(ARMED);
    view.type('28');
    view.click(110, 105);
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [11], format: { sizePt: 12, letterSpacingPt: 0, color: BLACK, bold: false } }]));
    await waitFor(() => expect(view.chosen()).toEqual(['Hello']));
    expect(view.styles()).toEqual([{ runs: [8], sizePt: 28 }]);
  });

  it('ignores a copy that is read after something else was pressed', async () => {
    const read = gate();
    const view = await open([hello, other], {
      copyTextFormat: async () => {
        await read.wait();
        return FORMAT;
      },
    });
    view.click(110, 155);
    await view.shows('20');
    fireEvent.click(button()!);
    await act(async () => {});
    view.click(110, 105);
    await view.shows('12');
    await read.open();
    expect(isArmed()).toBe(false);
    expect(view.chosen()).toEqual(['Hello']);
  });

  it('is asked for nothing while a copy of the content is read', async () => {
    const copy = gate();
    const copyTextFormat = vi.fn(async () => FORMAT);
    const view = await open([hello, other], {
      copyTextFormat,
      copyContentSelection: (async () => {
        await copy.wait();
        throw new Error('no copy');
      }) as unknown as Engine['copyContentSelection'],
    });
    view.click(110, 155);
    await view.shows('20');
    fireEvent.click(screen.getAllByRole('button', { name: 'Copy' }).at(-1)!);
    fireEvent.click(button()!);
    await copy.open();
    await act(async () => {});
    expect(copyTextFormat).not.toHaveBeenCalled();
  });

  it('stays armed over an undo, whose text it is not then', async () => {
    const view = await open([hello, other]);
    view.click(110, 105);
    await view.shows('12');
    view.type('30');
    fireEvent.click(button()!);
    await says(ARMED);
    fireEvent.click(screen.getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(view.now()[0]!.id).toBe(1));
    expect(isArmed()).toBe(true);
    await waitFor(() => expect(view.layer().dataset.state).toBe('ready'));
    view.click(110, 155);
    await waitFor(() => expect(view.given()).toHaveLength(1));
    expect(view.given()[0]!.format.sizePt).toBe(30);
  });

  it('stays armed over a change of order of what is selected', async () => {
    const view = await open([hello, other]);
    await arm(view);
    await act(async () => void fireEvent.click(screen.getByRole('button', { name: 'Send to back' })));
    await waitFor(() => expect(view.edits.map(({ kind }) => kind)).toEqual(['restackContent']));
    expect(isArmed()).toBe(true);
  });

  it('does not lose a finger’s press when something changes under it', async () => {
    const view = await open([hello, other]);
    await arm(view);
    const at = { pointerId: 1, button: 0, isPrimary: true, clientX: 147, clientY: 140, pointerType: 'touch' };
    fireEvent.pointerDown(view.layer(), at);
    // The page is drawn anew between the press and its end.
    await act(async () => void fireEvent.click(screen.getByRole('button', { name: 'Zoom in' })));
    await act(async () => void fireEvent.click(screen.getByRole('button', { name: 'Zoom out' })));
    fireEvent.pointerUp(view.layer(), at);
    await says('Format applied.');
  });

  it('is taken back by one undo, and an undo after the same format takes back what was before it', async () => {
    const view = await open([hello, other]);
    await arm(view);
    view.click(110, 105);
    await says('Format applied.');
    await view.shows('20');
    fireEvent.click(button()!);
    await says(ARMED);
    // Behind the press still on its way: that one is no step to take back.
    view.click(110, 155);
    fireEvent.click(screen.getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(view.now()).toEqual([hello, other]));
  });

  it('is let go of behind another tab, which is given the format all the same', async () => {
    let show = (_front: boolean) => {};
    let session: FormatStore | null = null;
    const Tab = ({ children }: { readonly children: ReactNode }) => {
      const [front, setFront] = useState(true);
      const store = useFormatStore();
      show = setFront;
      session = store;
      return (
        <TextFormatContext.Provider value={store}>
          <WorkspaceActiveContext.Provider value={front}>{children}</WorkspaceActiveContext.Provider>
        </TextFormatContext.Provider>
      );
    };
    const view = await open([hello, other], {}, { around: Tab });
    await arm(view);
    act(() => show(false));
    act(() => show(true));
    expect(isArmed()).toBe(false);
    expect(session!.format).toEqual(FORMAT);
    // As another document finds it: kept by the session, copied elsewhere.
    act(() => session!.keep({ sizePt: 33 }));
    view.click(110, 105);
    await view.shows('12');
    keys('v');
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [1], format: { sizePt: 33 } }]));
  });

  it('is given before a save asked for right after the press', async () => {
    const view = await open([hello, other]);
    await arm(view);
    view.click(110, 105);
    let given = -1;
    void settle().then(() => (given = view.given().length));
    await waitFor(() => expect(given).toBe(1));
  });

  it('is copied from an open editor whose text is as it was, and not from one that is not', async () => {
    const view = await open([hello, other]);
    view.click(110, 155);
    await view.shows('20');
    press('Enter');
    const field = await waitFor(() => {
      const found = view.container.querySelector<HTMLInputElement>('.content-layer input, .content-layer textarea');
      expect(found).not.toBeNull();
      return found!;
    });
    fireEvent.change(field, { target: { value: 'Others' } });
    fireEvent.click(button()!);
    await says('Finish retyping the text to copy its format.');
    fireEvent.change(field, { target: { value: 'Other' } });
    fireEvent.click(button()!);
    await says(ARMED);
    expect(view.container.querySelector('.content-layer input, .content-layer textarea')).toBeNull();
    expect(view.edits).toEqual([]);
  });

  it('speaks Spanish', async () => {
    const view = await open([hello, other], {}, { locale: 'es' });
    view.click(110, 155);
    await view.shows('20');
    fireEvent.click(button('Copiar formato')!);
    await says('Formato copiado: haz clic en un texto para darle ese formato, o elige uno con las flechas y pulsa Intro. Pulsa Esc para cancelar.');
    view.click(500, 500);
    await says('No hay texto que editar ahí.');
    view.click(110, 105);
    await says('Formato aplicado.');
  });
});

describe('the format by keyboard', () => {
  it('goes to the text the arrows choose, by Enter', async () => {
    const view = await open([hello, other, first, second]);
    view.click(110, 105);
    await view.shows('12');
    fireEvent.click(button()!);
    await says(ARMED);
    press('ArrowDown');
    await says('Text “Other” selected on page 1. Press Enter to give it the format.');
    expect(view.chosen()).toEqual(['Other']);
    press('ArrowRight');
    await says('Text “First line Second line” selected on page 1. Press Enter to give it the format.');
    expect(view.chosen()).toEqual(['First line', 'Second line']);
    // There is none after it.
    press('ArrowDown');
    await act(async () => {});
    press('ArrowUp');
    await says('Text “Other” selected on page 1. Press Enter to give it the format.');
    expect(view.edits).toEqual([]);
    press('Enter');
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [2], format: { sizePt: 12, letterSpacingPt: 0, color: BLACK, bold: false } }]));
    await says('Format applied.');
    expect(isArmed()).toBe(false);
    expect(view.chosen()).toEqual(['Other']);
  });

  it('is not given by the Enter that armed it, held down', async () => {
    const view = await open([hello, other]);
    await arm(view);
    fireEvent.keyDown(scroller(), { key: 'Enter', repeat: true });
    await act(async () => {});
    expect(isArmed()).toBe(true);
    expect(view.edits).toEqual([]);
  });

  it('goes on to the next page', async () => {
    const pages = { info: { ...info, pageCount: 3, pages: [info.pages[0]!, info.pages[0]!, info.pages[0]!], pageIds: [0, 1, 2] } };
    // The page between has no text.
    const view = await open([other, { ...hello, pageIndex: 2 }], {}, { initial: pages });
    await arm(view);
    press('ArrowDown');
    await waitFor(() => expect(scroller().scrollTop).toBeGreaterThan(0));
    fireEvent.scroll(scroller());
    await says('Text “Hello” selected on page 3. Press Enter to give it the format.');
    press('Enter');
    await waitFor(() => expect(view.given()).toEqual([{ page: 2, runs: [1], format: FORMAT }]));
  });

  it('is copied by Ctrl+Alt+C, which waits for nothing, and given by Ctrl+Alt+V to all that is selected', async () => {
    const view = await open([hello, other, first, second]);
    view.click(110, 155);
    await view.shows('20');
    keys('c');
    await says('Format copied. Select a text and press Ctrl+Alt+V to give it that format.');
    expect(isArmed()).toBe(false);
    view.click(110, 105);
    view.click(110, 304, { shiftKey: true });
    await view.shows('12');
    keys('v');
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [1, 3], format: FORMAT }]));
    await says('Format applied.');
    await waitFor(() => expect(view.chosen()).toEqual(['Hello', 'First line']));
    // As often as wanted.
    keys('v');
    await says('The text already has that format.');
  });

  it('keeps the whole paragraph ticked over Ctrl+Alt+V', async () => {
    const view = await open([other, first, second]);
    view.click(110, 155);
    await view.shows('20');
    keys('c');
    await says(/^Format copied/);
    await view.pickParagraph();
    keys('v');
    await waitFor(() => expect(view.given()).toEqual([{ page: 0, runs: [3, 4], format: FORMAT }]));
    await view.shows('20');
    expect(screen.getByRole<HTMLInputElement>('checkbox', { name: 'Whole paragraph' }).checked).toBe(true);
  });

  it('says that none was copied yet', async () => {
    const view = await open([hello]);
    view.click(110, 105);
    await view.shows('12');
    keys('v');
    await says('No format has been copied yet. Select a text and press Ctrl+Alt+C to copy its format.');
    expect(view.edits).toEqual([]);
  });

  it('leaves the keys to a field, to AltGr and to the browser without a text', async () => {
    const copyTextFormat = vi.fn(async () => FORMAT);
    const view = await open([hello, photo], { copyTextFormat });
    expect(keys('c')).toBe(true);
    view.click(150, 225);
    await says(/^Image/);
    expect(keys('c')).toBe(true);
    view.click(110, 105);
    await view.shows('12');
    expect(keys('c', view.size())).toBe(true);
    const altGr = new KeyboardEvent('keydown', { key: 'c', ctrlKey: true, altKey: true, bubbles: true, cancelable: true, modifierAltGraph: true });
    expect(fireEvent(document.body, altGr)).toBe(true);
    expect(copyTextFormat).not.toHaveBeenCalled();
    expect(keys('c')).toBe(false);
    await waitFor(() => expect(copyTextFormat).toHaveBeenCalledTimes(1));
  });
});
