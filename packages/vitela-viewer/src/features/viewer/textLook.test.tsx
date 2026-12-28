// The size and the colour of the text selected in "Edit content": what the
// tools panel shows and asks of the engine, what is still selected and
// focused afterwards, and what is refused.

import { act, fireEvent, waitFor, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { EditedDocument, TextStyleEdit } from '@vitela/core';
import { BLACK, first, hello, hidden, info, open, other, photo, RED, SCALE, second, settle, stylingEngine, withPages, type Styled } from '../../test/textLookHarness';

withPages();

describe('the size of the selected text', () => {
  it('is shown once text is selected, and not for an image', async () => {
    const { click, card, shows, colour } = await open([hello, photo]);
    expect(card()).toBeNull();
    click(110, 105);
    await shows('12');
    expect(colour()).toBe('#000000');
    click(150, 220);
    await waitFor(() => expect(card()).toBeNull());
  });

  it('changes on Enter as one step, not while typing, and the text and the focus stay', async () => {
    const { click, shows, type, enter, styles, size, selected, getByRole } = await open([hello, other]);
    click(110, 105);
    await shows('12');
    type('1');
    type('18');
    expect(styles()).toEqual([]);
    enter();
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], sizePt: 18 }]));
    await shows('18');
    expect(selected()).toBe(1);
    expect(document.activeElement).toBe(size());
    expect(within(getByRole('group', { name: 'Edit content' })).getByRole('status').textContent).toBe('Text changed.');
    // The text is known by its new id, wherever it went.
    type('18,5');
    fireEvent.blur(size());
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [11], sizePt: 18.5 }));
    await shows('18.5');
    expect(selected()).toBe(1);
  });

  it('records nothing for the size already there, nor for one taken back with Escape', async () => {
    const { click, shows, type, enter, styles, size } = await open([hello]);
    click(110, 105);
    await shows('12');
    type('12.00 pt');
    enter();
    await shows('12');
    type('40');
    fireEvent.keyDown(size(), { key: 'Escape' });
    await shows('12');
    fireEvent.blur(size());
    expect(styles()).toEqual([]);
  });

  it('puts a wrong one back and says why', async () => {
    const { click, shows, type, enter, styles, findByText } = await open([hello]);
    click(110, 105);
    await shows('12');
    type('huge');
    enter();
    await findByText('Text size is a number of points from 1 to 1000. The field was put back.');
    await shows('12');
    expect(styles()).toEqual([]);
  });

  it('goes up and down by a point, presses made while one runs adding up', async () => {
    const { click, shows, styles, swatch, size } = await open([hello]);
    click(110, 105);
    await shows('12');
    for (let press = 0; press < 4; press++) fireEvent.click(swatch('Larger text'));
    expect(size().value).toBe('16');
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], sizePt: 13 }, { runs: [11], sizePt: 16 }]));
    await shows('16');
    fireEvent.keyDown(size(), { key: 'ArrowDown' });
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [21], sizePt: 15 }));
  });

  it('goes to the text it was typed for when another is pressed, which is then selected', async () => {
    const { click, shows, type, styles, selected } = await open([hello, other]);
    click(110, 105);
    await shows('12');
    type('14');
    click(110, 155);
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], sizePt: 14 }]));
    await shows('20');
    expect(selected()).toBe(1);
    expect(styles()).toHaveLength(1);
  });

  it.each([[true], [false]])('goes to its text when another joins it with Ctrl, both then selected (new ids: %s)', async (renames) => {
    const { click, shows, type, styles, chosen, colour } = await open([hello, other], {}, { renames });
    click(110, 105);
    await shows('12');
    type('14');
    click(110, 155, { ctrlKey: true });
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], sizePt: 14 }]));
    await waitFor(() => expect(chosen()).toEqual(['Hello', 'Other']));
    await waitFor(() => expect(colour()).toBe('Mixed'));
  });

  it('goes to all the texts it was typed for when one of them is taken out', async () => {
    const { click, shows, type, styles, chosen, size } = await open([hello, other, first]);
    click(110, 105);
    click(110, 155, { ctrlKey: true });
    await waitFor(() => expect(size().placeholder).toBe('Mixed'));
    await waitFor(() => expect(size().readOnly).toBe(false));
    type('14');
    click(110, 105, { ctrlKey: true });
    await waitFor(() => expect(styles()).toEqual([{ runs: [1, 2], sizePt: 14 }]));
    await waitFor(() => expect(chosen()).toEqual(['Other']));
    await shows('14');
  });

  it.each([
    ['at once', async () => {}],
    ['with the change landing meanwhile', async () => act(async () => {})],
  ])('goes to its text when a marquee gathers others, which are then selected: %s', async (_when, middle) => {
    const { click, marquee, shows, type, styles, chosen } = await open([hello, other, photo]);
    click(110, 105);
    await shows('12');
    type('14');
    await marquee([50, 140], [300, 260], {}, middle);
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], sizePt: 14 }]));
    await waitFor(() => expect(chosen()).toEqual(['Other', 'image']));
  });

  it('goes to its text when a marquee adds to it', async () => {
    const { click, marquee, shows, type, styles, chosen } = await open([hello, other, photo]);
    click(110, 105);
    await shows('12');
    type('14');
    await marquee([50, 140], [300, 260], { shiftKey: true });
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], sizePt: 14 }]));
    await waitFor(() => expect(chosen()).toEqual(['Hello', 'Other', 'image']));
  });

  it('goes in before the text is dragged, which then moves and stays selected', async () => {
    const { click, pull, shows, type, styles, edits, chosen } = await open([hello, other]);
    click(110, 105);
    await shows('12');
    type('14');
    pull([110, 105], [130, 115]);
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ kind: 'moveTextRun', runId: 11 }));
    // Larger, its box began 10 higher by then: it goes down to where it was shown.
    expect(edits.at(-1)).toMatchObject({ dx: expect.closeTo(20), dy: expect.closeTo(20) });
    expect(styles()).toEqual([{ runs: [1], sizePt: 14 }]);
    await shows('14');
    expect(chosen()).toEqual(['Hello']);
    expect(edits).toHaveLength(2);
  });

  it('goes in before a group is dragged, which then moves and stays selected', async () => {
    const { click, pull, shows, type, styles, edits, chosen, size } = await open([hello, other]);
    click(110, 105);
    click(110, 155, { ctrlKey: true });
    await waitFor(() => expect(size().placeholder).toBe('Mixed'));
    await waitFor(() => expect(size().readOnly).toBe(false));
    type('14');
    pull([110, 105], [130, 115]);
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ kind: 'moveContentSelection', members: { runIds: [11, 12] } }));
    expect(styles()).toEqual([{ runs: [1, 2], sizePt: 14 }]);
    await shows('14');
    expect(chosen()).toEqual(['Hello', 'Other']);
  });

  it('is refused without losing the drag, and the text stays selected', async () => {
    const fake = stylingEngine([hello]);
    const { click, pull, shows, type, chosen, edits } = await open([hello], {
      applyEdit: async (handle, edit) => {
        if (edit.kind === 'setTextStyle') throw new Error('the text is in the way');
        return fake.engine.applyEdit(handle, edit);
      },
      readPageContent: fake.engine.readPageContent,
      textOffer: fake.engine.textOffer,
    });
    click(110, 105);
    await shows('12');
    type('14');
    pull([110, 105], [130, 115]);
    await waitFor(() => expect(fake.edits).toMatchObject([{ kind: 'moveTextRun', runId: 1 }]));
    await shows('12');
    expect(edits).toEqual([]);
    expect(chosen()).toHaveLength(1);
  });

  it.each([
    ['a size', false],
    ['a colour just picked', true],
  ])('goes in before an arrow key moves the text: %s', async (_what, colour) => {
    const { click, shows, type, drag, letGo, styles, edits, chosen, container } = await open([hello]);
    click(110, 105);
    await shows('12');
    if (colour) {
      drag('#304050');
      letGo();
    } else type('14');
    const pages = container.querySelector<HTMLElement>('.viewer__scroller')!;
    // Not `focus()`: in a browser where the press left the focus alone nothing says the field was left.
    fireEvent.keyDown(pages, { key: 'ArrowRight' });
    await waitFor(() => expect(edits.at(-1)).toMatchObject({ kind: 'moveTextRun', runId: 11 }));
    expect(styles()).toHaveLength(1);
    await waitFor(() => expect(chosen()).toEqual(['Hello']));
    expect(edits).toHaveLength(2);
  });

  it('keeps the text selected on a page that has moved since it was read', async () => {
    const two = { ...info, pageCount: 2, pages: [info.pages[0]!, info.pages[0]!] };
    const fake = stylingEngine([hello]);
    let at = 0;
    const pageIds = () => (at === 0 ? [0, 1] : [1, 0]);
    const { click, container, shows, swatch, colour, getByRole } = await open(
      [hello],
      {
        ...fake.engine,
        readPageContent: async (_handle, index) => (index === at ? fake.engine.readPageContent() : { runs: [], images: [], paths: [] }),
        applyEdit: async (handle, edit) => ({ ...(await fake.engine.applyEdit(handle, edit)), info: { ...two, pageIds: pageIds() } }),
        // Takes a page move back: the text's page is the second again, painted as it was.
        undo: async () => {
          at = 1;
          return { info: { ...two, pageIds: pageIds() }, canUndo: false, canRedo: true, annotations: [], addedAnnotationId: null, formFields: [], paintRevision: 0 } as unknown as EditedDocument;
        },
      },
      { initial: { info: { ...two, pageIds: pageIds() }, canUndo: true, paintRevision: 0 } },
    );
    click(110, 105);
    await shows('12');
    fireEvent.click(getByRole('button', { name: 'Undo' }));
    const second = await waitFor(() => {
      const layer = container.querySelectorAll<HTMLElement>('.content-layer')[1]!;
      expect(layer.dataset.state).toBe('ready');
      return layer;
    });
    const press = { pointerId: 1, button: 0, isPrimary: true, clientX: 110 * SCALE, clientY: 105 * SCALE };
    fireEvent.pointerDown(second, { ...press, buttons: 1 });
    fireEvent.pointerUp(second, { ...press, buttons: 0 });
    await shows('12');
    fireEvent.click(swatch('Red'));
    await waitFor(() => expect(colour()).toBe('#DC2828'));
    await shows('12');
    await waitFor(() => expect(fake.edits).toMatchObject([{ kind: 'setTextStyle', page: 1 }]));
    await shows('12');
    expect(container.querySelectorAll('.content-outline[data-state="selected"]')).toHaveLength(1);
  });

  it('is taken by a save, and by leaving the mode', async () => {
    const { click, shows, type, enter, styles, getByRole } = await open([hello]);
    click(110, 105);
    await shows('12');
    type('14');
    enter();
    // Typed while the first still runs: after it, by the name it leaves.
    type('15');
    await act(() => settle());
    expect(styles()).toEqual([{ runs: [1], sizePt: 14 }, { runs: [11], sizePt: 15 }]);
    await shows('15');
    type('16');
    fireEvent.click(getByRole('button', { name: 'Done' }));
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [21], sizePt: 16 }));
  });
});

describe('the colour of the selected text', () => {
  it('takes a palette colour as one step, and none for the one it has', async () => {
    const { click, shows, styles, swatch, colour, selected } = await open([hello]);
    click(110, 105);
    await shows('12');
    expect(swatch('Black').getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(swatch('Black'));
    act(() => swatch('Red').focus());
    fireEvent.click(swatch('Red'));
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], color: RED }]));
    await waitFor(() => expect(colour()).toBe('#DC2828'));
    await shows('12');
    expect(swatch('Red').getAttribute('aria-pressed')).toBe('true');
    expect(document.activeElement).toBe(swatch('Red'));
    expect(selected()).toBe(1);
  });

  it('is one step for a whole drag in the picker, however often it says it changed', async () => {
    const { click, shows, styles, drag, letGo, colour } = await open([hello]);
    click(110, 105);
    await shows('12');
    drag('#102030', '#203040');
    letGo();
    drag('#304050');
    letGo();
    expect(colour()).toBe('#304050');
    expect(styles()).toEqual([]);
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], color: { r: 48, g: 64, b: 80 } }]));
    await shows('12');
    expect(colour()).toBe('#304050');
    expect(styles()).toHaveLength(1);
  });

  it('goes in before what the picker is left for', async () => {
    const { click, shows, styles, drag, letGo, picker } = await open([hello]);
    click(110, 105);
    await shows('12');
    act(() => picker().focus());
    drag('#304050');
    letGo();
    act(() => picker().blur());
    expect(styles()).toEqual([]);
    await act(async () => {});
    expect(styles()).toEqual([{ runs: [1], color: { r: 48, g: 64, b: 80 } }]);
  });

  it.each([
    ['the first step', false],
    ['a later step', true],
  ])('is what Ctrl+Z takes back right after it was picked, the focus still in the picker: %s', async (_which, earlier) => {
    const { click, shows, styles, drag, letGo, picker, now, swatch, colour, container } = await open([hello]);
    click(110, 105);
    await shows('12');
    if (earlier) {
      fireEvent.click(swatch('Red'));
      await waitFor(() => expect(colour()).toBe('#DC2828'));
      await shows('12');
    }
    act(() => picker().focus());
    drag('#304050');
    letGo();
    await act(async () => void fireEvent.keyDown(picker(), { key: 'z', ctrlKey: true }));
    await waitFor(() => expect(styles().at(-1)).toMatchObject({ color: { r: 48, g: 64, b: 80 } }));
    await waitFor(() => expect((now()[0] as Styled).offer.color).toEqual(earlier ? RED : BLACK));
    expect(container.textContent).not.toContain('The page changed');
    await act(() => new Promise((resolve) => setTimeout(resolve, 400)));
    expect(styles()).toHaveLength(earlier ? 2 : 1);
  });

  it('shows the look an undo brings back, though it was read before', async () => {
    let revision = 0;
    let asked = 0;
    const fake = stylingEngine([hello], { renames: false });
    // As in the core, undoing goes back to the repaint the step came from.
    const { click, shows, swatch, colour, getByRole } = await open([hello], {
      ...fake.engine,
      applyEdit: async (handle, edit) => ({ ...(await fake.engine.applyEdit(handle, edit)), paintRevision: ++revision }),
      undo: async () => ({ ...(await fake.engine.undo()), paintRevision: --revision }),
      // The new look is still on its way when it is undone.
      textOffer: (...args) => (++asked === 3 ? new Promise(() => {}) : fake.engine.textOffer(...args)),
    });
    click(110, 105);
    await shows('12');
    fireEvent.click(swatch('Red'));
    // The step asked too, to see whether the text was red already.
    await waitFor(() => expect(asked).toBe(3));
    fireEvent.click(getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(getByRole('button', { name: 'Undo' }).getAttribute('aria-disabled')).toBe('true'));
    click(110, 105);
    await shows('12');
    expect(colour()).toBe('#000000');
  });

  it.each([
    ['the picker keeping the focus', false],
    ['the press leaving the picker', true],
  ])('is the last one chosen, as one step, when a palette colour follows the picker: %s', async (_how, leaves) => {
    const { click, shows, styles, drag, letGo, picker, swatch, colour } = await open([hello]);
    click(110, 105);
    await shows('12');
    act(() => picker().focus());
    drag('#304050');
    letGo();
    if (leaves) act(() => swatch('Red').focus());
    fireEvent.click(swatch('Red'));
    await waitFor(() => expect(styles()).toEqual([{ runs: [1], color: RED }]));
    await act(() => new Promise((resolve) => setTimeout(resolve, 400)));
    expect(styles()).toHaveLength(1);
    expect(colour()).toBe('#DC2828');
  });

  it('refused by the core, leaves the earlier step alone when Ctrl+Z was pressed for it', async () => {
    const fake = stylingEngine([hello]);
    const undo = vi.fn(fake.engine.undo);
    const { click, shows, drag, letGo, picker, findByText, container } = await open(
      [hello],
      { ...fake.engine, undo, applyEdit: async () => Promise.reject(new Error('the text is in the way')) },
      { initial: { canUndo: true } },
    );
    click(110, 105);
    await shows('12');
    act(() => picker().focus());
    drag('#304050');
    letGo();
    await act(async () => void fireEvent.keyDown(picker(), { key: 'z', ctrlKey: true }));
    await findByText(/text is in the way/i);
    await shows('12');
    expect(undo).not.toHaveBeenCalled();
    expect(container.textContent).toMatch(/text is in the way/i);
  });

  it('does not wait for the picker to rest when the document is saved', async () => {
    const { click, shows, styles, drag, letGo } = await open([hello]);
    click(110, 105);
    await shows('12');
    drag('#304050');
    letGo();
    await act(() => settle());
    expect(styles()).toEqual([{ runs: [1], color: { r: 48, g: 64, b: 80 } }]);
  });
});

describe('several texts at once', () => {
  it('shows what differs as mixed, gives all of them the value, and keeps them selected with what is among them', async () => {
    const { click, size, card, colour, type, enter, styles, edits, shows, selected } = await open([hello, other, photo]);
    click(110, 105);
    click(110, 155, { ctrlKey: true });
    click(150, 220, { ctrlKey: true });
    await waitFor(() => expect(colour()).toBe('Mixed'));
    expect(size().value).toBe('');
    expect(size().placeholder).toBe('Mixed');
    expect(within(card()!).getByRole('button', { name: 'Larger text' }).getAttribute('aria-disabled')).toBe('true');
    type('16');
    enter();
    await waitFor(() => expect(styles()).toEqual([{ runs: [1, 2], sizePt: 16 }]));
    expect((edits[0] as TextStyleEdit).members.imageIds).toEqual([6]);
    await shows('16');
    expect(selected()).toBe(3);
    expect(colour()).toBe('Mixed');
  });

  it('changes a whole paragraph as one, and goes on doing so', async () => {
    const { click, card, shows, type, enter, styles, selected } = await open([first, second]);
    click(110, 318);
    await shows('12');
    const whole = () => within(card()!).findByRole<HTMLInputElement>('checkbox', { name: 'Whole paragraph' });
    expect((await whole()).checked).toBe(false);
    fireEvent.click(await whole());
    await shows('12');
    type('14');
    enter();
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], sizePt: 14 }]));
    await shows('14');
    expect((await whole()).checked).toBe(true);
    // The line that was pressed is still the one selected.
    expect(selected()).toBe(1);
    type('15');
    enter();
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [13, 14], sizePt: 15 }));
    await shows('15');
    fireEvent.click(await whole());
    await shows('15');
    type('9');
    enter();
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [24], sizePt: 9 }));
  });
});

it('asks nothing for a whole paragraph ticked while a change of one line runs, until its lines are known again', async () => {
  const fake = stylingEngine([first, second]);
  let land = () => {};
  const { click, card, shows, swatch, size, container } = await open([first, second], {
    ...fake.engine,
    applyEdit: async (handle, edit) => {
      if (fake.edits.length === 0) await new Promise<void>((resolve) => (land = resolve));
      return fake.engine.applyEdit(handle, edit);
    },
  });
  click(110, 318);
  await shows('12');
  const whole = () => within(card()!).findByRole<HTMLInputElement>('checkbox', { name: 'Whole paragraph' });
  await whole();
  fireEvent.click(swatch('Larger text'));
  fireEvent.click(await whole());
  fireEvent.click(swatch('Larger text'));
  fireEvent.click(swatch('Red'));
  await act(async () => land());
  // One line is larger now: the paragraph's sizes differ.
  await waitFor(() => expect(size().placeholder).toBe('Mixed'));
  await waitFor(() => expect(size().readOnly).toBe(false));
  const looks = () => fake.edits.map((edit) => ({ runs: (edit as TextStyleEdit).members.runIds, ...(edit as TextStyleEdit).change }));
  expect(looks()).toEqual([{ runs: [4], sizePt: 13 }]);
  expect(container.textContent).not.toContain('The page changed');
  expect((await whole()).checked).toBe(true);
  fireEvent.click(swatch('Red'));
  await waitFor(() => expect(looks().at(-1)).toEqual({ runs: [13, 14], color: RED }));
});

it('goes on with the line alone when what was ticked is no paragraph any more', async () => {
  const fake = stylingEngine([first, second]);
  const { click, card, shows, swatch } = await open([first, second], {
    ...fake.engine,
    readParagraphBlocks: async () => (fake.edits.length > 0 ? [] : fake.engine.readParagraphBlocks()),
  });
  click(110, 318);
  await shows('12');
  const box = await within(card()!).findByRole('checkbox', { name: 'Whole paragraph' });
  fireEvent.click(swatch('Larger text'));
  fireEvent.click(box);
  await shows('13');
  expect(within(card()!).queryByRole('checkbox')).toBeNull();
  fireEvent.click(swatch('Larger text'));
  await waitFor(() => expect(fake.edits.at(-1)).toMatchObject({ members: { runIds: [14] }, change: { sizePt: 14 } }));
});

describe('text whose look cannot change', () => {
  it('says why, and asks nothing', async () => {
    const { click, card, size, swatch, picker, styles, findByText } = await open([hidden]);
    click(110, 405);
    await findByText('This text is invisible, like the text behind a scanned page, so its look cannot be changed.');
    expect(size().value).toBe('12');
    expect(size().readOnly).toBe(true);
    fireEvent.click(swatch('Red'));
    fireEvent.click(swatch('Larger text'));
    fireEvent.keyDown(size(), { key: 'ArrowUp' });
    expect(fireEvent.click(picker())).toBe(false);
    expect(card()!.querySelectorAll('.text-look__why')).toHaveLength(1);
    expect(styles()).toEqual([]);
  });

  it('shows what the core refused, with the value and the selection as they were', async () => {
    const { click, shows, type, enter, selected, findByText } = await open([hello], {
      applyEdit: async () => Promise.reject(new Error('the text is in the way')),
    });
    click(110, 105);
    await shows('12');
    type('30');
    enter();
    await findByText(/text is in the way/i);
    await shows('12');
    expect(selected()).toBe(1);
  });

  it('waits while the text is being retyped, which is not lost', async () => {
    const { click, layer, shows, size, swatch, container, edits, findByText } = await open([hello], {}, { renames: false });
    click(110, 105);
    await shows('12');
    fireEvent.doubleClick(layer(), { clientX: 110 * SCALE, clientY: 105 * SCALE });
    const editor = await waitFor(() => {
      const field = container.querySelector<HTMLInputElement>('.text-run-editor');
      expect(field).not.toBeNull();
      return field!;
    });
    fireEvent.change(editor, { target: { value: 'Howdy' } });
    await findByText('Finish typing to change how the text looks.');
    expect(size().readOnly).toBe(true);
    fireEvent.click(swatch('Red'));
    expect(edits).toEqual([]);
    fireEvent.blur(editor);
    await waitFor(() => expect(edits).toEqual([{ kind: 'retypeTextRun', page: 0, runId: 1, text: 'Howdy' }]));
    await shows('12');
  });

  it('asks nothing while the content is being copied', async () => {
    const { click, shows, size, swatch, styles, getByRole } = await open([hello], { copyContentSelection: () => new Promise(() => {}) });
    click(110, 105);
    await shows('12');
    fireEvent.click(within(getByRole('group', { name: 'Clipboard' })).getByRole('button', { name: 'Copy' }));
    await waitFor(() => expect(size().readOnly).toBe(true));
    fireEvent.click(swatch('Red'));
    fireEvent.click(swatch('Larger text'));
    expect(styles()).toEqual([]);
  });
});

it('drops the answer about text no longer selected', async () => {
  const answers: (() => void)[] = [];
  const offers = stylingEngine([hello, other]).engine.textOffer;
  const { click, shows, size } = await open([hello, other], {
    textOffer: async (...args) => {
      const offer = await offers(...args);
      if (args[2][0] === 1) await new Promise<void>((resolve) => answers.push(resolve));
      return offer;
    },
  });
  click(110, 105);
  await waitFor(() => expect(answers).toHaveLength(1));
  click(110, 155);
  await shows('20');
  await act(async () => answers[0]!());
  expect(size().value).toBe('20');
});

it('speaks Spanish', async () => {
  const { click, card, shows, colour, type, enter, findByText } = await open([hello, other, hidden], {}, { locale: 'es' });
  click(110, 105);
  await shows('12');
  const labelled = within(card()!);
  expect(labelled.getByRole('textbox', { name: 'Tamaño del texto seleccionado, en puntos' })).toBeTruthy();
  for (const name of ['Texto más pequeño', 'Texto más grande', 'Rojo', 'Negro']) expect(labelled.getByRole('button', { name })).toBeTruthy();
  expect(labelled.getByRole('group', { name: 'Color del texto seleccionado: #000000' })).toBeTruthy();
  expect(labelled.getByLabelText('Otro color')).toBeTruthy();
  type('0');
  enter();
  await findByText('El tamaño del texto es un número de puntos del 1 al 1000. Se ha restaurado el campo.');
  click(110, 155, { ctrlKey: true });
  await waitFor(() => expect(colour()).toBe('Varios'));
  click(110, 405);
  await findByText(/^Este texto es invisible/);
});
