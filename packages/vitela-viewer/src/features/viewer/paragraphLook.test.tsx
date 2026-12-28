// The alignment and the line spacing of the paragraph selected in "Edit
// content": who gets them, what each press and value asks of the engine and
// in which order, and what is refused. The sequences are the Linux shell's
// (`content_edit/text_look/tests.rs`).

import { act, fireEvent, waitFor, within } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { first, hello, open, other, refusal, second, settle, stylingEngine, text, withPages } from '../../test/textLookHarness';

withPages();

const PARAGRAPH = [first, second];
const LEFT = 'Align the lines to the left';
const CENTER = 'Centre the lines';
const RIGHT = 'Align the lines to the right';
const JUSTIFY = 'Justify the lines, from edge to edge but for the last one';
const HINT = 'Tick “Whole paragraph” to align its lines or change their spacing.';
const SPACING_INVALID = 'Line spacing is a number of points from 0.9 to 2.4 times the text size. The field was put back.';
const UNREAD = 'How this text looks now could not be read, so nothing was changed. Try again.';
const isOff = (button: HTMLElement) => button.getAttribute('aria-disabled') === 'true';

describe('who gets the controls of the lines', () => {
  it('is no line alone, and a line of a paragraph once the whole of it is ticked', async () => {
    const { click, card, shows, spacing, swatch, spaced, aligned, styles } = await open([hello, ...PARAGRAPH]);
    click(110, 105);
    await shows('12');
    expect(card()!.querySelector('.text-look__align, .text-look__spacing')).toBeNull();
    click(110, 318);
    await shows('12');
    await within(card()!).findByText(HINT);
    expect(isOff(swatch(CENTER)) && spacing().readOnly).toBe(true);
    fireEvent.click(swatch(CENTER));
    fireEvent.click(swatch('Lines further apart'));
    fireEvent.keyDown(spacing(), { key: 'Enter' });
    expect(styles()).toEqual([]);
    fireEvent.click(within(card()!).getByRole('checkbox', { name: 'Whole paragraph' }));
    await spaced('14');
    expect(within(card()!).queryByText(HINT)).toBeNull();
    expect(aligned()).toEqual([LEFT]);
    expect(within(card()!).getByRole('group', { name: 'Alignment' })).toBeTruthy();
    expect(within(card()!).getByRole('textbox', { name: 'Line spacing of the selected paragraph, in points' })).toBe(spacing());
  });

  it('is a selection of several texts that is exactly a paragraph', async () => {
    const { click, card, spaced, swatch, styles, chosen, aligned } = await open([other, ...PARAGRAPH]);
    click(110, 305);
    click(110, 318, { ctrlKey: true });
    await spaced('14');
    fireEvent.click(swatch(RIGHT));
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], alignment: 'right' }]));
    await spaced('14');
    expect(aligned()).toEqual([RIGHT]);
    expect(chosen()).toEqual(['First line', 'Second line']);
    click(110, 155, { ctrlKey: true });
    await waitFor(() => expect(card()!.querySelector('.text-look__spacing')).toBeNull());
  });
});

describe('the alignment of a paragraph', () => {
  it('is one step a press, none for where the lines are, and keeps the paragraph and the focus', async () => {
    const { pickParagraph, spaced, swatch, styles, aligned, card, selected } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    fireEvent.click(swatch(LEFT));
    act(() => swatch(CENTER).focus());
    fireEvent.click(swatch(CENTER));
    // Pressed twice, it is one step.
    fireEvent.click(swatch(CENTER));
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], alignment: 'center' }]));
    await spaced('14');
    expect(aligned()).toEqual([CENTER]);
    expect(document.activeElement).toBe(swatch(CENTER));
    expect(within(card()!).getByRole<HTMLInputElement>('checkbox').checked).toBe(true);
    expect(selected()).toBe(1);
    fireEvent.click(swatch(JUSTIFY));
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [13, 14], alignment: 'justified' }));
    await spaced('14');
    fireEvent.click(swatch(LEFT));
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [23, 24], alignment: 'left' }));
    await spaced('14');
    expect(styles()).toHaveLength(3);
  });

  it('shows every edge the lines are at, and asks for none of them', async () => {
    const { pickParagraph, spaced, swatch, styles, aligned } = await open(PARAGRAPH, {}, { lines: { alignedAs: ['left', 'center', 'right'] } });
    await pickParagraph();
    await spaced('14');
    expect(aligned()).toEqual([LEFT, CENTER, RIGHT]);
    fireEvent.click(swatch(RIGHT));
    await act(async () => {});
    expect(styles()).toEqual([]);
  });

  it.each([
    ['the field keeping the focus', false],
    ['the press leaving the field', true],
  ])('comes after what was being typed, each its own step: %s', async (_how, leaves) => {
    const { pickParagraph, spaced, type, typeSpacing, size, spacing, swatch, styles } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    type('18');
    if (leaves) fireEvent.blur(size());
    fireEvent.click(swatch(RIGHT));
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], sizePt: 18 }, { runs: [13, 14], alignment: 'right' }]));
    await spaced('21');
    typeSpacing('25');
    if (leaves) fireEvent.blur(spacing());
    fireEvent.click(swatch(CENTER));
    await waitFor(() => expect(styles().slice(2)).toEqual([{ runs: [23, 24], leadingPt: 25 }, { runs: [33, 34], alignment: 'center' }]));
    await spaced('25');
    expect(styles()).toHaveLength(4);
  });

  it.each([
    ['1x', 'size', 'Text size is a number of points from 1 to 1000. The field was put back.', false],
    ['', 'spacing', SPACING_INVALID, false],
    ['99', 'spacing', SPACING_INVALID, false],
    ['1x', 'size', 'Text size is a number of points from 1 to 1000. The field was put back.', true],
    ['99', 'spacing', SPACING_INVALID, true],
  ])('is not stopped by %j as the %s, which is put back and says why (left first: %4$s)', async (typed, field, why, leaves) => {
    const { pickParagraph, spaced, type, typeSpacing, size, spacing, swatch, styles, aligned, findByText } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    const input = field === 'size' ? size : spacing;
    (field === 'size' ? type : typeSpacing)(typed);
    if (leaves) fireEvent.blur(input());
    fireEvent.click(swatch(RIGHT));
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [3, 4], alignment: 'right' }));
    await spaced('14');
    expect(size().value).toBe('12');
    expect(aligned()).toEqual([RIGHT]);
    await findByText(why);
  });

  it.each([
    ['at once', false],
    ['once the size is in, and not read back', true],
  ])('is judged by where a size just typed leaves the lines: %s', async (_how, landed) => {
    const { pickParagraph, spaced, type, enter, swatch, styles, aligned } = await open(PARAGRAPH, {}, { lines: { alignedAs: ['left', 'right'] }, resized: { alignedAs: ['left'] } });
    await pickParagraph();
    await spaced('14');
    type('18');
    enter();
    if (landed) await waitFor(() => expect(styles()).toHaveLength(1), { interval: 1 });
    fireEvent.click(swatch(RIGHT));
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], sizePt: 18 }, { runs: [13, 14], alignment: 'right' }]));
    await spaced('21');
    expect(aligned()).toEqual([RIGHT]);
  });

  it('records nothing for where a size just typed leaves the lines', async () => {
    const { pickParagraph, spaced, type, enter, swatch, styles, selected, getByRole, lines } = await open(PARAGRAPH, {}, { resized: { alignedAs: ['left', 'right'] } });
    await pickParagraph();
    await spaced('14');
    type('18');
    enter();
    fireEvent.click(swatch(RIGHT));
    await spaced('21');
    expect(styles()).toHaveLength(1);
    expect(selected()).toBe(1);
    // One undo takes the size back: the press left no step.
    fireEvent.click(getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(lines().leadingPt).toBe(14));
  });

  it('is not said to be refused for a spacing refused before a colour that went in', async () => {
    const { pickParagraph, spaced, typeSpacing, enterSpacing, picker, swatch, styles, findByText, queryByText } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    typeSpacing('99');
    enterSpacing();
    await findByText(SPACING_INVALID);
    await spaced('14');
    fireEvent.change(picker(), { target: { value: '#112233' } });
    fireEvent.blur(picker());
    await waitFor(() => expect(queryByText(SPACING_INVALID)).toBeNull());
    await spaced('14');
    fireEvent.click(swatch(RIGHT));
    await waitFor(() => expect(styles().at(-1)).toMatchObject({ alignment: 'right' }));
    await spaced('14');
    await act(() => settle());
    expect(queryByText(SPACING_INVALID)).toBeNull();
  });

  it('does not show a refused spacing while the alignment asked for after it goes in', async () => {
    const { engine } = stylingEngine(PARAGRAPH);
    const { pickParagraph, spaced, typeSpacing, spacing, swatch, aligned } = await open(PARAGRAPH, {
      applyEdit: (handle, edit) => (edit.kind === 'setTextStyle' && edit.change.alignment ? new Promise(() => {}) : engine.applyEdit(handle, edit)),
    });
    await pickParagraph();
    await spaced('14');
    typeSpacing('99');
    fireEvent.click(swatch(RIGHT));
    expect(spacing().value).toBe('99');
    await waitFor(() => expect(spacing().value).toBe('14'));
    expect(aligned()).toEqual([RIGHT]);
  });

  it('is undone by the undo pressed for it, once', async () => {
    const { pickParagraph, spaced, swatch, lines, getByRole } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    fireEvent.click(swatch(CENTER));
    await waitFor(() => expect(lines().alignedAs).toEqual(['center']));
    await spaced('14');
    fireEvent.click(getByRole('button', { name: 'Undo' }));
    await waitFor(() => expect(lines().alignedAs).toEqual(['left']));
  });
});

describe('the line spacing of a paragraph', () => {
  it('goes in on Enter, when the field is left and by steps, which add up', async () => {
    const { pickParagraph, spaced, typeSpacing, enterSpacing, spacing, swatch, styles } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    typeSpacing('16,5');
    expect(styles()).toEqual([]);
    enterSpacing();
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], leadingPt: 16.5 }]));
    await spaced('16.5');
    expect(document.activeElement).toBe(spacing());
    typeSpacing('18');
    fireEvent.blur(spacing());
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [13, 14], leadingPt: 18 }));
    await spaced('18');
    for (let press = 0; press < 3; press++) fireEvent.click(swatch('Lines closer together'));
    expect(spacing().value).toBe('15');
    await waitFor(() => expect(styles().slice(2)).toEqual([{ runs: [23, 24], leadingPt: 17 }, { runs: [33, 34], leadingPt: 15 }]));
    await spaced('15');
    typeSpacing('20');
    fireEvent.keyDown(spacing(), { key: 'Escape' });
    fireEvent.blur(spacing());
    await spaced('15');
    expect(styles()).toHaveLength(4);
  });

  it.each([
    ['while the size goes in', false],
    ['once it is in, and not read back', true],
  ])('steps on from what another size leaves it as, the presses adding up: %s', async (_how, landed) => {
    const { pickParagraph, spaced, spacing, type, enter, swatch, styles } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    type('18');
    enter();
    if (landed) await waitFor(() => expect(styles()).toHaveLength(1), { interval: 1 });
    expect(isOff(swatch('Lines further apart'))).toBe(false);
    for (let press = 0; press < 3; press++) fireEvent.click(swatch('Lines further apart'));
    fireEvent.click(swatch('Lines closer together'));
    await act(() => settle());
    await spaced('23');
    expect(styles()[0]).toEqual({ runs: [3, 4], sizePt: 18 });
    expect(styles().at(-1)).toMatchObject({ leadingPt: 23 });
    expect(spacing().value).toBe('23');
  });

  it.each(['a save', 'an undo'])('has the presses held behind another size in before %s', async (what) => {
    const { pickParagraph, spaced, type, enter, swatch, styles, lines, getByRole } = await open(PARAGRAPH, {}, { initial: { canUndo: true } });
    await pickParagraph();
    await spaced('14');
    type('18');
    enter();
    fireEvent.click(swatch('Lines further apart'));
    fireEvent.click(swatch('Lines further apart'));
    if (what === 'an undo') fireEvent.click(getByRole('button', { name: 'Undo' }));
    await act(() => settle());
    expect(styles()).toEqual([{ runs: [3, 4], sizePt: 18 }, { runs: [13, 14], leadingPt: 23 }]);
    expect(lines().leadingPt).toBe(what === 'an undo' ? 21 : 23);
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(styles()).toHaveLength(2);
  });

  it('drops the presses held behind another size that leaves no paragraph, and never gives them to one line', async () => {
    const fake = stylingEngine(PARAGRAPH);
    const isNone = () => fake.edits.length > 0;
    const { pickParagraph, spaced, type, enter, swatch, size } = await open(PARAGRAPH, {
      ...fake.engine,
      readParagraphBlocks: async () => (isNone() ? [] : fake.engine.readParagraphBlocks()),
      textOffer: async (...args) => ({ ...(await fake.engine.textOffer(...args)), ...(isNone() ? { paragraph: null } : {}) }),
    });
    await pickParagraph();
    await spaced('14');
    type('18');
    enter();
    fireEvent.click(swatch('Lines further apart'));
    fireEvent.click(swatch('Lines further apart'));
    await act(() => settle());
    await waitFor(() => expect(size().readOnly).toBe(false));
    await act(() => new Promise((resolve) => setTimeout(resolve, 50)));
    expect(fake.styles()).toEqual([{ runs: [3, 4], sizePt: 18 }]);
  });

  it('evens uneven lines out when their average is entered, not when the field is only left', async () => {
    const { pickParagraph, spaced, typeSpacing, enterSpacing, spacing, styles } = await open(PARAGRAPH, {}, { lines: { leadingPt: 14.5, evenlySpaced: false } });
    await pickParagraph();
    await spaced('14.5');
    act(() => spacing().focus());
    fireEvent.blur(spacing());
    typeSpacing('15');
    typeSpacing('14.5');
    fireEvent.blur(spacing());
    await act(() => settle());
    expect(styles()).toEqual([]);
    enterSpacing();
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], leadingPt: 14.5 }]));
    enterSpacing();
    await spaced('14.5');
    enterSpacing();
    await act(() => settle());
    expect(styles()).toHaveLength(1);
  });

  it('evens uneven lines out when entered while another size goes in, by the average that leaves', async () => {
    const { pickParagraph, spaced, type, enter, spacing, enterSpacing, styles } = await open(PARAGRAPH, {}, { lines: { leadingPt: 14.5, evenlySpaced: false } });
    await pickParagraph();
    await spaced('14.5');
    type('18');
    enter();
    act(() => spacing().focus());
    enterSpacing();
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], sizePt: 18 }, { runs: [13, 14], leadingPt: 21.75 }]));
    await spaced('21.75');
  });

  it('and the alignment that went in are still known when the step after them is refused', async () => {
    const { engine } = stylingEngine(PARAGRAPH);
    let paint = () => {};
    const painted = new Promise<void>((resolve) => (paint = resolve));
    const { pickParagraph, spaced, typeSpacing, enterSpacing, spacing, type, enter, size, swatch, aligned } = await open(PARAGRAPH, {
      ...engine,
      applyEdit: async (handle, edit) => {
        const change = edit.kind === 'setTextStyle' ? edit.change : {};
        if (change.sizePt || change.alignment === 'right') throw refusal('inTheWay');
        if (change.color) await painted;
        return engine.applyEdit(handle, edit);
      },
    });
    await pickParagraph();
    await spaced('14');
    typeSpacing('20');
    enterSpacing();
    fireEvent.click(swatch(CENTER));
    type('15');
    enter();
    fireEvent.click(swatch(RIGHT));
    // Holds the text back from being read again.
    fireEvent.click(swatch('Red'));
    await waitFor(() => expect(size().value).toBe('12'));
    await waitFor(() => expect(aligned()).toEqual([CENTER]));
    expect(spacing().value).toBe('20');
    fireEvent.click(swatch('Lines further apart'));
    expect(spacing().value).toBe('21');
    fireEvent.click(swatch(LEFT));
    await act(async () => paint());
    await waitFor(() => expect(aligned()).toEqual([LEFT]));
    await spaced('21');
  });

  it.each([
    ['still typed with it', false],
    ['left for it', true],
  ])('is asked for after a size that scales the one it reads the same as: %s', async (_how, leaves) => {
    const { pickParagraph, spaced, size, spacing, styles, lines } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    // The size makes it 17.5 first.
    fireEvent.change(size(), { target: { value: '15' } });
    if (leaves) fireEvent.blur(size());
    for (const value of ['1', '14']) fireEvent.change(spacing(), { target: { value } });
    await act(() => settle());
    expect(styles()).toEqual([{ runs: [3, 4], sizePt: 15 }, { runs: [13, 14], leadingPt: 14 }]);
    expect(lines().leadingPt).toBe(14);
  });

  it('goes to the paragraph it was typed for when the box is unticked', async () => {
    const { pickParagraph, spaced, typeSpacing, styles, card, shows, type, enter } = await open(PARAGRAPH);
    await pickParagraph();
    await spaced('14');
    typeSpacing('20');
    // Not `blur`: a press on a box leaves the field alone in some browsers.
    fireEvent.click(within(card()!).getByRole('checkbox'));
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], leadingPt: 20 }]));
    await within(card()!).findByText(HINT);
    await shows('12');
    type('9');
    enter();
    await waitFor(() => expect(styles().at(-1)).toEqual({ runs: [14], sizePt: 9 }));
  });

  it('goes to its paragraph when another text is pressed', async () => {
    const { pickParagraph, spaced, typeSpacing, styles, click, shows, chosen } = await open([other, ...PARAGRAPH]);
    await pickParagraph();
    await spaced('14');
    typeSpacing('20');
    click(110, 155);
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], leadingPt: 20 }]));
    await shows('20');
    expect(chosen()).toEqual(['Other']);
  });
});

describe('lines that cannot be moved', () => {
  it('say why by the reason of each, the rest still working', async () => {
    const { pickParagraph, swatch, spacing, styles, findByText, card } = await open(PARAGRAPH, {}, { lines: { spacingRefusal: 'textBeside', justifyRefusal: 'gapsTooWide' } });
    await pickParagraph();
    await findByText('There is text beside lines of this paragraph, as in columns or a table, so its line spacing cannot be changed.');
    await findByText('A line of this paragraph is too short to fill the width without very wide gaps, so it cannot be justified.');
    expect(spacing().value).toBe('14');
    expect(spacing().readOnly).toBe(true);
    expect(isOff(swatch(JUSTIFY)) && !isOff(swatch(RIGHT))).toBe(true);
    fireEvent.click(swatch(JUSTIFY));
    fireEvent.click(swatch('Lines further apart'));
    fireEvent.click(swatch(RIGHT));
    await waitFor(() => expect(styles()).toEqual([{ runs: [3, 4], alignment: 'right' }]));
    expect(card()!.querySelectorAll('.text-look__why')).toHaveLength(2);
  });

  it('are held whole on a turned page, once said', async () => {
    const { pickParagraph, swatch, spacing, card, size, findByText } = await open(PARAGRAPH, {}, { lines: { refusal: 'notLevel', justifyRefusal: 'notLevel' } });
    await pickParagraph();
    await findByText('This text is not level on the page as it is shown, so its lines cannot be moved.');
    expect(card()!.querySelectorAll('.text-look__why')).toHaveLength(1);
    expect([LEFT, CENTER, RIGHT, JUSTIFY].every((name) => isOff(swatch(name))) && spacing().readOnly).toBe(true);
    expect(size().readOnly).toBe(false);
  });

  it.each([
    ['en', 'Other text is between the lines of this paragraph, or where they would go, so they cannot be moved.', 'Centre the lines'],
    ['es', 'Hay otro texto entre las líneas de este párrafo, o donde irían, así que no se pueden mover.', 'Centrar las líneas'],
  ] as const)('say in the reader’s words what is known only on trying: %s', async (locale, why, center) => {
    const { pickParagraph, spaced, swatch, findByText, container, selected, aligned } = await open(
      PARAGRAPH,
      { applyEdit: async () => Promise.reject(refusal('inTheWay')) },
      { locale },
    );
    await pickParagraph();
    await spaced('14');
    fireEvent.click(swatch(center));
    await findByText(why);
    expect(container.textContent).not.toContain('the core');
    await spaced('14');
    expect(selected()).toBe(1);
    expect(aligned()).toHaveLength(1);
  });

  it('are held with the reason when the core finds no paragraph in what was ticked', async () => {
    const fake = stylingEngine(PARAGRAPH);
    const { click, shows, card, swatch, findByText } = await open(PARAGRAPH, {
      textOffer: async (...args) => ({ ...(await fake.engine.textOffer(...args)), paragraph: null }),
    });
    click(110, 318);
    await shows('12');
    fireEvent.click(await within(card()!).findByRole('checkbox'));
    await findByText('Only the lines of one whole paragraph, with all of its text selected, can be moved.');
    expect(isOff(swatch(CENTER))).toBe(true);
  });
});

it.each([
  ['cannot be read', async () => Promise.reject(new Error('the core’s words'))],
  ['is not known to the page', async () => null],
])('says why when the average entered goes in after a size, and the look it is worked out from %s', async (_how, unread) => {
  const fake = stylingEngine(PARAGRAPH, { lines: { leadingPt: 14.5, evenlySpaced: false } });
  let refused = 0;
  const { pickParagraph, spaced, type, enter, enterSpacing, findByText, container } = await open(PARAGRAPH, {
    ...fake.engine,
    textOffer: async (...args) => (args[2].includes(13) && refused++ === 0 ? unread() : fake.engine.textOffer(...args)),
  });
  await pickParagraph();
  await spaced('14.5');
  type('18');
  enter();
  enterSpacing();
  await findByText(UNREAD);
  expect(container.textContent).not.toContain('the core’s words');
  expect(fake.styles()).toEqual([{ runs: [3, 4], sizePt: 18 }]);
  await spaced('21.75');
});

it('asks nothing of the lines while the content is copied or the text retyped', async () => {
  const { pickParagraph, spaced, swatch, spacing, styles, getByRole } = await open(PARAGRAPH, { copyContentSelection: () => new Promise(() => {}) });
  await pickParagraph();
  await spaced('14');
  fireEvent.click(within(getByRole('group', { name: 'Clipboard' })).getByRole('button', { name: 'Copy' }));
  await waitFor(() => expect(spacing().readOnly).toBe(true));
  fireEvent.click(swatch(CENTER));
  fireEvent.click(swatch('Lines further apart'));
  fireEvent.keyDown(spacing(), { key: 'Enter' });
  expect(styles()).toEqual([]);
});

it('speaks Spanish', async () => {
  const { pickParagraph, spaced, card, typeSpacing, enterSpacing, findByText } = await open([...PARAGRAPH, text(9, 'x', 500)], {}, { locale: 'es' });
  await pickParagraph();
  await spaced('14');
  const labelled = within(card()!);
  expect(labelled.getByRole('group', { name: 'Alineación' })).toBeTruthy();
  for (const name of ['Alinear las líneas a la izquierda', 'Centrar las líneas', 'Alinear las líneas a la derecha', 'Justificar las líneas, de borde a borde salvo la última', 'Juntar las líneas', 'Separar las líneas']) {
    expect(labelled.getByRole('button', { name })).toBeTruthy();
  }
  expect(labelled.getByRole('textbox', { name: 'Interlineado del párrafo seleccionado, en puntos' })).toBeTruthy();
  typeSpacing('99');
  enterSpacing();
  await findByText('El interlineado es un número de puntos entre 0,9 y 2,4 veces el tamaño del texto. Se ha restaurado el campo.');
});
