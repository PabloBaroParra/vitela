// The space between the letters of the text selected in "Edit content": what
// its field shows and takes, what each value asks of the engine and in which
// order, and what is refused. The sequences are the Linux shell's
// (`content_edit/text_look/tests/spacing.rs`).

import { act, fireEvent, waitFor, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { ContentClip, Engine } from '@vitela/core';
import { first, hello, hidden, open, other, photo, second, settle, stylingEngine, text, withPages } from '../../test/textLookHarness';

withPages();

const PARAGRAPH = [first, second];
const CLOSER = 'Letters closer together';
const APART = 'Letters further apart';
const INVALID = 'Letter spacing is a number of points from -0.2 to 1 times the text size. The field was put back.';
const isOff = (button: HTMLElement) => button.getAttribute('aria-disabled') === 'true';

describe('the letter spacing of the selected text', () => {
  it('goes in on Enter and when the field is left, one step each, below nothing too, and the text and the focus stay', async () => {
    const { click, lettered, typeLetters, enterLetters, letters, styles, selected } = await open([hello, other]);
    click(110, 105);
    await lettered('0');
    typeLetters('1,5');
    expect(styles()).toEqual([]);
    enterLetters();
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], letterSpacingPt: 1.5 }]));
    await lettered('1.5');
    expect(document.activeElement).toBe(letters());
    expect(selected()).toBe(1);
    typeLetters('-0.5');
    fireEvent.blur(letters());
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [11], letterSpacingPt: -0.5 }));
    await lettered('-0.5');
    typeLetters('0');
    enterLetters();
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [21], letterSpacingPt: 0 }));
    await lettered('0');
    expect(styles()).toHaveLength(3);
  });

  it('records nothing for the one already there, nor for one taken back with Escape', async () => {
    const { click, lettered, typeLetters, enterLetters, letters, styles } = await open([hello]);
    click(110, 105);
    await lettered('0');
    enterLetters();
    typeLetters(' 0,00 pt');
    enterLetters();
    await lettered('0');
    typeLetters('3');
    fireEvent.keyDown(letters(), { key: 'Escape' });
    await lettered('0');
    fireEvent.blur(letters());
    await act(() => settle());
    expect(styles()).toEqual([]);
  });

  it('can be typed on a phone, whose keys for numbers may have no minus', async () => {
    const { click, lettered, letters, size } = await open([hello]);
    click(110, 105);
    await lettered('0');
    expect(letters().inputMode).toBe('text');
    expect(size().inputMode).toBe('decimal');
  });

  it.each(['', 'wide', '12.5', '-2.5'])('is put back with the reason when it is %j', async (typed) => {
    const { click, lettered, typeLetters, enterLetters, styles, selected, findByText } = await open([hello]);
    click(110, 105);
    await lettered('0');
    typeLetters(typed);
    enterLetters();
    await findByText(INVALID);
    await lettered('0');
    expect(styles().every(({ letterSpacingPt }) => letterSpacingPt === Number(typed))).toBe(true);
    expect(selected()).toBe(1);
  });

  it('goes over nothing by steps, which add up while one runs, and stops at the limit', async () => {
    const { click, lettered, letters, swatch, styles } = await open([text(1, 'Hello', 100, { letterSpacingPt: 0.1 })]);
    click(110, 105);
    await lettered('0.1');
    for (let press = 0; press < 3; press++) fireEvent.click(swatch(CLOSER));
    expect(letters().value).toBe('-0.2');
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], letterSpacingPt: 0 }, { runs: [11], letterSpacingPt: -0.2 }]));
    await lettered('-0.2');
    fireEvent.keyDown(letters(), { key: 'ArrowUp' });
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [21], letterSpacingPt: -0.1 }));
    await lettered('-0.1');
    fireEvent.change(letters(), { target: { value: '-2.35' } });
    fireEvent.click(swatch(CLOSER));
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [31], letterSpacingPt: -2.4 }));
    await lettered('-2.4');
    fireEvent.click(swatch(CLOSER));
    await act(() => settle());
    expect(styles()).toHaveLength(4);
    expect(letters().value).toBe('-2.4');
  });

  it('is mixed for texts that differ until one goes to all of them', async () => {
    const { click, lettered, letters, typeLetters, enterLetters, swatch, styles, selected } = await open([hello, text(2, 'Other', 150, { letterSpacingPt: 2 }), photo]);
    click(110, 105);
    click(110, 155, { ctrlKey: true });
    click(150, 220, { ctrlKey: true });
    await waitFor(() => expect(letters().placeholder).toBe('Mixed'));
    await lettered('');
    expect(isOff(swatch(APART))).toBe(true);
    enterLetters();
    await act(() => settle());
    expect(styles()).toEqual([]);
    typeLetters('1');
    enterLetters();
    await waitFor(() => expect(styles()).toEqual([{ runs: [1, 2], letterSpacingPt: 1 }]));
    await lettered('1');
    expect(letters().placeholder).toBe('');
    expect(selected()).toBe(3);
  });

  it('says why it cannot change where the size cannot', async () => {
    const { click, letters, swatch, styles, findByText, card } = await open([hidden]);
    click(110, 405);
    await findByText('This text is invisible, like the text behind a scanned page, so its look cannot be changed.');
    expect(letters().value).toBe('0');
    expect(letters().readOnly && isOff(swatch(APART))).toBe(true);
    fireEvent.click(swatch(APART));
    expect(styles()).toEqual([]);
    expect(card()!.querySelectorAll('.text-look__why')).toHaveLength(1);
  });

  it('is asked nothing while the content is copied', async () => {
    const { click, lettered, letters, swatch, styles, getByRole } = await open([hello], { copyContentSelection: () => new Promise(() => {}) });
    click(110, 105);
    await lettered('0');
    fireEvent.click(within(getByRole('group', { name: 'Clipboard' })).getByRole('button', { name: 'Copy' }));
    await waitFor(() => expect(letters().readOnly).toBe(true));
    fireEvent.click(swatch(APART));
    expect(styles()).toEqual([]);
  });
});

describe('the order a letter spacing goes in', () => {
  it('is after the size and before the line spacing, whichever was typed first', async () => {
    const { pickParagraph, spaced, size, letters, spacing, styles } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    fireEvent.change(spacing(), { target: { value: '30' } });
    fireEvent.change(letters(), { target: { value: '15' } });
    fireEvent.change(size(), { target: { value: '20' } });
    await act(() => settle());
    expect(styles()).toEqual([
      { runs: [3, 4], sizePt: 20 },
      { runs: [13, 14], letterSpacingPt: 15 },
      { runs: [23, 24], leadingPt: 30 },
    ]);
  });

  it('is before the lines are aligned, which one refused does not stop', async () => {
    const { pickParagraph, spaced, lettered, typeLetters, swatch, styles, findByText } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    typeLetters('1');
    fireEvent.click(swatch('Centre the lines'));
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], letterSpacingPt: 1 }, { runs: [13, 14], alignment: 'center' }]));
    await lettered('1');
    typeLetters('99');
    fireEvent.click(swatch('Align the lines to the right'));
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [23, 24], alignment: 'right' }));
    await findByText(INVALID);
    await lettered('1');
  });

  it('is before the text is dragged or moved by an arrow key', async () => {
    const { click, pull, lettered, typeLetters, styles, edits, chosen, container } = await open([hello]);
    click(110, 105);
    await lettered('0');
    typeLetters('1');
    pull([110, 105], [130, 115]);
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ kind: 'moveTextRun', runId: 11 }));
    await lettered('1');
    typeLetters('2');
    fireEvent.keyDown(container.querySelector<HTMLElement>('.viewer__scroller')!, { key: 'ArrowRight' });
    await waitFor(() => expect(edits).toHaveLength(4));
    expect(edits.at(-1)).toMatchObject({ kind: 'moveTextRun' });
    expect(styles()).toHaveLength(2);
    await waitFor(() => expect(chosen()).toEqual(['Hello']));
  });

  it('goes to the text it was typed for when another is pressed', async () => {
    const { click, lettered, typeLetters, shows, styles, chosen } = await open([hello, other]);
    click(110, 105);
    await lettered('0');
    typeLetters('1');
    click(110, 155);
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], letterSpacingPt: 1 }]));
    await shows('20');
    await lettered('0');
    expect(chosen()).toEqual(['Other']);
  });

  it('keeps one typed again after a size it fits in, though the first is still to be refused', async () => {
    const { click, lettered, type, enter, typeLetters, enterLetters, letters, styles } = await open([hello]);
    click(110, 105);
    await lettered('0');
    typeLetters('15');
    enterLetters();
    type('20');
    enter();
    // It reads 15 by a guess: at 12 points it does not go in.
    typeLetters('1');
    typeLetters('15');
    fireEvent.blur(letters());
    await act(() => settle());
    expect(styles().slice(-2)).toEqual([{ runs: [1], sizePt: 20 }, { runs: [11], letterSpacingPt: 15 }]);
    await lettered('15');
  });
});

describe('the letter spacing of a paragraph', () => {
  it('goes to all of it as one step, and leaves it justified', async () => {
    const { pickParagraph, spaced, lettered, typeLetters, enterLetters, swatch, styles, aligned } = await open(PARAGRAPH, {}, { lines: { alignedAs: ['justified'] } });
    await pickParagraph();
    await spaced('14');
    typeLetters('0.5');
    enterLetters();
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], letterSpacingPt: 0.5 }]));
    await lettered('0.5');
    await spaced('14');
    const justify = 'Justify the lines, from edge to edge but for the last one';
    expect(aligned()).toEqual([justify]);
    fireEvent.click(swatch(justify));
    await act(() => settle());
    expect(styles()).toHaveLength(1);
  });

  it('is not justified once one line of it is spaced alone, and says so', async () => {
    const { click, card, lettered, spaced, swatch, letters, styles, aligned } = await open(PARAGRAPH, {}, { lines: { alignedAs: ['justified'] } });
    click(110, 318);
    await lettered('0');
    fireEvent.click(swatch(APART));
    await waitFor(() => expect(styles()).toEqual([{ runs: [4], letterSpacingPt: 0.1 }]));
    await lettered('0.1');
    fireEvent.click(await within(card()!).findByRole('checkbox', { name: 'Whole paragraph' }));
    await spaced('14');
    expect(letters().placeholder).toBe('Mixed');
    expect(aligned()).toEqual(['Align the lines to the left']);
    fireEvent.click(swatch('Justify the lines, from edge to edge but for the last one'));
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [13, 14], alignment: 'justified' }));
  });
});

describe('the buttons under the finger', () => {
  /** The page's paragraphs, read only once `release` is called when `held`. */
  const slowParagraphs = (items: Parameters<typeof stylingEngine>[0]) => {
    const fake = stylingEngine(items);
    const waiting: (() => void)[] = [];
    let held = false;
    return {
      fake,
      hold: () => void (held = true),
      release: () => {
        held = false;
        for (const go of waiting.splice(0)) go();
      },
      engine: {
        ...fake.engine,
        readParagraphBlocks: async () => {
          if (held) await new Promise<void>((resolve) => waiting.push(resolve));
          return fake.engine.readParagraphBlocks();
        },
      },
    };
  };
  const rows = (card: HTMLElement) => [...card.children].map(({ className }) => className);

  it('stay where they are while a line, changed, is not known to be part of its paragraph again', async () => {
    const slow = slowParagraphs(PARAGRAPH);
    const { click, card, lettered, swatch } = await open(PARAGRAPH, slow.engine);
    click(110, 318);
    await within(card()!).findByRole('checkbox', { name: 'Whole paragraph' });
    await lettered('0');
    const before = rows(card()!);
    slow.hold();
    fireEvent.click(swatch(APART));
    await waitFor(() => expect(slow.fake.styles()).toHaveLength(1));
    await lettered('0.1');
    await act(() => settle());
    expect(rows(card()!)).toEqual(before);
    await act(async () => slow.release());
    expect(rows(card()!)).toEqual(before);
  });

  it('stay where they are when the line, changed, is part of no paragraph any more', async () => {
    const fake = stylingEngine(PARAGRAPH);
    const { click, card, lettered, swatch } = await open(PARAGRAPH, {
      ...fake.engine,
      readParagraphBlocks: async () => (fake.edits.length > 0 ? [] : fake.engine.readParagraphBlocks()),
    });
    click(110, 318);
    await within(card()!).findByRole('checkbox', { name: 'Whole paragraph' });
    await lettered('0');
    const before = rows(card()!).indexOf('text-look__points text-look__letters');
    fireEvent.click(swatch(APART));
    await waitFor(() => expect(within(card()!).queryByRole('checkbox')).toBeNull());
    expect(rows(card()!).indexOf('text-look__points text-look__letters')).toBe(before);
  });

  it('have nothing over them that changes height as a step ends', async () => {
    const { click, card, lettered, getByRole } = await open([hello]);
    click(110, 105);
    await lettered('0');
    const status = within(getByRole('group', { name: 'Edit content' })).getByRole('status');
    expect(card()!.compareDocumentPosition(status) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

});

describe('a press while something else than a change of the look runs', () => {
  /** An engine whose steps of `kind` land only when told to. */
  const landing = (items: Parameters<typeof stylingEngine>[0], kind: string, more: Partial<Engine> = {}) => {
    const fake = stylingEngine(items);
    const waiting: (() => void)[] = [];
    const engine: Partial<Engine> = {
      ...fake.engine,
      applyEdit: async (handle, edit) => {
        if (edit.kind === kind) await new Promise<void>((resolve) => waiting.push(resolve));
        return fake.engine.applyEdit(handle, edit);
      },
      ...more,
    };
    const land = async () => {
      await waitFor(() => expect(waiting).not.toHaveLength(0));
      await act(async () => waiting.splice(0).forEach((go) => go()));
    };
    return { fake, engine, land };
  };
  const arrow = (container: HTMLElement) => fireEvent.keyDown(container.querySelector<HTMLElement>('.viewer__scroller')!, { key: 'ArrowRight' });
  const rest = () => act(() => new Promise((resolve) => setTimeout(resolve, 50)));

  it('does nothing while a paste runs, nor to what it pasted', async () => {
    const pasted = { ...text(9, 'Hello', 130), pending: true };
    const clip = { bbox: [0, 0, 60, 12], rect: { left: 100, top: 130, width: 60, height: 12 } } as unknown as ContentClip;
    const { fake, engine, land } = landing([hello], 'pasteContent');
    const isIn = () => fake.edits.some(({ kind }) => kind === 'pasteContent');
    const { click, card, lettered, swatch, getByRole } = await open([hello], {
      ...engine,
      copyContentSelection: async () => clip,
      readPageContent: async () => ({ runs: isIn() ? [hello, pasted] : [hello], images: [], paths: [] }),
      textOffer: async () => ({ runs: [hello.offer], paragraph: null }),
    });
    click(110, 105);
    await lettered('0');
    const clipboard = within(getByRole('group', { name: 'Clipboard' }));
    fireEvent.click(clipboard.getByRole('button', { name: 'Copy' }));
    await waitFor(() => expect(clipboard.getByRole<HTMLButtonElement>('button', { name: 'Paste' }).disabled).toBe(false));
    fireEvent.click(clipboard.getByRole('button', { name: 'Paste' }));
    await waitFor(() => expect(isOff(swatch(APART))).toBe(true));
    fireEvent.click(swatch(APART));
    fireEvent.click(swatch('Red'));
    await land();
    await waitFor(() => expect(card()).not.toBeNull());
    await lettered('0');
    await rest();
    expect(fake.styles()).toEqual([]);
  });

  it('does nothing while a line of a ticked paragraph moves', async () => {
    const { fake, engine, land } = landing(PARAGRAPH, 'moveTextRun');
    const { pickParagraph, lettered, swatch, container } = await open(PARAGRAPH, engine);
    await pickParagraph();
    await lettered('0');
    arrow(container);
    await waitFor(() => expect(isOff(swatch(APART))).toBe(true));
    fireEvent.click(swatch(APART));
    fireEvent.click(swatch('Red'));
    await land();
    await lettered('0');
    await rest();
    expect(fake.styles()).toEqual([]);
  });

  it('is off too for a move asked for while a change of the look runs, and what was held goes in before it', async () => {
    const { fake, engine, land } = landing([hello], 'setTextStyle');
    const { click, lettered, swatch, container } = await open([hello], engine);
    click(110, 105);
    await lettered('0');
    fireEvent.click(swatch(APART));
    fireEvent.click(swatch(APART));
    arrow(container);
    await waitFor(() => expect(isOff(swatch(APART))).toBe(true));
    fireEvent.click(swatch(APART));
    await land();
    await land();
    await waitFor(() => expect(fake.edits.map(({ kind }) => kind)).toEqual(['setTextStyle', 'setTextStyle', 'moveTextRun']));
    await lettered('0.2');
    await rest();
    expect(fake.edits).toHaveLength(3);
  });

  it.each([
    ['a move', 'moveTextRun', 0],
    ['a change of the look', 'setTextStyle', 2],
  ])('leaves no step after an undo asked for while %s runs', async (_what, kind, changes) => {
    const { fake, engine, land } = landing([hello], kind);
    const order: string[] = [];
    const { applyEdit } = engine;
    const { click, lettered, swatch, container, getByRole } = await open(
      [hello],
      {
        ...engine,
        applyEdit: async (handle, edit) => {
          const edited = await applyEdit!(handle, edit);
          order.push(edit.kind);
          return edited;
        },
        undo: async () => {
          order.push('undo');
          return fake.engine.undo();
        },
      },
      { initial: { canUndo: true } },
    );
    click(110, 105);
    await lettered('0');
    if (kind === 'moveTextRun') arrow(container);
    else fireEvent.click(swatch(APART));
    fireEvent.click(swatch(APART));
    fireEvent.click(getByRole('button', { name: 'Undo' }));
    // Behind the undo it would be a new step, and there would be nothing to redo.
    await waitFor(() => expect(isOff(swatch(APART))).toBe(true));
    fireEvent.click(swatch(APART));
    await land();
    if (changes > 1) await land();
    await waitFor(() => expect(order.at(-1)).toBe('undo'));
    await rest();
    expect(order.at(-1)).toBe('undo');
    expect(fake.styles()).toHaveLength(changes);
  });

  it.each(['a move', 'an undo', 'a save'])('counts again once the change %s was asked for behind is refused', async (what) => {
    const fake = stylingEngine([hello]);
    let refuse: (() => void) | null = null;
    let refused = false;
    const { click, lettered, swatch, container, getByRole, findByText } = await open(
      [hello],
      {
        ...fake.engine,
        applyEdit: async (handle, edit) => {
          if (edit.kind === 'setTextStyle' && !refused) {
            await new Promise<void>((resolve) => (refuse = resolve));
            refused = true;
            throw new Error('the text is in the way');
          }
          return fake.engine.applyEdit(handle, edit);
        },
      },
      { initial: { canUndo: true } },
    );
    click(110, 105);
    await lettered('0');
    fireEvent.click(swatch(APART));
    await waitFor(() => expect(refuse).not.toBeNull());
    let saved: Promise<unknown> = Promise.resolve();
    if (what === 'a move') arrow(container);
    else if (what === 'an undo') fireEvent.click(getByRole('button', { name: 'Undo' }));
    else act(() => void (saved = settle()));
    await waitFor(() => expect(isOff(swatch(APART))).toBe(true));
    await act(async () => refuse!());
    await act(() => saved);
    if (what === 'a move') await waitFor(() => expect(fake.edits.map(({ kind }) => kind)).toEqual(['moveTextRun']));
    else await findByText(/text is in the way/i);
    await lettered('0');
    expect(isOff(swatch(APART))).toBe(false);
    fireEvent.click(swatch(APART));
    await waitFor(() => expect(fake.styles()).toEqual([{ runs: [1], letterSpacingPt: 0.1 }]));
    await lettered('0.1');
  });

  it('is in what a save writes, or does nothing', async () => {
    const { fake, engine, land } = landing([hello], 'moveTextRun');
    const { click, lettered, swatch, container } = await open([hello], engine);
    click(110, 105);
    await lettered('0');
    // Held behind another change: the save waits for it.
    fireEvent.click(swatch(APART));
    fireEvent.click(swatch(APART));
    fireEvent.click(swatch(APART));
    await act(() => settle());
    expect(fake.styles().at(-1)).toMatchObject({ letterSpacingPt: 0.3 });
    await lettered('0.3');
    const before = fake.styles().length;
    // Pressed while the text moves: not held at all.
    arrow(container);
    await waitFor(() => expect(isOff(swatch(APART))).toBe(true));
    fireEvent.click(swatch(APART));
    let saved = false;
    const save = settle().then(() => void (saved = true));
    await land();
    await act(() => save);
    expect(saved).toBe(true);
    await lettered('0.3');
    await rest();
    expect(fake.styles()).toHaveLength(before);
  });
});

it('speaks Spanish', async () => {
  const { click, card, lettered, typeLetters, enterLetters, findByText } = await open([hello], {}, { locale: 'es' });
  click(110, 105);
  await lettered('0');
  const labelled = within(card()!);
  expect(labelled.getByRole('textbox', { name: 'Espacio entre letras del texto seleccionado, en puntos' })).toBeTruthy();
  for (const name of ['Juntar las letras', 'Separar las letras']) expect(labelled.getByRole('button', { name })).toBeTruthy();
  expect(labelled.getByText('Espacio entre letras')).toBeTruthy();
  typeLetters('99');
  enterLetters();
  await findByText('El espacio entre letras es un número de puntos entre -0,2 y 1 veces el tamaño del texto. Se ha restaurado el campo.');
});
