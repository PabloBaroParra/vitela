// The colours of an annotation: the palette, the recent ones and the
// browser's own picker, whose choice is one however often it says it changed.

import { act, cleanup, fireEvent, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { Rgb } from '@vitela/core';
import { SaveWaitsForEditsContext } from '../save/MarkDirtyContext';
import { ColorChoice } from './ColorChoice';
import { PALETTE } from './drawing';

beforeEach(() => void vi.useFakeTimers());
afterEach(() => {
  cleanup();
  vi.useRealTimers();
});

const YELLOW = PALETTE[0]!.color;
const TEAL: Rgb = { r: 18, g: 171, b: 52 };
const PINK: Rgb = { r: 255, g: 238, b: 255 };

function choice(color: Rgb = YELLOW, recent: readonly Rgb[] = []) {
  const onColor = vi.fn();
  const shown = (now: Rgb, subject = 1, choose = onColor) => <ColorChoice label="Colour" color={now} recent={recent} subject={subject} onColor={choose} />;
  const view = render(shown(color));
  const picker = view.getByLabelText(/^Other colour/) as HTMLInputElement;
  const drag = (...hexes: readonly string[]) => hexes.forEach((value) => fireEvent.input(picker, { target: { value } }));
  const pick = (hex: string) => {
    drag(hex);
    // Set already, as the browser has it by then.
    act(() => void picker.dispatchEvent(new Event('change', { bubbles: true })));
  };
  const rest = () => act(() => void vi.advanceTimersByTime(1000));
  return { ...view, onColor, picker, drag, pick, rest, show: (...args: Parameters<typeof shown>) => view.rerender(shown(...args)) };
}

describe('ColorChoice', () => {
  it('shows which colour it is: of the palette, a recent one, or another', () => {
    const { getByRole, getAllByRole, picker, show } = choice(YELLOW, [TEAL]);
    const pressed = () => getAllByRole('button', { pressed: true }).map((button) => button.getAttribute('aria-label'));
    expect(pressed()).toEqual(['Yellow']);
    show(TEAL);
    expect(pressed()).toEqual(['#12AB34']);
    expect(getByRole('group', { name: 'Recent colours' }).contains(getByRole('button', { name: '#12AB34' }))).toBe(true);
    expect(picker.dataset.chosen).toBeUndefined();
    show(PINK);
    expect(getByRole('group', { name: 'Colour' }).querySelector('[aria-pressed="true"]')).toBeNull();
    expect(picker.dataset.chosen).toBe('true');
    expect(picker.value).toBe('#ffeeff');
    expect(picker.getAttribute('aria-label')).toBe('Other colour: #FFEEFF');
  });

  it('has no group of recent colours before there is one', () => {
    expect(choice().queryByRole('group', { name: 'Recent colours' })).toBeNull();
  });

  it('takes a recent colour once when pressed twice in a row', () => {
    const { getByRole, onColor } = choice(YELLOW, [PINK, TEAL]);
    const swatch = getByRole('button', { name: '#12AB34' });
    fireEvent.click(swatch, { detail: 1 });
    // The colours have changed places: another may be under the pointer.
    fireEvent.click(swatch, { detail: 2 });
    expect(onColor.mock.calls).toEqual([[TEAL]]);
  });

  it('is one choice however the picker says it, and none while it is dragged about', () => {
    const { onColor, drag, pick, rest } = choice();
    drag('#111111', '#222222');
    rest();
    expect(onColor).not.toHaveBeenCalled();
    pick('#333333');
    pick('#12ab34');
    rest();
    expect(onColor.mock.calls).toEqual([[TEAL]]);
  });

  it('is left alone by a picker closed without choosing', () => {
    for (const close of [
      // Escape puts the colour it began with back (seen in Chromium), or is the editor's to hear.
      ({ drag }: ReturnType<typeof choice>) => drag('#111111', '#ffdc00'),
      ({ drag, picker }: ReturnType<typeof choice>) => (drag('#111111'), fireEvent.keyDown(picker, { key: 'Escape' })),
      ({ picker }: ReturnType<typeof choice>) => fireEvent.click(picker),
    ]) {
      const view = choice();
      close(view);
      fireEvent.pointerDown(document.body);
      fireEvent.blur(view.picker);
      view.rest();
      view.unmount();
      expect(view.onColor).not.toHaveBeenCalled();
    }
  });

  it('takes the colour last shown when a press outside closes the picker, before its change comes', () => {
    const { onColor, drag, picker, rest } = choice();
    drag('#111111', '#12ab34');
    fireEvent.pointerDown(document.body);
    expect(onColor.mock.calls).toEqual([[TEAL]]);
    fireEvent.blur(picker);
    act(() => void picker.dispatchEvent(new Event('change', { bubbles: true })));
    rest();
    expect(onColor).toHaveBeenCalledTimes(1);
  });

  it('takes the colour last shown when what it is of goes away', () => {
    const { onColor, drag, show } = choice();
    drag('#12ab34');
    const next = vi.fn();
    show(YELLOW, 2, next);
    expect(onColor.mock.calls).toEqual([[TEAL]]);
    expect(next).not.toHaveBeenCalled();
  });

  it('is not written over while it is open, and shows the colour there is once it is not', () => {
    const { onColor, drag, picker, rest, show } = choice();
    fireEvent.click(picker);
    show(PINK);
    expect(picker.value).toBe('#ffdc00');
    drag('#12ab34');
    show(YELLOW);
    show(PINK);
    fireEvent.blur(picker);
    expect(picker.value).toBe('#12ab34');
    act(() => void picker.dispatchEvent(new Event('change', { bubbles: true })));
    rest();
    expect(onColor.mock.calls).toEqual([[TEAL]]);

    show(TEAL);
    fireEvent.click(picker);
    show(YELLOW);
    expect(picker.value).toBe('#12ab34');
    fireEvent.pointerDown(document.body);
    expect(picker.value).toBe('#ffdc00');
  });

  it('is taken before a save is made, wherever the focus is', () => {
    const waits = new Set<() => Promise<unknown>>();
    const onColor = vi.fn();
    const { getByLabelText } = render(
      <SaveWaitsForEditsContext.Provider value={(settled) => (waits.add(settled), () => void waits.delete(settled))}>
        <ColorChoice label="Colour" color={YELLOW} recent={[]} onColor={onColor} />
      </SaveWaitsForEditsContext.Provider>,
    );
    fireEvent.change(getByLabelText(/^Other colour/), { target: { value: '#12ab34' } });
    for (const settled of waits) void settled();
    expect(onColor.mock.calls).toEqual([[TEAL]]);
  });

  it('takes the colour picked before anything else is pressed, typed or shown', () => {
    for (const next of [
      // The focus is not on it: Safari leaves it where it was.
      () => fireEvent.keyDown(document.body, { key: 'z', metaKey: true }),
      ({ picker }: ReturnType<typeof choice>) => fireEvent.blur(picker),
      () => fireEvent.pointerDown(document.body),
      ({ show }: ReturnType<typeof choice>) => show(YELLOW, 2, vi.fn()),
      ({ unmount }: ReturnType<typeof choice>) => unmount(),
    ]) {
      const view = choice();
      view.pick('#12ab34');
      next(view);
      expect(view.onColor.mock.calls).toEqual([[TEAL]]);
      view.rest();
      expect(view.onColor).toHaveBeenCalledTimes(1);
      cleanup();
    }
  });

  it('gives way to a colour of the palette pressed right after', () => {
    const { onColor, pick, rest, getByRole } = choice();
    pick('#12ab34');
    const blue = getByRole('button', { name: 'Blue' });
    fireEvent.pointerDown(blue);
    fireEvent.click(blue);
    rest();
    expect(onColor.mock.calls).toEqual([[PALETTE[2]!.color]]);
  });

  it('shows the colour it still has when the one picked is refused', async () => {
    const { pick, picker, rest } = choice();
    pick('#12ab34');
    rest();
    await act(async () => {});
    expect(picker.value).toBe('#ffdc00');
  });
});
